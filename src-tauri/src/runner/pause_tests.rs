use super::*;
use crate::automation_control::run::AutomationRun;
use crate::device_operation::{AutomationKind, DeviceOperation, DeviceOperationCoordinator};
use std::sync::mpsc;

const LIMIT: Duration = Duration::from_secs(5);

fn reserve(account: &DeviceOperationCoordinator) -> AutomationRun {
    let lease = account
        .reserve(DeviceOperation::Automation(AutomationKind::Battle))
        .unwrap();
    AutomationRun::new(lease)
}

impl BattleRunHandle {
    // Unit tests that need only a retained handle don't have to hold a device.
    pub(crate) fn for_test(id: uuid::Uuid, state: RunnerState, max_runs: Option<u32>) -> Self {
        let owner = reserve(&DeviceOperationCoordinator::default());
        Self::new(id, state, max_runs, owner.control())
    }
}

fn run(state: RunnerState) -> BattleRunHandle {
    BattleRunHandle::for_test(uuid::Uuid::new_v4(), state, None)
}

#[test]
fn closing_one_profile_wakes_its_paused_battle_without_releasing_resources_early() {
    let root = tempfile::tempdir().unwrap();
    let profile = || DeviceOperationCoordinator::for_profile(root.path(), uuid::Uuid::new_v4());
    let account = profile();
    let owner = reserve(&account);
    owner.lease().bind_device("battle-device").unwrap();
    let other = reserve(&profile());
    let run = Arc::new(BattleRunHandle::new(
        uuid::Uuid::new_v4(),
        RunnerState::Running,
        None,
        owner.control(),
    ));
    run.set_paused(true).unwrap();
    let worker = run.clone();
    let (tx, rx) = mpsc::channel();
    let (release, cleanup) = mpsc::channel();
    let thread = thread::spawn(move || {
        let _owner = owner;
        let error = worker
            .wait_at_boundary(Duration::ZERO, &mut RunStatistics::new(None), |msg| {
                tx.send(msg.to_owned()).unwrap();
            })
            .unwrap_err();
        assert!(error.is_cancelled());
        assert!(worker.finish_cancelled());
        assert!(!worker.finish_cancelled());
        tx.send("stopped".into()).unwrap();
        cleanup.recv_timeout(LIMIT).unwrap();
    });
    assert_eq!(rx.recv_timeout(LIMIT).unwrap(), "已暂停，进度已保留");
    assert!(account.begin_close());
    run.set_paused(false).unwrap();
    assert_eq!(rx.recv_timeout(LIMIT).unwrap(), "stopped");
    assert!(!other.control().is_cancelled());
    assert!(!account.is_drained());
    assert!(other.lease().bind_device("battle-device").is_err());
    release.send(()).unwrap();
    thread.join().unwrap();
    assert!(account.is_drained());
    other.lease().bind_device("battle-device").unwrap();
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Idle);
    assert!(rx.try_recv().is_err());
}

#[test]
fn unavailable_at_start_holds_the_first_detection_until_explicit_resume() {
    use crate::automation_control::DeviceState;
    use crate::commands::automation::availability;
    use crate::device::availability::TestSource;

    let account = DeviceOperationCoordinator::default();
    let owner = reserve(&account);
    owner.lease().bind_device("battle-device").unwrap();
    let run = BattleRunHandle::new(
        uuid::Uuid::new_v4(),
        RunnerState::Starting,
        None,
        owner.control(),
    );
    let device = TestSource::new(Some(false));
    let _binding = availability::bind(device.availability(), &owner.control());
    assert!(run.worker_started());
    let (send, events) = mpsc::channel();
    let mut client = SidecarClient::scripted([serde_json::json!({"screen": "TeamConfirm"})]);
    let probe = send.clone();
    client.before_next_reply(move || probe.send("detect".to_owned()).unwrap());
    let screen = run
        .detect_next_screen(
            &mut RunStatistics::new(None),
            |message| {
                send.send(message.to_owned()).unwrap();
                if run.state.lock().unwrap().status() == "paused" {
                    assert_eq!(run.control.snapshot().device, DeviceState::Unavailable);
                    assert!(run.set_paused(false).is_err());
                    device.report(Some(true));
                    assert_eq!(run.control.snapshot().device, DeviceState::AwaitingResume);
                    run.set_paused(false).unwrap();
                }
            },
            || client.detect(None),
        )
        .unwrap();
    assert_eq!(screen, Screen::TeamConfirm);
    assert_eq!(client.scripted_requests().len(), 1);
    assert_eq!(
        events.try_iter().collect::<Vec<_>>(),
        ["已暂停，进度已保留", "继续运行", "detect"]
    );
}

#[test]
fn pause_only_takes_effect_between_actions_and_retains_progress() {
    let run = run(RunnerState::Starting);
    let mut statistics = RunStatistics::new(None);
    run.set_paused(true).unwrap();
    assert!(run.worker_started());
    let mut events = Vec::new();
    for action in ["skill A", "skill B"] {
        let paused = run
            .wait_at_boundary(Duration::ZERO, &mut statistics, |msg| {
                events.push(msg.to_owned());
                let state = run.state.lock().unwrap().clone();
                if state.status() == "paused" {
                    assert!(!state.awaiting_decision());
                    assert_eq!(state.event_state(), "Paused");
                    assert_eq!(
                        serde_json::to_value(state).unwrap(),
                        serde_json::json!({"status":"paused"})
                    );
                    run.set_paused(true).unwrap();
                    run.set_paused(false).unwrap();
                    run.set_paused(false).unwrap();
                }
            })
            .unwrap();
        assert!(paused);
        events.push(action.into());
        run.set_paused(true).unwrap();
        run.set_paused(true).unwrap();
        assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
    }
    run.set_paused(false).unwrap();
    assert!(!run
        .wait_at_boundary(Duration::ZERO, &mut statistics, |_| panic!(
            "withdrawn pause"
        ))
        .unwrap());
    assert_eq!(
        events,
        [
            "已暂停，进度已保留",
            "继续运行",
            "skill A",
            "已暂停，进度已保留",
            "继续运行",
            "skill B"
        ]
    );
}

#[test]
fn pause_needs_an_active_run() {
    for state in [RunnerState::Idle, RunnerState::Finished] {
        let run = run(state);
        assert!(run.set_paused(true).is_err());
        assert_eq!(run.set_paused(false), Ok(()));
    }
    let stopping = run(RunnerState::Running);
    stopping.request_stop();
    assert!(stopping.set_paused(true).is_err());
}

#[test]
fn a_check_waiting_for_a_decision_is_not_a_manual_pause() {
    let run = run(RunnerState::Running);
    run.transition_lifecycle(RunnerLifecycleEvent::VerificationBlocked);
    assert!(run.set_paused(true).is_err());
    assert!(run.set_paused(false).is_err());
    let paused = run.state.lock().unwrap().clone();
    assert!(paused.awaiting_decision());
    assert_eq!(paused.event_state(), "Paused");
    assert_eq!(
        serde_json::to_value(paused).unwrap(),
        serde_json::json!({"status":"paused"})
    );
    assert!(
        !run.transition_lifecycle(RunnerLifecycleEvent::PauseEnded)
            .accepted
    );
}

#[test]
fn only_the_paused_battle_keeps_its_remaining_attack_timeout() {
    use crate::automation_control::WaitEvent;

    let start_attack = || {
        let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, None);
        run.control.set_test_time(Duration::ZERO);
        let mut battle = BattleState::new();
        battle.transition(BattleFlowEvent::BattleActionable);
        battle.transition(BattleFlowEvent::AttackButtonTapped { at: run.now() });
        (run, battle)
    };
    let (first, first_battle) = start_attack();
    let (second, second_battle) = start_attack();
    let gate = |run: &BattleRunHandle, battle: &BattleState| {
        attack_screen_wait_gate(
            battle.attack_screen_wait_started_at(),
            run.now(),
            ATTACK_SCREEN_WAIT_TIMEOUT,
        )
    };

    let remaining = Duration::from_millis(100);
    let before_pause = ATTACK_SCREEN_WAIT_TIMEOUT - remaining;
    let after_pause = before_pause + Duration::from_secs(20);
    first.control.request_pause().unwrap();
    first.control.set_test_time(before_pause);
    let paused = first.control.wait_observed(Duration::ZERO, |event| {
        if event == WaitEvent::Paused {
            first.control.set_test_time(after_pause);
            second.control.set_test_time(after_pause);
            assert_eq!(gate(&first, &first_battle), AttackScreenWaitGate::Waiting);
            assert_eq!(
                gate(&second, &second_battle),
                AttackScreenWaitGate::TimedOut
            );
            first.control.request_resume().unwrap();
        }
        None
    });
    assert_eq!(paused, Ok(true));
    assert_eq!(first.now(), Instant::ZERO + before_pause);
    first.control.set_test_time(after_pause + remaining);
    assert_eq!(gate(&first, &first_battle), AttackScreenWaitGate::TimedOut);
}

#[test]
fn paused_entry_wait_only_allows_the_next_scheduled_detection() {
    let run = run(RunnerState::Running);
    let mut statistics = RunStatistics::new(None);
    run.control.set_test_time(Duration::ZERO);
    let mut battle = BattleState::new();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at: run.now(),
    });
    let before = battle.flow.clone();
    let wait = engine::support_select_entry_wait(Screen::Unknown, Screen::SupportSelect).unwrap();
    let paused = Duration::from_secs(30);
    run.set_paused(true).unwrap();
    let mut events = Vec::new();
    let did_pause = run
        .wait_at_boundary(wait, &mut statistics, |msg| {
            events.push(msg.to_string());
            assert_eq!(battle.flow, before);
            if events.len() == 1 {
                run.control.set_test_time(paused);
                run.set_paused(false).unwrap();
            } else {
                assert_eq!(run.now(), Instant::ZERO);
                run.control.set_test_time(paused + wait);
            }
        })
        .unwrap();
    assert!(did_pause);
    assert_eq!(run.now(), Instant::ZERO + Duration::from_secs(2));
    assert_eq!(events, ["已暂停，进度已保留", "继续运行"]);
    assert_eq!(battle.flow, before);
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, run.now(), 100),
        BattleLoadGate::Waiting
    );
}

#[test]
fn late_cancellation_keeps_the_result_already_chosen_by_the_battle() {
    for event in [
        RunnerLifecycleEvent::Finished,
        RunnerLifecycleEvent::Failed {
            message: "触控失败".into(),
        },
    ] {
        let run = run(RunnerState::Running);
        let result = run.transition_lifecycle(event).next;
        run.request_stop();
        assert!(!run.finish_cancelled());
        assert_eq!(*run.state.lock().unwrap(), result);
    }
}
