use super::*;

fn option(target: bool) -> Value {
    let mut action = servant(target);
    action["skill"] = json!("skill_2");
    action["skillSelection"] = json!({
        "type":"commandTypeSelfTreasureDevice", "index":2, "optionCount":3,
    });
    action
}

#[test]
fn retry_only_the_missed_choice_even_when_the_ally_picker_shares_its_close_icon() {
    // The title changes, but the X is still found in the same selection region.
    let mut game = Game::new(
        true,
        [
            (SERVANT_SKILLS[0][1], vec![(150, "choice")]),
            (NP_SELECTION_OPTIONS_3[2], vec![]),
            (NP_SELECTION_OPTIONS_3[2], vec![(300, "target")]),
            (TARGET, animation()),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([option(true)]));
    assert!(game.taps[2].0 - game.taps[1].0 >= 2000);
}

#[test]
fn a_title_glitch_over_the_original_options_does_not_authorize_an_ally_tap() {
    let mut game = Game::new(
        true,
        [
            (SERVANT_SKILLS[0][1], vec![(150, "choice")]),
            (
                NP_SELECTION_OPTIONS_3[2],
                vec![(0, "choice_title_glitch"), (40, "choice")],
            ),
            (NP_SELECTION_OPTIONS_3[2], vec![(300, "target")]),
            (TARGET, animation()),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([option(true)]));
    assert!(game.taps[2].0 - game.taps[1].0 >= 2000);
}

#[test]
fn confirmed_choice_can_start_animation_without_a_target() {
    let mut game = Game::new(
        true,
        [
            (SERVANT_SKILLS[0][1], vec![(0, "confirm")]),
            (SKILL_USE_CONFIRM_POINT, vec![(350, "choice")]),
            (NP_SELECTION_OPTIONS_3[2], animation()),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([option(false)]));
}

fn master() -> Value {
    json!({"id":"m1","type":"equipment","skill":"skill_1"})
}

#[test]
fn open_master_panel_only_if_closed_and_wait_for_its_icons() {
    let mut game = Game::new(
        true,
        [
            (EQUIPMENT_BUTTON, vec![(750, "master")]),
            (EQUIPMENT_SKILLS[0], animation()),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([master()]));
    assert!(game.taps[1].0 >= 750);
    assert!(!game.requested_picker);

    let mut open = Game::new(true, [(EQUIPMENT_SKILLS[0], animation()), (SKIP, vec![])]);
    open.screen = "master";
    open.completes(json!([master()]));
}

fn swap(back: &str) -> Value {
    json!({"id":"swap", "type":"equipment", "skill":"skill_3",
           "orderChange":{"front":"servant_2","back":back}})
}

const FRONT: Point = ORDER_CHANGE_SLOTS[1];
const BACK: Point = ORDER_CHANGE_SLOTS[3];

#[test]
fn order_change_retries_only_the_unmarked_slot() {
    for (miss_front, miss_back) in [(true, false), (false, true), (true, true), (false, false)] {
        let mut steps = vec![
            (EQUIPMENT_BUTTON, vec![(200, "master")]),
            (EQUIPMENT_SKILLS[2], vec![(150, "swap_empty")]),
        ];
        if miss_front {
            steps.push((FRONT, vec![]));
        }
        steps.push((FRONT, vec![(450, "swap_front")]));
        if miss_back {
            steps.push((BACK, vec![(0, "swap_waiting_back")]));
        }
        steps.extend([
            (BACK, vec![(100, "swap_both")]),
            (ORDER_CHANGE_CONFIRM, animation()),
            (SKILL, animation()),
            (SKIP, vec![]),
        ]);
        let mut game = Game::new(false, steps);
        game.completes(json!([swap("servant_4"), servant(false)]));
        assert!(!game.requested_picker);
        let confirm = game.taps.len() - 3;
        assert!(game.taps[confirm + 1].0 - game.taps[confirm].0 >= 1500);
    }
}

#[test]
fn late_order_change_retry_gets_its_own_feedback_window_but_no_third_tap() {
    for delay in [Some(100), Some(2550), None] {
        let mut steps = vec![
            (EQUIPMENT_SKILLS[2], vec![(0, "swap_empty")]),
            (FRONT, vec![(0, "swap_front")]),
            // After a stall the two fresh unselected observations arrive
            // 2500 and 2800 ms after the missed tap. The next poll is at 3100.
            (BACK, vec![(0, "frozen"), (2450, "swap_waiting_back")]),
            (
                BACK,
                delay.map(|ms| (ms, "swap_both")).into_iter().collect(),
            ),
        ];
        if delay.is_some() {
            steps.push((ORDER_CHANGE_CONFIRM, animation()));
        }
        let mut game = Game::new(false, steps);
        game.screen = "master";
        let actions = json!([swap("servant_4")]);
        if let Some(delay) = delay {
            game.completes(actions);
            assert!(game.taps[4].0 - game.taps[3].0 >= delay);
        } else {
            assert!(!game.run(actions));
            assert!(game.failure.is_some());
            assert!(game.steps.is_empty());
            assert!((3000..3300).contains(&(game.ms - game.taps[3].0)));
        }
        assert_eq!(game.taps[3].0 - game.taps[2].0, 2800);
    }
}

#[test]
fn missing_front_marker_never_toggles_the_selected_back_or_submits_the_wrong_pair() {
    let mut game = Game::new(
        true,
        [
            (EQUIPMENT_SKILLS[2], vec![(0, "swap_empty")]),
            (FRONT, vec![(200, "swap_front")]),
            (ORDER_CHANGE_SLOTS[4], vec![(100, "swap_back_only")]),
        ],
    );
    game.screen = "master";
    assert!(!game.run(json!([swap("servant_5")])));
    assert!(game.steps.is_empty());
    assert_eq!(game.screen, "swap_back_only");
    assert!(game.failure.is_some());
}

#[test]
fn command_spell_waits_for_the_ally_title_after_confirmation() {
    let mut game = Game::new(
        true,
        [
            (COMMAND_SPELL_BUTTON, vec![(900, "spell_menu")]),
            (COMMAND_SPELL_OPTIONS[0], vec![(300, "spell_confirm")]),
            (COMMAND_SPELL_CONFIRM, vec![(1200, "spell_target")]),
            (TARGET, animation()),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([{
        "type":"commandSpell","id":"np","spell":"np_release","target":"servant_2"
    }]));
    assert!(game.taps[3].0 - game.taps[2].0 >= 1200);
}

#[test]
fn dim_button_then_marker_flicker_never_deselects_the_back_slot() {
    let mut game = Game::new(
        true,
        [
            (EQUIPMENT_SKILLS[2], vec![(0, "swap_empty")]),
            (FRONT, vec![(0, "swap_front")]),
            (
                BACK,
                vec![
                    (0, "swap_dim"),
                    (900, "swap_waiting_back"),
                    (2450, "swap_both"),
                ],
            ),
            (ORDER_CHANGE_CONFIRM, animation()),
        ],
    );
    game.screen = "master";
    game.completes(json!([swap("servant_4")]));
    assert!(game.taps[3].0 - game.taps[2].0 >= 2450);
}

#[test]
fn missed_panel_open_does_not_toggle_again_or_press_a_hidden_icon() {
    let mut game = Game::new(true, [(EQUIPMENT_BUTTON, vec![])]);
    assert!(!game.run(json!([master()])));
    assert_eq!(game.taps.len(), 1);
}

#[test]
fn missed_swap_confirmation_keeps_both_selected_slots() {
    let mut game = Game::new(
        true,
        [
            (EQUIPMENT_SKILLS[2], vec![(0, "swap_empty")]),
            (FRONT, vec![(0, "swap_front")]),
            (BACK, vec![(0, "swap_both")]),
            (ORDER_CHANGE_CONFIRM, vec![]),
        ],
    );
    game.screen = "master";
    assert!(!game.run(json!([swap("servant_4")])));
    assert_eq!(game.taps.len(), 4);
    assert_eq!(game.screen, "swap_both");
}

#[test]
fn wait_for_brightness_then_submit_once_and_keep_the_same_pair_until_closed() {
    let mut game = Game::new(
        true,
        [
            (EQUIPMENT_SKILLS[2], vec![(0, "swap_front")]),
            (BACK, vec![(0, "swap_unknown"), (3400, "swap_both")]),
            (
                ORDER_CHANGE_CONFIRM,
                vec![(3600, "animation"), (4200, "menu")],
            ),
            (SKILL, animation()),
            (SKIP, vec![]),
        ],
    );
    game.screen = "master";
    game.completes(json!([swap("servant_4"), servant(false)]));
    assert!(game.taps[2].0 - game.taps[1].0 >= 3400);
    assert!(game.taps[3].0 - game.taps[2].0 >= 4200);
}

#[test]
fn previously_selected_pair_is_never_toggled_off() {
    let mut game = Game::new(
        true,
        [
            (EQUIPMENT_SKILLS[2], vec![(0, "swap_both")]),
            (ORDER_CHANGE_CONFIRM, animation()),
        ],
    );
    game.screen = "master";
    game.completes(json!([swap("servant_4")]));
}

#[test]
fn unrelated_overlay_and_partial_icon_borders_are_not_actionable() {
    for verify in [false, true] {
        let mut game = Game::new(
            verify,
            [
                (
                    EQUIPMENT_BUTTON,
                    vec![(100, "master_sliding"), (3200, "master")],
                ),
                (EQUIPMENT_SKILLS[0], vec![]),
                (EQUIPMENT_SKILLS[0], animation()),
                (SKIP, vec![]),
            ],
        );
        game.screen = "confirm";
        game.changes.push_back((600, "menu"));
        game.completes(json!([master()]));
        assert!(game.taps[0].0 >= 600);
        assert!(game.taps[1].0 - game.taps[0].0 >= 3200);
    }
}

#[test]
fn choice_closure_can_be_followed_by_cooldown_without_a_visible_animation() {
    let mut game = Game::new(
        true,
        [
            (SERVANT_SKILLS[0][1], vec![(0, "choice")]),
            (NP_SELECTION_OPTIONS_3[2], vec![(0, "cooldown")]),
            (SKIP, vec![]),
        ],
    );
    assert!(game.run(json!([option(false)])));
    assert!(game.steps.is_empty());
    assert_eq!(game.screen, "cooldown");
    assert!(game
        .snapshot(&json!({"elements":frames()["common"]["elements"]}))
        .battle_ready());
    assert!((300..950).contains(&(game.taps[2].0 - game.taps[1].0)));
}

#[test]
fn failed_enemy_input_stops_before_a_spell_or_skill_even_without_cancellation() {
    for attempt in [1, 2] {
        // The simulated marker starts on enemy 1 and never moves to enemy 3.
        let mut game = Game::new(false, (0..attempt).map(|_| (ENEMY_TARGETS[2], vec![])));
        game.fail_tap = Some(attempt);
        assert!(!game.run(json!([
            {"id":"e","type":"enemyTarget","target":"enemy_3"},
            {"id":"np","type":"commandSpell","spell":"np_release","target":"servant_2"},
            servant(false)
        ])));
        assert!(!game.is_cancelled());
        assert_eq!(game.taps.len(), attempt);
        assert!(game
            .failure
            .as_deref()
            .unwrap()
            .contains("touch transport error"));
    }
}

#[test]
fn skill_and_spell_skip_errors_only_warn_and_wait_for_the_hud() {
    for (action, mut steps) in [
        (
            servant(false),
            vec![(SKILL, vec![(0, "animation"), (1600, "menu")])],
        ),
        (
            json!({"id":"np","type":"commandSpell","spell":"np_release","target":"servant_2"}),
            vec![
                (COMMAND_SPELL_BUTTON, vec![(0, "spell_menu")]),
                (COMMAND_SPELL_OPTIONS[0], vec![(0, "spell_confirm")]),
                (COMMAND_SPELL_CONFIRM, vec![(0, "spell_target")]),
                (TARGET, vec![(0, "animation"), (1600, "menu")]),
            ],
        ),
    ] {
        steps.push((SKIP, vec![]));
        let fail_at = steps.len();
        steps.extend([(SKILL, animation()), (SKIP, vec![])]);
        let mut game = Game::new(false, steps);
        game.fail_tap = Some(fail_at);
        game.completes(json!([action, servant(false)]));
        assert!(game.taps[fail_at].0 - game.taps[fail_at - 2].0 >= 1600);
        assert!(game
            .messages
            .borrow()
            .iter()
            .any(|message| message.contains("touch transport error")));
    }
}

#[test]
fn post_submission_skip_failure_does_not_fail_the_run() {
    let mut game = Game::new(false, [(SKIP, vec![])]);
    game.fail_tap = Some(1);
    SkillExecutor { io: &mut game }.tap_skip_animation_button("出卡后等待战斗动作");
    assert!(game.failure.is_none());
    assert!(game
        .messages
        .borrow()
        .iter()
        .any(|message| message.contains("touch transport error")));
}
