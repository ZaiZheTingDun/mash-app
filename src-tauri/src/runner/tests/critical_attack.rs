use super::*;

fn picked_servant_ids(picks: &[Pick], cards: &[CommandCardMatch]) -> Vec<Option<u32>> {
    picks
        .iter()
        .map(|pick| match pick {
            Pick::Card { slot, .. } => cards
                .iter()
                .find(|card| card.slot == *slot)
                .and_then(|card| card.servant_id),
            Pick::Np { .. } => None,
        })
        .collect()
}

#[test]
fn critical_mode_alternates_four_cards_from_one_member_with_the_other_member() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(90)),
        command_card(1, Some(10), Some("a"), Some(80)),
        command_card(2, Some(10), Some("q"), Some(70)),
        command_card(3, Some(10), Some("b"), Some(60)),
        command_card(4, Some(20), Some("a"), Some(50)),
    ];
    let members = [
        frontline_member("owned-10", 0, 10, false),
        frontline_member("owned-20", 1, 20, false),
        None,
    ];
    let strategy = CriticalAttackStrategy {
        member_priority: vec![
            AttackMemberPriorityItem {
                member_id: Some("owned-10".into()),
                slot_index: 0,
                servant_id: Some(10),
                is_support: false,
            },
            AttackMemberPriorityItem {
                member_id: Some("owned-20".into()),
                slot_index: 1,
                servant_id: Some(20),
                is_support: false,
            },
        ],
        ..CriticalAttackStrategy::default()
    };

    let (picks, summary) = choose_critical_picks(&cards, &members, &strategy);

    assert_eq!(
        picked_servant_ids(&picks, &cards),
        vec![Some(10), Some(20), Some(10)]
    );
    assert!(!summary.relaxed_alternation);
}

#[test]
fn critical_mode_prioritizes_three_full_crit_cards_before_member_priority() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(30)),
        command_card(1, Some(10), Some("a"), Some(30)),
        command_card(2, Some(20), Some("a"), Some(100)),
        command_card(3, Some(20), Some("q"), Some(100)),
        command_card(4, Some(30), Some("b"), Some(100)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];
    let strategy = CriticalAttackStrategy {
        member_priority: vec![
            AttackMemberPriorityItem {
                member_id: Some("one".into()),
                slot_index: 0,
                servant_id: Some(10),
                is_support: false,
            },
            AttackMemberPriorityItem {
                member_id: Some("two".into()),
                slot_index: 1,
                servant_id: Some(20),
                is_support: false,
            },
            AttackMemberPriorityItem {
                member_id: Some("three".into()),
                slot_index: 2,
                servant_id: Some(30),
                is_support: false,
            },
        ],
        ..CriticalAttackStrategy::default()
    };

    let (picks, summary) = choose_critical_picks(&cards, &members, &strategy);

    assert_eq!(pick_labels(&picks), vec!["C2", "C4", "C3"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::MightyChain));
}

#[test]
fn critical_mode_applies_twenty_percent_for_mighty_chain_in_any_order() {
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];
    for suits in [["b", "a", "q"], ["a", "q", "b"], ["q", "b", "a"]] {
        let cards = vec![
            command_card(0, Some(10), Some(suits[0]), Some(80)),
            command_card(1, Some(20), Some(suits[1]), Some(80)),
            command_card(2, Some(30), Some(suits[2]), Some(80)),
        ];
        let (picks, summary) =
            choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());
        assert_eq!(picks.len(), 3);
        assert_eq!(summary.bonus, Some(CriticalBonusType::MightyChain));
    }
}

#[test]
fn critical_mode_applies_twenty_percent_when_quick_is_first_including_quick_chain() {
    let cards = vec![
        command_card(0, Some(10), Some("q"), Some(80)),
        command_card(1, Some(20), Some("q"), Some(80)),
        command_card(2, Some(30), Some("q"), Some(80)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C2"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::QuickChain));
}

#[test]
fn critical_mode_prefers_mighty_chain_over_quick_chain_when_crit_rates_match() {
    let cards = vec![
        command_card(0, Some(30), Some("b"), Some(50)),
        command_card(1, Some(20), Some("a"), Some(50)),
        command_card(2, Some(10), Some("q"), Some(50)),
        command_card(3, Some(20), Some("q"), Some(50)),
        command_card(4, Some(10), Some("q"), Some(50)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C2", "C1", "C0"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::MightyChain));
}

#[test]
fn critical_mode_uses_prioritized_bonus_chain_before_higher_crit_cards() {
    let cards = vec![
        command_card(0, Some(30), Some("b"), Some(10)),
        command_card(1, Some(20), Some("a"), Some(10)),
        command_card(2, Some(10), Some("q"), Some(60)),
        command_card(3, Some(20), Some("q"), Some(60)),
        command_card(4, Some(10), Some("q"), Some(60)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C2", "C1", "C0"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::MightyChain));
}

#[test]
fn critical_mode_prefers_quick_chain_over_quick_first_when_crit_rates_match() {
    let cards = vec![
        command_card(0, Some(10), Some("q"), Some(50)),
        command_card(1, Some(20), Some("q"), Some(50)),
        command_card(2, Some(30), Some("q"), Some(50)),
        command_card(3, Some(20), Some("b"), Some(50)),
        command_card(4, Some(10), Some("b"), Some(50)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C2"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::QuickChain));
}

#[test]
fn critical_mode_uses_configured_quick_before_mighty_fallback_priority() {
    let cards = vec![
        command_card(0, Some(30), Some("b"), Some(50)),
        command_card(1, Some(20), Some("a"), Some(50)),
        command_card(2, Some(10), Some("q"), Some(50)),
        command_card(3, Some(20), Some("q"), Some(50)),
        command_card(4, Some(10), Some("q"), Some(50)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];
    let strategy = CriticalAttackStrategy {
        chain_priority: vec![
            CriticalChainType::Quick,
            CriticalChainType::Mighty,
            CriticalChainType::Buster,
            CriticalChainType::Arts,
        ],
        ..CriticalAttackStrategy::default()
    };

    let (picks, summary) = choose_critical_picks(&cards, &members, &strategy);

    assert_eq!(pick_labels(&picks), vec!["C2", "C3", "C4"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::QuickChain));
}

#[test]
fn critical_mode_uses_configured_chain_priority_after_three_full_crit_cards() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(100)),
        command_card(1, Some(20), Some("b"), Some(100)),
        command_card(2, Some(10), Some("b"), Some(100)),
        command_card(3, Some(20), Some("a"), Some(100)),
        command_card(4, Some(30), Some("q"), Some(100)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];
    let strategy = CriticalAttackStrategy {
        chain_priority: vec![
            CriticalChainType::Buster,
            CriticalChainType::Mighty,
            CriticalChainType::Arts,
            CriticalChainType::Quick,
        ],
        ..CriticalAttackStrategy::default()
    };

    let (picks, summary) = choose_critical_picks(&cards, &members, &strategy);

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C2"]);
    assert_eq!(summary.chain, Some(CriticalChainType::Buster));
    assert_eq!(summary.bonus, None);
}

#[test]
fn critical_mode_distinguishes_owned_and_support_copies() {
    let cards = vec![
        command_card_with_support(0, Some(10), true, Some("b"), Some(50)),
        command_card_with_support(1, Some(10), false, Some("a"), Some(50)),
        command_card_with_support(2, Some(10), true, Some("q"), Some(50)),
        command_card_with_support(3, Some(10), false, Some("b"), Some(50)),
        command_card_with_support(4, Some(10), false, Some("q"), Some(50)),
    ];
    let members = [
        frontline_member("support", 0, 10, true),
        frontline_member("owned", 1, 10, false),
        None,
    ];
    let strategy = CriticalAttackStrategy {
        member_priority: vec![
            AttackMemberPriorityItem {
                member_id: Some("support".into()),
                slot_index: 0,
                servant_id: Some(10),
                is_support: true,
            },
            AttackMemberPriorityItem {
                member_id: Some("owned".into()),
                slot_index: 1,
                servant_id: Some(10),
                is_support: false,
            },
        ],
        ..CriticalAttackStrategy::default()
    };

    let (picks, summary) = choose_critical_picks(&cards, &members, &strategy);

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C2"]);
    assert!(!summary.relaxed_alternation);
}

#[test]
fn critical_mode_excludes_stunned_cards_and_never_selects_np_candidates() {
    let cards = vec![
        command_card_with_state(0, Some(10), false, true, Some("b"), Some(100)),
        command_card(1, Some(10), Some("b"), Some(20)),
        command_card(2, Some(20), Some("a"), Some(30)),
        command_card(3, Some(10), Some("q"), Some(40)),
        command_card(4, Some(20), Some("b"), Some(50)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        None,
    ];

    let (picks, _) = choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(picks.len(), 3);
    assert!(!pick_labels(&picks).contains(&"C0".to_string()));
    assert!(picks.iter().all(|pick| matches!(pick, Pick::Card { .. })));
}

#[test]
fn critical_mode_reports_actionable_shortage_before_positional_fill() {
    let cards = vec![
        command_card_with_state(0, Some(10), false, true, Some("b"), Some(100)),
        command_card(1, Some(10), Some("a"), Some(20)),
        command_card_with_state(2, Some(20), false, true, Some("q"), Some(100)),
        command_card_with_state(3, Some(10), false, true, Some("b"), Some(100)),
        command_card(4, Some(20), Some("q"), Some(30)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        None,
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C1", "C4"]);
    assert_eq!(summary.relaxed_reason, Some("可行动卡不足"));
}

#[test]
fn critical_mode_uses_highest_crit_cards_when_no_bonus_route_exists() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(10)),
        command_card(1, Some(10), Some("b"), Some(90)),
        command_card(2, Some(20), Some("a"), Some(20)),
        command_card(3, Some(30), Some("a"), Some(30)),
        command_card(4, Some(20), Some("b"), Some(100)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C1", "C4", "C3"]);
    assert_eq!(summary.bonus, None);
}

#[test]
fn critical_mode_uses_quick_first_when_no_quick_or_mighty_chain_exists() {
    let cards = vec![
        command_card(0, Some(10), Some("q"), Some(10)),
        command_card(1, Some(20), Some("b"), Some(100)),
        command_card(2, Some(10), Some("b"), Some(90)),
        command_card(3, Some(30), Some("b"), Some(80)),
        command_card(4, Some(20), Some("b"), Some(70)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C2"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::QuickFirst));
}

#[test]
fn critical_mode_relaxes_alternation_when_card_owner_recognition_failed() {
    let cards = vec![
        command_card(0, None, Some("b"), Some(90)),
        command_card(1, Some(10), Some("a"), Some(80)),
        command_card(2, Some(10), Some("q"), Some(70)),
        command_card(3, Some(10), Some("b"), Some(60)),
        command_card(4, Some(10), Some("a"), Some(50)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        None,
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(picks.len(), 3);
    assert!(summary.relaxed_alternation);
    assert_eq!(summary.relaxed_reason.as_deref(), Some("成员识别失败"));
}
