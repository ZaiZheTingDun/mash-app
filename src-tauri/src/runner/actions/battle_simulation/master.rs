//! Arctic Chaldea Uniform (110): skill 2 opens an ally picker.
//! The Japanese test panel uses the same three icons as the Arctic uniform.
use super::*;

const BUFF: Point = EQUIPMENT_SKILLS[1];

fn arctic_buff() -> Value {
    json!([{"id":"buff", "type":"equipment","skill":"skill_2","target":"servant_2"}])
}

#[test]
fn wait_for_slow_panel_before_tapping_second_icon() {
    for verify in [false, true] {
        let mut game = Game::new(
            verify,
            [
                (EQUIPMENT_BUTTON, vec![(2450, "master")]),
                (BUFF, vec![(120, "jp_target")]),
                (TARGET, animation()),
                (SKIP, vec![]),
            ],
        );
        game.completes(arctic_buff());
        assert!(game.taps[1].0 >= 2450);
    }
}

#[test]
fn missed_second_icon_retries_the_icon_without_closing_the_panel() {
    for verify in [true, false] {
        let mut game = Game::new(
            verify,
            [
                (EQUIPMENT_BUTTON, vec![(750, "master")]),
                (BUFF, vec![]),
                (BUFF, vec![(120, "jp_target")]),
                (TARGET, animation()),
                (SKIP, vec![]),
            ],
        );
        game.completes(arctic_buff());
        assert!(game.taps[2].0 - game.taps[1].0 >= 2000);
    }
}

#[test]
fn master_panel_closing_before_a_late_picker_does_not_authorize_another_tap() {
    for verify in [true, false] {
        let mut game = Game::new(
            verify,
            [
                (BUFF, vec![(100, "menu"), (2400, "jp_target")]),
                (TARGET, animation()),
                (SKIP, vec![]),
            ],
        );
        game.screen = "master";
        game.completes(arctic_buff());
        assert!(game.taps[1].0 >= 2400);
    }
}

#[test]
fn a_title_glitch_without_a_close_button_requires_new_panel_evidence() {
    for verify in [false, true] {
        let mut game = Game::new(
            verify,
            [
                (BUFF, vec![(0, "master_title_glitch"), (40, "master")]),
                (BUFF, vec![(120, "jp_target")]),
                (TARGET, animation()),
                (SKIP, vec![]),
            ],
        );
        game.screen = "master";
        game.completes(arctic_buff());
        assert!(game.taps[1].0 >= 2000);
    }
}

#[test]
fn second_icon_has_one_retry_even_if_both_inputs_are_missed() {
    for verify in [false, true] {
        let mut game = Game::new(verify, [(BUFF, vec![]), (BUFF, vec![])]);
        game.screen = "master";
        assert!(!game.run(arctic_buff()));
        assert_eq!(game.taps.len(), 2);
        assert!(game.taps[1].0 >= 2000);
        assert!(game
            .failure
            .as_deref()
            .unwrap()
            .contains(MASTER_PANEL_STILL_OPEN_MESSAGE));
    }
}

#[test]
fn late_picker_after_retry_is_still_accepted() {
    let mut game = Game::new(
        false,
        [
            (BUFF, vec![]),
            (BUFF, vec![(2450, "jp_target")]),
            (TARGET, animation()),
            (SKIP, vec![]),
        ],
    );
    game.screen = "master";
    game.completes(arctic_buff());
    assert!(game.taps[2].0 - game.taps[1].0 >= 2450);
}

#[test]
fn later_panel_is_not_the_original_panel() {
    for next in ["menu", "animation", "choice"] {
        let mut game = Game::new(
            true,
            [
                (
                    BUFF,
                    vec![(350, next), (1100, "master"), (3800, "jp_target")],
                ),
                (TARGET, animation()),
                (SKIP, vec![]),
            ],
        );
        game.screen = "master";
        game.completes(arctic_buff());
        assert!(game.taps[1].0 >= 3800);
    }
}

#[test]
fn frozen_or_cancelled_stream_never_replays_a_master_icon() {
    for (frozen_until, cancel_at) in [(20000, None), (0, Some(1700))] {
        let mut game = Game::new(true, [(BUFF, vec![])]);
        game.screen = "master";
        game.frozen_until = frozen_until;
        game.cancel_at = cancel_at;
        assert!(!game.run(arctic_buff()));
        assert_eq!(game.taps.len(), 1);
    }
}

#[test]
fn confirm_after_icon_retry_only_advances_to_target() {
    let mut game = Game::new(
        false,
        [
            (BUFF, vec![]),
            (BUFF, vec![(150, "confirm")]),
            (SKILL_USE_CONFIRM_POINT, vec![(50, "jp_target")]),
            (TARGET, animation()),
            (SKIP, vec![]),
        ],
    );
    game.screen = "master";
    game.completes(arctic_buff());
}

#[test]
fn master_retry_requires_consecutive_fresh_frames_on_the_same_stream() {
    let mut game = Game::new(false, []);
    game.screen = "master";
    let mut frame = game.snapshot(&json!({
        "elements":frames()["common"]["elements"],"dialog":frames()["common"]["dialog"],
        "masterPanel":true,
    }));
    let cursor = |stream: &str, frame_id| SkillCursor {
        stream_id: stream.to_owned(),
        decoded_at_ms: None,
        frame_id,
    };
    let elapsed = SKILL_ACTIVATION_START_TIMEOUT;
    for interrupted in [cursor("a", 1), cursor("b", 2)] {
        let mut retry = feedback::MasterPanelRetry::new(
            BUFF,
            Some(&cursor("a", 0)),
            SkillPostTapExpectation::TargetPicker,
        );
        assert!(!retry.due(Some(&frame), Some(&cursor("a", 1)), elapsed));
        assert!(!retry.due(Some(&frame), Some(&interrupted), elapsed));
        assert!(!retry.due(Some(&frame), Some(&cursor("a", 3)), elapsed));
    }
    let mut retry = feedback::MasterPanelRetry::new(
        BUFF,
        Some(&cursor("a", 0)),
        SkillPostTapExpectation::TargetPicker,
    );
    assert!(!retry.due(Some(&frame), Some(&cursor("a", 1)), elapsed));
    assert!(!retry.due(None, None, elapsed));
    assert!(!retry.due(Some(&frame), Some(&cursor("a", 2)), elapsed));
    frame.master_panel = None;
    assert!(!retry.due(Some(&frame), Some(&cursor("a", 3)), elapsed));
    frame.master_panel = Some(true);
    assert!(!retry.due(Some(&frame), Some(&cursor("a", 4)), elapsed));
    assert!(retry.due(Some(&frame), Some(&cursor("a", 5)), elapsed));
    assert!(!retry.due(Some(&frame), Some(&cursor("a", 6)), elapsed));
}

#[test]
fn an_icon_is_not_sent_to_a_panel_that_never_opens() {
    let mut game = Game::new(false, [(EQUIPMENT_BUTTON, vec![])]);
    assert!(!game.run(arctic_buff()));
    assert_eq!(game.taps.len(), 1);
    assert_eq!(game.screen, "menu");
}

#[test]
fn order_change_retries_only_the_master_icon_before_the_slot_picker() {
    let mut game = Game::new(
        false,
        [
            (EQUIPMENT_SKILLS[2], vec![]),
            (EQUIPMENT_SKILLS[2], vec![(300, "swap_empty")]),
            (ORDER_CHANGE_SLOTS[1], vec![(100, "swap_front")]),
            (ORDER_CHANGE_SLOTS[3], vec![(100, "swap_both")]),
            (ORDER_CHANGE_CONFIRM, animation()),
        ],
    );
    game.screen = "master";
    game.completes(json!([{
        "id":"swap", "type":"equipment","skill":"skill_3",
        "orderChange":{"front":"servant_2","back":"servant_4"}
    }]));
}
