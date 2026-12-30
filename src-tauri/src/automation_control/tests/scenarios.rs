use super::*;
use std::sync::{Arc, Barrier};

#[test]
fn finish_the_in_flight_action_then_resume_once_or_stop_before_the_next() {
    for stop in [false, true] {
        let run = test_run();
        let control = run.control();
        let worker = run.control();
        let (events, trace) = mpsc::channel();
        let (finish, in_flight) = mpsc::channel();
        let result = spawn(move || {
            worker.checkpoint()?;
            events.send("A started").unwrap();
            receive(&in_flight);
            events.send("A finished").unwrap();
            worker.checkpoint().map(|()| events.send("B").unwrap())
        });

        assert_eq!(receive(&trace), "A started");
        control.request_pause().unwrap();
        control.request_pause().unwrap();
        assert_eq!(control.snapshot().phase, ControlPhase::Pausing);
        if stop {
            control.request_stop();
        }
        finish.send(()).unwrap();
        assert_eq!(receive(&trace), "A finished");
        if stop {
            assert_eq!(receive(&result), Err(ControlError::Cancelled));
        } else {
            wait_for_phase(&control, ControlPhase::Paused);
            assert!(matches!(trace.try_recv(), Err(mpsc::TryRecvError::Empty)));
            control.request_resume().unwrap();
            control.request_resume().unwrap();
            assert_eq!(receive(&result), Ok(()));
            assert_eq!(receive(&trace), "B");
        }
        assert!(trace.try_recv().is_err());
    }
}

#[test]
fn serial_child_obeys_the_parent_pause_and_stop() {
    fn child(
        control: &AutomationControl,
        entered: mpsc::Sender<()>,
        next: mpsc::Receiver<()>,
    ) -> Result<(), ControlError> {
        entered.send(()).unwrap();
        receive(&next);
        control.checkpoint()
    }

    for stop in [false, true] {
        let run = test_run();
        let parent = run.control();
        let worker = run.control();
        let (entered, in_child) = mpsc::channel();
        let (proceed, next) = mpsc::channel();
        let result = spawn(move || child(&worker, entered, next).map(|()| "parent continued"));
        receive(&in_child);
        parent.request_pause().unwrap();
        proceed.send(()).unwrap();
        wait_for_phase(&parent, ControlPhase::Paused);
        if stop {
            parent.request_stop();
            assert_eq!(receive(&result), Err(ControlError::Cancelled));
        } else {
            parent.request_resume().unwrap();
            assert_eq!(receive(&result), Ok("parent continued"));
        }
    }
}

#[test]
fn resume_does_not_resolve_a_business_check_or_skip_the_next_checkpoint() {
    let run = test_run();
    let control = run.control();
    let worker = run.control();
    let (report, pending) = mpsc::channel();
    let (resolve, decision) = mpsc::channel();
    let result = spawn(move || {
        let check_id = 42;
        report.send(check_id).unwrap();
        assert_eq!(receive(&decision), check_id);
        worker.checkpoint().map(|()| "next action")
    });

    let id = receive(&pending);
    control.request_pause().unwrap();
    control.request_resume().unwrap();
    assert_eq!(control.snapshot().phase, ControlPhase::Ready);
    assert!(matches!(result.try_recv(), Err(mpsc::TryRecvError::Empty)));
    control.request_pause().unwrap();
    resolve.send(id).unwrap();
    wait_for_phase(&control, ControlPhase::Paused);
    control.request_resume().unwrap();
    assert_eq!(receive(&result), Ok("next action"));
}

#[test]
fn closing_a_profile_alone_wakes_its_paused_worker() {
    let coordinator = DeviceOperationCoordinator::default();
    let run = AutomationRun::new(coordinator.reserve(BATTLE).unwrap());
    let control = run.control();
    control.set_device_available(Some(false));
    let worker = run.control();
    let result = spawn(move || worker.checkpoint());
    wait_for_phase(&control, ControlPhase::Paused);

    assert!(coordinator.begin_close());
    assert_eq!(control.snapshot().phase, ControlPhase::Stopping);
    control.set_device_available(Some(true));
    assert_eq!(control.request_resume(), Err(ControlError::Cancelled));
    assert_eq!(receive(&result), Err(ControlError::Cancelled));
    assert!(!coordinator.is_drained());
    drop(run);
    assert!(coordinator.is_drained());
}

#[test]
fn concurrent_stops_from_both_ends_wake_the_same_checkpoint() {
    let run = test_run();
    let operation = run.lease().cancellation();
    let control = run.control();
    control.request_pause().unwrap();
    let worker = run.control();
    let result = spawn(move || worker.checkpoint());
    wait_for_phase(&control, ControlPhase::Paused);

    let ready = Arc::new(Barrier::new(2));
    let other = ready.clone();
    let stopped = spawn(move || {
        other.wait();
        operation.cancel();
        operation.check()
    });
    ready.wait();
    control.request_stop();
    assert_eq!(receive(&stopped).unwrap_err(), "操作已停止");
    assert_eq!(receive(&result), Err(ControlError::Cancelled));
}

#[test]
fn control_and_clock_outlive_the_run_without_retaining_its_device() {
    let root = tempfile::tempdir().unwrap();
    let profile = || DeviceOperationCoordinator::for_profile(root.path(), uuid::Uuid::new_v4());
    let account = profile();
    let first = AutomationRun::new(account.reserve(BATTLE).unwrap());
    let second = AutomationRun::new(profile().reserve(BATTLE).unwrap());
    first.lease().bind_device("device-a").unwrap();
    let old = first.control();
    let clock = old.clock();
    old.request_pause().unwrap();
    let worker = first.control();
    let result = spawn(move || worker.checkpoint());
    wait_for_phase(&old, ControlPhase::Paused);
    assert!(account.require_idle().is_err());
    assert!(second.lease().bind_device("device-a").is_err());
    old.request_stop();
    assert_eq!(receive(&result), Err(ControlError::Cancelled));
    assert_eq!(
        first.lease().cancellation().device().as_deref(),
        Some("device-a")
    );
    assert!(account.require_idle().is_err());
    assert!(second.lease().bind_device("device-a").is_err());

    drop(first);
    account.require_idle().unwrap();
    second.lease().bind_device("device-a").unwrap();
    old.request_stop();
    assert_eq!(second.control().snapshot().phase, ControlPhase::Ready);
    assert!(second.lease().cancellation().check().is_ok());
    drop(clock);
}

#[test]
fn finishing_a_run_releases_the_profile_but_device_references_keep_the_binding() {
    let root = tempfile::tempdir().unwrap();
    let profile = || DeviceOperationCoordinator::for_profile(root.path(), uuid::Uuid::new_v4());
    let account = profile();
    let run = AutomationRun::new(account.reserve(BATTLE).unwrap());
    run.lease().bind_device("device-a").unwrap();
    let device_operation = run.lease().cancellation();
    let control = run.control();
    let clock = control.clock();

    drop(run);
    let next = AutomationRun::new(account.reserve(BATTLE).unwrap());
    assert!(!device_operation.is_cancelled());
    let other = AutomationRun::new(profile().reserve(BATTLE).unwrap());
    assert!(other.lease().bind_device("device-a").is_err());
    drop(device_operation);
    other.lease().bind_device("device-a").unwrap();

    control.request_stop();
    assert!(!next.control().is_cancelled());
    assert!(!other.control().is_cancelled());
    drop(clock);
}
