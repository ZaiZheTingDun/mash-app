use super::*;
use crate::automation_control::{run::AutomationRun, ControlPhase};
use crate::control_signal::Waiting;
use crate::device_operation::{AutomationKind, DeviceOperation, DeviceOperationCoordinator};
use crate::touch::DragPath;
use serde_json::{json, Value};
use std::sync::mpsc;

const LIMIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Action {
    Tap(u32, u32),
    Swipe(u32),
}

pub(super) fn tap(p: Point) -> Action {
    let (x, y) = p.to_physical(1920, 1080);
    Action::Tap(x, y)
}

#[derive(Default)]
struct Input {
    actions: Vec<Action>,
    failure: bool,
    during: Option<Box<dyn FnOnce() + Send>>,
}

struct Touch(Arc<Mutex<Input>>);

impl Touch {
    fn record(&self, action: Action) -> Result<(), String> {
        let mut input = self.0.lock().unwrap();
        input.actions.push(action);
        if let Some(callback) = input.during.take() {
            callback();
        }
        if std::mem::take(&mut input.failure) {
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
        _: u32,
        _: u32,
    ) -> Result<(), String> {
        panic!("unexpected swipe with settle")
    }
    fn drag_path(&mut self, _: DragPath) -> Result<(), String> {
        panic!("unexpected drag path")
    }
}

pub(super) struct Rig {
    _run: AutomationRun,
    pub(super) control: AutomationControl,
    pub(super) devices: DeviceOperationCoordinator,
    input: Arc<Mutex<Input>>,
    waits: mpsc::Receiver<Waiting>,
    last_wait: Option<Duration>,
    now: Duration,
}

impl Rig {
    pub(super) fn actions(&self) -> Vec<Action> {
        self.input.lock().unwrap().actions.clone()
    }

    pub(super) fn fail_next(&self) {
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

    pub(super) fn wait(&mut self, ms: u64) {
        self.expect_wait(Some(Duration::from_millis(ms)));
    }

    pub(super) fn advance(&mut self, ms: u64) {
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

    pub(super) fn wait_paused(&mut self) {
        self.expect_wait(None);
        assert_eq!(self.control.snapshot().phase, ControlPhase::Paused);
    }

    pub(super) fn pause(&mut self) {
        self.control.request_pause().unwrap();
        self.wait_paused();
    }

    pub(super) fn resume(&self) {
        self.control.request_resume().unwrap();
    }
}

pub(super) fn setup(replies: impl IntoIterator<Item = Value>) -> (EnhancementRunner, Rig) {
    let devices = DeviceOperationCoordinator::default();
    let run = AutomationRun::new(
        devices
            .reserve(DeviceOperation::Automation(
                AutomationKind::ServantEnhancement,
            ))
            .unwrap(),
    );
    let control = run.control();
    control.set_test_time(Duration::ZERO);
    let waits = run.lease().cancellation().signal().observe_waits();
    let input = Arc::default();
    let runner = EnhancementRunner::new(
        Box::new(Touch(Arc::clone(&input))),
        SidecarClient::scripted(replies),
        run.control(),
        (1920, 1080),
        EnhancementTarget {
            id: 1,
            variant_key: "1".into(),
            name_jp: "テスト".into(),
            class_name: "Caster".into(),
            rarity: 4,
            face_template_paths: vec![],
        },
        None,
        |_, _| {},
    );
    let rig = Rig {
        _run: run,
        control,
        devices,
        input,
        waits,
        last_wait: None,
        now: Duration::ZERO,
    };
    (runner, rig)
}

impl EnhancementRunner {
    pub(super) fn sidecar(&mut self) -> &mut SidecarClient {
        self.sidecar.as_mut().unwrap()
    }
}

// Exercise the real control waits with a deterministic clock. Always unblock
// the worker if a test assertion fails, including an unexpected extra wait.
pub(super) fn drive<T: Send>(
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

pub(super) fn ocr(text: &str) -> OcrRegionResult {
    OcrRegionResult {
        full_text: text.into(),
        fragments: vec![],
    }
}

pub(super) fn element(found: bool) -> Value {
    json!({"found": found, "x": 0.3, "y": 0.5, "score": if found { 1.0 } else { 0.0 }})
}

pub(super) fn screen(keys: &[&str]) -> Vec<Value> {
    let mut replies = vec![json!({})];
    replies.extend(
        UNKNOWN_DIAGNOSTIC_PROBES
            .iter()
            .map(|p| element(keys.contains(&p.key))),
    );
    replies
}

#[test]
fn clock_advance_discards_only_repeated_reports_from_the_previous_instant() {
    let (_, mut rig) = setup([]);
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

#[test]
fn first_pause_can_stop_without_any_recognition_or_touch() {
    let (mut runner, mut rig) = setup([]);
    rig.control.request_pause().unwrap();
    let failure = drive(
        &mut rig,
        || runner.run_loop(),
        |rig| {
            rig.wait_paused();
            assert!(!rig.devices.is_drained());
            assert!(rig.actions().is_empty());
            rig.control.request_stop();
        },
    )
    .unwrap_err();
    assert!(failure.source.is_cancelled());
    assert!(runner.sidecar().scripted_requests().is_empty());
}

#[test]
fn in_flight_ocr_returns_but_stop_prevents_the_rest_of_the_probes() {
    let (mut runner, mut rig) = setup([json!({})]);
    let control = rig.control.clone();
    runner
        .sidecar()
        .before_next_reply(move || control.request_stop());
    let failure = drive(&mut rig, || runner.run_loop(), |_| {}).unwrap_err();
    assert!(failure.source.is_cancelled());
    assert_eq!(runner.sidecar().scripted_requests().len(), 1);
    assert!(rig.actions().is_empty());
}

#[test]
fn stop_before_fallback_and_template_failure_both_prevent_compatibility_tap() {
    for cancel in [false, true] {
        let reply = if cancel {
            element(false)
        } else {
            broken_template()
        };
        let (mut runner, mut rig) = setup([reply]);
        if cancel {
            let control = rig.control.clone();
            runner
                .sidecar()
                .before_next_reply(move || control.request_stop());
        }
        let failure = drive(&mut rig, || runner.handle_home_menu_closed(), |_| {}).unwrap_err();
        assert_eq!(failure.source.is_cancelled(), cancel);
        assert!(rig.actions().is_empty());
    }
}

#[test]
fn pause_during_drag_is_acknowledged_only_after_the_swipe_returns() {
    let (mut runner, mut rig) = setup([
        element(true),
        json!({"fullText":"20/20"}),
        json!({"fullText":"20/20"}),
    ]);
    let control = rig.control.clone();
    rig.input.lock().unwrap().during = Some(Box::new(move || {
        control.request_pause().unwrap();
        assert_eq!(control.snapshot().phase, ControlPhase::Pausing);
    }));
    drive(
        &mut rig,
        || runner.handle_material_select(&ocr(&"EXP ".repeat(8))),
        |rig| {
            rig.wait_paused();
            assert_eq!(rig.actions(), [Action::Swipe(1100)]);
            rig.resume();
            rig.wait(1000);
            rig.advance(1000);
            rig.wait(900);
            rig.advance(900);
        },
    )
    .unwrap();
    assert_eq!(
        rig.actions(),
        [Action::Swipe(1100), tap(MATERIAL_CONFIRM_BUTTON)]
    );
}

#[test]
fn full_level_not_ready_and_unsafe_confirmation_end_the_loop_without_more_requests() {
    let mut max = screen(&["text_enhancement_servant"]);
    max.extend([json!({}), json!({"found": true, "current": 90, "max": 90})]);
    let not_ready = screen(&[
        "screen_enhancement_ascension",
        "enhancement_ascension_not_ready",
    ]);
    for (script, failure_screen, expected_text) in [
        (max, None, "90/90"),
        (not_ready, Some("Ascension"), "not_ready"),
        (
            vec![json!({"fullText":"★4以上"})],
            Some("ConfirmDialog"),
            "高星",
        ),
    ] {
        let count = script.len();
        let (mut runner, mut rig) = setup(script);
        let result = drive(&mut rig, || runner.run_loop(), |_| {});
        let text = match result {
            Ok(msg) => {
                assert_eq!(failure_screen, None);
                msg
            }
            Err(err) => {
                assert_eq!(failure_screen, Some(err.screen));
                err.source.to_string()
            }
        };
        assert!(text.contains(expected_text));
        assert_eq!(runner.sidecar().scripted_requests().len(), count);
        assert!(rig.actions().is_empty());
    }
}

#[test]
fn unknown_screen_counter_survives_pause_before_the_sixth_observation() {
    let mut unknown = screen(&[]);
    unknown.extend(vec![json!({}); 5]); // Result check and four diagnostic regions.
    let (mut runner, mut rig) = setup((0..6).flat_map(|_| unknown.iter().cloned()));
    let failure = drive(
        &mut rig,
        || runner.run_loop(),
        |rig| {
            for _ in 0..4 {
                rig.wait(800);
                rig.advance(800);
            }
            rig.wait(800);
            rig.advance(500);
            rig.wait(300);
            rig.pause();
            rig.advance(60_000);
            rig.resume();
            rig.wait(300);
            rig.advance(300);
        },
    )
    .unwrap_err();
    assert_eq!(failure.screen, "Unknown");
    assert_eq!(
        runner.sidecar().scripted_requests().len(),
        unknown.len() * 6
    );
    assert!(rig.actions().is_empty());
}

pub(super) fn broken_template() -> Value {
    json!({"errorCode":"template_load_failed","templateKey":"button_menu","error":"template load failed: button_menu"})
}
