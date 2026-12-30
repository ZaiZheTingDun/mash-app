//! Script the real control waits and observe input across automation runners.
use super::{run::AutomationRun, AutomationControl, ControlPhase};
use crate::control_signal::Waiting;
use crate::device_operation::{AutomationKind, DeviceOperation, DeviceOperationCoordinator};
use crate::screen::Point;
use crate::touch::DragPath;
use crate::touch::TouchBackend;
use serde_json::{json, Value};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Tap(u32, u32),
    Swipe(u32),
    SwipeWithSettle(u32, u32),
    Drag,
}

pub(crate) fn tap(p: Point) -> Action {
    let (x, y) = p.to_physical(1920, 1080);
    Action::Tap(x, y)
}

#[derive(Default)]
struct Input {
    actions: Vec<Action>,
    failure: bool,
    during: Option<Box<dyn FnOnce() + Send>>,
}

pub(crate) struct Touch(Arc<Mutex<Input>>);

impl Touch {
    fn record(&self, action: Action) -> Result<(), String> {
        let mut input = self.0.lock().unwrap();
        input.actions.push(action);
        let during = input.during.take();
        let failure = std::mem::take(&mut input.failure);
        drop(input);
        if let Some(callback) = during {
            callback();
        }
        if failure {
            return Err("touch failed".into());
        }
        Ok(())
    }
}

impl TouchBackend for Touch {
    fn name(&self) -> &'static str {
        "test"
    }
    fn tap(&mut self, x: u32, y: u32) -> Result<(), String> {
        self.record(Action::Tap(x, y))
    }
    fn swipe(&mut self, _: (u32, u32), _: (u32, u32), ms: u32) -> Result<(), String> {
        self.record(Action::Swipe(ms))
    }
    fn swipe_with_settle(
        &mut self,
        _: (u32, u32),
        _: (u32, u32),
        ms: u32,
        settle: u32,
    ) -> Result<(), String> {
        self.record(Action::SwipeWithSettle(ms, settle))
    }
    fn drag_path(&mut self, _: DragPath) -> Result<(), String> {
        self.record(Action::Drag)
    }
}

pub(crate) struct Rig {
    _run: AutomationRun,
    pub(crate) control: AutomationControl,
    pub(crate) devices: DeviceOperationCoordinator,
    input: Arc<Mutex<Input>>,
    waits: mpsc::Receiver<Waiting>,
    last_wait: Option<Duration>,
    now: Duration,
}

impl Rig {
    pub(crate) fn new(kind: AutomationKind) -> (Touch, Self) {
        let devices = DeviceOperationCoordinator::default();
        let run = AutomationRun::new(devices.reserve(DeviceOperation::Automation(kind)).unwrap());
        let control = run.control();
        control.set_test_time(Duration::ZERO);
        let waits = run.lease().cancellation().signal().observe_waits();
        let input = Arc::default();
        (
            Touch(Arc::clone(&input)),
            Self {
                _run: run,
                control,
                devices,
                input,
                waits,
                last_wait: None,
                now: Duration::ZERO,
            },
        )
    }

    pub(crate) fn during_next(&self, callback: impl FnOnce() + Send + 'static) {
        self.input.lock().unwrap().during = Some(Box::new(callback));
    }

    pub(crate) fn actions(&self) -> Vec<Action> {
        self.input.lock().unwrap().actions.clone()
    }

    pub(crate) fn fail_next(&self) {
        self.input.lock().unwrap().failure = true;
    }

    fn expect_wait(&mut self, expected: Option<Duration>) {
        let deadline = std::time::Instant::now() + LIMIT;
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            assert!(!remaining.is_zero(), "missing wait {expected:?}");
            let event = self.waits.recv_timeout(remaining).expect("missing wait");
            // A pause or resume can race with a repeat of the previous wait.
            if expected.is_some() != self.last_wait.is_some()
                && event == Waiting::Change(self.last_wait)
            {
                continue;
            }
            assert_eq!(event, Waiting::Change(expected));
            self.last_wait = expected;
            return;
        }
    }

    pub(crate) fn wait(&mut self, ms: u64) {
        self.expect_wait(Some(Duration::from_millis(ms)));
    }

    pub(crate) fn advance(&mut self, ms: u64) {
        self.now += Duration::from_millis(ms);
        // The real condvar can time out repeatedly while the test clock is
        // frozen. Separate those reports even if the next wait is just as long.
        let mut repeats = Vec::new();
        self.control.set_test_time_with(self.now, || {
            repeats.extend(self.waits.try_iter());
        });
        for event in repeats {
            assert_eq!(event, Waiting::Change(self.last_wait));
        }
    }

    pub(crate) fn wait_paused(&mut self) {
        self.expect_wait(None);
        assert_eq!(self.control.snapshot().phase, ControlPhase::Paused);
    }

    pub(crate) fn pause(&mut self) {
        self.control.request_pause().unwrap();
        self.wait_paused();
    }

    pub(crate) fn resume(&self) {
        self.control.request_resume().unwrap();
    }
}

// Exercise the real control waits with a deterministic clock. Always unblock
// the worker if a test assertion fails, including an unexpected extra wait.
pub(crate) fn drive<T: Send>(
    rig: &mut Rig,
    task: impl FnOnce() -> T + Send,
    steps: impl FnOnce(&mut Rig),
) -> T {
    struct CancelOnPanic(AutomationControl);
    impl Drop for CancelOnPanic {
        fn drop(&mut self) {
            if std::thread::panicking() {
                self.0.request_stop();
            }
        }
    }

    std::thread::scope(|scope| {
        let _guard = CancelOnPanic(rig.control.clone());
        let (tx, rx) = mpsc::channel();
        scope.spawn(move || {
            let _ = tx.send(task());
        });
        steps(rig);
        rx.recv_timeout(LIMIT).expect("runner did not return")
    })
}

pub(crate) fn element(found: bool) -> Value {
    json!({"found": found, "x": 0.3, "y": 0.5, "score": if found { 1.0 } else { 0.0 }})
}

#[test]
fn clock_advance_discards_only_repeated_reports_from_the_previous_instant() {
    let (_, mut rig) = Rig::new(AutomationKind::ServantEnhancement);
    let (tx, rx) = mpsc::channel();
    rig.waits = rx;
    let report = |ms| {
        tx.send(Waiting::Change(Some(Duration::from_millis(ms))))
            .unwrap()
    };
    for (old, next) in [(1, 900), (400, 400)] {
        report(old);
        rig.wait(old);
        report(old);
        report(old);
        rig.advance(old);
        report(next);
        rig.wait(next);
        assert!(rig.waits.try_recv().is_err());
    }
}
