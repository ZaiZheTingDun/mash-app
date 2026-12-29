use super::tests::*;
use super::*;
use serde_json::{json, Value};

fn non_target() -> Value {
    // The confirmation dialog can still be visible as the animation starts.
    json!({"fullText": "決定 キャンセル"})
}

fn update_dialog() -> Value {
    json!({"fullText":"プロフィール 閉じる"})
}

fn target() -> Vec<Value> {
    screen(&["screen_enhancement_ascension"])
}

fn observe(runner: &mut EnhancementRunner) -> StepResult {
    runner.skip_until(
        "AscensionAnimation",
        &[EnhancementScreen::Ascension],
        Duration::from_secs(90),
    )
}

#[test]
fn first_skip_is_immediate_and_pause_freezes_both_poll_and_tap_interval() {
    let mut replies = vec![non_target(); 4];
    replies.extend(target());
    let (mut runner, mut rig) = setup(replies);
    drive(
        &mut rig,
        || observe(&mut runner),
        |rig| {
            rig.wait(400);
            assert_eq!(rig.actions(), [tap(PAGE_CENTER_TAP)]);
            rig.advance(123);
            rig.wait(277);
            rig.pause();
            rig.advance(120_000);
            rig.resume();
            rig.wait(277);
            rig.advance(277);
            for _ in 0..2 {
                rig.wait(400);
                assert_eq!(rig.actions(), [tap(PAGE_CENTER_TAP)]);
                rig.advance(400);
            }
            rig.wait(400);
            assert_eq!(rig.actions(), [tap(PAGE_CENTER_TAP); 2]);
            rig.advance(400);
        },
    )
    .unwrap();
    assert_eq!(rig.actions(), [tap(PAGE_CENTER_TAP); 2]);
}

#[test]
fn enhancement_and_ascension_keep_their_own_budget_after_a_long_pause() {
    for (pending, budget) in [
        (PendingConfirm::Enhancement, 30_000),
        (PendingConfirm::Ascension, 90_000),
    ] {
        let (mut runner, mut rig) = setup(vec![non_target(); 3]);
        runner.pending_confirm = Some(pending);
        drive(
            &mut rig,
            || runner.handle_confirm_dialog(&ocr("")),
            |rig| {
                rig.wait(900);
                rig.advance(900);
                rig.wait(400);
                rig.pause();
                rig.advance(120_000);
                rig.resume();
                rig.wait(400);
                // Wake late, one poll before timeout. No catch-up taps are due.
                rig.advance(budget - 400);
                rig.wait(400);
                assert_eq!(
                    rig.actions(),
                    [
                        tap(DIALOG_CONFIRM_BUTTON),
                        tap(PAGE_CENTER_TAP),
                        tap(PAGE_CENTER_TAP)
                    ]
                );
                rig.advance(400);
            },
        )
        .unwrap();
        assert_eq!(runner.sidecar().scripted_requests().len(), 3);
        assert_eq!(rig.actions().len(), 3);
    }
}

#[test]
fn pause_before_the_first_request_keeps_the_fresh_observation() {
    let replies = target();
    let expected = replies.len();
    let (mut runner, mut rig) = setup(replies);
    rig.control.request_pause().unwrap();
    drive(
        &mut rig,
        || observe(&mut runner),
        |rig| {
            rig.wait_paused();
            rig.resume();
        },
    )
    .unwrap();
    assert_eq!(runner.sidecar().scripted_requests().len(), expected);
    assert!(rig.actions().is_empty());
}

#[test]
fn mid_observation_pause_discards_a_mixed_animation_frame() {
    let mut replies = screen(&["text_enhancement"]);
    replies.extend(target());
    let count = replies.len();
    let (mut runner, mut rig) = setup(replies);
    let control = rig.control.clone();
    runner
        .sidecar()
        .before_next_reply(move || control.request_pause().unwrap());
    drive(
        &mut rig,
        || observe(&mut runner),
        |rig| {
            rig.wait_paused();
            rig.resume();
        },
    )
    .unwrap();
    assert_eq!(runner.sidecar().scripted_requests().len(), count);
    assert!(rig.actions().is_empty());
}

#[test]
fn pause_between_detection_and_tap_rechecks_the_animation_before_skipping_or_closing() {
    for first in [non_target(), update_dialog()] {
        let mut replies = vec![first];
        replies.extend(target());
        let count = replies.len();
        let (mut runner, mut rig) = setup(replies);
        let control = rig.control.clone();
        runner.progress = Box::new(move |_, _| control.request_pause().unwrap());
        drive(
            &mut rig,
            || observe(&mut runner),
            |rig| {
                rig.wait_paused();
                rig.advance(100_000);
                rig.resume();
            },
        )
        .unwrap();
        assert!(rig.actions().is_empty());
        assert_eq!(runner.sidecar().scripted_requests().len(), count);
    }
}

#[test]
fn update_at_deadline_is_closed_before_timeout_without_extending_it() {
    let (mut runner, mut rig) = setup([non_target(), update_dialog(), non_target()]);
    drive(
        &mut rig,
        || observe(&mut runner),
        |rig| {
            rig.wait(400);
            rig.advance(90_000);
            rig.wait(700);
            rig.advance(700);
        },
    )
    .unwrap();
    assert_eq!(rig.actions(), [tap(PAGE_CENTER_TAP); 2]);
    assert_eq!(runner.sidecar().scripted_requests().len(), 3);
}

#[test]
fn timeout_and_ordinary_animation_ocr_errors_return_to_the_main_loop() {
    for timeout in [true, false] {
        let mut script = vec![non_target()];
        if timeout {
            script.extend([non_target(), non_target()]);
        } else {
            script.push(json!({"error":"transient OCR failure"}));
        }
        script.extend(screen(&["text_enhancement_servant"]));
        script.extend([json!({}), json!({"found": true, "current": 70, "max": 70})]);
        let (mut runner, mut rig) = setup(script);
        runner.pending_confirm = Some(PendingConfirm::Enhancement);
        let result = drive(
            &mut rig,
            || runner.run(),
            |rig| {
                rig.wait(900);
                rig.advance(900);
                if timeout {
                    rig.wait(400);
                    rig.advance(30_000);
                }
            },
        );
        assert!(
            matches!(result, EnhancementOutcome::Finished { message } if message.contains("70/70"))
        );
    }
}

#[test]
fn animation_input_errors_template_failures_and_stop_never_use_the_timeout_path() {
    for (reply, screen) in [
        (non_target(), "AscensionAnimation"),
        (update_dialog(), "ProfileDialog"),
        (broken_template(), "CV"),
    ] {
        let (mut runner, mut rig) = setup([reply]);
        rig.fail_next();
        let err = drive(&mut rig, || observe(&mut runner), |_| {}).unwrap_err();
        assert_eq!(err.screen, screen);
        if screen == "CV" {
            assert!(rig.actions().is_empty());
            assert!(matches!(
                err.source,
                AutomationError::Cv(crate::screen::CvError::TemplateLoad { .. })
            ));
        } else {
            assert!(err.source.to_string().contains("touch failed"));
            assert_eq!(rig.actions(), [tap(PAGE_CENTER_TAP)]);
        }
    }

    let (mut runner, mut rig) = setup([non_target(), non_target()]);
    runner.pending_confirm = Some(PendingConfirm::Ascension);
    let outcome = drive(
        &mut rig,
        || runner.run(),
        |rig| {
            rig.wait(900);
            rig.advance(900);
            rig.wait(400);
            rig.pause();
            rig.control.request_stop();
        },
    );
    assert_eq!(outcome, EnhancementOutcome::Stopped);
    assert_eq!(
        rig.actions(),
        [tap(DIALOG_CONFIRM_BUTTON), tap(PAGE_CENTER_TAP)]
    );
}
