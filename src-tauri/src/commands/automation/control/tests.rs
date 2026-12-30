use super::*;
use crate::automation_control::{run::AutomationRun, ControlError, ControlPhase, DeviceState};
use crate::automation_protocol::Phase;
use crate::commands::automation::{fail_automation_start, BattleStartup};
use crate::craft_essence_enhancement_runner::CraftEssenceEnhancementMode;
use crate::device::availability::TestSource;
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
    old.lease().bind_device("main").unwrap();
    let first = install_lottery(&account, &old);
    let device = TestSource::new(Some(true));
    let watch = super::super::availability::bind(device.availability(), &old.control());
    let stale = device.callback();
    let previous = old.control();
    previous.set_test_time(Duration::ZERO);
    let parallel = reserve(&other, kind);
    parallel.lease().bind_device("other").unwrap();
    parallel.control().set_test_time(Duration::ZERO);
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
        drop(watch);
        end_lottery(&account);
        drop(old);
        let idle = account.automation_snapshot();
        assert!(idle.active.is_none());
        let next = reserve(&account, kind);
        next.lease().bind_device("main").unwrap();
        next.control().set_test_time(Duration::ZERO);
        let current = install_lottery(&account, &next);
        let watch = super::super::availability::bind(device.availability(), &next.control());
        let untouched = account.automation_snapshot();
        stale(Some(false));
        assert_eq!(previous.snapshot().device, DeviceState::Available);
        assert_eq!(account.automation_snapshot(), untouched);
        device.report(Some(false));
        assert_eq!(next.control().snapshot().device, DeviceState::Unavailable);
        parallel.control().set_test_time(Duration::from_secs(3));
        assert_eq!(parallel.control().clock().elapsed(), Duration::from_secs(3));
        assert_eq!(previous.clock().elapsed(), Duration::ZERO);
        assert_eq!(next.control().clock().elapsed(), Duration::ZERO);
        assert_eq!(other.automation_snapshot(), before);
        release.send(()).unwrap();
        assert_eq!(request.join().unwrap(), Err(ErrorCode::RunMismatch));
        assert!(!next.control().snapshot().manual_pause);
        assert_ne!(first.run_id, current.run_id);
        assert!(account.automation_snapshot().revision > idle.revision);
        drop(watch);
        assert_eq!(device.counts(), (2, 2));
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

#[tokio::test]
async fn device_reports_drive_the_registered_draw_through_recovery_and_close() {
    use super::super::lottery_draw::tests::run_observed_draw;
    use crate::control_signal::Waiting;
    use std::sync::mpsc::channel;

    let (_root, account) = profile(Server::Cn);
    let run = reserve(&account, AutomationKind::LotteryDraw);
    let target = install_lottery(&account, &run);
    let set = |paused| account.set_run_paused(target.kind, &target.run_id, paused);
    let control = run.control();
    control.set_test_time(Duration::ZERO);
    let waits = run.lease().cancellation().signal().observe_waits();
    let (tap, taps) = channel();
    let (reply, result) = channel();
    let device = TestSource::new(Some(false));
    let connection = device.clone();
    let worker_profile = account.clone();
    let (done, finished) = channel();
    let worker = std::thread::spawn(move || {
        run_observed_draw(worker_profile.value(), run, connection, || {
            tap.send(()).unwrap();
            result.recv_timeout(LIMIT).unwrap()
        });
        done.send(()).unwrap();
    });

    // Let registration, the first device report and the first checkpoint
    // coalesce before starting the normal event relay.
    let wait_for = |expected| {
        let deadline = std::time::Instant::now() + LIMIT;
        loop {
            let wait = waits
                .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                .unwrap();
            if wait == Waiting::Change(expected) {
                return;
            }
            assert!(std::time::Instant::now() < deadline);
        }
    };
    wait_for(None);
    let weak = Arc::downgrade(&account);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let relay = tokio::spawn(forward_changes(
        account.controls.take_receiver().unwrap(),
        move || weak.upgrade(),
        |profile| profile.automation_snapshot(),
        move |_, snapshot| tx.send(snapshot).unwrap(),
    ));
    let first = next(&mut rx).await;
    let active = first.active.as_ref().unwrap();
    assert_eq!(active.run_id, target.run_id);
    assert_eq!(active.phase, Phase::Paused);
    assert_eq!(active.device, DeviceState::Unavailable);
    assert_eq!(first, account.automation_snapshot());
    assert!(taps.try_recv().is_err());
    let manual = set(true).unwrap();
    assert_eq!(next(&mut rx).await, manual);
    device.report(None);
    device.report(Some(false));
    assert_eq!(set(false), Err(ErrorCode::DeviceUnavailable));
    assert_eq!(account.automation_snapshot(), manual);
    device.report(Some(true));
    let recovered = next(&mut rx).await;
    let active = recovered.active.as_ref().unwrap();
    assert_eq!(active.device, DeviceState::AwaitingResume);
    assert!(active.manual_pause);
    device.report(Some(true));
    assert_eq!(account.automation_snapshot(), recovered);
    assert!(taps.try_recv().is_err());
    let resumed = set(false).unwrap();
    assert_eq!(resumed.active.as_ref().unwrap().phase, Phase::Running);
    assert_eq!(next(&mut rx).await, resumed);
    taps.recv_timeout(LIMIT).unwrap();
    // Discard any repeat waits from the first pause while the tap is in flight.
    waits.try_iter().for_each(drop);

    // The device recovers within a single in-flight tap. Even if the UI
    // misses both edges, the next boundary must hold the original interval.
    device.report(Some(false));
    device.report(Some(true));
    reply.send(Ok(())).unwrap();
    wait_for(None);
    let held = next(&mut rx).await;
    assert_eq!(held.active.as_ref().unwrap().phase, Phase::Paused);
    assert_eq!(
        held.active.as_ref().unwrap().device,
        DeviceState::AwaitingResume
    );
    assert!(!held.active.as_ref().unwrap().manual_pause);
    assert!(taps.try_recv().is_err());
    control.set_test_time(Duration::from_secs(20));
    assert_eq!(control.clock().elapsed(), Duration::ZERO);
    let resumed = set(false).unwrap();
    assert_eq!(next(&mut rx).await, resumed);
    wait_for(Some(Duration::from_millis(500)));
    assert!(taps.try_recv().is_err());
    control.set_test_time(Duration::from_millis(20_500));
    taps.recv_timeout(LIMIT).unwrap();
    waits.try_iter().for_each(drop);
    device.report(Some(false));
    reply.send(Ok(())).unwrap();
    wait_for(None);
    assert_eq!(set(false), Err(ErrorCode::DeviceUnavailable));
    let stale = device.callback();
    assert!(account.begin_close());
    // A blocked join on Tokio's blocking pool would also block runtime shutdown.
    finished
        .recv_timeout(LIMIT)
        .expect("closing the account must wake the paused draw");
    worker.join().unwrap();
    assert_eq!(device.counts(), (1, 1));
    let idle = account.automation_snapshot();
    assert!(idle.active.is_none());
    assert!(account.value::<DeviceOperationCoordinator>().is_drained());
    stale(Some(true));
    assert_eq!(account.automation_snapshot(), idle);
    assert_eq!(control.snapshot().phase, ControlPhase::Stopping);
    assert!(taps.try_recv().is_err());
    drop(account);
    timeout(LIMIT, relay).await.unwrap().unwrap();
}

#[test]
fn battle_history_is_readable_but_not_controllable_after_finish_or_startup_failure() {
    use super::super::startup::Prepared;
    use crate::battle_statistics::BattleRunRecorder;

    for failed in [false, true] {
        let (root, account) = profile(Server::Jp);
        let kind = AutomationKind::Battle;
        let owner = reserve(&account, kind);
        let id = Uuid::new_v4();
        let device = TestSource::new(Some(true));
        let observer = device.clone();
        let (update, history) = std::sync::mpsc::channel();
        let recorder =
            BattleRunRecorder::start_at(root.path().join("battle.sqlite3"), None, id, move || {
                update.send(observer.counts()).unwrap();
            })
            .unwrap();
        assert_eq!(history.try_recv().unwrap(), (0, 0));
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
            Some(recorder),
        );
        assert_eq!(started.run_id, id.to_string());
        let set = |paused| account.set_run_paused(kind, &id.to_string(), paused);
        let mut stale = None;
        let prepare = |startup: &BattleStartup| {
            startup.automation.lease().bind_device("battle").unwrap();
            let prepared = Prepared::observed((), &startup.automation, &device);
            stale = Some(device.callback());
            assert_eq!(device.counts(), (1, 0));
            let session = (!failed).then_some(prepared);
            if session.is_none() {
                fail_automation_start(&startup.run, "启动错误".into(), |_| {});
            }
            session
        };
        let execute = |startup: &BattleStartup, ()| {
            assert!(!failed);
            let run = &startup.run;
            assert!(run.worker_started());
            run.stop_after_current.store(true, Ordering::Relaxed);
            assert_eq!(set(false).unwrap().active.unwrap().phase, Phase::Running);
            assert!(
                run.transition_lifecycle(RunnerLifecycleEvent::Finished)
                    .accepted
            );
            assert_eq!(device.counts(), (1, 0));
        };
        let notified = std::cell::Cell::new(false);
        let notify = |_| {
            assert!(!notified.replace(true));
            assert_eq!(device.counts(), (1, 1));
            assert_eq!(history.try_recv().unwrap(), (1, 1));
            assert_eq!(
                account.automation_snapshot().active.unwrap().phase,
                Phase::Finishing
            );
            assert_eq!(set(true), Err(ErrorCode::Finishing));
            assert_eq!(set(false), Err(ErrorCode::Finishing));
            assert!(!account.value::<DeviceOperationCoordinator>().is_drained());
            Ok(())
        };
        // Delay the real worker until the command has returned its identity.
        let mut worker = None;
        startup
            .spawn(
                |execution| {
                    worker = Some(execution.into_worker(prepare, execute, notify));
                    Ok(())
                },
                |_| panic!("unexpected spawn failure"),
            )
            .unwrap();
        assert_eq!(device.counts(), (0, 0));
        run.set_paused(true).unwrap();
        assert_eq!(
            account.automation_snapshot().active.unwrap().phase,
            Phase::Pausing
        );
        worker.unwrap()();
        assert!(notified.get());
        let stale = stale.unwrap();
        let old = run.control.snapshot();
        stale(Some(false));
        assert_eq!(run.control.snapshot(), old);
        assert_eq!(device.counts(), (1, 1));
        assert!(account.value::<DeviceOperationCoordinator>().is_drained());
        reserve(&account, kind)
            .lease()
            .bind_device("battle")
            .unwrap();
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

    fn reject_thread(_worker: impl FnOnce()) -> std::io::Result<()> {
        Err(std::io::Error::other("thread unavailable"))
    }

    let device = TestSource::new(Some(false));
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
            |execution| {
                reject_thread(execution.into_worker(
                    |startup| {
                        Some(super::super::startup::Prepared::observed(
                            (),
                            &startup.automation,
                            &device,
                        ))
                    },
                    |_, ()| panic!("rejected worker executed"),
                    |_| panic!("rejected worker notified"),
                ))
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
    assert_eq!(device.counts(), (0, 0));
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
