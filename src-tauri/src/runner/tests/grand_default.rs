use super::*;

#[test]
fn extra_grand_dual_np_prefers_same_color_and_main_deputy_order() {
    for grand_class in [
        GrandClass::Extra1Fire,
        GrandClass::Assassin,
        GrandClass::Archer,
        GrandClass::Rider,
        GrandClass::Caster,
    ] {
        let picks = extra_picks(
            grand_class,
            vec![
                command_card(0, Some(30), Some("q"), None),
                command_card(1, Some(10), Some("a"), None),
                command_card(2, Some(20), Some("a"), None),
            ],
            vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)],
            vec![
                grand_config(10, "arts", "damage"),
                grand_config_at(1, 20, "arts", "damage"),
            ],
        );

        assert_eq!(pick_labels(&picks), vec!["NP0", "NP1", "C1"]);
    }
}

#[test]
fn shared_default_dual_np_prefers_exquisite_before_unrestricted_filler() {
    for grand_class in [
        GrandClass::Archer,
        GrandClass::Rider,
        GrandClass::Caster,
        GrandClass::Assassin,
        GrandClass::Extra1Fire,
        GrandClass::Extra1Earth,
        GrandClass::Extra2Wind,
        GrandClass::Extra2Water,
    ] {
        let picks = extra_picks(
            grand_class,
            vec![
                command_card(0, Some(30), Some("b"), None),
                command_card(1, Some(20), Some("q"), None),
                command_card(2, Some(30), Some("b"), None),
            ],
            vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)],
            vec![
                grand_config(10, "arts", "damage"),
                grand_config_at(1, 20, "buster", "damage"),
            ],
        );

        assert_eq!(pick_labels(&picks), vec!["NP0", "NP1", "C1"]);
    }
}

#[test]
fn shared_default_dual_np_fallback_precedes_main_brave_chain() {
    let picks = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("a"), None),
            command_card(1, Some(10), Some("a"), None),
            command_card(2, Some(30), Some("a"), None),
        ],
        vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)],
        vec![
            grand_config(10, "arts", "damage"),
            grand_config_at(1, 20, "buster", "damage"),
        ],
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "NP1", "C0"]);
}

#[test]
fn extra_grand_main_np_prefers_same_color_brave_chain_before_fallback() {
    for grand_class in [
        GrandClass::Extra2Wind,
        GrandClass::Assassin,
        GrandClass::Archer,
        GrandClass::Caster,
    ] {
        let picks = extra_picks(
            grand_class,
            vec![
                command_card(0, Some(10), Some("a"), None),
                command_card(1, Some(10), Some("a"), None),
                command_card(2, Some(20), Some("a"), None),
                command_card(3, Some(30), Some("a"), None),
            ],
            vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
            vec![
                grand_config(10, "arts", "damage"),
                grand_config_at(1, 20, "arts", "damage"),
            ],
        );

        assert_eq!(pick_labels(&picks), vec!["NP0", "C0", "C1"]);
    }
}

#[test]
fn shared_default_main_brave_prefers_exquisite_before_unrestricted_cards() {
    let picks = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("q"), None),
            command_card(2, Some(30), Some("a"), None),
            command_card(3, Some(30), Some("a"), None),
            command_card(4, Some(30), Some("b"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "C0", "C1"]);

    let unrestricted = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("b"), None),
            command_card(2, Some(30), Some("a"), None),
            command_card(3, Some(30), Some("a"), None),
            command_card(4, Some(30), Some("q"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );

    assert_eq!(pick_labels(&unrestricted), vec!["NP0", "C0", "C1"]);
}

#[test]
fn shared_default_main_np_uses_same_then_exquisite_then_unrestricted_cards() {
    let same_color = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("a"), None),
            command_card(1, Some(30), Some("a"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("q"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&same_color), vec!["NP0", "C0", "C1"]);

    let exquisite = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(30), Some("q"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("q"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&exquisite), vec!["NP0", "C0", "C1"]);

    let unrestricted = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(30), Some("b"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("b"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&unrestricted), vec!["NP0", "C0", "C1"]);
}

#[test]
fn shared_default_deputy_np_uses_same_then_exquisite_then_unrestricted_cards() {
    let same_color = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("a"), None),
            command_card(1, Some(20), Some("a"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("q"), None),
        ],
        vec![np_slot(0, false), np_slot(1, true), np_slot(2, false)],
        vec![
            grand_config(10, "arts", "damage"),
            grand_config_at(1, 20, "arts", "damage"),
        ],
    );
    assert_eq!(pick_labels(&same_color), vec!["NP1", "C0", "C1"]);

    let exquisite = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("a"), None),
            command_card(1, Some(30), Some("q"), None),
            command_card(2, Some(30), Some("b"), None),
        ],
        vec![np_slot(0, false), np_slot(1, true), np_slot(2, false)],
        vec![
            grand_config(10, "arts", "damage"),
            grand_config_at(1, 20, "buster", "damage"),
        ],
    );
    assert_eq!(pick_labels(&exquisite), vec!["NP1", "C0", "C1"]);

    let unrestricted = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("b"), None),
            command_card(2, Some(20), Some("b"), None),
            command_card(3, Some(30), Some("b"), None),
        ],
        vec![np_slot(0, false), np_slot(1, true), np_slot(2, false)],
        vec![
            grand_config(10, "arts", "damage"),
            grand_config_at(1, 20, "arts", "damage"),
        ],
    );
    assert_eq!(pick_labels(&unrestricted), vec!["NP1", "C0", "C1"]);
}

#[test]
fn shared_default_command_cards_use_same_then_exquisite_then_unrestricted() {
    let same_color = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("b"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("a"), None),
            command_card(4, Some(30), Some("q"), None),
        ],
        Vec::new(),
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&same_color), vec!["C0", "C1", "C2"]);

    let exquisite = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("a"), None),
            command_card(2, Some(30), Some("q"), None),
            command_card(3, Some(30), Some("b"), None),
        ],
        Vec::new(),
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&exquisite), vec!["C0", "C1", "C2"]);

    let unrestricted = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("q"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("q"), None),
        ],
        Vec::new(),
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&unrestricted), vec!["C0", "C1", "C2"]);
}

#[test]
fn shared_default_caster_original_hand_picks_arts_chain_with_main_np() {
    let picks = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("a"), None),
            command_card(1, Some(30), Some("q"), None),
            command_card(2, Some(30), Some("a"), None),
            command_card(3, Some(30), Some("a"), None),
            command_card(4, Some(30), Some("b"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "C0", "C2"]);
}

#[test]
fn shared_default_main_np_exquisite_chain_uses_available_cards() {
    for grand_class in [
        GrandClass::Extra1Earth,
        GrandClass::Assassin,
        GrandClass::Archer,
        GrandClass::Caster,
    ] {
        let picks = extra_picks(
            grand_class,
            vec![
                command_card(0, Some(30), Some("a"), None),
                command_card(1, Some(10), Some("b"), None),
                command_card(2, Some(30), Some("q"), None),
                command_card(3, Some(30), Some("a"), None),
            ],
            vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
            vec![grand_config(10, "buster", "damage")],
        );

        assert_eq!(pick_labels(&picks), vec!["NP0", "C0", "C2"]);
    }
}

#[test]
fn shared_default_fallback_prefers_main_then_deputy_then_other_and_b_a_q() {
    for grand_class in [
        GrandClass::Extra2Water,
        GrandClass::Assassin,
        GrandClass::Archer,
        GrandClass::Caster,
    ] {
        let picks = extra_picks(
            grand_class,
            vec![
                command_card(0, Some(30), None, None),
                command_card(1, Some(20), Some("b"), None),
                command_card(2, Some(10), Some("q"), None),
                command_card(3, Some(30), Some("q"), None),
                command_card(4, Some(10), Some("b"), None),
            ],
            Vec::new(),
            vec![
                grand_config(10, "buster", "damage"),
                grand_config_at(1, 20, "buster", "damage"),
            ],
        );

        assert_eq!(pick_labels(&picks), vec!["C4", "C2", "C1"]);
    }
}
