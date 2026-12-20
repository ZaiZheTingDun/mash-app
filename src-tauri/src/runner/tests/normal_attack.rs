use super::*;

#[test]
fn grand_priority_unavailable_member_leaves_a_hole_without_inheriting_or_shifting() {
    let members = [
        frontline_member("own", 0, 10, false),
        frontline_member("other", 3, 20, false),
        None,
        None,
        None,
        None,
    ];
    let priority: Vec<AttackCard> = serde_json::from_value(serde_json::json!([
        {"id":"first", "card":"servant_1_buster", "memberId":"own"},
        {"id":"missing", "card":"servant_2_np", "memberId":"gone"},
        {"id":"third", "card":"servant_1_np", "memberId":"own"},
        {"id":"green", "card":"servant_1_quick", "memberId":"other"}
    ]))
    .unwrap();
    let picks = pick_by_priority(
        &grand_attack_priority(&members, &priority),
        &[
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("b"), None),
            command_card(2, Some(20), Some("q"), None),
        ],
        &[np_slot(0, true), np_slot(1, true)],
        &[Some(10), Some(20), None],
        &[false; 3],
        &mut HashSet::new(),
        &mut HashSet::new(),
    );
    assert_eq!(pick_labels(&picks), ["C0", "C2", "NP0"]);
}

#[test]
fn normal_priority_skips_missing_chain_card_then_uses_fallbacks() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_1_buster".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_1_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: Some("servant_1_arts".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "fallback_1".into(),
            card: Some("servant_2_quick".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(20), Some("q"), None),
    ];
    let nps = vec![np_slot(0, true)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C1", "NP0", "C0"]);
}

#[test]
fn normal_priority_preserves_chain_order_between_duplicate_card_colors_and_np() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_1_buster".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_1_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: Some("servant_1_buster".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(10), Some("b"), None),
    ];
    let nps = vec![np_slot(0, true)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "NP0", "C1"]);
}

#[test]
fn normal_priority_prefers_higher_crit_between_same_member_and_color() {
    let priority = vec![AttackCard {
        command_code_id: None,
        id: "chain_1".into(),
        card: Some("servant_1_buster".into()),
        member_id: None,
        servant_id: None,
        is_support: false,
    }];
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(20)),
        command_card(1, Some(20), Some("a"), Some(100)),
        command_card(3, Some(10), Some("b"), Some(80)),
    ];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority_with_crit(
        &priority,
        &cards,
        &[],
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
        true,
        CommandCodeMode::Strict,
        &mut |_| {},
    );

    assert_eq!(pick_labels(&picks), vec!["C3"]);
}

#[test]
fn normal_fallback_prefers_higher_crit_between_same_member_and_color() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(20)),
        command_card(1, Some(20), Some("a"), Some(40)),
        command_card(2, Some(30), Some("q"), Some(60)),
        command_card(3, Some(10), Some("b"), Some(80)),
    ];
    let mut picks = Vec::new();
    let mut used_cards = HashSet::new();

    fill_remaining(&mut picks, &cards, &mut used_cards, true);

    assert_eq!(pick_labels(&picks), vec!["C3", "C1", "C2"]);
}

#[test]
fn normal_preference_keeps_slot_order_when_equivalent_crit_is_unrecognized() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(20), Some("a"), Some(40)),
        command_card(3, Some(10), Some("b"), Some(80)),
    ];
    let mut picks = Vec::new();
    let mut used_cards = HashSet::new();

    fill_remaining(&mut picks, &cards, &mut used_cards, true);

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C3"]);
}

#[test]
fn normal_priority_all_matches_any_suit_for_servant() {
    let priority = vec![AttackCard {
        command_code_id: None,
        id: "chain_1".into(),
        card: Some("servant_1_all".into()),
        member_id: None,
        servant_id: None,
        is_support: false,
    }];
    let cards = vec![
        command_card(0, Some(20), Some("b"), None),
        command_card(1, Some(10), Some("q"), None),
        command_card(2, Some(10), Some("a"), None),
    ];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &[],
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C1"]);
}

#[test]
fn normal_priority_empty_fixed_slot_inherits_previous_non_np_rule() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_1_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_1_all".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: None,
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(20), Some("b"), None),
        command_card(2, Some(10), Some("a"), None),
        command_card(3, Some(20), Some("a"), None),
        command_card(4, Some(10), Some("q"), None),
    ];
    let nps = vec![np_slot(0, true)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "C0", "C2"]);
}

#[test]
fn normal_priority_fills_missed_first_fixed_slot_in_place() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_3_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_3_all".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: Some("servant_3_all".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![
        command_card(0, Some(284), Some("a"), None),
        command_card(1, Some(309), Some("b"), None),
        command_card(2, Some(37), Some("a"), None),
        command_card(3, Some(309), Some("q"), None),
        command_card(4, Some(37), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(284), Some(37), Some(309)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C3"]);
}

#[test]
fn normal_fallback_priority_repeats_before_next_fallback() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_1_buster".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_1_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: Some("servant_1_arts".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "fallback_1".into(),
            card: Some("servant_1_all".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "fallback_2".into(),
            card: Some("servant_2_all".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![
        command_card(0, Some(20), Some("b"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(10), Some("q"), None),
        command_card(3, Some(20), Some("b"), None),
        command_card(4, Some(10), Some("q"), None),
    ];
    let nps = vec![np_slot(0, false)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C2", "C4", "C1"]);
}

#[test]
fn normal_fallback_fills_missing_fixed_chain_slot_before_ready_nps() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_1_arts".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_1_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: Some("servant_2_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "fallback_1".into(),
            card: Some("servant_2_arts".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "fallback_2".into(),
            card: Some("servant_3_arts".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![command_card(0, Some(30), Some("a"), None)];
    let nps = vec![np_slot(0, true), np_slot(1, true)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "NP0", "NP1"]);
}

#[test]
fn normal_priority_keeps_first_equal_code_reservation_and_never_reuses_an_np() {
    let priority: Vec<AttackCard> = serde_json::from_value(serde_json::json!([
        {"id":"first", "card":"servant_1_all", "commandCodeId":7},
        {"id":"second", "card":"servant_1_buster", "commandCodeId":7},
        {"id":"np", "card":"servant_1_np"},
        {"id":"repeat", "card":"servant_1_np"},
        {"id":"green", "card":"servant_1_quick"}
    ]))
    .unwrap();
    let mut cards = [
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(10), Some("b"), None),
        command_card(2, Some(10), Some("q"), None),
    ];
    cards[0].command_code = Some(crate::screen::CommandCodeMatch {
        id: 7,
        score: 0.9,
        region: rect(),
    });
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();
    let picks = pick_by_priority(
        &priority,
        &cards,
        &[np_slot(0, true)],
        &[Some(10), None, None],
        &[false; 3],
        &mut used_cards,
        &mut used_nps,
    );
    assert_eq!(pick_labels(&picks), ["C0", "C2", "NP0"]);
    assert_eq!(used_cards, HashSet::from([0, 2]));
    assert_eq!(used_nps, HashSet::from([0]));
}
