use super::*;
use crate::control_signal::Waiting;

const LONG: Duration = Duration::from_secs(60);

fn start_wait(
    control: &AutomationControl,
    duration: Duration,
) -> mpsc::Receiver<Result<(), ControlError>> {
    let worker = control.clone();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || tx.send(worker.wait(duration)).unwrap());
    rx
}

fn start_ordinary_wait(
    operation: &OperationCancellation,
    duration: Duration,
) -> mpsc::Receiver<Duration> {
    let worker = operation.clone();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let start = Instant::now();
        worker.wait(duration);
        tx.send(start.elapsed()).unwrap();
    });
    rx
}

fn set_time(control: &AutomationControl, elapsed_ms: u64) {
    control
        .state
        .lock()
        .unwrap()
        .clock
        .set_time(Duration::from_millis(elapsed_ms));
}

#[test]
fn the_clock_freezes_only_after_acknowledgement_and_charges_overlapping_holds_once() {
    let run = test_run();
    let other_run = test_run();
    let other = other_run.control();
    {
        let first = run.control();
        set_time(&first, 2000);
        first.request_pause().unwrap();
    }

    // No external handle survives. Reacquiring one must not reset the state.
    let child = run.control();
    assert_eq!(child.snapshot().phase, ControlPhase::Pausing);
    let clock = child.clock();
    assert_eq!(clock.elapsed(), Duration::from_secs(2));
    set_time(&child, 3000);
    assert_eq!(clock.elapsed(), Duration::from_secs(3));
    let finished = start_wait(&child, Duration::ZERO);
    wait_for_phase(&child, ControlPhase::Paused);

    let parent = run.control();
    assert_eq!(parent.snapshot().phase, ControlPhase::Paused);
    assert!(parent.snapshot().manual_pause);

    set_time(&parent, 13000);
    parent.set_device_available(Some(false));
    assert_eq!(child.clock().elapsed(), Duration::from_secs(3));
    set_time(&parent, 23000);
    parent.set_device_available(Some(true));
    assert_eq!(clock.elapsed(), Duration::from_secs(3));
    parent.request_resume().unwrap();
    assert_eq!(finished.recv_timeout(TIMEOUT).unwrap(), Ok(()));
    set_time(&parent, 25000);
    set_time(&other, 25000);
    assert_eq!(clock.elapsed(), Duration::from_secs(5));
    assert_eq!(run.control().clock().elapsed(), clock.elapsed());
    assert_eq!(other.clock().elapsed(), Duration::from_secs(25));
}

#[test]
fn interrupted_wait_keeps_its_budget_through_two_pauses_and_repeated_wakes() {
    let run = test_run();
    let control = run.control();
    set_time(&control, 0);
    let events = control.signal.observe_waits();
    let finished = start_wait(&control, Duration::from_millis(500));
    let expect_remaining = |ms| {
        let expected = Waiting::Change(Some(Duration::from_millis(ms)));
        let deadline = Instant::now() + TIMEOUT;
        while events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap()
            != expected
        {
            assert!(Instant::now() < deadline);
        }
    };
    expect_remaining(500);
    set_time(&control, 200);
    control.request_pause().unwrap();
    wait_for_phase(&control, ControlPhase::Paused);
    set_time(&control, 20200);
    control.request_resume().unwrap();
    expect_remaining(300);

    set_time(&control, 20400);
    control.set_device_available(Some(false));
    wait_for_phase(&control, ControlPhase::Paused);
    set_time(&control, 21400);
    control.set_device_available(Some(true));
    control.request_resume().unwrap();
    expect_remaining(100);
    set_time(&control, 21499);
    control.signal.lock().notify_all();
    expect_remaining(1);
    assert!(matches!(
        finished.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    set_time(&control, 21500);
    control.signal.lock().notify_all();
    assert_eq!(finished.recv_timeout(TIMEOUT).unwrap(), Ok(()));
}

#[test]
fn a_pending_pause_or_stop_wins_even_at_the_deadline() {
    for stop in [false, true] {
        let run = test_run();
        let control = run.control();
        set_time(&control, 0);
        let events = control.signal.observe_waits();
        let finished = start_wait(&control, LONG);
        assert_eq!(
            events.recv_timeout(TIMEOUT).unwrap(),
            Waiting::Change(Some(LONG))
        );
        // Establish both conditions before the waiter can observe either one.
        {
            let _guard = control.signal.lock();
            let mut state = control.state.lock().unwrap();
            state.clock.set_time(LONG);
            state.manual_pause = true;
        }
        control.signal.lock().notify_all();
        wait_for_phase(&control, ControlPhase::Paused);
        if stop {
            // Resume and then cancel before the worker reacquires the lock.
            let mut signal = control.signal.lock();
            control.state.lock().unwrap().resume().unwrap();
            signal.cancel();
        } else {
            control.request_resume().unwrap();
        }
        let expected = if stop {
            Err(ControlError::Cancelled)
        } else {
            Ok(())
        };
        assert_eq!(finished.recv_timeout(TIMEOUT).unwrap(), expected);
    }
}

#[test]
fn either_stop_source_wakes_both_kinds_of_wait() {
    for from_device in [true, false] {
        let run = test_run();
        let operation = run.lease().cancellation();
        let control = run.control();
        let events = control.signal.observe_waits();
        let ordinary = start_ordinary_wait(&operation, LONG);
        assert_eq!(
            events.recv_timeout(TIMEOUT).unwrap(),
            Waiting::CancellationOnly
        );
        let worker = start_wait(&control, LONG);
        assert!(matches!(
            events.recv_timeout(TIMEOUT).unwrap(),
            Waiting::Change(Some(_))
        ));

        if from_device {
            operation.cancel();
        } else {
            control.request_stop();
        }
        assert_eq!(operation.check().unwrap_err(), "操作已停止");
        ordinary.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(
            worker.recv_timeout(TIMEOUT).unwrap(),
            Err(ControlError::Cancelled)
        );
        assert_eq!(control.wait(Duration::ZERO), Err(ControlError::Cancelled));
    }
}

#[test]
fn repeated_pause_and_resume_notifications_do_not_restart_an_ordinary_wait() {
    let run = test_run();
    let operation = run.lease().cancellation();
    let control = run.control();
    let events = control.signal.observe_waits();
    let duration = Duration::from_millis(100);
    let ordinary = start_ordinary_wait(&operation, duration);
    assert_eq!(
        events.recv_timeout(TIMEOUT).unwrap(),
        Waiting::CancellationOnly
    );
    // Keep notifying more often than the wait interval, without relying on a
    // narrow upper bound for thread scheduling on CI.
    let deadline = Instant::now() + TIMEOUT;
    loop {
        control.request_pause().unwrap();
        control.request_resume().unwrap();
        match ordinary.recv_timeout(Duration::from_millis(10)) {
            Ok(elapsed) => {
                assert!(elapsed >= duration);
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => assert!(Instant::now() < deadline),
            Err(err) => panic!("operation waiter disconnected: {err}"),
        }
    }
}

#[test]
fn a_real_timed_wait_can_pause_while_the_ordinary_deadline_keeps_running() {
    let run = test_run();
    let operation = run.lease().cancellation();
    let control = run.control();
    let events = control.signal.observe_waits();
    let duration = Duration::from_millis(100);
    let ordinary = start_ordinary_wait(&operation, duration);
    assert_eq!(
        events.recv_timeout(TIMEOUT).unwrap(),
        Waiting::CancellationOnly
    );
    let worker = start_wait(&control, LONG);
    assert!(matches!(
        events.recv_timeout(TIMEOUT).unwrap(),
        Waiting::Change(Some(_))
    ));
    control.request_pause().unwrap();
    wait_for_phase(&control, ControlPhase::Paused);
    assert!(!operation.is_cancelled());
    assert!(ordinary.recv_timeout(TIMEOUT).unwrap() >= duration);
    assert!(matches!(worker.try_recv(), Err(mpsc::TryRecvError::Empty)));
    control.request_resume().unwrap();
    control.request_stop();
    assert_eq!(
        worker.recv_timeout(TIMEOUT).unwrap(),
        Err(ControlError::Cancelled)
    );
}
