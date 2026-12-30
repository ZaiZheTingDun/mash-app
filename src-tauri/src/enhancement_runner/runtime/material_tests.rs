//! Observable inputs and waits during servant selection, filtering and confirmation.

use super::tests::*;
use super::*;
use serde_json::json;

fn labels(texts: &[&str]) -> OcrRegionResult {
    let mut result = ocr(&texts.join(" "));
    for (i, text) in texts.iter().enumerate() {
        result.fragments.push(OcrFragment {
            text: text.to_string(),
            region: NormRect {
                x: 0.25 + 0.25 * i as f64,
                y: 0.45,
                w: 0.25,
                h: 0.1,
            },
            ocr_confidence: 1.0,
        });
    }
    result
}

fn exp_materials() -> OcrRegionResult {
    ocr(&"EXP ".repeat(8))
}

fn elapse(rig: &mut Rig, ms: u64) {
    rig.wait(ms);
    rig.advance(ms);
}

fn pause_during(rig: &mut Rig, total_ms: u64, elapsed_ms: u64) {
    rig.wait(total_ms);
    rig.advance(elapsed_ms);
    rig.wait(total_ms - elapsed_ms);
    rig.pause();
    rig.advance(100_000);
    rig.resume();
    elapse(rig, total_ms - elapsed_ms);
}

#[test]
fn density_retry_limit_survives_pause() {
    let (mut runner, mut rig) = setup(vec![element(false); 4]);
    let failure = drive(
        &mut rig,
        || runner.handle_material_select(&exp_materials()),
        |rig| {
            elapse(rig, 500);
            pause_during(rig, 500, 300);
            elapse(rig, 500);
        },
    )
    .unwrap_err();
    assert!(failure.source.to_string().contains("button_scale_level_3"));
    assert_eq!(rig.actions(), vec![tap(GRID_DENSITY_BUTTON); 3]);
    assert_eq!(runner.sidecar().scripted_requests().len(), 4);
}

#[test]
fn servant_sort_resumes_before_the_next_option_and_missing_labels_are_optional() {
    let grid_miss = json!({"found":false, "score":0.0, "x":0.0, "y":0.0, "diagnostics":{}});
    let (mut runner, mut rig) = setup([element(true), grid_miss.clone(), grid_miss]);
    drive(
        &mut rig,
        || {
            runner
                .handle_servant_select(&labels(&["Lv.順", "降順"]))
                .unwrap();
            runner.handle_servant_select(&ocr(""))
        },
        |rig| {
            pause_during(rig, 250, 50);
            for ms in [250, 800, 250, 250, 800] {
                elapse(rig, ms);
            }
        },
    )
    .unwrap();
    assert_eq!(
        rig.actions(),
        [
            tap(Point::new(0.375, 0.5)),
            tap(Point::new(0.625, 0.5)),
            Action::Swipe(450),
            Action::Swipe(450),
        ]
    );
    assert_eq!(runner.sidecar().scripted_requests().len(), 3);
}

#[test]
fn filter_resumes_at_confirm_or_stops_after_selection_before_and_after_scroll() {
    for refreshed in [false, true] {
        for stop in [false, true] {
            let option = labels(&["サーヴァント(経験値)"]);
            let mut replies = vec![element(true)];
            let initial = if refreshed {
                replies.push(json!(option));
                ocr("")
            } else {
                option
            };
            let (mut runner, mut rig) = setup(replies);
            let result = drive(
                &mut rig,
                || runner.handle_filter_dialog(&initial),
                |rig| {
                    if refreshed {
                        elapse(rig, 700);
                    }
                    if stop {
                        rig.wait(400);
                        rig.pause();
                        rig.control.request_stop();
                    } else {
                        pause_during(rig, 400, 150);
                        elapse(rig, 900);
                    }
                },
            );
            let mut actions = Vec::new();
            if refreshed {
                actions.push(Action::Swipe(500));
            }
            actions.push(tap(Point::new(0.375, 0.5)));
            if stop {
                assert!(result.unwrap_err().source.is_cancelled());
            } else {
                result.unwrap();
                actions.push(tap(FILTER_CONFIRM_BUTTON));
            }
            assert_eq!(rig.actions(), actions);
        }
    }
}

#[test]
fn filter_requires_the_type_area_and_never_extends_its_five_scroll_budget() {
    let (mut runner, mut rig) = setup([element(false)]);
    let error = drive(
        &mut rig,
        || runner.handle_filter_dialog(&labels(&["経験値"])),
        |_| {},
    )
    .unwrap_err();
    assert!(error.source.to_string().contains("种类区域"));
    assert!(rig.actions().is_empty());

    let mut replies = vec![element(true)];
    replies.extend(vec![json!({}); 5]);
    let (mut runner, mut rig) = setup(replies);
    let error = drive(
        &mut rig,
        || runner.handle_filter_dialog(&ocr("")),
        |rig| {
            pause_during(rig, 700, 200);
            for _ in 1..5 {
                elapse(rig, 700);
            }
        },
    )
    .unwrap_err();
    assert!(error.source.to_string().contains("未找到"));
    assert_eq!(rig.actions(), vec![Action::Swipe(500); 5]);
    assert_eq!(runner.sidecar().scripted_requests().len(), 6);
}

#[test]
fn failed_filter_tap_or_material_drag_cannot_trigger_follow_up_input_or_ocr() {
    for action in [tap(Point::new(0.375, 0.5)), Action::Swipe(1100)] {
        let (mut runner, mut rig) = setup([element(true)]);
        rig.fail_next();
        let failure = drive(
            &mut rig,
            || match action {
                Action::Tap(..) => runner.handle_filter_dialog(&labels(&["経験値"])),
                Action::Swipe(..) => runner.handle_material_select(&exp_materials()),
                _ => unreachable!("unexpected input in this test: {action:?}"),
            },
            |_| {},
        )
        .unwrap_err();
        assert!(failure.source.to_string().contains("touch failed"));
        assert_eq!(rig.actions(), [action]);
        assert_eq!(runner.sidecar().scripted_requests().len(), 1);
    }
}

#[test]
fn material_selection_keeps_the_pending_count_and_resumes_at_the_next_grid_cell() {
    let (mut runner, mut rig) = setup([
        element(true),
        json!({"fullText":"18/20"}),
        json!({"error":"transient OCR failure"}),
        json!({"fullText":"20/20"}),
        json!({"fullText":"20/20"}),
    ]);
    drive(
        &mut rig,
        || runner.handle_material_select(&exp_materials()),
        |rig| {
            pause_during(rig, 1000, 100);
            elapse(rig, 140);
            rig.wait(140);
            rig.advance(80);
            rig.wait(60);
            rig.pause();
            rig.advance(10_000);
            rig.resume();
            rig.wait(60);
            rig.advance(59);
            rig.wait(1);
            assert_eq!(
                rig.actions(),
                [
                    Action::Swipe(1100),
                    tap(MATERIAL_GRID_POINTS[0]),
                    tap(MATERIAL_GRID_POINTS[1]),
                ]
            );
            rig.advance(1);
            elapse(rig, 900);
        },
    )
    .unwrap();
    assert!(runner.exp_materials_verified);
    assert_eq!(
        rig.actions(),
        [
            Action::Swipe(1100),
            tap(MATERIAL_GRID_POINTS[0]),
            tap(MATERIAL_GRID_POINTS[1]),
            tap(MATERIAL_CONFIRM_BUTTON),
        ]
    );
    assert_eq!(runner.sidecar().scripted_requests().len(), 5);
}

#[test]
fn material_submission_requires_a_successful_final_count_even_after_a_full_drag() {
    for read in [json!({"fullText":"19/20"}), json!({"error":"unavailable"})] {
        let (mut runner, mut rig) = setup([element(true), json!({"fullText":"20/20"}), read]);
        let error = drive(
            &mut rig,
            || runner.handle_material_select(&exp_materials()),
            |rig| elapse(rig, 1000),
        )
        .unwrap_err();
        assert_eq!(error.screen, "MaterialSelect");
        assert!(!error.source.is_cancelled());
        assert_eq!(rig.actions(), [Action::Swipe(1100)]);
        assert_eq!(runner.sidecar().scripted_requests().len(), 3);
    }
}

#[test]
fn banned_or_insufficient_exp_evidence_opens_the_filter_instead_of_selecting() {
    for text in ["ATK", "HP", "フォウ", "Fou", ""] {
        let mut materials = if text.is_empty() {
            ocr("EXP")
        } else {
            exp_materials()
        };
        materials.full_text.push_str(text);
        let (mut runner, mut rig) = setup([]);
        drive(
            &mut rig,
            || runner.handle_material_select(&materials),
            |rig| elapse(rig, 900),
        )
        .unwrap();
        assert!(!runner.exp_materials_verified);
        assert_eq!(rig.actions(), [tap(FILTER_BUTTON)]);
    }
}

#[test]
fn resume_does_not_authorize_an_unverified_high_rarity_warning() {
    let (runner, mut rig) = setup([json!({"fullText":"★4以上"})]);
    rig.control.request_pause().unwrap();
    let result = drive(
        &mut rig,
        || runner.run(),
        |rig| {
            rig.wait_paused();
            rig.resume();
        },
    );
    assert!(
        matches!(result, EnhancementOutcome::Failed {screen: "ConfirmDialog", message} if message.contains("高星"))
    );
    assert!(rig.actions().is_empty());
}

#[test]
fn paused_confirmation_uses_its_original_animation_target_exactly_once() {
    for kind in [PendingConfirm::Enhancement, PendingConfirm::Ascension] {
        let replies = match kind {
            PendingConfirm::Enhancement => {
                let mut replies = vec![json!({"found":true, "current":1, "max":80})];
                replies.extend(screen(&["text_enhancement_servant"]));
                replies.push(json!({})); // Ascension entrance OCR on the enhancement page.
                replies
            }
            PendingConfirm::Ascension => screen(&["screen_enhancement_ascension"]),
        };
        let request_count = replies.len();
        let (mut runner, mut rig) = setup(replies);
        drive(
            &mut rig,
            || {
                match kind {
                    PendingConfirm::Enhancement => {
                        runner.exp_materials_verified = true;
                        assert_eq!(runner.handle_servant_enhance(&ocr("")).unwrap(), None);
                        assert!(!runner.exp_materials_verified);
                    }
                    PendingConfirm::Ascension => runner.handle_ascension().unwrap(),
                }
                assert_eq!(runner.pending_confirm, Some(kind));
                runner.handle_confirm_dialog(&ocr("決定 キャンセル"))
            },
            |rig| {
                elapse(rig, 900);
                pause_during(rig, 900, 600);
            },
        )
        .unwrap();
        assert_eq!(runner.pending_confirm, None);
        assert_eq!(runner.sidecar().scripted_requests().len(), request_count);
        assert_eq!(
            rig.actions(),
            [tap(ENHANCE_CONFIRM_BUTTON), tap(DIALOG_CONFIRM_BUTTON)]
        );
    }
}

#[test]
fn stopping_during_paused_confirmation_skips_animation_requests() {
    for close in [false, true] {
        let (mut runner, mut rig) = setup([]);
        runner.pending_confirm = Some(PendingConfirm::Ascension);
        let error = drive(
            &mut rig,
            || runner.handle_confirm_dialog(&ocr("決定 キャンセル")),
            |rig| {
                rig.wait(900);
                rig.pause();
                if close {
                    assert!(rig.devices.begin_close());
                } else {
                    rig.control.request_stop();
                }
            },
        )
        .unwrap_err();
        assert!(error.source.is_cancelled());
        assert_eq!(rig.actions(), [tap(DIALOG_CONFIRM_BUTTON)]);
        assert!(runner.sidecar().scripted_requests().is_empty());
    }
}
