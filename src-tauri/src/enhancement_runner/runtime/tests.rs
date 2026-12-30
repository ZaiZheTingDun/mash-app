use super::*;
pub(super) use crate::automation_control::test_support::{drive, element, tap, Action, Rig};
use crate::automation_control::ControlPhase;
use crate::device_operation::AutomationKind;
use serde_json::{json, Value};

pub(super) fn setup(replies: impl IntoIterator<Item = Value>) -> (EnhancementRunner, Rig) {
    let (touch, rig) = Rig::new(AutomationKind::ServantEnhancement);
    let runner = EnhancementRunner::new(
        Box::new(touch),
        SidecarClient::scripted(replies),
        rig.control.clone(),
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
    (runner, rig)
}

impl EnhancementRunner {
    pub(super) fn sidecar(&mut self) -> &mut SidecarClient {
        self.sidecar.as_mut().unwrap()
    }
}

pub(super) fn ocr(text: &str) -> OcrRegionResult {
    OcrRegionResult {
        full_text: text.into(),
        fragments: vec![],
    }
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
    rig.during_next(move || {
        control.request_pause().unwrap();
        assert_eq!(control.snapshot().phase, ControlPhase::Pausing);
    });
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
