use super::tests::{ce_cell, screen_elements};
use super::*;
use crate::automation_control::test_support::{drive, element, tap, Action, Rig, Touch};
use crate::device_operation::AutomationKind;
use serde_json::{json, Value};
use CraftEssenceEnhancementMode::{Fast, QpEfficient};

const MAIN: Screen = Screen::Main {
    target_selected: true,
    ready: false,
};
const EMPTY: &[&str] = &[
    "icon_enhancement_result",
    "element_enhancement_ce_stripe",
    "element_enhancement_new",
];

pub(super) fn setup(replies: impl IntoIterator<Item = Value>) -> (Touch, SidecarClient, Rig) {
    let (touch, rig) = Rig::new(AutomationKind::CraftEssenceEnhancement);
    (touch, SidecarClient::scripted(replies), rig)
}

pub(super) fn runner<'a>(
    touch: &'a mut Touch,
    sidecar: &'a mut SidecarClient,
    rig: &Rig,
    mode: CraftEssenceEnhancementMode,
) -> CraftEssenceEnhancementRunner<'a> {
    CraftEssenceEnhancementRunner::new(
        touch,
        sidecar,
        rig.control.clone(),
        (1920, 1080),
        mode,
        &|_, _| {},
    )
}

pub(super) fn elapse(rig: &mut Rig, ms: u64) {
    rig.wait(ms);
    rig.advance(ms);
}

pub(super) fn pause_in_wait(rig: &mut Rig, ms: u64, elapsed: u64) {
    rig.wait(ms);
    rig.advance(elapsed);
    rig.wait(ms - elapsed);
    rig.pause();
    rig.advance(10_000);
    rig.resume();
    elapse(rig, ms - elapsed);
}

#[test]
fn first_pause_and_stop_during_a_probe_do_not_allow_the_next_request() {
    for in_flight in [false, true] {
        let (mut touch, mut client, mut rig) = setup([element(false)]);
        if in_flight {
            let control = rig.control.clone();
            client.before_next_reply(move || control.request_stop());
        } else {
            rig.control.request_pause().unwrap();
        }
        let runner = runner(&mut touch, &mut client, &rig, Fast);
        let err = drive(
            &mut rig,
            || runner.run(),
            |rig| {
                if !in_flight {
                    rig.wait_paused();
                    assert!(!rig.devices.is_drained());
                    rig.devices.begin_close();
                }
            },
        )
        .unwrap_err();
        assert!(err.is_cancelled());
        assert_eq!(client.scripted_requests().len(), usize::from(in_flight));
        assert!(rig.actions().is_empty());
    }
}

#[test]
fn empty_slot_failure_exits_before_fallback_or_next_observation() {
    for template_failure in [false, true] {
        let mut replies = screen_elements(EMPTY);
        replies.push(if template_failure {
            json!({"errorCode":"template_load_failed","templateKey":"element_enhancement_new","error":"template load failed: element_enhancement_new"})
        } else {
            element(false)
        });
        let expected = replies.len();
        let (mut touch, mut client, mut rig) = setup(replies);
        rig.fail_next();
        let runner = runner(&mut touch, &mut client, &rig, QpEfficient);
        let err = drive(&mut rig, || runner.run(), |_| {}).unwrap_err();
        assert_eq!(client.scripted_requests().len(), expected);
        if template_failure {
            assert!(err.to_string().contains("element_enhancement_new"));
            assert!(AutomationResult::<()>::Err(err).recoverable().is_err());
            assert!(rig.actions().is_empty());
        } else {
            assert_eq!(err.screen(), "CraftEssenceEnhancement");
            assert_eq!(err.to_string(), "点击失败: touch failed");
            assert_eq!(rig.actions(), [tap(TARGET_SELECT_BUTTON)]);
        }
    }
}

#[test]
fn interrupted_probe_set_restarts_without_combining_two_frames() {
    // Pre-pause result icon and post-pause stripe cannot jointly prove Main.
    let mut replies = vec![element(true)];
    replies.extend(screen_elements(&["element_enhancement_ce_stripe"]));
    let expected = replies.len();
    let (mut touch, mut client, mut rig) = setup(replies);
    let control = rig.control.clone();
    client.before_next_reply(move || control.request_pause().unwrap());
    let mut runner = runner(&mut touch, &mut client, &rig, Fast);
    let screen = drive(
        &mut rig,
        || runner.detect_screen(),
        |rig| {
            rig.wait_paused();
            rig.resume();
        },
    )
    .unwrap();
    assert_eq!(screen, Screen::Unknown);
    assert_eq!(client.scripted_requests().len(), expected);
}

#[test]
fn lock_click_survives_pause_and_only_the_original_slot_can_confirm_it() {
    let mut other = ce_cell(1, 50, 1, 4, true, "base");
    other.col = 1;
    let grid = |cell: CraftEssenceGridCell| json!({"found": true, "cells":[cell], "diagnostics":{"scrollbarThumbY":0.3}});
    let mut locked = ce_cell(1, 50, 1, 4, true, "base");
    locked.current_target = true;
    let (mut touch, mut client, mut rig) = setup([grid(other), grid(locked.clone()), grid(locked)]);
    let mut runner = runner(&mut touch, &mut client, &rig, Fast);
    runner.strategy_stage = StrategyStage::LockBombBaseActive;
    runner.current_bomb_fingerprint = "base".into();
    runner.lock_candidate_row = Some(0);
    runner.lock_candidate_col = Some(0);
    let point = Point::new(0.145, 0.29);
    runner.lock_candidate_point = Some(point);
    drive(
        &mut rig,
        || -> AutomationResult<()> {
            runner.handle_craft_essence_lock_mode()?;
            assert_eq!(runner.strategy_stage, StrategyStage::VerifyBombBaseLock);
            runner.handle_craft_essence_lock_mode()?;
            assert_eq!(runner.target_return_waits, 1);
            runner.handle_craft_essence_lock_mode()?;
            assert_eq!(runner.strategy_stage, StrategyStage::ExitBombBaseLockMode);
            runner.handle_lock_exit(LockExitAction::Reopen {
                target_selected: true,
            })?;
            assert_eq!(runner.strategy_stage, StrategyStage::RecheckLockedBombBase);
            runner.filter_two_star_enabled = Some(false);
            runner.order_configured = true;
            runner.target_density_checked = true;
            runner.handle_craft_essence_select(true)?;
            Ok(())
        },
        |rig| {
            pause_in_wait(rig, 650, 200);
            pause_in_wait(rig, 450, 100);
            for ms in [700, 850, 900] {
                elapse(rig, ms);
            }
        },
    )
    .unwrap();
    assert_eq!(runner.strategy_stage, StrategyStage::FastAutoFeedPending);
    assert_eq!(
        rig.actions(),
        [
            tap(point),
            tap(TARGET_LIST_CLOSE_BUTTON),
            tap(TARGET_RESELECT_BUTTON),
            tap(TARGET_LIST_CLOSE_BUTTON)
        ]
    );
}

#[test]
fn warning_stop_during_slider_or_settling_wait_prevents_decide() {
    for in_gesture in [true, false] {
        let (mut touch, mut client, mut rig) = setup([]);
        if in_gesture {
            let control = rig.control.clone();
            rig.during_next(move || control.request_stop());
        }
        let mut runner = runner(&mut touch, &mut client, &rig, QpEfficient);
        runner.strategy_stage = StrategyStage::BombSelectedForFeed;
        runner.materials.committed = true;
        let err = drive(
            &mut rig,
            || runner.handle_enhanced_material_warning_dialog(),
            |rig| {
                if !in_gesture {
                    rig.wait(450);
                    rig.control.request_stop();
                }
            },
        )
        .unwrap_err();
        assert!(err.is_cancelled());
        assert_eq!(rig.actions(), [Action::SwipeWithSettle(900, 180)]);
        assert!(client.scripted_requests().is_empty());
    }
}

#[test]
fn both_strategies_execute_recommendation_once_and_still_require_readiness() {
    for (mode, stage) in [
        (Fast, StrategyStage::FastAutoFeedPending),
        (QpEfficient, StrategyStage::PacketAutoFeedPending),
    ] {
        let profile = recommend_profile_for_mode(mode);
        let mut replies: Vec<_> = RECOMMEND_FILTERS.iter().map(|filter| {
            json!({"ok":true,"meanLuma":if filter.target_on(profile) {200} else {100}})
        }).collect();
        replies.extend([
            json!({"ok":true,"meanLuma":200,"meanSaturation":120,"meanValue":200}),
            element(true),
            json!({"ok":true,"meanLuma":100}),
            element(false),
        ]);
        let (mut touch, mut client, mut rig) = setup(replies);
        let mut runner = runner(&mut touch, &mut client, &rig, mode);
        runner.strategy_stage = stage;
        runner.recommend_reset_done = true;
        drive(
            &mut rig,
            || -> AutomationResult<()> {
                runner.handle_recommend_material_dialog()?;
                runner.handle_recommend_material_dialog()?;
                runner.handle_strategy_main(false)?;
                assert!(!runner.materials.committed);
                assert_eq!(runner.recommend_ready_waits, 2);
                runner.handle_strategy_main(true)?;
                Ok(())
            },
            |rig| {
                pause_in_wait(rig, 900, 200);
                elapse(rig, 700);
                pause_in_wait(rig, 650, 300);
                elapse(rig, 800);
            },
        )
        .unwrap();
        assert!(runner.materials.committed);
        assert_eq!(runner.recommend_configured_profile, Some(profile));
        assert_eq!(
            rig.actions(),
            [tap(RECOMMEND_EXECUTE_BUTTON), tap(ENHANCE_BUTTON)]
        );
    }
}

#[test]
fn exhaustion_wait_can_stop_or_finish_with_original_count_and_reason() {
    for stop in [false, true] {
        let mut replies = screen_elements(&["dialog_enhancement_ce_recommend_empty"]);
        replies.extend(screen_elements(&[]));
        replies.extend(screen_elements(&[
            "dialog_enhancement_ce_recommend_material",
        ]));
        let (mut touch, mut client, mut rig) = setup(replies);
        let mut runner = runner(&mut touch, &mut client, &rig, Fast);
        runner.strategy_stage = StrategyStage::FastAutoFeedPending;
        runner.completed_enhancements = 2;
        let result = drive(
            &mut rig,
            || runner.run(),
            |rig| {
                elapse(rig, 800);
                if stop {
                    rig.wait(350);
                    rig.pause();
                    rig.control.request_stop();
                } else {
                    pause_in_wait(rig, 350, 50);
                    elapse(rig, 850);
                }
            },
        );
        if stop {
            assert!(result.unwrap_err().is_cancelled());
            assert_eq!(rig.actions(), [tap(RECOMMEND_EMPTY_CLOSE_BUTTON)]);
        } else {
            let done = result.unwrap();
            assert_eq!(done.screen, "CraftEssenceEnhancement");
            assert_eq!(done.enhancements, 2);
            assert!(done.message.contains("没有可用"));
            assert_eq!(
                rig.actions(),
                [
                    tap(RECOMMEND_EMPTY_CLOSE_BUTTON),
                    tap(RECOMMEND_CLOSE_BUTTON)
                ]
            );
        }
        assert_eq!(
            client.scripted_requests().len(),
            (if stop { 2 } else { 3 }) * PROBES.len()
        );
    }
}

#[test]
fn pause_before_dynamic_tap_reobserves_without_dismissing_the_new_screen() {
    for stale in [Screen::EnhancementSuccess, Screen::ExpOverflowDialog] {
        let first = if stale == Screen::EnhancementSuccess {
            "element_enhancement_ce_success"
        } else {
            "text_exp_overflow"
        };
        let mut replies = screen_elements(&[first]);
        replies.extend(screen_elements(&["dialog_enhancement_ce_confirm"]));
        let (mut touch, mut client, mut rig) = setup(replies);
        let control = rig.control.clone();
        let progress = |screen: &str, _: &str| {
            if screen == "EnhancementAnimation" {
                control.request_pause().unwrap();
            }
        };
        let mut runner = CraftEssenceEnhancementRunner::new(
            &mut touch,
            &mut client,
            rig.control.clone(),
            (1920, 1080),
            Fast,
            &progress,
        );
        runner.pending_enhancement_stage = Some(StrategyStage::FastAutoFeedPending);
        runner.awaiting_enhancement_return = true;
        let err = drive(
            &mut rig,
            || runner.run(),
            |rig| {
                rig.wait_paused();
                rig.resume();
                // The new confirmation frame waits without repeating a click.
                rig.wait(500);
                rig.control.request_stop();
            },
        )
        .unwrap_err();
        assert!(err.is_cancelled());
        assert_eq!(client.scripted_requests().len(), 2 * PROBES.len());
        assert!(rig.actions().is_empty());
    }
}

#[test]
fn qp_confirmation_pause_needs_departure_and_two_returns_to_settle_once() {
    let (mut touch, mut client, mut rig) = setup([json!({"found":true, "level":1, "levelCap":20})]);
    let mut runner = runner(&mut touch, &mut client, &rig, QpEfficient);
    runner.strategy_stage = StrategyStage::PacketSelected;
    runner.materials.committed = true;
    drive(
        &mut rig,
        || -> AutomationResult<()> {
            runner.handle_enhancement_confirm_dialog()?;
            assert_eq!(
                runner.pending_enhancement_stage,
                Some(StrategyStage::PacketSelected)
            );
            runner.handle_enhancement_return(Screen::EnhancementConfirmDialog)?;
            runner.handle_enhancement_return(MAIN)?;
            assert!(!runner.enhancement_left_main);
            assert_eq!(runner.enhancement_return_waits, 2);
            runner.handle_enhancement_return(Screen::EnhancementSuccess)?;
            runner.handle_enhancement_return(MAIN)?;
            assert_eq!(runner.completed_enhancements, 0);
            runner.handle_enhancement_return(MAIN)?;
            runner.step(Screen::EnhancementConfirmDialog)?;
            Ok(())
        },
        |rig| {
            pause_in_wait(rig, 900, 200);
            for ms in [500, 700, 700, 700, 700, 500] {
                elapse(rig, ms);
            }
        },
    )
    .unwrap();
    assert_eq!(runner.strategy_stage, StrategyStage::PacketAutoFeedPending);
    assert_eq!(runner.completed_enhancements, 1);
    assert_eq!(runner.pending_enhancement_stage, None);
    assert_eq!(
        rig.actions()
            .iter()
            .filter(|a| **a == tap(ENHANCE_CONFIRM_BUTTON))
            .count(),
        1
    );
    assert_eq!(client.scripted_requests().len(), 1);
}

#[test]
fn fast_settlement_keeps_only_current_overflow_or_two_empty_slot_observations() {
    for overflow in [true, false] {
        let mut replies = vec![json!({"found":false})];
        if !overflow {
            replies.extend(screen_elements(EMPTY));
        }
        let (mut touch, mut client, mut rig) = setup(replies);
        if !overflow {
            let control = rig.control.clone();
            client.before_next_reply(move || control.request_pause().unwrap());
        }
        let mut runner = runner(&mut touch, &mut client, &rig, Fast);
        runner.strategy_stage = StrategyStage::FastAutoFeedPending;
        runner.materials.committed = true;
        drive(
            &mut rig,
            || -> AutomationResult<()> {
                runner.handle_enhancement_confirm_dialog()?;
                runner.handle_enhancement_return(if overflow {
                    Screen::ExpOverflowDialog
                } else {
                    Screen::EnhancementSuccess
                })?;
                let home = if overflow { MAIN } else { EMPTY_TARGET_MAIN };
                runner.handle_enhancement_return(home)?;
                assert_eq!(runner.completed_enhancements, 0);
                runner.handle_enhancement_return(home)?;
                runner.step(Screen::EnhancementSuccess)?;
                Ok(())
            },
            |rig| {
                elapse(rig, 900);
                pause_in_wait(rig, 700, 250);
                elapse(rig, 700);
                elapse(rig, 700);
                if !overflow {
                    rig.wait_paused();
                    rig.resume();
                }
                elapse(rig, 500);
            },
        )
        .unwrap();
        assert_eq!(runner.completed_enhancements, 1);
        assert_eq!(runner.pending_enhancement_stage, None);
        assert_eq!(runner.strategy_stage, StrategyStage::SelectBomb);
        assert!(!runner.pending_exp_overflow);
        assert_eq!(runner.completed_bombs, 0);
        assert_eq!(
            client.scripted_requests().len(),
            if overflow { 1 } else { PROBES.len() + 1 }
        );
    }
}

#[test]
fn nested_stop_between_readiness_probes_or_before_a_fallback_stays_cancelled() {
    for before_fallback in [false, true] {
        let (mut touch, mut client, mut rig) = setup([element(false)]);
        let control = rig.control.clone();
        client.before_next_reply(move || control.request_stop());
        let mut runner = runner(&mut touch, &mut client, &rig, Fast);
        runner.strategy_stage = StrategyStage::FastAutoFeedPending;
        runner.recommend_executed_for_target = true;
        runner.recommend_configured_profile = Some(runner.recommend_profile);
        let err = drive(
            &mut rig,
            || runner.handle_strategy_main(before_fallback),
            |_| {},
        )
        .unwrap_err();
        assert!(err.is_cancelled());
        assert_eq!(client.scripted_requests().len(), 1);
        assert!(rig.actions().is_empty());
    }
}

#[test]
fn withdrawn_pause_does_not_invalidate_the_current_animation_input() {
    let (mut touch, mut client, mut rig) = setup([]);
    let control = rig.control.clone();
    let progress = |_: &str, _: &str| {
        control.request_pause().unwrap();
        control.request_resume().unwrap();
    };
    let mut runner = CraftEssenceEnhancementRunner::new(
        &mut touch,
        &mut client,
        rig.control.clone(),
        (1920, 1080),
        Fast,
        &progress,
    );
    drive(
        &mut rig,
        || runner.step(Screen::ExpOverflowDialog),
        |rig| elapse(rig, 700),
    )
    .unwrap();
    assert_eq!(rig.actions(), [tap(EXP_OVERFLOW_CLOSE_BUTTON)]);
}
