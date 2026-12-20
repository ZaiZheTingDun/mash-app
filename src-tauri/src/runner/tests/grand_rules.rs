use super::*;

fn custom_rule_slot_at(
    slot_index: u32,
    servant_id: u32,
    kind: &str,
    color: &str,
) -> GrandCardRuleSlotConfig {
    GrandCardRuleSlotConfig {
        command_code_id: None,
        member_id: None,
        slot_index: Some(slot_index),
        servant_id: Some(servant_id),
        is_support: false,
        grand_servant: false,
        kind: kind.into(),
        color: color.into(),
    }
}

fn custom_grand_rule_slot(kind: &str, color: &str) -> GrandCardRuleSlotConfig {
    GrandCardRuleSlotConfig {
        command_code_id: None,
        member_id: None,
        slot_index: None,
        servant_id: None,
        is_support: false,
        grand_servant: true,
        kind: kind.into(),
        color: color.into(),
    }
}

fn custom_strategy(rule: GrandCardRuleConfig) -> GrandCardStrategy {
    GrandCardStrategy {
        chain_priority: default_grand_chain_priority(),
        custom_rules: vec![rule],
    }
}

#[test]
fn custom_grand_rule_config_maps_supported_constraints() {
    let rule = custom_rule_config_to_rule(&GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "约束".into(),
        slots: vec![
            custom_rule_slot(None, "any", "buster"),
            custom_rule_slot(Some(20), "np", "quick"),
            custom_grand_rule_slot("command", "arts"),
        ],
    })
    .expect("supported custom rule should convert");

    assert!(!rule.same_color);
    assert!(!rule.color_set_baq);
    assert!(rule.include.is_empty());
    assert!(rule.exclude.is_empty());
    assert_eq!(rule.slots[0].owner, RuleOwner::Any);
    assert_eq!(rule.slots[0].kind, RuleKind::Any);
    assert_eq!(rule.slots[1].owner, RuleOwner::ExactServant(20));
    assert_eq!(rule.slots[1].kind, RuleKind::Np);
    assert_eq!(rule.slots[2].owner, RuleOwner::AnyGrand);
    assert_eq!(rule.slots[2].kind, RuleKind::Command);
    assert_eq!(rule.target_role, None);
}

#[test]
fn custom_grand_rule_accepts_any_servant_slots() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("q"), None),
        command_card(1, Some(20), Some("b"), None),
        command_card(2, Some(30), Some("a"), None),
        command_card(3, Some(20), Some("q"), None),
        command_card(4, Some(30), Some("b"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(10, "buster", "damage")];
    let strategy = custom_strategy(GrandCardRuleConfig {
        id: "custom_any".into(),
        name: "指定宝具加任意两张".into(),
        slots: vec![
            custom_rule_slot(Some(10), "np", "any"),
            custom_rule_slot(None, "any", "any"),
            custom_rule_slot(None, "any", "any"),
        ],
    });

    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &strategy,
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "C1", "C0"]);
}

#[test]
fn grand_attack_uses_each_turns_rules_before_builtin_rules_and_repeats_the_last() {
    let mut scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("q"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "arts", "damage"),
    ];
    let project_strategy = custom_strategy(GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "先打副手红卡".into(),
        slots: vec![
            custom_rule_slot(Some(20), "any", "buster"),
            custom_rule_slot(Some(10), "any", "quick"),
            custom_rule_slot(Some(10), "np", "any"),
        ],
    });
    let second_turn = custom_strategy(GrandCardRuleConfig {
        id: "custom_2".into(),
        name: "先打主手宝具".into(),
        slots: vec![
            custom_rule_slot(Some(10), "np", "any"),
            custom_rule_slot(Some(10), "command", "quick"),
            custom_rule_slot(Some(20), "command", "buster"),
        ],
    });
    scene.turns = vec![
        crate::AdvancedBattleTurn {
            id: "first".into(),
            actions: vec![],
            attack_mode: Default::default(),
            attack_priority: Vec::new(),
            grand_card_strategy: None,
        },
        crate::AdvancedBattleTurn {
            id: "second".into(),
            actions: vec![],
            attack_mode: Default::default(),
            attack_priority: Vec::new(),
            grand_card_strategy: Some(second_turn),
        },
    ];
    for (prepared_turn_count, expected) in [
        (0, ["C2", "C0", "NP0"]),
        (1, ["C2", "C0", "NP0"]),
        (2, ["NP0", "C0", "C2"]),
        (3, ["NP0", "C0", "C2"]),
    ] {
        let GrandAttack::Strategy(strategy) =
            GrandAttack::resolve(&scene, prepared_turn_count, &project_strategy)
        else {
            panic!("existing turns should use Grand strategies")
        };
        let picks = choose_advanced_auto_picks(
            &scene,
            &cards,
            &nps,
            &[Some(10), Some(20), Some(30)],
            &[false, false, false],
            &grands,
            &strategy,
        );
        assert_eq!(pick_labels(&picks), expected);
    }
}

#[test]
fn custom_grand_rule_matches_duplicate_servant_by_slot_index() {
    let candidates = vec![
        AdvancedPickCandidate {
            command_code_id: None,
            pick: Pick::Np {
                slot: 0,
                point: Point::new(0.0, 0.0),
                from_priority: "test".into(),
            },
            servant_index: Some(0),
            servant_id: Some(10),
            is_support: false,
            color: None,
            original_order: 0,
            is_np: true,
        },
        AdvancedPickCandidate {
            command_code_id: None,
            pick: Pick::Np {
                slot: 1,
                point: Point::new(0.0, 0.0),
                from_priority: "test".into(),
            },
            servant_index: Some(1),
            servant_id: Some(10),
            is_support: true,
            color: None,
            original_order: 1,
            is_np: true,
        },
        AdvancedPickCandidate {
            command_code_id: None,
            pick: Pick::Card {
                code_match: None,
                slot: 0,
                point: Point::new(0.0, 0.0),
                servant_id: Some(30),
                suit: Some("b".into()),
                from_priority: Some("test".into()),
            },
            servant_index: Some(2),
            servant_id: Some(30),
            is_support: false,
            color: Some("b".into()),
            original_order: 10,
            is_np: false,
        },
    ];
    let rule = custom_rule_config_to_rule(&GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "指定支援槽".into(),
        slots: vec![
            custom_rule_slot_at(1, 10, "np", "any"),
            custom_rule_slot(Some(30), "command", "buster"),
            custom_rule_slot_at(0, 10, "np", "any"),
        ],
    })
    .expect("slot-index rule should convert");
    let combo = vec![&candidates[0], &candidates[1], &candidates[2]];
    let matched = match_grand_rule(&combo, &rule, &[])
        .expect("rule should match by slot");
    let labels = pick_labels(
        &matched
            .ordered
            .into_iter()
            .map(|candidate| candidate.pick)
            .collect::<Vec<_>>(),
    );

    assert_eq!(labels, vec!["NP1", "C0", "NP0"]);
}

#[test]
fn grand_role_for_candidate_distinguishes_duplicate_servant_id_by_support() {
    let grands = vec![
        GrandServantRuntimeConfig {
            slot_index: 0,
            servant_id: 10,
            is_support: false,
            np_card: "buster".into(),
            priority: "damage".into(),
            role: "main".into(),
        },
        GrandServantRuntimeConfig {
            slot_index: 1,
            servant_id: 10,
            is_support: true,
            np_card: "arts".into(),
            priority: "damage".into(),
            role: "deputy".into(),
        },
    ];
    let candidate = AdvancedPickCandidate {
        command_code_id: None,
        pick: Pick::Np {
            slot: 1,
            point: Point::new(0.0, 0.0),
            from_priority: "test".into(),
        },
        servant_index: Some(1),
        servant_id: Some(10),
        is_support: true,
        color: None,
        original_order: 1,
        is_np: true,
    };

    assert_eq!(
        grand_role_for_candidate(&candidate, &grands),
        GrandRole::Deputy
    );
}

#[test]
fn grand_role_for_candidate_rejects_unconfigured_support_duplicate() {
    let grands = vec![GrandServantRuntimeConfig {
        slot_index: 0,
        servant_id: 10,
        is_support: false,
        np_card: "buster".into(),
        priority: "damage".into(),
        role: "main".into(),
    }];
    let candidate = AdvancedPickCandidate {
        command_code_id: None,
        pick: Pick::Np {
            slot: 1,
            point: Point::new(0.0, 0.0),
            from_priority: "test".into(),
        },
        servant_index: Some(1),
        servant_id: Some(10),
        is_support: true,
        color: None,
        original_order: 1,
        is_np: true,
    };

    assert_eq!(
        grand_role_for_candidate(&candidate, &grands),
        GrandRole::Other
    );
}

#[test]
fn grand_role_for_candidate_follows_servant_after_order_change() {
    let grands = vec![
        grand_config_at(1, 20, "buster", "damage"),
        grand_config_at(3, 40, "arts", "damage"),
    ];
    // Servant 40 was originally in slot 4, then moved into the old slot 2
    // position. Slot-based matching would incorrectly call it the main.
    let candidate = AdvancedPickCandidate {
        command_code_id: None,
        pick: Pick::Np {
            slot: 1,
            point: Point::new(0.0, 0.0),
            from_priority: "test".into(),
        },
        servant_index: Some(1),
        servant_id: Some(40),
        is_support: false,
        color: None,
        original_order: 1,
        is_np: true,
    };

    assert_eq!(
        grand_role_for_candidate(&candidate, &grands),
        GrandRole::Deputy
    );
}

#[test]
fn grand_config_for_candidate_prefers_identity_after_order_change() {
    let grands = vec![
        grand_config_at(0, 10, "buster", "damage"),
        grand_config_at(3, 40, "arts", "damage"),
    ];

    let config =
        grand_config_for_candidate(Some(0), Some(40), false, &grands).expect("moved deputy config");

    assert_eq!(config.servant_id, 40);
    assert_eq!(grand_np_color(config), Some("a"));
}

#[test]
fn grand_config_for_candidate_does_not_inherit_occupied_original_slot() {
    let grands = vec![grand_config_at(0, 10, "buster", "damage")];

    assert!(grand_config_for_candidate(Some(0), Some(30), false, &grands).is_none());
}

#[test]
fn custom_grand_rule_with_member_metadata_follows_servant_after_order_change() {
    let rule = custom_rule_config_to_rule(&GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "换位后仍选择从者 4 宝具".into(),
        slots: vec![
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: Some("slot-4".into()),
                slot_index: Some(3),
                servant_id: Some(40),
                is_support: false,
                grand_servant: false,
                kind: "np".into(),
                color: "any".into(),
            },
            custom_rule_slot(None, "any", "any"),
            custom_rule_slot(None, "any", "any"),
        ],
    })
    .expect("custom rule should convert");
    let candidate = AdvancedPickCandidate {
        command_code_id: None,
        pick: Pick::Np {
            slot: 1,
            point: Point::new(0.0, 0.0),
            from_priority: "test".into(),
        },
        servant_index: Some(1),
        servant_id: Some(40),
        is_support: false,
        color: None,
        original_order: 1,
        is_np: true,
    };

    assert!(owner_matches(&candidate, rule.slots[0].owner, &[],));
}

#[test]
fn custom_grand_np_rule_selects_all_configured_nps_after_order_change() {
    let strategy = custom_strategy(GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "换位后的三张宝具".into(),
        slots: vec![
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: Some("slot-1".into()),
                slot_index: Some(0),
                servant_id: Some(10),
                is_support: false,
                grand_servant: false,
                kind: "np".into(),
                color: "any".into(),
            },
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: Some("slot-4".into()),
                slot_index: Some(3),
                servant_id: Some(40),
                is_support: false,
                grand_servant: false,
                kind: "np".into(),
                color: "any".into(),
            },
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: Some("slot-3".into()),
                slot_index: Some(2),
                servant_id: Some(30),
                is_support: false,
                grand_servant: false,
                kind: "np".into(),
                color: "any".into(),
            },
        ],
    });
    let picks = choose_advanced_auto_picks(
        &empty_advanced_scene(),
        &[
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(40), Some("a"), None),
            command_card(2, Some(30), Some("q"), None),
        ],
        &[np_slot(0, true), np_slot(1, true), np_slot(2, true)],
        &[Some(10), Some(40), Some(30)],
        &[false, false, false],
        &[grand_config(10, "buster", "damage")],
        &strategy,
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "NP1", "NP2"]);
}

#[test]
fn custom_grand_rule_prioritizes_main_then_deputy_for_grand_slots() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(30), Some("a"), None),
        command_card(1, Some(10), Some("b"), None),
        command_card(2, Some(20), Some("q"), None),
        command_card(3, Some(30), Some("b"), None),
        command_card(4, Some(20), Some("a"), None),
    ];
    let nps = vec![np_slot(0, false), np_slot(1, false), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "arts", "damage"),
    ];
    let strategy = custom_strategy(GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "冠位优先".into(),
        slots: vec![
            custom_grand_rule_slot("any", "any"),
            custom_grand_rule_slot("any", "any"),
            custom_grand_rule_slot("any", "any"),
        ],
    });

    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &strategy,
    );

    assert_eq!(pick_labels(&picks), vec!["C1", "C2", "C4"]);
}

#[test]
fn invalid_custom_grand_rule_falls_back_to_builtin_rules() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("q"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(10, "buster", "damage")];
    let strategy = custom_strategy(GrandCardRuleConfig {
        id: "invalid".into(),
        name: "无效".into(),
        slots: vec![
            custom_rule_slot(Some(20), "invalid", "buster"),
            custom_rule_slot(Some(10), "any", "quick"),
            custom_rule_slot(Some(10), "np", "any"),
        ],
    });

    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &strategy,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "NP0"]);
}
