//! CN battle in mash_battle_20261215_184134_001.mp4, zero-based frames.
//! Delays use PTS relative to the first visible change after each input.
//! The recording has no touch timestamps. Vary when the runner samples a
//! transition independently of how long the player spent choosing an option.

use super::*;

// Reuse the two partial HUD samples wherever the same controls were visible.
fn cast_animation(attack_hidden: u64, menu_back: u64, attack_back: u64) -> Vec<Change> {
    vec![
        (0, "skill_attack_lingers"),
        (attack_hidden, "animation"),
        (menu_back, "skill_menu_returns"),
        (attack_back, "menu"),
    ]
}

#[test]
fn untargeted_cast_waits_for_both_controls_to_return() {
    // #610, 616, 661, 666. Attack lingers for 200 ms on entry. The menu
    // returns 167 ms before Attack, so neither control is sufficient alone.
    for verify in [false, true] {
        let mut game = Game::new(
            verify,
            [
                (SERVANT_SKILLS[2][0], cast_animation(200, 1700, 1867)),
                (SKIP, vec![]),
            ],
        );
        let mut cast = servant(false);
        cast["servant"] = json!("servant_3");
        game.completes(json!([cast]));
        assert!(game.ms >= 1867);
    }
}

fn confirm_cast(opening: Vec<Change>) {
    // #954, 956, 997, 1001. Sample the first frame after the dialog closes.
    let mut game = Game::new(
        true,
        [
            (SERVANT_SKILLS[0][2], opening),
            (SKILL_USE_CONFIRM_POINT, cast_animation(69, 1434, 1566)),
            (SKIP, vec![]),
        ],
    );
    let mut cast = servant(false);
    cast["skill"] = json!("skill_3");
    game.completes(json!([cast]));
}

#[test]
fn bright_confirmation_leads_to_one_cast() {
    confirm_cast(vec![(0, "skill_confirm_ready")]);
}

#[test]
fn opening_confirmation_is_not_an_already_used_skill() {
    // #911 -> #912. The same enabled button crosses the luma threshold.
    confirm_cast(vec![
        (0, "skill_confirm_opening"),
        (33, "skill_confirm_ready"),
    ]);
}

#[test]
fn pressing_confirm_must_not_reclassify_the_skill_as_used() {
    // #947 -> #954. A pressed button dims while the dialog is closing.
    let mut game = Game::new(
        true,
        [
            (SERVANT_SKILLS[0][2], vec![(0, "skill_confirm_ready")]),
            (
                SKILL_USE_CONFIRM_POINT,
                vec![
                    (0, "skill_confirm_pressed"),
                    (234, "skill_attack_lingers"),
                    (302, "animation"),
                    (1800, "menu"),
                ],
            ),
            (SKIP, vec![]),
        ],
    );
    let mut executor = SkillExecutor { io: &mut game };
    assert!(executor.tap_skill_step(SERVANT_SKILLS[0][2]).unwrap());
    let outcome = executor
        .handle_skill_post_tap(
            "玉兔",
            SkillPostTapExpectation::ActivationStart,
            &SkillPress::Servant(None),
        )
        .unwrap();
    assert!(
        matches!(
            outcome,
            Some(
                SkillPostTapOutcome::Confirmed
                    | SkillPostTapOutcome::Observed(SkillPostTapExpectation::ActivationStart)
            )
        ),
        "unexpected confirmation outcome: {outcome:?}"
    );
}

#[test]
fn ally_picker_with_visible_attack_and_menu_selects_the_first_ally() {
    // #1189. This is the servant skill picker, not the command spell picker.
    let mut game = Game::new(
        true,
        [
            (SERVANT_SKILLS[2][1], vec![(0, "skill_target")]),
            (SKILL_TARGETS[0], cast_animation(201, 1400, 1566)),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([{
        "id":"target", "type":"servant", "servant":"servant_3", "skill":"skill_2", "target":"servant_1"
    }]));
}

fn add_info() -> Value {
    // 玉兔 skill 2 uses SelectAddInfo even though the heading mentions NP type.
    json!({
        "id":"choice", "type":"servant", "servant":"servant_1", "skill":"skill_2",
        "skillSelection":{"type":"SelectAddInfo", "optionCount":2, "index":1},
    })
}

fn choose_sun() -> Step {
    // #1453 -> #1458. The menu is already gone while the option fades.
    (
        SELECT_ADD_INFO_OPTIONS_2[1],
        vec![
            (0, "skill_add_info_closing"),
            (166, "skill_animation"),
            (2699, "skill_menu_returns"),
            (2831, "menu"),
        ],
    )
}

#[test]
fn secondary_choice_waits_for_its_own_control_then_casts_once() {
    // #1369 -> #1371. Only the generic close button is visible at first.
    let mut game = Game::new(
        true,
        [
            (
                SERVANT_SKILLS[0][1],
                vec![
                    (0, "skill_add_info_opening"),
                    (67, "skill_add_info"),
                    (100, "skill_add_info_settled"),
                ],
            ),
            choose_sun(),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([add_info()]));
    assert!(game.taps[1].0 >= 100);
}

fn missed_option(first: &'static str) {
    // Simulate one missed tap. #1436 shows the options fully visible.
    let mut game = Game::new(
        true,
        [
            (
                SERVANT_SKILLS[0][1],
                if first == "skill_add_info_settled" {
                    vec![(0, first)]
                } else {
                    vec![(0, first), (33, "skill_add_info_settled")]
                },
            ),
            (
                SELECT_ADD_INFO_OPTIONS_2[1],
                vec![(0, "skill_add_info_settled")],
            ),
            choose_sun(),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([add_info()]));
    assert!(game.taps[2].0 - game.taps[1].0 >= 2000);
}

#[test]
fn missed_option_can_be_retried_on_a_settled_dialog() {
    missed_option("skill_add_info_settled");
}

#[test]
fn missed_option_can_be_retried_after_the_same_dialog_finishes_fading_in() {
    // #1371 is the first legible frame of the very same dialog.
    missed_option("skill_add_info");
}

#[test]
fn order_change_waits_for_the_recorded_pair_without_toggling_either_slot() {
    // #1667, 1708, 1738, 1741, 1743. The second SELECT marker precedes
    // the lit button by 166 ms. Also delay the response so that the first
    // 500 ms poll lands on the dim button instead of the final state.
    for delay in [0, 460] {
        let mut game = Game::new(
            true,
            [
                (EQUIPMENT_BUTTON, vec![(0, "master")]),
                (EQUIPMENT_SKILLS[2], vec![(0, "swap_35_empty")]),
                (ORDER_CHANGE_SLOTS[2], vec![(0, "swap_35_front")]),
                (
                    ORDER_CHANGE_SLOTS[4],
                    vec![
                        (delay, "swap_35_dim"),
                        (delay + 101, "swap_35_fading"),
                        (delay + 166, "swap_35_ready"),
                    ],
                ),
                (ORDER_CHANGE_CONFIRM, cast_animation(200, 3397, 3564)),
            ],
        );
        game.completes(json!([{
            "id":"swap", "type":"equipment", "skill":"skill_3",
            "orderChange":{"front":"servant_3", "back":"servant_5"}
        }]));
        assert!(game.taps[4].0 - game.taps[3].0 >= delay + 166);
    }
}
