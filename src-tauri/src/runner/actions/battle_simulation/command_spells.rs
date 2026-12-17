use super::*;

fn spell(kind: &str) -> Value {
    json!({"type":"commandSpell","id":kind,"spell":kind,"target":"servant_2"})
}

fn cast(index: usize) -> Vec<Step> {
    let confirmation = if index == 0 {
        "spell_confirm"
    } else {
        "spell_restore"
    };
    vec![
        (COMMAND_SPELL_BUTTON, vec![(720, "spell_menu")]),
        (COMMAND_SPELL_OPTIONS[index], vec![(460, confirmation)]),
        (COMMAND_SPELL_CONFIRM, vec![(1200, "spell_target")]),
        (TARGET, vec![(1400, "animation"), (2100, "menu")]),
        (SKIP, vec![]),
    ]
}

#[test]
fn independent_decisions_do_not_leak_between_actions_turns_or_runs() {
    let actions = json!([spell("np_release"), spell("restore")]);
    for verify in [false, true] {
        let mut game = Game::new(verify, cast(0).into_iter().chain(cast(1)));
        game.completes(actions.clone());
        game.completes(actions.clone());
        assert_eq!(game.taps.len(), 10);
        game.spells.submitted();
        game.steps.extend(cast(0));
        game.completes(json!([spell("np_release")]));
    }
}

#[test]
fn wrong_dialog_disabled_buttons_and_missing_configuration_spend_nothing() {
    let mut invalid = Game::new(true, []);
    let mut action = spell("restore");
    action["target"] = json!("enemy_1");
    invalid.completes(json!([spell("unknown"), action]));
    for screen in ["choice", "spell_blocked", "confirm"] {
        let mut g = Game::new(true, [(COMMAND_SPELL_BUTTON, vec![(0, screen)])]);
        assert!(!g.run(json!([spell("restore")])));
        assert_eq!(g.taps.len(), 1);
    }
    for screen in ["spell_restore", "spell_disabled", "spell_menu", "choice"] {
        let mut g = Game::new(
            true,
            [
                (COMMAND_SPELL_BUTTON, vec![(0, "spell_menu")]),
                (COMMAND_SPELL_OPTIONS[0], vec![(0, screen)]),
            ],
        );
        assert!(!g.run(json!([spell("np_release")])));
        assert_eq!(g.taps.len(), 2);
    }
}

#[test]
fn identical_close_and_title_do_not_transfer_control_between_spell_and_skill() {
    let mut g = Game::new(true, [(SKILL, vec![(0, "spell_target")])]);
    assert!(!g.run(json!([servant(true)])));
    let mut g = Game::new(
        true,
        [
            (SKILL, vec![(0, "target")]),
            (TARGET, vec![(0, "spell_target")]),
        ],
    );
    assert!(!g.run(json!([servant(true)])));
    let mut g = Game::new(
        true,
        [
            (COMMAND_SPELL_BUTTON, vec![(0, "spell_menu")]),
            (COMMAND_SPELL_OPTIONS[0], vec![(0, "spell_confirm")]),
            (COMMAND_SPELL_CONFIRM, vec![(0, "target")]),
        ],
    );
    assert!(!g.run(json!([spell("np_release")])));
    assert!(g.failure.as_ref().unwrap().contains("消费结果未明"));
    assert_eq!(g.taps.len(), 3);
}

#[test]
fn reentry_after_decision_or_target_never_replays_previous_inputs() {
    for (cancel_at, count) in [(2000, 3), (3200, 4)] {
        let mut g = Game::new(true, cast(0));
        g.cancel_at = Some(cancel_at);
        let turn = json!([spell("np_release")]);
        assert!(!g.run(turn.clone()));
        assert_eq!(g.taps.len(), count);
        // Model re-entry using a different decoder while preserving the same
        // task's unresolved action. No old-frame retry budget is renewed.
        g.stream = "reconnected";
        g.cancel_at = None;
        g.completes(turn);
        assert_eq!(g.taps.len(), 5);
    }
}

#[test]
fn pending_decision_cannot_be_replaced_by_a_different_action() {
    let mut g = Game::new(false, cast(0));
    g.cancel_at = Some(2000);
    assert!(!g.run(json!([spell("np_release")])));
    g.cancel_at = None;
    assert!(!g.run(json!([spell("restore")])));
    let mut changed = spell("np_release");
    changed["target"] = json!("servant_1");
    assert!(!g.run(json!([changed])));
    assert_eq!(g.taps.len(), 3);
}
