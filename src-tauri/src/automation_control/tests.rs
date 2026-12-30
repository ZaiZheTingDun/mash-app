use super::run::AutomationRun;
use super::*;
use crate::device_operation::{
    AutomationKind, DeviceOperation, DeviceOperationCoordinator, OperationCancellation,
};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

mod changes;
mod observed;
mod scenarios;
mod waits;

const TIMEOUT: Duration = Duration::from_secs(5);
const BATTLE: DeviceOperation = DeviceOperation::Automation(AutomationKind::Battle);

fn test_run() -> AutomationRun {
    let coordinator = DeviceOperationCoordinator::default();
    AutomationRun::new(coordinator.reserve(BATTLE).unwrap())
}

fn receive<T>(rx: &mpsc::Receiver<T>) -> T {
    rx.recv_timeout(TIMEOUT).unwrap()
}

fn spawn<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || tx.send(work()).unwrap());
    rx
}

fn wait_for_phase(control: &AutomationControl, phase: ControlPhase) {
    let deadline = Instant::now() + TIMEOUT;
    let mut signal = control.signal.lock();
    loop {
        let current = control
            .state
            .lock()
            .unwrap()
            .snapshot(signal.is_cancelled())
            .phase;
        if current == phase {
            return;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "expected {phase:?}, saw {current:?}");
        signal = signal.wait_for_change(Some(remaining));
    }
}

#[test]
fn controls_are_shared_within_a_run_and_isolated_across_profiles_and_restarts() {
    let coordinator = DeviceOperationCoordinator::default();
    let run = AutomationRun::new(coordinator.reserve(BATTLE).unwrap());
    let other = test_run();
    let first = run.control();
    first.request_pause().unwrap();
    let sibling = run.control();
    assert_eq!(sibling.snapshot().phase, ControlPhase::Pausing);
    assert_eq!(other.control().snapshot().phase, ControlPhase::Ready);
    run.lease().cancellation().cancel();
    assert_eq!(first.request_pause(), Err(ControlError::Cancelled));
    assert_eq!(sibling.request_resume(), Err(ControlError::Cancelled));
    assert_eq!(run.control().snapshot().phase, ControlPhase::Stopping);
    assert!(coordinator.reserve(BATTLE).is_err());

    drop(run);
    let next = AutomationRun::new(coordinator.reserve(BATTLE).unwrap());
    first.request_stop();
    assert_eq!(next.control().snapshot().phase, ControlPhase::Ready);
    assert_eq!(next.control().checkpoint(), Ok(()));
    assert_eq!(other.control().checkpoint(), Ok(()));
}

#[test]
fn closing_before_run_creation_cannot_restart_the_operation() {
    let coordinator = DeviceOperationCoordinator::default();
    let lease = coordinator.reserve(BATTLE).unwrap();
    assert!(coordinator.begin_close());
    let run = AutomationRun::new(lease);
    let late = run.control();
    assert!(late.is_cancelled());
    assert_eq!(late.snapshot().phase, ControlPhase::Stopping);
    assert_eq!(late.checkpoint(), Err(ControlError::Cancelled));
    assert_eq!(late.wait(TIMEOUT), Err(ControlError::Cancelled));
    assert!(!coordinator.is_drained());
    drop(run);
    assert!(coordinator.is_drained());
}

#[test]
fn withdrawing_a_pending_pause_never_holds_the_worker() {
    let run = test_run();
    let control = run.control();
    let initial = ControlSnapshot {
        phase: ControlPhase::Ready,
        manual_pause: false,
        device: DeviceState::Available,
    };
    control.set_device_available(None);
    assert_eq!(control.snapshot(), initial);
    control.set_device_available(Some(true));
    assert_eq!(control.snapshot(), initial);
    control.request_pause().unwrap();
    control.request_pause().unwrap();
    control.request_resume().unwrap();
    assert_eq!(control.snapshot(), initial);
    assert_eq!(control.checkpoint(), Ok(()));
}

#[test]
fn device_recovery_before_the_first_checkpoint_still_needs_resume() {
    let run = test_run();
    let control = run.control();
    control.set_device_available(Some(false));
    control.set_device_available(None);
    assert_eq!(
        control.request_resume(),
        Err(ControlError::DeviceUnavailable)
    );
    control.set_device_available(Some(true));
    control.set_device_available(Some(true));
    assert_eq!(
        control.snapshot(),
        ControlSnapshot {
            phase: ControlPhase::Pausing,
            manual_pause: false,
            device: DeviceState::AwaitingResume,
        }
    );
    let worker = control.clone();
    let result = spawn(move || worker.checkpoint());
    wait_for_phase(&control, ControlPhase::Paused);
    control.request_resume().unwrap();
    assert_eq!(receive(&result), Ok(()));
}

#[test]
fn recovery_does_not_clear_a_manual_hold_or_queue_a_failed_resume() {
    let run = test_run();
    let control = run.control();
    control.request_pause().unwrap();
    let worker = control.clone();
    let result = spawn(move || worker.checkpoint());
    wait_for_phase(&control, ControlPhase::Paused);
    control.set_device_available(Some(false));
    assert_eq!(
        control.request_resume(),
        Err(ControlError::DeviceUnavailable)
    );
    assert_eq!(
        control.snapshot(),
        ControlSnapshot {
            phase: ControlPhase::Paused,
            manual_pause: true,
            device: DeviceState::Unavailable,
        }
    );
    control.set_device_available(Some(true));
    control.set_device_available(Some(true));
    assert_eq!(
        control.snapshot(),
        ControlSnapshot {
            phase: ControlPhase::Paused,
            manual_pause: true,
            device: DeviceState::AwaitingResume,
        }
    );
    control.request_resume().unwrap();
    assert_eq!(receive(&result), Ok(()));
    assert_eq!(control.snapshot().phase, ControlPhase::Ready);
}
