use super::*;
use crate::automation_control::{
    run::AutomationRun,
    test_support::{drive, Rig},
    ControlError, ControlPhase, DeviceState,
};
use crate::device::availability::TestSource;
use crate::device_operation::{AutomationKind, DeviceOperation, DeviceOperationCoordinator};
use crate::touch::TouchBackend;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(5);

#[test]
fn no_monitor_or_failed_subscription_leaves_control_unchanged() {
    let (_, rig) = Rig::new(AutomationKind::Battle);
    let initial = rig.control.snapshot();
    let failed = TestSource::failing();
    assert!(bind(Availability::AlwaysAvailable, &rig.control).is_none());
    assert!(bind(failed.availability(), &rig.control).is_none());
    failed.report(Some(false));
    assert_eq!(failed.counts(), (0, 0));
    assert_eq!(rig.control.snapshot(), initial);
}

#[test]
fn short_interruption_during_touch_and_overlapping_pause_preserve_progress() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::LotteryDraw);
    let source = TestSource::new(None);
    let control = rig.control.clone();
    let _binding = bind(source.availability(), &control).unwrap();
    let device = source.clone();
    rig.during_next(move || {
        device.report(Some(false));
        device.report(Some(true));
    });
    drive(
        &mut rig,
        || {
            control.checkpoint().unwrap();
            touch.tap(200, 300).unwrap();
            assert_eq!(control.snapshot().phase, ControlPhase::Pausing);
            control.wait(Duration::from_millis(500)).unwrap();
            touch.tap(200, 300).unwrap();
        },
        |rig| {
            rig.wait_paused();
            assert_eq!(rig.actions().len(), 1);
            assert_eq!(control.snapshot().device, DeviceState::AwaitingResume);
            rig.resume();
            rig.wait(500);
            rig.advance(200);
            rig.wait(300);
            rig.pause();
            source.report(Some(false));
            assert_eq!(
                control.request_resume(),
                Err(ControlError::DeviceUnavailable)
            );
            rig.advance(20_000);
            source.report(Some(true));
            assert_eq!(control.snapshot().phase, ControlPhase::Paused);
            assert!(control.snapshot().manual_pause);
            assert_eq!(control.clock().elapsed(), Duration::from_millis(200));
            assert_eq!(rig.actions().len(), 1);
            rig.resume();
            rig.wait(300);
            rig.advance(300);
        },
    );
    assert_eq!(rig.actions().len(), 2);
    assert_eq!(control.clock().elapsed(), Duration::from_millis(500));
}

#[test]
fn revoke_serializes_with_in_flight_delivery_before_unsubscribing() {
    let devices = DeviceOperationCoordinator::default();
    let run = AutomationRun::new(
        devices
            .reserve(DeviceOperation::Automation(AutomationKind::Battle))
            .unwrap(),
    );
    let control = run.control();
    let source = TestSource::new(Some(true));
    let binding = bind(source.availability(), &control).unwrap();
    let late = source.callback();
    let on_release = late.clone();
    source.on_unsubscribe(move || on_release(Some(true)));

    // Hold the stop signal so this report enters the bridge but cannot yet
    // update the control. This forces teardown to compete with delivery.
    let operation = run.lease().cancellation();
    let signal = operation.signal().lock();
    let report = source.callback();
    let (sent, delivered) = mpsc::channel();
    std::thread::spawn(move || {
        report(Some(false));
        sent.send(()).unwrap();
    });
    let deadline = Instant::now() + LIMIT;
    while binding.target.try_lock().is_ok() {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    let (done, released) = mpsc::channel();
    std::thread::spawn(move || {
        drop(binding);
        done.send(()).unwrap();
    });
    drop(signal);
    delivered.recv_timeout(LIMIT).unwrap();
    released.recv_timeout(LIMIT).unwrap();
    assert_eq!(source.counts(), (1, 1));
    assert!(!control.is_cancelled());
    assert_eq!(control.snapshot().device, DeviceState::Unavailable);
    late(Some(true));
    assert_eq!(control.snapshot().device, DeviceState::Unavailable);
}
