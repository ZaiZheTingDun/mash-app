use super::*;
use crate::control_signal::Waiting;
use WaitEvent::*;

#[test]
fn callback_can_resume_repause_or_stop_without_lost_requests() {
    let run = test_run();
    let control = run.control();
    control.request_pause().unwrap();
    let finished = spawn(move || {
        let mut events = Vec::new();
        let result = control.wait_observed(Duration::ZERO, |event| {
            events.push(event);
            match events.as_slice() {
                [Paused] => {
                    // Still held when the callback returns. No transient resume.
                    control.request_resume().unwrap();
                    control.request_pause().unwrap();
                    return Some(Instant::now());
                }
                [Paused, Maintenance] => control.request_resume().unwrap(),
                [Paused, Maintenance, Resumed] => control.request_pause().unwrap(),
                [Paused, Maintenance, Resumed, Paused] => {
                    control.request_resume().unwrap();
                    control.request_stop();
                }
                _ => panic!("unexpected events: {events:?}"),
            }
            None
        });
        (result, events)
    });
    let (result, events) = receive(&finished);
    assert_eq!(result, Err(ControlError::Cancelled));
    assert_eq!(events, [Paused, Maintenance, Resumed, Paused]);
}

#[test]
fn maintenance_during_pause_preserves_the_original_active_deadline() {
    let run = test_run();
    let control = run.control();
    control.set_test_time(Duration::ZERO);
    let waits = control.signal.observe_waits();
    let worker = run.control();
    let (send, events) = mpsc::channel();
    let finished = spawn(move || {
        let mut due = None;
        worker.wait_observed(Duration::from_millis(500), |event| {
            send.send(event).unwrap();
            if event == Paused {
                due = Some(Instant::now() + Duration::from_millis(10));
            }
            // Deliberately return the same deadline after maintenance.
            due
        })
    });
    assert_eq!(
        receive(&waits),
        Waiting::Change(Some(Duration::from_millis(500)))
    );
    control.set_test_time(Duration::from_millis(200));
    control.request_pause().unwrap();
    assert_eq!(receive(&events), Paused);
    assert_eq!(receive(&events), Maintenance);
    control.request_pause().unwrap();
    control.set_test_time(Duration::from_millis(20200));
    assert_eq!(control.clock().elapsed(), Duration::from_millis(200));
    control.request_resume().unwrap();
    assert_eq!(receive(&events), Resumed);

    // One millisecond of the remaining 300 is still outstanding.
    control.set_test_time(Duration::from_millis(20499));
    let deadline = Instant::now() + TIMEOUT;
    while waits
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .unwrap()
        != Waiting::Change(Some(Duration::from_millis(1)))
    {
        assert!(Instant::now() < deadline);
    }
    assert!(matches!(
        finished.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    control.set_test_time(Duration::from_millis(20500));
    assert_eq!(receive(&finished), Ok(true));
    assert!(events.try_recv().is_err());
}

#[test]
fn clearing_pending_manual_requests_preserves_other_or_acknowledged_holds() {
    let run = test_run();
    let control = run.control();
    control.request_pause().unwrap();
    control.clear_pending_pause().unwrap();
    assert_eq!(
        control.wait_observed(Duration::ZERO, |_| panic!()),
        Ok(false)
    );
    for (available, device) in [
        (false, DeviceState::Unavailable),
        (true, DeviceState::AwaitingResume),
    ] {
        control.set_device_available(Some(available));
        control.request_pause().unwrap();
        control.clear_pending_pause().unwrap();
        assert_eq!(
            control.snapshot(),
            ControlSnapshot {
                phase: ControlPhase::Pausing,
                manual_pause: false,
                device,
            }
        );
    }
    control.request_resume().unwrap();
    control.request_pause().unwrap();
    let worker = run.control();
    let finished = spawn(move || worker.checkpoint());
    wait_for_phase(&control, ControlPhase::Paused);
    control.clear_pending_pause().unwrap();
    assert!(control.snapshot().manual_pause);
    control.request_stop();
    assert_eq!(receive(&finished), Err(ControlError::Cancelled));
    assert_eq!(control.clear_pending_pause(), Err(ControlError::Cancelled));
}

#[test]
fn indivisible_wait_ignores_pause_but_accepts_either_stop_source() {
    for from_device in [false, true] {
        let run = test_run();
        let control = run.control();
        let waits = control.signal.observe_waits();
        let worker = run.control();
        let finished = spawn(move || worker.wait_for_stop(Duration::from_secs(60)));
        assert_eq!(receive(&waits), Waiting::CancellationOnly);
        control.request_pause().unwrap();
        assert_eq!(control.snapshot().phase, ControlPhase::Pausing);
        assert!(matches!(
            finished.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        if from_device {
            run.lease().cancellation().cancel();
        } else {
            control.request_stop();
        }
        assert_eq!(receive(&finished), Err(ControlError::Cancelled));
        assert_eq!(
            control.wait_for_stop(Duration::ZERO),
            Err(ControlError::Cancelled)
        );
    }
}
