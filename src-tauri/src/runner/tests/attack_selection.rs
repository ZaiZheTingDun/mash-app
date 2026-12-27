use super::*;

#[test]
fn retry_picks_follow_the_new_card_read_even_when_the_gauge_stays_bright() {
    let picks = vec![
        Pick::Np {
            slot: 2,
            point: Point::new(0.0, 0.0),
            from_priority: "servant_3_np".into(),
        },
        Pick::Card {
            code_match: None,
            slot: 0,
            point: Point::new(0.0, 0.0),
            servant_id: Some(10),
            suit: Some("a".into()),
            from_priority: None,
        },
        Pick::Card {
            code_match: None,
            slot: 1,
            point: Point::new(0.0, 0.0),
            servant_id: Some(20),
            suit: Some("b".into()),
            from_priority: None,
        },
    ];
    let cards = (0..5)
        .map(|slot| command_card(slot, Some(10 + slot), Some("a"), None))
        .collect::<Vec<_>>();
    for (still_ready, first_pick) in [(true, "NP2"), (false, "C2")] {
        let frame = (0..3)
            .map(|slot| NoblePhantasmMatch {
                card_ready: Some(slot == 2 && still_ready),
                np_glow_ready: Some(slot == 2),
                ..np_slot(slot, slot == 2)
            })
            .collect();
        let nps = resolve_np_cards(frame).unwrap();
        let refreshed = refresh_retry_picks_for_np_state(&picks, &cards, &nps, false);
        assert_eq!(pick_labels(&refreshed), [first_pick, "C0", "C1"]);
    }
}

#[test]
fn pick_by_priority_distinguishes_owned_and_support_cards_with_same_servant_id() {
    let cards = vec![
        command_card_with_support(0, Some(309), false, Some("a"), None),
        command_card_with_support(1, Some(309), true, Some("a"), None),
    ];
    let priority = vec![AttackCard {
        command_code_id: None,
        id: "atk_1".into(),
        card: Some("servant_1_arts".into()),
        member_id: None,
        servant_id: Some(309),
        is_support: true,
    }];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &[],
        &[Some(309), None, None],
        &[true, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(picks.len(), 1);
    match &picks[0] {
        Pick::Card {
            slot, servant_id, ..
        } => {
            assert_eq!(*slot, 1);
            assert_eq!(*servant_id, Some(309));
        }
        _ => panic!("expected command card pick"),
    }
}

#[test]
fn command_card_priority_uses_stunned_cards_only_when_no_actionable_match_exists() {
    let cards = vec![
        command_card_with_state(0, Some(309), false, true, Some("a"), None),
        command_card_with_state(1, Some(309), false, false, Some("a"), None),
        command_card_with_state(2, Some(309), false, false, Some("b"), None),
    ];
    let priority = vec![AttackCard {
        command_code_id: None,
        id: "atk_1".into(),
        card: Some("servant_1_arts".into()),
        member_id: None,
        servant_id: Some(309),
        is_support: false,
    }];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &[],
        &[Some(309), None, None],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert!(matches!(picks.first(), Some(Pick::Card { slot: 1, .. })));

    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();
    let only_stunned = vec![command_card_with_state(
        0,
        Some(309),
        false,
        true,
        Some("a"),
        None,
    )];
    let picks = pick_by_priority(
        &priority,
        &only_stunned,
        &[],
        &[Some(309), None, None],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );
    assert!(matches!(picks.first(), Some(Pick::Card { slot: 0, .. })));
}

#[test]
fn command_card_fillers_use_stunned_cards_only_after_actionable_cards() {
    let cards = vec![
        command_card_with_state(0, Some(1), false, true, Some("a"), None),
        command_card_with_state(1, Some(1), false, false, Some("a"), None),
        command_card_with_state(2, Some(1), false, false, Some("a"), None),
    ];
    let mut used_cards = HashSet::new();
    let mut fixed = [None, None, None];

    fill_empty_pick_slots(&mut fixed, &cards, &mut used_cards, false);
    assert!(matches!(fixed[0], Some(Pick::Card { slot: 1, .. })));
    assert!(matches!(fixed[1], Some(Pick::Card { slot: 2, .. })));
    assert!(matches!(fixed[2], Some(Pick::Card { slot: 0, .. })));

    let mut remaining = Vec::new();
    let mut used_cards = HashSet::new();
    fill_remaining(&mut remaining, &cards, &mut used_cards, false);
    assert!(matches!(remaining[0], Pick::Card { slot: 1, .. }));
    assert!(matches!(remaining[1], Pick::Card { slot: 2, .. }));
    assert!(matches!(remaining[2], Pick::Card { slot: 0, .. }));
}

#[test]
fn normal_mode_uses_other_actionable_cards_before_a_stunned_priority_target() {
    let all_cards = vec![
        // C1 Oberon Arts; C2/C3 Morgan Arts/Quick (stunned); C4 Oberon
        // Buster; C5 Nocnaree Quick. With a "Morgan, any card" rule, the
        // normal cards must fill left-to-right as C1, C4, C5.
        command_card_with_state(0, Some(304), false, false, Some("a"), None),
        command_card_with_state(1, Some(309), false, true, Some("a"), None),
        command_card_with_state(2, Some(309), false, true, Some("q"), None),
        command_card_with_state(3, Some(304), false, false, Some("b"), None),
        command_card_with_state(4, Some(383), false, false, Some("q"), None),
    ];
    let actionable = actionable_command_cards(&all_cards);
    let priority = vec![AttackCard {
        command_code_id: None,
        id: "atk_1".into(),
        card: Some("servant_1_all".into()),
        member_id: None,
        servant_id: Some(309),
        is_support: false,
    }];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();
    let mut picks = pick_by_priority(
        &priority,
        &actionable,
        &[],
        &[Some(309), Some(304), Some(383)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );
    fill_remaining(&mut picks, &actionable, &mut used_cards, false);

    assert_eq!(pick_labels(&picks), vec!["C0", "C3", "C4"]);
}

#[test]
fn advanced_auto_picks_exclude_stunned_command_cards() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card_with_state(0, Some(10), false, true, Some("b"), None),
        command_card_with_state(1, Some(10), false, false, Some("a"), None),
        command_card_with_state(2, Some(20), false, false, Some("q"), None),
        command_card_with_state(3, Some(20), false, false, Some("b"), None),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &[],
        &[Some(10), Some(20), None],
        &[false, false, false],
        &[],
        &GrandCardStrategy::default(),
    );

    assert_eq!(pick_labels(&picks), vec!["C2", "C3", "C1"]);
}

#[test]
fn advanced_auto_picks_prefer_higher_crit_between_equivalent_cards() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(20)),
        command_card(1, Some(20), Some("a"), Some(40)),
        command_card(2, Some(30), Some("q"), Some(60)),
        command_card(3, Some(10), Some("b"), Some(80)),
        command_card(4, Some(40), Some("q"), Some(100)),
    ];

    let picks = choose_advanced_auto_picks_with_crit(
        &scene,
        &cards,
        &[],
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &[],
        &GrandCardStrategy::default(),
        GrandClass::Saber,
        true,
        CommandCodeMode::Strict,
        &mut |_| {},
    );

    assert!(pick_labels(&picks).contains(&"C3".to_string()));
    assert!(!pick_labels(&picks).contains(&"C0".to_string()));
}

#[test]
fn advanced_auto_picks_fill_leftmost_stunned_card_when_actionable_cards_are_short() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card_with_state(0, None, false, true, Some("b"), None),
        command_card_with_state(1, Some(10), false, false, Some("a"), None),
        command_card_with_state(2, Some(20), false, false, Some("q"), None),
        command_card_with_state(3, None, false, true, Some("b"), None),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &[],
        &[Some(10), Some(20), None],
        &[false, false, false],
        &[],
        &GrandCardStrategy::default(),
    );

    assert_eq!(pick_labels(&picks), vec!["C2", "C1", "C0"]);
}

#[test]
fn unavailable_np_replacements_skip_planned_cards_and_prefer_actionable_cards() {
    let picks = vec![
        Pick::Np {
            slot: 0,
            point: Point::new(0.1, 0.1),
            from_priority: "servant_1_np".into(),
        },
        Pick::Card {
            code_match: None,
            slot: 1,
            point: Point::new(0.3, 0.7),
            servant_id: Some(10),
            suit: Some("a".into()),
            from_priority: None,
        },
        Pick::Card {
            code_match: None,
            slot: 3,
            point: Point::new(0.7, 0.7),
            servant_id: Some(20),
            suit: Some("b".into()),
            from_priority: None,
        },
    ];
    let cards = vec![
        command_card_with_state(0, Some(30), false, true, Some("q"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("q"), None),
        command_card(3, Some(20), Some("b"), None),
        command_card(4, Some(30), Some("a"), None),
    ];

    let replacements: Vec<Pick> = replacement_command_card_picks(&picks, &cards)
        .into_iter()
        .collect();

    assert_eq!(pick_labels(&replacements), vec!["C2", "C4", "C0"]);
}

#[test]
fn grand_auto_picks_fill_leftmost_stunned_card_when_actionable_cards_are_short() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card_with_state(0, None, false, true, Some("b"), None),
        command_card_with_state(1, Some(10), false, false, Some("a"), None),
        command_card_with_state(2, Some(20), false, false, Some("q"), None),
        command_card_with_state(3, None, false, true, Some("b"), None),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &[],
        &[Some(10), Some(20), None],
        &[false, false, false],
        &[grand_config(10, "buster", "damage")],
        &GrandCardStrategy::default(),
    );

    assert_eq!(picks.len(), 3);
    assert_eq!(pick_labels(&picks)[2], "C0");
}
