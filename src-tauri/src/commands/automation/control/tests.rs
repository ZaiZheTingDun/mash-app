use super::*;
use crate::automation_control::{run::AutomationRun, ControlError, ControlPhase};
use crate::automation_protocol::Phase;
use crate::commands::automation::{
    battle_notification::BattleFinish, fail_automation_start, BattleStartup,
};
use crate::craft_essence_enhancement_runner::CraftEssenceEnhancementMode;
use crate::device_operation::{DeviceOperation, DeviceOperationCoordinator};
use crate::profiles::Profiles;
use crate::runner::{BattleRunHandle, BattleSource, RunnerLifecycleEvent, RunnerState};
use crate::Server;
use std::sync::{atomic::Ordering, Arc};
use std::time::Duration;
use tokio::time::timeout;
use uuid::Uuid;

const LIMIT: Duration = Duration::from_secs(5);

fn profile(server: Server) -> (tempfile::TempDir, Arc<ProfileRuntime>) {
    let root = tempfile::tempdir().unwrap();
    let profiles = Profiles::load(root.path(), "控制测试", server).unwrap();
    let profile = profiles.default_profile().unwrap();
    let data = profiles.data_root(profile.id).unwrap().0;
    let runtime = ProfileRuntime::load(&profile, data, root.path()).unwrap();
    (root, Arc::new(runtime))
}

fn reserve(profile: &ProfileRuntime, kind: AutomationKind) -> AutomationRun {
    let coordinator = profile.value::<DeviceOperationCoordinator>();
    AutomationRun::new(
        coordinator
            .reserve(DeviceOperation::Automation(kind))
            .unwrap(),
    )
}

fn install_lottery(profile: &ProfileRuntime, run: &AutomationRun) -> ActiveControl {
    let mut handle = profile.value::<Mutex<LotteryDrawHandle>>().lock().unwrap();
    handle.status = LotteryDrawStatus::Starting;
    handle.control = Some(
        profile
            .controls
            .bind(AutomationKind::LotteryDraw, run.control()),
    );
    profile.controls.snapshot().active.unwrap()
}

fn end_lottery(profile: &ProfileRuntime) {
    let mut handle = profile.value::<Mutex<LotteryDrawHandle>>().lock().unwrap();
    handle.control = None;
    handle.status = LotteryDrawStatus::Stopped;
}

async fn next(rx: &mut mpsc::UnboundedReceiver<ControlSnapshotDto>) -> ControlSnapshotDto {
    timeout(LIMIT, rx.recv()).await.unwrap().unwrap()
}

#[tokio::test]
async fn all_modes_share_the_query_response_and_event_contract() {
    use AutomationKind::*;
    for (kind, server) in [
        (Battle, Server::Jp),
        (LotteryDraw, Server::Cn),
        (ServantEnhancement, Server::Jp),
        (CraftEssenceEnhancement, Server::Cn),
        (FriendPointSummon, Server::Cn),
    ] {
        let (_root, account) = profile(server);
        assert_eq!(
            account.set_run_paused(kind, "old", true),
            Err(ErrorCode::NoActiveRun)
        );
        let owner = reserve(&account, kind);
        let bind = || account.controls.bind(kind, owner.control());
        let _registration;
        match kind {
            Battle => {
                let run = Arc::new(BattleRunHandle::new(
                    Uuid::new_v4(),
                    RunnerState::Starting,
                    None,
                    owner.control(),
                ));
                let mut handle = account.value::<Mutex<RunnerHandle>>().lock().unwrap();
                handle.replace_current(run.clone(), BattleSource::Mcp);
                _registration = account.controls.register(kind, run.run_id, &run.control);
            }
            LotteryDraw => {
                install_lottery(&account, &owner);
            }
            ServantEnhancement => {
                let mut handle = account
                    .value::<Mutex<EnhancementRunnerHandle>>()
                    .lock()
                    .unwrap();
                *handle.state.lock().unwrap() = EnhancementRunnerState::Starting;
                handle.control = Some(bind());
            }
            CraftEssenceEnhancement => {
                *account
                    .value::<Mutex<CraftEssenceEnhancementRunnerHandle>>()
                    .lock()
                    .unwrap() = CraftEssenceEnhancementRunnerHandle::starting(
                    CraftEssenceEnhancementMode::Fast,
                    bind(),
                );
            }
            FriendPointSummon => {
                let mut handle = account
                    .value::<Mutex<FriendPointSummonRunnerHandle>>()
                    .lock()
                    .unwrap();
                *handle.state.lock().unwrap() = FriendPointSummonRunnerState::Starting;
                handle.control = Some(bind());
            }
        }
        let target = account.automation_snapshot().active.unwrap();
        assert_eq!((target.kind, target.phase), (kind, Phase::Starting));
        let wrong = if kind == Battle { LotteryDraw } else { Battle };
        assert_eq!(
            account.set_run_paused(wrong, &target.run_id, true),
            Err(ErrorCode::RunMismatch)
        );
        assert_eq!(
            account.set_run_paused(kind, "stale", true),
            Err(ErrorCode::RunMismatch)
        );
        assert!(!owner.control().snapshot().manual_pause);
        let pause = |paused| account.set_run_paused(kind, &target.run_id, paused);
        let accepted = pause(true).unwrap();
        assert_eq!(accepted.active.as_ref().unwrap().phase, Phase::Pausing);
        assert_eq!(accepted, account.automation_snapshot());
        assert_eq!(accepted, pause(true).unwrap());
        assert!(owner.control().snapshot().manual_pause);

        // Subscribe after a request. Reads and the first coalesced event must
        // describe the same version even if no business progress is emitted.
        let weak = Arc::downgrade(&account);
        let (tx, mut rx) = mpsc::unbounded_channel();
        let relay = tokio::spawn(forward_changes(
            account.controls.take_receiver().unwrap(),
            move || weak.upgrade(),
            |profile| profile.automation_snapshot(),
            move |_, snapshot| tx.send(snapshot).unwrap(),
        ));
        assert_eq!(next(&mut rx).await, accepted);
        let resumed = pause(false).unwrap();
        assert_eq!(next(&mut rx).await, resumed);
        assert_eq!(resumed.active.unwrap(), target);
        owner.control().request_stop();
        assert_eq!(pause(false), Err(ErrorCode::Stopping));
        let stopped = next(&mut rx).await;
        assert_eq!(stopped, account.automation_snapshot());
        assert_eq!(stopped.active.unwrap().phase, Phase::Stopping);
        drop(account);
        timeout(LIMIT, relay).await.unwrap().unwrap();
    }
}

#[test]
fn delayed_command_and_cleanup_cannot_touch_a_new_generation_or_a_parallel_account() {
    let (_root, account) = profile(Server::Cn);
    let (_other_root, other) = profile(Server::Cn);
    let kind = AutomationKind::LotteryDraw;
    let old = reserve(&account, kind);
    let first = install_lottery(&account, &old);
    let parallel = reserve(&other, kind);
    let other_target = install_lottery(&other, &parallel);
    let before = other.automation_snapshot();
    assert_eq!(
        account.set_run_paused(kind, &other_target.run_id, true),
        Err(ErrorCode::RunMismatch)
    );
    // Hold a request between its routing read and the actual mode lock.
    let (release, wait) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let request = scope.spawn(|| {
            let (rx, target) = (wait, first.clone());
            rx.recv_timeout(LIMIT).unwrap();
            account.sample_run(&target, Some(true))
        });
        end_lottery(&account);
        drop(old);
        let idle = account.automation_snapshot();
        assert!(idle.active.is_none());
        let next = reserve(&account, kind);
        let current = install_lottery(&account, &next);
        release.send(()).unwrap();
        assert_eq!(request.join().unwrap(), Err(ErrorCode::RunMismatch));
        assert!(!next.control().snapshot().manual_pause);
        assert_ne!(first.run_id, current.run_id);
        assert!(account.automation_snapshot().revision > idle.revision);
        end_lottery(&account);
        drop(next);
        let battle = reserve(&account, AutomationKind::Battle);
        let run = Arc::new(BattleRunHandle::new(
            Uuid::new_v4(),
            RunnerState::Starting,
            None,
            battle.control(),
        ));
        account
            .value::<Mutex<RunnerHandle>>()
            .lock()
            .unwrap()
            .replace_current(run.clone(), BattleSource::Battle);
        let _registration =
            account
                .controls
                .register(AutomationKind::Battle, run.run_id, &run.control);
        assert_eq!(
            account.sample_run(&current, Some(true)),
            Err(ErrorCode::RunMismatch)
        );
        assert!(!battle.control().snapshot().manual_pause);
    });
    assert_eq!(other.automation_snapshot(), before);
    assert!(!parallel.control().is_cancelled());
}

#[test]
fn battle_history_is_readable_but_not_controllable_after_finish_or_startup_failure() {
    for failed in [false, true] {
        let (_root, account) = profile(Server::Jp);
        let kind = AutomationKind::Battle;
        let owner = reserve(&account, kind);
        let id = Uuid::new_v4();
        let run = Arc::new(BattleRunHandle::new(
            id,
            RunnerState::Starting,
            None,
            owner.control(),
        ));
        let handle = account.value::<Mutex<RunnerHandle>>();
        let (startup, started) = BattleStartup::register(
            handle,
            &account.controls,
            BattleSource::Mcp,
            run.clone(),
            owner,
            None,
        );
        assert_eq!(started.run_id, id.to_string());
        // Keep only the worker's ownership after a successful spawn.
        let mut worker = None;
        startup
            .spawn(
                |execution| {
                    worker = Some(execution);
                    Ok(())
                },
                |_| panic!("unexpected spawn failure"),
            )
            .unwrap();
        let set = |paused| account.set_run_paused(kind, &id.to_string(), paused);
        let finish = BattleFinish {
            run: run.clone(),
            recorder: None,
            notify: |_| {
                assert_eq!(
                    account.automation_snapshot().active.unwrap().phase,
                    Phase::Finishing
                );
                assert_eq!(set(false), Err(ErrorCode::Finishing));
                assert!(!account.value::<DeviceOperationCoordinator>().is_drained());
                Ok(())
            },
        };
        run.set_paused(true).unwrap();
        assert_eq!(
            account.automation_snapshot().active.unwrap().phase,
            Phase::Pausing
        );
        if failed {
            fail_automation_start(&run, "启动错误".into(), |_| {});
        } else {
            assert!(run.worker_started());
            run.stop_after_current.store(true, Ordering::Relaxed);
            assert_eq!(set(false).unwrap().active.unwrap().phase, Phase::Running);
            assert!(
                run.transition_lifecycle(RunnerLifecycleEvent::Finished)
                    .accepted
            );
        }
        assert_eq!(set(true), Err(ErrorCode::Finishing));
        drop(finish);
        drop(worker);
        assert!(account.value::<DeviceOperationCoordinator>().is_drained());
        assert!(account.automation_snapshot().active.is_none());
        assert_eq!(set(false), Err(ErrorCode::NoActiveRun));
        assert!(Arc::ptr_eq(
            handle.lock().unwrap().latest_mcp.as_ref().unwrap(),
            &run
        ));
        let result = serde_json::to_value(handle.lock().unwrap().battle_status()).unwrap();
        assert_eq!(result["runId"], id.to_string());
        assert_eq!(result["status"], if failed { "error" } else { "finished" });
        assert!(result["endedAtMs"].is_number());
        assert!(!run.state.lock().unwrap().is_active());
    }
}

#[test]
fn rejected_battle_thread_keeps_its_identity_and_lease_through_failure_and_statistics() {
    use crate::battle_statistics::BattleRunRecorder;
    let (root, account) = profile(Server::Jp);
    let path = root.path().join("battle.sqlite3");
    let kind = AutomationKind::Battle;
    let automation = reserve(&account, kind);
    let id = Uuid::new_v4();
    let run = Arc::new(BattleRunHandle::new(
        id,
        RunnerState::Starting,
        None,
        automation.control(),
    ));
    let (updates, history) = std::sync::mpsc::channel();
    let observer = account.clone();
    let recorder = BattleRunRecorder::start_at(path.clone(), None, id, move || {
        updates
            .send((
                observer.automation_snapshot(),
                observer.value::<DeviceOperationCoordinator>().is_drained(),
            ))
            .unwrap();
    })
    .unwrap();
    // The initial statistics row precedes installation of the run.
    assert!(history.try_recv().unwrap().0.active.is_none());
    let handles = account.value::<Mutex<RunnerHandle>>();
    let (startup, started) = BattleStartup::register(
        handles,
        &account.controls,
        BattleSource::Mcp,
        run.clone(),
        automation,
        Some(recorder),
    );
    assert_eq!(started.run_id, id.to_string());
    let coordinator = account.value::<DeviceOperationCoordinator>();
    let set = |paused| account.set_run_paused(kind, &id.to_string(), paused);
    let mut finishing = None;
    let error = startup
        .spawn(
            |worker| {
                // Match Builder::spawn dropping the unstarted closure before Err.
                drop(worker);
                Err(std::io::Error::other("thread unavailable"))
            },
            |text| {
                assert!(text.contains("thread unavailable"));
                let snapshot = account.automation_snapshot();
                let active = snapshot.active.as_ref().unwrap();
                assert_eq!(active.run_id, id.to_string());
                assert_eq!(active.phase, Phase::Finishing);
                assert_eq!(set(true), Err(ErrorCode::Finishing));
                assert_eq!(set(false), Err(ErrorCode::Finishing));
                assert!(coordinator
                    .reserve(DeviceOperation::Automation(kind))
                    .is_err());
                finishing = Some(snapshot);
            },
        )
        .unwrap_err();
    let finishing = finishing.unwrap();
    let (at_history_update, drained) = history.try_recv().unwrap();
    assert_eq!(at_history_update, finishing);
    assert!(!drained);
    let idle = account.automation_snapshot();
    assert!(idle.active.is_none());
    assert!(idle.revision > finishing.revision);
    assert_eq!(set(true), Err(ErrorCode::NoActiveRun));
    assert!(coordinator.is_drained());
    let saved = serde_json::to_value(handles.lock().unwrap().battle_status()).unwrap();
    assert_eq!(saved["runId"], id.to_string());
    assert_eq!(saved["errorMessage"], error);
    assert_eq!(saved["message"], error);
    assert!(saved["endedAtMs"].is_number());
    assert_eq!(
        *run.state.lock().unwrap(),
        RunnerState::Error { message: error }
    );
    let status: String = rusqlite::Connection::open(path)
        .unwrap()
        .query_row(
            "SELECT status FROM battle_runs WHERE run_id = ?1 AND ended_at_ms IS NOT NULL",
            [id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(status, "error");
}

#[test]
fn closing_before_or_during_installation_never_appears_ready() {
    for early in [true, false] {
        let (_root, account) = profile(Server::Cn);
        let mut rx = account.controls.take_receiver().unwrap();
        let owner = reserve(&account, AutomationKind::LotteryDraw);
        if early {
            assert!(account.begin_close());
            assert!(account.automation_snapshot().active.is_none());
        }
        let target = install_lottery(&account, &owner);
        if !early {
            assert_eq!(target.phase, Phase::Starting);
            rx.try_recv().unwrap();
            assert!(account.begin_close());
        }
        rx.try_recv().unwrap();
        assert_eq!(
            account.automation_snapshot().active.unwrap().phase,
            Phase::Stopping
        );
        assert_eq!(
            account.set_run_paused(target.kind, &target.run_id, false),
            Err(ErrorCode::Stopping)
        );
        end_lottery(&account);
        drop(owner);
        assert!(account.automation_snapshot().active.is_none());
    }
}

#[tokio::test]
async fn events_cover_silent_checkpoints_shutdown_idle_and_recovery_after_a_lost_delivery() {
    let (_root, account) = profile(Server::Cn);
    let receiver = account.controls.take_receiver().unwrap();
    assert!(account.controls.take_receiver().is_none());
    let owner = reserve(&account, AutomationKind::LotteryDraw);
    let target = install_lottery(&account, &owner);
    let first_read = account.automation_snapshot();
    let weak = Arc::downgrade(&account);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let relay = tokio::spawn(forward_changes(
        receiver,
        move || weak.upgrade(),
        |profile| profile.automation_snapshot(),
        move |profile, snapshot| {
            // The first delivery fails. A new command while emitting must
            // queue another sample even if the previous one was just drained.
            if snapshot.revision == first_read.revision {
                let active = snapshot.active.unwrap();
                profile
                    .set_run_paused(active.kind, &active.run_id, true)
                    .unwrap();
                return;
            }
            tx.send(snapshot).unwrap();
        },
    ));
    let pending = next(&mut rx).await;
    assert_eq!(pending, account.automation_snapshot());
    assert_eq!(pending.active.as_ref().unwrap().phase, Phase::Pausing);
    // Duplicate refreshes (including a read ahead of the event) cannot send
    // the same version twice.
    account.controls.notify_change();
    let control = owner.control();
    let worker = std::thread::spawn(move || control.checkpoint());
    let paused = next(&mut rx).await;
    assert_eq!(paused.active.as_ref().unwrap().phase, Phase::Paused);
    assert_eq!(paused, account.automation_snapshot());
    owner.control().set_device_available(Some(false));
    let unavailable = account.automation_snapshot();
    assert_eq!(next(&mut rx).await, unavailable);
    assert_eq!(
        account.set_run_paused(target.kind, &target.run_id, false),
        Err(ErrorCode::DeviceUnavailable)
    );
    assert!(account.begin_close());
    assert_eq!(worker.join().unwrap(), Err(ControlError::Cancelled));
    assert_eq!(owner.control().snapshot().phase, ControlPhase::Stopping);
    let stopping = next(&mut rx).await;
    assert_eq!(stopping.active.as_ref().unwrap().phase, Phase::Stopping);
    end_lottery(&account);
    let idle = next(&mut rx).await;
    assert!(idle.active.is_none());
    let newest = [
        idle.clone(),
        pending,
        stopping,
        paused,
        first_read,
        unavailable,
    ]
    .into_iter()
    .max_by_key(|s| s.revision)
    .unwrap();
    assert_eq!(newest, idle);
    drop(account);
    timeout(LIMIT, relay).await.unwrap().unwrap();
    // A surviving control or lease must not keep the listener alive.
    drop(owner);
}
