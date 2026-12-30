use super::*;
use tokio::sync::mpsc::{channel, error::TryRecvError};

#[test]
fn pending_changes_are_shared_coalesced_and_do_not_keep_the_channel_open() {
    let run = test_run();
    let control = run.control();
    let (sender, mut changes) = channel(1);
    run.control().observe_changes(sender.downgrade());

    control.request_pause().unwrap();
    assert_eq!(changes.try_recv(), Ok(()));
    control.request_pause().unwrap();
    assert_eq!(changes.try_recv(), Err(TryRecvError::Empty));
    control.request_resume().unwrap();
    assert_eq!(changes.try_recv(), Ok(()));
    control.request_resume().unwrap();
    control.checkpoint().unwrap();
    assert_eq!(changes.try_recv(), Err(TryRecvError::Empty));

    // A business check can take over after a pending pause was reported.
    control.request_pause().unwrap();
    assert_eq!(changes.try_recv(), Ok(()));
    control.clear_pending_pause().unwrap();
    assert_eq!(changes.try_recv(), Ok(()));
    control.clear_pending_pause().unwrap();
    assert_eq!(changes.try_recv(), Err(TryRecvError::Empty));

    // No receiver drains the channel between these two updates.
    control.request_pause().unwrap();
    control.request_resume().unwrap();
    assert_eq!(changes.try_recv(), Ok(()));
    assert_eq!(control.snapshot().phase, ControlPhase::Ready);
    assert_eq!(changes.try_recv(), Err(TryRecvError::Empty));

    drop(sender);
    assert_eq!(changes.try_recv(), Err(TryRecvError::Disconnected));
    control.request_pause().unwrap();
    control.request_resume().unwrap();
    control.checkpoint().unwrap();
}

#[test]
fn a_plain_checkpoint_reports_acknowledgement_and_overlapping_device_changes() {
    let run = test_run();
    let control = run.control();
    let (sender, mut changes) = channel(1);
    control.observe_changes(sender.downgrade());
    control.request_pause().unwrap();
    assert_eq!(changes.try_recv(), Ok(()));
    let worker = run.control();
    let finished = spawn(move || worker.checkpoint());
    wait_for_phase(&control, ControlPhase::Paused);
    assert_eq!(changes.try_recv(), Ok(()));
    control.clear_pending_pause().unwrap();
    assert_eq!(changes.try_recv(), Err(TryRecvError::Empty));

    control.set_device_available(Some(false));
    assert_eq!(changes.try_recv(), Ok(()));
    control.set_device_available(Some(false));
    control.set_device_available(None);
    assert_eq!(
        control.request_resume(),
        Err(ControlError::DeviceUnavailable)
    );
    assert_eq!(changes.try_recv(), Err(TryRecvError::Empty));
    control.set_device_available(Some(true));
    assert_eq!(changes.try_recv(), Ok(()));
    control.set_device_available(Some(true));
    control.set_device_available(None);
    assert_eq!(changes.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(control.snapshot().device, DeviceState::AwaitingResume);
    assert!(control.snapshot().manual_pause);
    control.request_resume().unwrap();
    assert_eq!(receive(&finished), Ok(()));
    assert_eq!(changes.try_recv(), Ok(()));
    assert_eq!(control.snapshot().phase, ControlPhase::Ready);
}

#[test]
fn rapid_repause_refreshes_when_the_clock_freezes_again_without_another_pause_callback() {
    let run = test_run();
    let worker = run.control();
    let (sender, mut changes) = channel(1);
    worker.observe_changes(sender.downgrade());
    worker.set_test_time(Duration::ZERO);
    worker.request_pause().unwrap();
    assert_eq!(changes.try_recv(), Ok(()));

    let result = spawn(move || {
        let mut events = Vec::new();
        let finished = worker.wait_observed(Duration::ZERO, |event| {
            events.push(event);
            match event {
                WaitEvent::Paused => {
                    assert_eq!(changes.try_recv(), Ok(()));
                    worker.set_test_time(Duration::from_secs(10));
                    worker.request_resume().unwrap();
                    worker.request_pause().unwrap();
                    assert_eq!(changes.try_recv(), Ok(()));
                    assert_eq!(worker.snapshot().phase, ControlPhase::Pausing);
                    Some(Instant::now())
                }
                WaitEvent::Maintenance => {
                    assert_eq!(changes.try_recv(), Ok(()));
                    assert_eq!(worker.snapshot().phase, ControlPhase::Paused);
                    worker.set_test_time(Duration::from_secs(20));
                    assert_eq!(worker.clock().elapsed(), Duration::ZERO);
                    worker.request_stop();
                    assert_eq!(changes.try_recv(), Ok(()));
                    worker.request_stop();
                    assert_eq!(changes.try_recv(), Err(TryRecvError::Empty));
                    None
                }
                WaitEvent::Resumed => panic!("worker should remain paused until cancelled"),
            }
        });
        (finished, events)
    });
    assert_eq!(
        receive(&result),
        (
            Err(ControlError::Cancelled),
            vec![WaitEvent::Paused, WaitEvent::Maintenance]
        )
    );
}
