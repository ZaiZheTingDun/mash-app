use super::*;

#[test]
fn advanced_rule_matches_np_and_command_groups_with_and_between_types() {
    let rule = AdvancedRule {
        id: "rule".into(),
        np_condition_groups: vec![
            crate::AdvancedNpConditionGroup {
                id: "np1".into(),
                slots: vec![crate::AdvancedNpSlotCondition {
                    servant: "servant_1".into(),
                    ready: false,
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            },
            crate::AdvancedNpConditionGroup {
                id: "np2".into(),
                slots: vec![crate::AdvancedNpSlotCondition {
                    servant: "servant_2".into(),
                    ready: true,
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            },
        ],
        command_condition_groups: vec![crate::AdvancedCommandConditionGroup {
            id: "cmd".into(),
            cards: vec![AdvancedCommandCardCondition {
                slot: 0,
                servant: "servant_1".into(),
                suit: "buster".into(),
                min_crit_chance: Some(80),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        }],
        actions: vec![],
    };
    let cards = vec![command_card(0, Some(11), Some("b"), Some(80))];
    let nps = vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)];
    let party_ids = [Some(11), Some(22), Some(33)];

    assert!(advanced_rule_matches(
        &rule,
        &cards,
        &nps,
        &party_ids,
        &[false, false, false],
    ));
}

#[test]
fn advanced_rule_rejects_when_command_group_misses_even_if_np_matches() {
    let rule = AdvancedRule {
        id: "rule".into(),
        np_condition_groups: vec![crate::AdvancedNpConditionGroup {
            id: "np".into(),
            slots: vec![crate::AdvancedNpSlotCondition {
                servant: "servant_1".into(),
                ready: true,
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        }],
        command_condition_groups: vec![crate::AdvancedCommandConditionGroup {
            id: "cmd".into(),
            cards: vec![AdvancedCommandCardCondition {
                slot: 0,
                servant: "servant_1".into(),
                suit: "arts".into(),
                min_crit_chance: Some(90),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        }],
        actions: vec![],
    };
    let cards = vec![command_card(0, Some(11), Some("a"), Some(80))];
    let nps = vec![np_slot(0, true)];
    let party_ids = [Some(11), None, None];

    assert!(!advanced_rule_matches(
        &rule,
        &cards,
        &nps,
        &party_ids,
        &[false, false, false],
    ));
}

#[test]
fn advanced_startup_conditions_match_only_configured_command_cards() {
    let scene = AdvancedBattleScene {
        id: "advanced_scene_1".into(),
        enemy_target: None,
        main_output: None,
        grand_auto_order_change: None,
        command_conditions: vec![
            AdvancedCommandCardCondition {
                slot: 0,
                servant: "servant_1".into(),
                suit: "buster".into(),
                min_crit_chance: None,
                member_id: None,
                servant_id: None,
                is_support: false,
            },
            AdvancedCommandCardCondition {
                slot: 1,
                servant: "any".into(),
                suit: "any".into(),
                min_crit_chance: None,
                member_id: None,
                servant_id: None,
                is_support: false,
            },
        ],
        control_actions: Vec::new(),
        turns: Vec::new(),
        startup_actions: Vec::new(),
        rules: Vec::new(),
    };
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(20), Some("a"), None),
    ];
    let party_ids = [Some(10), Some(20), Some(30)];

    assert!(advanced_startup_conditions_match(
        &scene,
        &cards,
        &party_ids,
        &[false, false, false],
    ));
}

#[test]
fn grand_startup_skips_precheck_without_conditions_or_backline_swap() {
    let scene = empty_advanced_scene();
    let front_main = grand_config_at(1, 10, "buster", "damage");

    assert!(grand_startup_can_run_before_attack(&scene, &[front_main]));
}

#[test]
fn grand_startup_keeps_attack_precheck_for_backline_auto_order_change() {
    let mut scene = empty_advanced_scene();
    scene.grand_auto_order_change = Some(true);
    let back_main = grand_config_at(4, 10, "buster", "damage");

    assert!(!grand_startup_can_run_before_attack(&scene, &[back_main]));
}

#[test]
fn advanced_scene_requires_crit_chance_only_for_min_crit_conditions() {
    let mut scene = empty_advanced_scene();
    assert!(!advanced_scene_requires_crit_chance(&scene));

    scene.command_conditions = vec![AdvancedCommandCardCondition {
        slot: 0,
        servant: "servant_1".into(),
        suit: "buster".into(),
        min_crit_chance: None,
        member_id: None,
        servant_id: None,
        is_support: false,
    }];
    assert!(!advanced_scene_requires_crit_chance(&scene));

    scene.rules = vec![AdvancedRule {
        id: "rule".into(),
        np_condition_groups: Vec::new(),
        command_condition_groups: vec![crate::AdvancedCommandConditionGroup {
            id: "cmd".into(),
            cards: vec![AdvancedCommandCardCondition {
                slot: 1,
                servant: "any".into(),
                suit: "any".into(),
                min_crit_chance: Some(50),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        }],
        actions: Vec::new(),
    }];
    assert!(advanced_scene_requires_crit_chance(&scene));
}

#[test]
fn grand_startup_keeps_attack_precheck_for_command_card_conditions() {
    let mut scene = empty_advanced_scene();
    scene.command_conditions = vec![AdvancedCommandCardCondition {
        slot: 0,
        servant: "servant_1".into(),
        member_id: None,
        servant_id: Some(10),
        is_support: false,
        suit: "buster".into(),
        min_crit_chance: None,
    }];
    let front_main = grand_config_at(1, 10, "buster", "damage");

    assert!(!grand_startup_can_run_before_attack(&scene, &[front_main]));
}

#[test]
fn advanced_startup_conditions_match_duplicate_servant_cards_in_any_slots() {
    let scene = AdvancedBattleScene {
        id: "advanced_scene_1".into(),
        enemy_target: None,
        main_output: None,
        grand_auto_order_change: None,
        command_conditions: vec![
            AdvancedCommandCardCondition {
                slot: 0,
                servant: "servant_1".into(),
                suit: "any".into(),
                min_crit_chance: None,
                member_id: None,
                servant_id: None,
                is_support: false,
            },
            AdvancedCommandCardCondition {
                slot: 1,
                servant: "servant_1".into(),
                suit: "any".into(),
                min_crit_chance: None,
                member_id: None,
                servant_id: None,
                is_support: false,
            },
        ],
        control_actions: Vec::new(),
        turns: Vec::new(),
        startup_actions: Vec::new(),
        rules: Vec::new(),
    };
    let cards = vec![
        command_card(0, Some(20), Some("a"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(30), Some("b"), None),
        command_card(3, Some(10), Some("q"), None),
        command_card(4, Some(20), Some("q"), None),
    ];
    let party_ids = [Some(10), Some(20), Some(30)];

    assert!(advanced_startup_conditions_match(
        &scene,
        &cards,
        &party_ids,
        &[false, false, false],
    ));
}

#[test]
fn ordinary_advanced_mode_uses_the_first_matching_rule_in_configured_order() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(20)),
        command_card(1, Some(20), Some("a"), Some(30)),
        command_card(2, Some(10), Some("q"), Some(40)),
        command_card(3, Some(20), Some("b"), Some(50)),
        command_card(4, Some(10), Some("a"), Some(60)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        None,
    ];
    let slot =
        |member_id: &str, slot_index: u32, servant_id: u32, color: &str| GrandCardRuleSlotConfig {
            command_code_id: None,
            member_id: Some(member_id.into()),
            slot_index: Some(slot_index),
            servant_id: Some(servant_id),
            is_support: false,
            grand_servant: false,
            kind: "command".into(),
            color: color.into(),
        };
    let strategy = AdvancedCardStrategy {
        custom_rules: vec![
            GrandCardRuleConfig {
                id: "miss".into(),
                name: "不会命中".into(),
                slots: vec![
                    slot("one", 0, 10, "buster"),
                    slot("one", 0, 10, "buster"),
                    slot("one", 0, 10, "buster"),
                ],
            },
            GrandCardRuleConfig {
                id: "match".into(),
                name: "交错规则".into(),
                slots: vec![
                    slot("two", 1, 20, "arts"),
                    slot("one", 0, 10, "quick"),
                    slot("two", 1, 20, "buster"),
                ],
            },
        ],
    };

    let (picks, matched) = choose_ordinary_advanced_picks(&cards, &[], &members, &strategy);

    assert_eq!(pick_labels(&picks), vec!["C1", "C2", "C3"]);
    assert_eq!(matched.as_deref(), Some("交错规则"));
}

#[test]
fn ordinary_advanced_rule_prefers_higher_crit_between_equivalent_cards() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(20)),
        command_card(1, Some(20), Some("a"), Some(40)),
        command_card(2, Some(30), Some("q"), Some(100)),
        command_card(3, Some(10), Some("b"), Some(80)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];
    let slot =
        |member_id: &str, slot_index: u32, servant_id: u32, color: &str| GrandCardRuleSlotConfig {
            command_code_id: None,
            member_id: Some(member_id.into()),
            slot_index: Some(slot_index),
            servant_id: Some(servant_id),
            is_support: false,
            grand_servant: false,
            kind: "command".into(),
            color: color.into(),
        };
    let strategy = AdvancedCardStrategy {
        custom_rules: vec![GrandCardRuleConfig {
            id: "same-card".into(),
            name: "同色卡".into(),
            slots: vec![
                slot("one", 0, 10, "buster"),
                slot("two", 1, 20, "arts"),
                slot("one", 0, 10, "buster"),
            ],
        }],
    };

    let (picks, matched) = choose_ordinary_advanced_picks_with_crit(
        &cards,
        &[],
        &members,
        &strategy,
        true,
        CommandCodeMode::Strict,
        &mut |_| {},
    );

    assert_eq!(pick_labels(&picks), vec!["C3", "C1", "C0"]);
    assert_eq!(matched.as_deref(), Some("同色卡"));
}

#[test]
fn ordinary_advanced_mode_falls_back_to_actionable_command_cards_from_left_to_right() {
    let cards = vec![
        command_card_with_state(0, Some(10), false, true, Some("b"), Some(100)),
        command_card(1, Some(20), Some("a"), Some(30)),
        command_card(2, Some(10), Some("q"), Some(40)),
        command_card(3, Some(20), Some("b"), Some(50)),
        command_card(4, Some(10), Some("a"), Some(60)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        None,
    ];

    let (picks, matched) =
        choose_ordinary_advanced_picks(&cards, &[], &members, &AdvancedCardStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C1", "C2", "C3"]);
    assert_eq!(matched, None);
}

#[test]
fn advanced_startup_conditions_match_respects_support_flag() {
    let scene = AdvancedBattleScene {
        id: "scene".into(),
        enemy_target: None,
        main_output: None,
        grand_auto_order_change: None,
        command_conditions: vec![AdvancedCommandCardCondition {
            slot: 0,
            servant: "servant_1".into(),
            member_id: None,
            servant_id: Some(309),
            is_support: true,
            suit: "arts".into(),
            min_crit_chance: None,
        }],
        control_actions: vec![],
        turns: Vec::new(),
        startup_actions: vec![],
        rules: vec![],
    };
    let support_cards = vec![command_card_with_support(
        0,
        Some(309),
        true,
        Some("a"),
        None,
    )];

    assert!(advanced_startup_conditions_match(
        &scene,
        &support_cards,
        &[Some(309), None, None],
        &[true, false, false],
    ));
    assert!(!advanced_startup_conditions_match(
        &scene,
        &support_cards,
        &[Some(309), None, None],
        &[false, false, false],
    ));
}

#[test]
fn advanced_auto_np_output_prefers_ready_np_and_arts_cards() {
    let scene = AdvancedBattleScene {
        id: "advanced_scene_1".into(),
        enemy_target: None,
        main_output: Some(crate::AdvancedMainOutput {
            member_id: None,
            servant: Some("servant_1".into()),
            servant_id: None,
            is_support: false,
            output_type: Some(AdvancedOutputType::Np),
            np_card: Some("arts".into()),
        }),
        grand_auto_order_change: None,
        command_conditions: Vec::new(),
        control_actions: Vec::new(),
        turns: Vec::new(),
        startup_actions: Vec::new(),
        rules: Vec::new(),
    };
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("a"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("b"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &[],
        &GrandCardStrategy::default(),
    );

    assert!(picks
        .iter()
        .any(|pick| matches!(pick, Pick::Np { slot: 0, .. })));
    assert!(picks
        .iter()
        .any(|pick| matches!(pick, Pick::Card { slot: 1, .. })));
    assert!(picks
        .iter()
        .any(|pick| matches!(pick, Pick::Card { slot: 2, .. })));
}
