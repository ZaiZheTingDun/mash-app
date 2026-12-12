use super::*;

#[test]
fn command_code_selection_reserves_later_red_card_before_color_fallback() {
    let member = Some(42);
    let mut cards = vec![
        command_card(0, member, Some("b"), Some(100)),
        command_card(1, member, Some("b"), Some(10)),
        command_card(2, member, Some("a"), None),
        command_card(3, member, Some("q"), None),
    ];
    cards[0].command_code = Some(crate::screen::CommandCodeMatch {
        id: 2,
        score: 0.9,
        region: rect(),
    });
    let priority: Vec<AttackCard> = serde_json::from_value(serde_json::json!([
        {"id":"r1","card":"servant_1_buster","commandCodeId":1},
        {"id":"r2","card":"servant_1_buster","commandCodeId":2},
        {"id":"a","card":"servant_1_arts"},
        {"id":"q","card":"servant_1_quick"}
    ]))
    .unwrap();
    let mut slots = vec![
        custom_rule_slot(member, "command", "buster"),
        custom_rule_slot(member, "command", "buster"),
        custom_rule_slot(member, "command", "arts"),
    ];
    for slot in &mut slots { slot.member_id = Some("one".into()); slot.slot_index = Some(0); }
    slots[0].command_code_id = Some(1);
    slots[1].command_code_id = Some(2);
    let strategy = AdvancedCardStrategy {
        custom_rules: vec![GrandCardRuleConfig {
            id: "codes".into(),
            name: "双红".into(),
            slots,
        }],
    };
    let members = [frontline_member("one", 0, 42, false), None, None];
    let card_slots = |picks: &[Pick]| {
        picks
            .iter()
            .map(|pick| match pick {
                Pick::Card { slot, .. } => *slot,
                Pick::Np { .. } => panic!("unexpected NP"),
            })
            .collect::<Vec<_>>()
    };
    for (mode, expected) in [
        (CommandCodeMode::Prefer, [1, 0, 2]),
        (CommandCodeMode::Strict, [3, 0, 2]),
    ] {
        let mut skipped = Vec::new();
        let picks = pick_by_priority_with_crit(
            &priority,
            &cards,
            &[],
            &[member, None, None],
            &[false; 3],
            &mut HashSet::new(),
            &mut HashSet::new(),
            true,
            mode,
            &mut |skip| skipped.push(skip),
        );
        assert_eq!(card_slots(&picks), expected);
        assert!(matches!(picks[1], Pick::Card { code_match: Some((2, CommandCodeOutcome::Matched)), .. }));
        assert_eq!(skipped.iter().map(|s| s.id).collect::<Vec<_>>(), if mode == CommandCodeMode::Strict { vec![1] } else { vec![] });
        skipped.clear();
        if mode == CommandCodeMode::Prefer {
            assert!(
                matches!(&picks[0], Pick::Card { code_match: Some((1, CommandCodeOutcome::ColorFallback)), .. })
            );
        }
        let (picks, rule) =
            choose_ordinary_advanced_picks_with_crit(&cards, &[], &members, &strategy, true, mode, &mut |skip| skipped.push(skip));
        if mode == CommandCodeMode::Prefer {
            assert_eq!(rule.as_deref(), Some("双红"));
            assert_eq!(card_slots(&picks), [1, 0, 2]);
        } else {
            assert!(rule.is_none());
            assert_eq!(skipped.len(), 1);
            assert_eq!(skipped[0].id, 1);
            assert!(skipped[0].source.contains("双红"));
        }
    }
    let mut ranked = strategy.clone();
    let mut alternate = ranked.custom_rules[0].clone();
    alternate.name = "蓝先".into();
    alternate.slots.rotate_right(1);
    for slot in &mut alternate.slots {
        slot.command_code_id = None;
    }
    ranked.custom_rules.push(alternate);
    let grand_strategy = GrandCardStrategy {
        custom_rules: ranked.custom_rules.clone(),
        ..Default::default()
    };
    for (mode, first_slot, name) in [
        (CommandCodeMode::Prefer, 1, "双红"),
        (CommandCodeMode::Strict, 2, "蓝先"),
    ] {
        let mut skipped = Vec::new();
        let grand_picks = choose_advanced_auto_picks_with_crit(
            &empty_advanced_scene(), &cards, &[], &[member, None, None], &[false; 3],
            &[grand_config(42, "buster", "damage")], &grand_strategy,
            GrandClass::Saber, true, mode,
            &mut |skip| skipped.push(skip),
        );
        assert_eq!(card_slots(&grand_picks)[0], first_slot);
        if mode == CommandCodeMode::Strict {
            assert_eq!(skipped.len(), 1);
            assert_eq!(skipped[0].id, 1);
            assert_eq!(skipped[0].suit.as_deref(), Some("b"));
            assert!(skipped[0].source.contains("双红"));
        } else {
            assert!(skipped.is_empty());
            assert!(matches!(grand_picks[0], Pick::Card { code_match: Some((1, CommandCodeOutcome::ColorFallback)), .. }));
            assert!(matches!(grand_picks[1], Pick::Card { code_match: Some((2, CommandCodeOutcome::Matched)), .. }));
        }
        let (_, selected_rule) = choose_ordinary_advanced_picks_with_crit(
            &cards, &[], &members, &ranked, true, mode,
            &mut |_| {},
        );
        assert_eq!(selected_rule.as_deref(), Some(name));
    }
    for unavailable in [
        command_card(1, Some(99), Some("b"), None),
        command_card_with_state(1, member, false, true, Some("b"), None),
    ] {
        let mut constrained = cards.clone();
        constrained[1] = unavailable;
        let (_, matched) = choose_ordinary_advanced_picks_with_crit(
            &constrained, &[], &members, &strategy, true, CommandCodeMode::Prefer,
            &mut |_| {},
        );
        assert!(matched.is_none());
    }
    cards[1].command_code = Some(crate::screen::CommandCodeMatch {
        id: 1,
        score: 0.9,
        region: rect(),
    });
    let (picks, rule) = choose_ordinary_advanced_picks_with_crit(
        &cards,
        &[],
        &members,
        &strategy,
        true,
        CommandCodeMode::Strict,
        &mut |_| {},
    );
    assert_eq!(rule.as_deref(), Some("双红"));
    assert_eq!(card_slots(&picks), [1, 0, 2]);
}

#[test]
fn strict_command_code_skips_distinguish_same_named_rules_in_both_editors() {
    let cards = ["b", "a", "q", "a", "b"]
        .iter()
        .enumerate()
        .map(|(slot, suit)| command_card(slot as u32, Some(42), Some(suit), None))
        .collect::<Vec<_>>();
    let mut red = custom_rule_slot(None, "command", "buster");
    red.command_code_id = Some(8400120);
    let first = GrandCardRuleConfig {
        id: "first".into(),
        name: "自定义规则".into(),
        slots: vec![
            red,
            custom_rule_slot(None, "command", "arts"),
            custom_rule_slot(None, "command", "quick"),
        ],
    };
    let mut second = first.clone();
    second.id = "second".into();
    second.slots.swap(1, 2);
    let strategy = AdvancedCardStrategy {
        custom_rules: vec![first, second],
    };
    let expected = ["01 自定义规则 第 1 手", "02 自定义规则 第 1 手"];
    let mut sources = Vec::new();
    choose_ordinary_advanced_picks_with_crit(
        &cards,
        &[],
        &[frontline_member("one", 0, 42, false), None, None],
        &strategy,
        false,
        CommandCodeMode::Strict,
        &mut |skip| sources.push(skip.source),
    );
    assert_eq!(sources, expected);

    sources.clear();
    choose_advanced_auto_picks_with_crit(
        &empty_advanced_scene(),
        &cards,
        &[],
        &[Some(42), None, None],
        &[false; 3],
        &[grand_config(42, "buster", "damage")],
        &GrandCardStrategy {
            custom_rules: strategy.custom_rules,
            ..Default::default()
        },
        GrandClass::Saber,
        false,
        CommandCodeMode::Strict,
        &mut |skip| sources.push(skip.source),
    );
    assert_eq!(sources, expected);
}

#[test]
fn command_code_read_reports_unloaded_templates_and_stage_errors() {
    let read = |value| serde_json::from_value(value).unwrap();
    let partial = read(serde_json::json!({"cards":[],"loadedCommandCodeIds":[1]}));
    assert!(command_code_read_warning(&[1, 2], &partial).unwrap().contains("[2]"));
    assert!(command_code_read_warning(&[1], &partial).is_none());
    let failed = read(serde_json::json!({"cards":[],"commandCodeError":"读取失败"}));
    assert!(command_code_read_warning(&[1], &failed).unwrap().contains("读取失败"));
}

#[test]
fn only_active_attack_mode_contributes_command_code_templates() {
    let priority = serde_json::from_value(serde_json::json!([
        {"id":"a","card":"servant_1_buster","commandCodeId":1},
        {"id":"b","card":"servant_1_np","commandCodeId":2}
    ])).unwrap();
    let mut turn = normal_turn(vec![], priority);
    assert_eq!(turn_command_code_ids(&turn), [1]);
    let mut slot = custom_rule_slot(None, "command", "arts");
    slot.command_code_id = Some(3);
    turn.advanced_card_strategy.custom_rules.push(GrandCardRuleConfig {
        id:"b".into(), name:"蓝".into(), slots:vec![slot],
    });
    turn.attack_mode = AttackMode::Advanced;
    assert_eq!(turn_command_code_ids(&turn), [3]);
    turn.attack_mode = AttackMode::Critical;
    assert!(turn_command_code_ids(&turn).is_empty());
}
