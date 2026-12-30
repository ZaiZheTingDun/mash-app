use super::*;
use crate::automation_control::{ControlError, ControlPhase};
use crate::control_signal::Waiting;
use crate::device::availability::TestSource;
use std::cell::RefCell;
use std::sync::{mpsc, Arc};
use std::time::Duration;
use LotteryDrawStatus::*;

fn target() -> Result<DeviceTarget, String> {
    Ok(DeviceTarget::Adb { serial: None })
}

// Keep the real startup path but let each test drive the worker's schedule.
fn start(
    handle: &Mutex<LotteryDrawHandle>,
    coordinator: &DeviceOperationCoordinator,
    publisher: &ControlPublisher,
    notify: impl Fn(LotteryDrawStatus),
) -> AutomationRun {
    let mut started = None;
    handle
        .lock()
        .unwrap()
        .start(coordinator, publisher, target, notify, |run, _| {
            started = Some(run);
            Ok(())
        })
        .unwrap();
    started.unwrap()
}

#[test]
fn rejected_start_preserves_the_previous_status_and_control() {
    let coordinator = DeviceOperationCoordinator::default();
    let handle = Mutex::default();
    let publisher = ControlPublisher::default();
    let run = start(&handle, &coordinator, &publisher, |_| {});
    let initial = publisher.snapshot();
    let mut current = handle.lock().unwrap();
    let rejected = current.start(
        &coordinator,
        &publisher,
        || panic!("busy operation should precede target selection"),
        |_| panic!("unexpected status"),
        |_, _| panic!("spawned another worker"),
    );
    assert!(rejected.is_err());
    assert_eq!(publisher.snapshot(), initial);
    assert_eq!(current.status, Starting);
    current.stop(&|_| {});
    assert!(run.control().is_cancelled());
    drop(current);
    execute(
        &handle,
        run,
        |_| {},
        |_| Ok(Prepared::new((), None)),
        |_, _| panic!(),
    );

    let mut current = handle.lock().unwrap();
    let idle = publisher.snapshot();
    assert!(idle.active.is_none());
    let result = current.start(
        &coordinator,
        &publisher,
        || Err("no device".into()),
        |_| panic!("unexpected status"),
        |_, _| panic!("spawned without a target"),
    );
    assert_eq!(result, Err("no device".into()));
    assert_eq!(publisher.snapshot(), idle);
    assert_eq!(current.status, Stopped);
    assert!(current.control.is_none());
    assert!(coordinator.reserve(OPERATION).is_ok());
}

#[test]
fn failed_spawn_releases_the_run_and_reports_the_command_error() {
    let coordinator = DeviceOperationCoordinator::default();
    let publisher = ControlPublisher::default();
    let mut handle = LotteryDrawHandle::default();
    let events = RefCell::new(Vec::new());
    let message = handle
        .start(
            &coordinator,
            &publisher,
            target,
            |status| {
                if matches!(status, Error { .. }) {
                    assert!(publisher.snapshot().active.is_none());
                    assert!(coordinator.reserve(OPERATION).is_ok());
                }
                events.borrow_mut().push(status);
            },
            |_, _| Err(std::io::Error::other("no thread")),
        )
        .unwrap_err();
    assert!(message.contains("no thread"));
    assert_eq!(*events.borrow(), [Starting, Error { message }]);
    assert!(handle.control.is_none());
}

#[test]
fn stopping_during_startup_does_not_run_the_click_loop() {
    let coordinator = DeviceOperationCoordinator::default();
    let handle = Mutex::default();
    let statuses = RefCell::new(Vec::new());
    let notify = |status| statuses.borrow_mut().push(status);
    let run = start(&handle, &coordinator, &ControlPublisher::default(), notify);
    execute(
        &handle,
        run,
        notify,
        |_| {
            handle.lock().unwrap().stop(&notify);
            handle.lock().unwrap().stop(&notify);
            Ok(Prepared::new((), None))
        },
        |_, _| panic!("cancelled startup sent a click"),
    );
    assert_eq!(*statuses.borrow(), [Starting, Stopping, Stopped]);
    assert!(coordinator.reserve(OPERATION).is_ok());
}

#[test]
fn closing_before_or_during_preparation_needs_no_second_stop() {
    for before_prepare in [true, false] {
        let coordinator = DeviceOperationCoordinator::default();
        let handle = Mutex::default();
        let events = RefCell::new(Vec::new());
        let notify = |status| events.borrow_mut().push(status);
        let run = start(&handle, &coordinator, &ControlPublisher::default(), notify);
        if before_prepare {
            assert!(coordinator.begin_close());
        }
        execute(
            &handle,
            run,
            notify,
            |_| {
                assert!(!before_prepare);
                assert!(coordinator.begin_close());
                Ok(Prepared::new((), None))
            },
            |_, _| panic!("closed profile sent a click"),
        );
        handle.lock().unwrap().stop(&notify);
        assert_eq!(*events.borrow(), [Starting, Stopped]);
        assert!(coordinator.is_drained());
    }
}

#[test]
fn stop_preserves_device_ownership_until_an_in_flight_click_returns() {
    let root = tempfile::tempdir().unwrap();
    let coordinator = DeviceOperationCoordinator::for_profile(root.path(), uuid::Uuid::new_v4());
    let other = DeviceOperationCoordinator::for_profile(root.path(), uuid::Uuid::new_v4());
    let handle = Mutex::default();
    let events = RefCell::new(Vec::new());
    let notify = |status| {
        if status == Stopped {
            other
                .reserve(OPERATION)
                .unwrap()
                .bind_device("device")
                .unwrap();
        }
        events.borrow_mut().push(status);
    };
    let publisher = ControlPublisher::default();
    let run = start(&handle, &coordinator, &publisher, notify);
    let first_id = publisher.snapshot().active.unwrap().run_id;
    let old = run.control();
    execute(
        &handle,
        run,
        notify,
        |run| {
            run.lease().bind_device("device")?;
            Ok(Prepared::new((), None))
        },
        |_, control| {
            handle.lock().unwrap().stop(&notify);
            assert!(control.is_cancelled());
            assert!(other.reserve(OPERATION)?.bind_device("device").is_err());
            Ok(())
        },
    );
    assert!(publisher.snapshot().active.is_none());
    let next = start(&handle, &coordinator, &publisher, notify);
    assert_ne!(publisher.snapshot().active.unwrap().run_id, first_id);
    next.lease().bind_device("device").unwrap();
    old.request_stop();
    assert!(!next.control().is_cancelled());
    assert_eq!(
        *events.borrow(),
        [Starting, Running, Stopping, Stopped, Starting]
    );
}

#[test]
fn preparation_and_tap_errors_only_report_failure_if_not_stopped() {
    for during_prepare in [true, false] {
        for stopped in [true, false] {
            let coordinator = DeviceOperationCoordinator::default();
            let handle = Mutex::default();
            let events = RefCell::new(Vec::new());
            let notify = |status| {
                if matches!(status, Stopped | Error { .. }) {
                    assert!(coordinator.reserve(OPERATION).is_ok());
                }
                events.borrow_mut().push(status);
            };
            let run = start(&handle, &coordinator, &ControlPublisher::default(), notify);
            let source = TestSource::new(Some(true));
            let fail = || {
                source.report(Some(false));
                if stopped {
                    handle.lock().unwrap().stop(&notify);
                }
                "device offline".to_string()
            };
            execute(
                &handle,
                run,
                notify,
                |run| {
                    let prepared = Prepared::observed((), run, &source);
                    if during_prepare {
                        Err(fail())
                    } else {
                        Ok(prepared)
                    }
                },
                |_, _| Err(fail()),
            );
            assert_eq!(source.counts(), (1, 1));
            handle.lock().unwrap().stop(&notify);
            let mut expected = vec![Starting];
            if !during_prepare {
                expected.push(Running);
            }
            if stopped {
                expected.extend([Stopping, Stopped]);
            } else {
                expected.push(Error {
                    message: "device offline".into(),
                });
            }
            assert_eq!(&handle.lock().unwrap().status, expected.last().unwrap());
            assert_eq!(*events.borrow(), expected);
        }
    }
}

const TIMEOUT: Duration = Duration::from_secs(5);
const INTERVAL: Duration = Duration::from_millis(500);

/// Run the same worker and click loop as the page, with the caller's profile
/// registration and a controllable device in place of a physical tap session.
pub(in crate::commands::automation) fn run_observed_draw(
    handle: &Mutex<LotteryDrawHandle>,
    run: AutomationRun,
    source: TestSource,
    tap: impl FnMut() -> Result<(), String>,
) {
    execute(
        handle,
        run,
        |_| {},
        |run| {
            run.lease().bind_device("test-draw")?;
            Ok(Prepared::observed(tap, run, &source))
        },
        |tap, control| runner::repeat_taps(control, tap, || INTERVAL),
    );
}

// Keep each simulated tap in flight until the test supplies its result.
struct Draw {
    handle: Arc<Mutex<LotteryDrawHandle>>,
    control: AutomationControl,
    publisher: ControlPublisher,
    changes: tokio::sync::mpsc::Receiver<()>,
    events: mpsc::Receiver<LotteryDrawStatus>,
    waits: mpsc::Receiver<Waiting>,
    taps: mpsc::Receiver<()>,
    reply: mpsc::Sender<Result<(), String>>,
    worker: std::thread::JoinHandle<()>,
}

impl Draw {
    fn launch(
        coordinator: &DeviceOperationCoordinator,
        serial: &'static str,
        pause_in_prepare: bool,
    ) -> Self {
        let handle = Arc::new(Mutex::default());
        let (send, events) = mpsc::channel();
        let publisher = ControlPublisher::default();
        let mut changes = publisher.take_receiver().unwrap();
        let run = start(&handle, coordinator, &publisher, |status| {
            send.send(status).unwrap()
        });
        changes.try_recv().unwrap();
        let control = run.control();
        control.set_test_time(Duration::ZERO);
        let waits = run.lease().cancellation().signal().observe_waits();
        let (tap, taps) = mpsc::channel();
        let (reply, result) = mpsc::channel();
        let current = handle.clone();
        let worker = std::thread::spawn(move || {
            execute(
                &current,
                run,
                |status| send.send(status).unwrap(),
                |run| {
                    run.lease().bind_device(serial)?;
                    if pause_in_prepare {
                        current
                            .lock()
                            .unwrap()
                            .control
                            .as_ref()
                            .unwrap()
                            .request_pause()
                            .unwrap();
                    }
                    Ok(Prepared::new((), None))
                },
                |_, control| {
                    runner::repeat_taps(
                        control,
                        || {
                            tap.send(()).unwrap();
                            result.recv_timeout(TIMEOUT).unwrap()
                        },
                        || INTERVAL,
                    )
                },
            );
        });
        assert_eq!(events.recv_timeout(TIMEOUT).unwrap(), Starting);
        assert_eq!(events.recv_timeout(TIMEOUT).unwrap(), Running);
        Self {
            handle,
            control,
            publisher,
            changes,
            events,
            waits,
            taps,
            reply,
            worker,
        }
    }

    fn waiting(&self, remaining: Option<Duration>) {
        assert_eq!(
            self.waits.recv_timeout(TIMEOUT).unwrap(),
            Waiting::Change(remaining)
        );
        assert_eq!(self.handle.try_lock().unwrap().status, Running);
        assert!(self.events.try_recv().is_err());
        assert!(self.taps.try_recv().is_err());
    }

    fn finish(mut self, expected: LotteryDrawStatus) {
        assert_eq!(self.events.recv_timeout(TIMEOUT).unwrap(), expected);
        self.worker.join().unwrap();
        self.changes.try_recv().unwrap();
        assert!(self.publisher.snapshot().active.is_none());
        assert_eq!(self.handle.lock().unwrap().status, expected);
        assert!(self.events.try_recv().is_err());
        assert!(self.taps.try_recv().is_err());
    }
}

#[test]
fn draw_notifies_pause_confirmation_and_resume_without_business_progress() {
    let mut draw = Draw::launch(&DeviceOperationCoordinator::default(), "device", false);
    draw.taps.recv_timeout(TIMEOUT).unwrap();
    draw.changes.try_recv().unwrap(); // Running
    draw.control.request_pause().unwrap();
    draw.changes.try_recv().unwrap(); // Request accepted while the tap is in flight.
    draw.reply.send(Ok(())).unwrap();
    draw.waiting(None);
    draw.changes.try_recv().unwrap(); // Worker confirmed the pause.
    assert_eq!(draw.control.snapshot().phase, ControlPhase::Paused);
    draw.control.request_resume().unwrap();
    draw.waiting(Some(INTERVAL));
    draw.changes.try_recv().unwrap();
    assert_eq!(draw.control.snapshot().phase, ControlPhase::Ready);
    draw.control.request_stop();
    draw.finish(Stopped);
}

#[test]
fn pausing_before_the_first_tap_does_not_pause_another_profile() {
    let root = tempfile::tempdir().unwrap();
    let profile = || DeviceOperationCoordinator::for_profile(root.path(), uuid::Uuid::new_v4());
    let first = Draw::launch(&profile(), "first", true);
    first.waiting(None);
    let second = Draw::launch(&profile(), "second", false);
    second.taps.recv_timeout(TIMEOUT).unwrap();
    second.reply.send(Ok(())).unwrap();
    second.waiting(Some(INTERVAL));
    second.control.set_test_time(INTERVAL);
    second.taps.recv_timeout(TIMEOUT).unwrap();
    assert_eq!(first.control.snapshot().phase, ControlPhase::Paused);
    assert!(first.taps.try_recv().is_err());

    first.control.request_resume().unwrap();
    first.taps.recv_timeout(TIMEOUT).unwrap();
    first.control.request_stop();
    first.reply.send(Ok(())).unwrap();
    first.finish(Stopped);
    assert!(!second.control.is_cancelled());
    second.control.request_stop();
    second.reply.send(Ok(())).unwrap();
    second.finish(Stopped);
}

#[test]
fn pause_during_a_tap_takes_effect_only_after_success_and_can_be_withdrawn() {
    for withdraw in [false, true] {
        let draw = Draw::launch(&DeviceOperationCoordinator::default(), "device", false);
        draw.taps.recv_timeout(TIMEOUT).unwrap();
        draw.control.request_pause().unwrap();
        assert_eq!(draw.control.snapshot().phase, ControlPhase::Pausing);
        if withdraw {
            draw.control.request_resume().unwrap();
        }
        draw.reply.send(Ok(())).unwrap();
        if !withdraw {
            draw.waiting(None);
            assert_eq!(draw.control.snapshot().phase, ControlPhase::Paused);
            draw.control.request_resume().unwrap();
        }
        draw.waiting(Some(INTERVAL));
        draw.control.set_test_time(INTERVAL);
        draw.taps.recv_timeout(TIMEOUT).unwrap();
        draw.control.request_pause().unwrap();
        draw.reply.send(Err("touch failed".into())).unwrap();
        draw.finish(Error {
            message: "touch failed".into(),
        });
    }
}

#[test]
fn page_stop_or_profile_close_wakes_both_timed_and_paused_draws() {
    for close in [true, false] {
        for paused in [true, false] {
            let coordinator = DeviceOperationCoordinator::default();
            let draw = Draw::launch(&coordinator, "device", false);
            draw.taps.recv_timeout(TIMEOUT).unwrap();
            if paused {
                draw.control.request_pause().unwrap();
            }
            draw.reply.send(Ok(())).unwrap();
            draw.waiting((!paused).then_some(INTERVAL));
            if close {
                assert!(coordinator.begin_close());
            } else {
                let stopping = RefCell::new(Vec::new());
                draw.handle
                    .try_lock()
                    .unwrap()
                    .stop(&|status| stopping.borrow_mut().push(status));
                assert_eq!(*stopping.borrow(), [Stopping]);
            }
            assert_eq!(draw.control.request_resume(), Err(ControlError::Cancelled));
            draw.finish(Stopped);
            assert!(coordinator.is_drained());
        }
    }
}
