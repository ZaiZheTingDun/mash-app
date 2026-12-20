use super::*;

// --- Action::CommandSpell + BattleScene serde --------------------------

#[test]
fn action_command_spell_serializes_with_camel_case_tag() {
    // The frontend identifies the variant by `type:"commandSpell"`;
    // pin that wire shape so a refactor that drops the
    // `#[serde(rename = "commandSpell")]` attribute breaks loudly.
    let action = Action::CommandSpell {
        id: "cs_1".into(),
        spell: Some("np_release".into()),
        target: Some("servant_2".into()),
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };
    let json = serde_json::to_value(&action).unwrap();
    assert_eq!(json["type"], serde_json::json!("commandSpell"));
    assert_eq!(json["spell"], serde_json::json!("np_release"));
    assert_eq!(json["target"], serde_json::json!("servant_2"));
}

#[test]
fn action_command_spell_target_defaults_to_none_when_missing() {
    // Mirror the equipment-action behaviour: an action stored
    // without a target field still loads (target left null).
    let json = serde_json::json!({
        "type": "commandSpell",
        "id": "cs_1",
        "spell": "restore",
    });
    let action: Action = serde_json::from_value(json).unwrap();
    match action {
        Action::CommandSpell {
            id, spell, target, ..
        } => {
            assert_eq!(id, "cs_1");
            assert_eq!(spell.as_deref(), Some("restore"));
            assert!(target.is_none());
        }
        _ => panic!("expected Action::CommandSpell"),
    }
}

#[test]
fn action_equipment_order_change_round_trips() {
    let json = serde_json::json!({
        "type": "equipment",
        "id": "eq_1",
        "skill": "skill_3",
        "target": null,
        "orderChange": {
            "front": "servant_1",
            "back": "servant_4"
        }
    });
    let action: Action = serde_json::from_value(json).unwrap();
    match action {
        Action::Equipment {
            skill,
            target,
            order_change,
            ..
        } => {
            assert_eq!(skill.as_deref(), Some("skill_3"));
            assert!(target.is_none());
            let order_change = order_change.unwrap();
            assert_eq!(order_change.front.as_deref(), Some("servant_1"));
            assert_eq!(order_change.back.as_deref(), Some("servant_4"));
        }
        _ => panic!("expected Action::Equipment"),
    }
}

#[test]
fn action_enemy_target_round_trips() {
    let json = serde_json::json!({
        "type": "enemyTarget",
        "id": "enemy_target_1",
        "target": "enemy_3"
    });
    let action: Action = serde_json::from_value(json).unwrap();
    match action {
        Action::EnemyTarget { target, .. } => assert_eq!(target.as_deref(), Some("enemy_3")),
        _ => panic!("expected Action::EnemyTarget"),
    }
}

#[test]
fn battle_scene_legacy_json_merges_old_action_buckets_in_fixed_order() {
    // Pre-ordered-action configs stored three separate preparation
    // buckets. Normalization preserves their historical execution
    // order so old projects keep behaving the same after loading.
    let json = serde_json::json!({
        "id": "scene_1",
        "servantActions": [{
            "type": "servant",
            "id": "sa_1",
            "servant": "servant_1",
            "skill": "skill_1",
            "target": null
        }],
        "equipmentActions": [{
            "type": "equipment",
            "id": "eq_1",
            "skill": "skill_2",
            "target": null
        }],
        "commandSpellActions": [{
            "type": "commandSpell",
            "id": "cs_1",
            "spell": "restore",
            "target": "servant_2"
        }],
        "attackPriority": [],
    });
    let scene: BattleScene = serde_json::from_value::<BattleScene>(json)
        .unwrap()
        .normalize_turns();
    assert_eq!(scene.id, "scene_1");
    assert_eq!(scene.turns.len(), 1);
    let turn = &scene.turns[0];
    assert_eq!(turn.preparation_actions.len(), 3);
    assert!(matches!(
        turn.preparation_actions[0],
        Action::Servant { .. }
    ));
    assert!(matches!(
        turn.preparation_actions[1],
        Action::Equipment { .. }
    ));
    assert!(matches!(
        turn.preparation_actions[2],
        Action::CommandSpell { .. }
    ));
    assert!(scene.servant_actions.is_empty());
    assert!(scene.equipment_actions.is_empty());
    assert!(scene.command_spell_actions.is_empty());
}

#[test]
fn battle_scene_round_trips_preparation_actions_under_camel_case_key() {
    let scene = BattleScene {
        id: "scene_1".into(),
        turns: vec![BattleTurn {
            id: "turn_1".into(),
            preparation_actions: vec![Action::CommandSpell {
                id: "cs_1".into(),
                spell: Some("np_release".into()),
                target: Some("servant_1".into()),
                target_member_id: None,
                target_servant_id: None,
                target_is_support: false,
            }],
            servant_actions: vec![],
            equipment_actions: vec![],
            command_spell_actions: vec![],
            enemy_target: None,
            attack_priority: vec![],
            attack_mode: AttackMode::Normal,
            critical_strategy: CriticalAttackStrategy::default(),
            advanced_card_strategy: AdvancedCardStrategy::default(),
        }],
        preparation_actions: vec![],
        servant_actions: vec![],
        equipment_actions: vec![],
        command_spell_actions: vec![],
        enemy_target: None,
        attack_priority: vec![],
    };
    let json = serde_json::to_value(&scene).unwrap();
    assert!(json["turns"][0]["preparationActions"].is_array());
    assert!(json["preparationActions"].is_null());
    assert!(json["commandSpellActions"].is_null());
    assert_eq!(
        json["turns"][0]["preparationActions"][0]["type"],
        serde_json::json!("commandSpell")
    );

    // Deserialize back — symmetry guards against accidentally
    // exposing a field under one name and reading it under another.
    let parsed: BattleScene = serde_json::from_value::<BattleScene>(json)
        .unwrap()
        .normalize_turns();
    assert_eq!(parsed.turns[0].preparation_actions.len(), 1);
    match &parsed.turns[0].preparation_actions[0] {
        Action::CommandSpell { spell, target, .. } => {
            assert_eq!(spell.as_deref(), Some("np_release"));
            assert_eq!(target.as_deref(), Some("servant_1"));
        }
        _ => panic!("expected Action::CommandSpell"),
    }
}

#[test]
fn legacy_battle_turn_defaults_to_normal_attack_mode_and_preserves_all_strategies() {
    let legacy: BattleTurn = serde_json::from_value(serde_json::json!({
        "id": "turn_legacy",
        "preparationActions": [],
        "attackPriority": [],
        "criticalStrategy": {
            "memberPriority": [],
            "chainPriority": ["quick", "mighty", "buster", "arts"]
        }
    }))
    .unwrap();
    assert_eq!(legacy.attack_mode, AttackMode::Normal);
    assert!(legacy.critical_strategy.member_priority.is_empty());
    assert_eq!(
        legacy.critical_strategy.chain_priority,
        vec![
            CriticalChainType::Quick,
            CriticalChainType::Mighty,
            CriticalChainType::Buster,
            CriticalChainType::Arts,
        ]
    );
    assert!(legacy.advanced_card_strategy.custom_rules.is_empty());

    let mut configured = legacy;
    configured.attack_mode = AttackMode::Critical;
    configured.critical_strategy.member_priority = vec![AttackMemberPriorityItem {
        member_id: Some("slot-support".into()),
        slot_index: 2,
        servant_id: Some(10),
        is_support: true,
    }];
    configured.advanced_card_strategy.custom_rules = vec![GrandCardRuleConfig {
        id: "rule_1".into(),
        name: "保留规则".into(),
        slots: vec![],
    }];

    let value = serde_json::to_value(configured).unwrap();
    assert_eq!(value["attackMode"], "critical");
    assert_eq!(
        value["criticalStrategy"]["memberPriority"][0]["memberId"],
        "slot-support"
    );
    assert_eq!(value["criticalStrategy"]["chainPriority"][0], "quick");
    assert_eq!(
        value["advancedCardStrategy"]["customRules"][0]["name"],
        "保留规则"
    );
}

#[test]
fn battle_scene_defaults_missing_enemy_target_to_none() {
    let json = serde_json::json!({
        "id": "scene_1",
        "preparationActions": [],
        "attackPriority": []
    });

    let scene: BattleScene = serde_json::from_value(json).unwrap();

    assert_eq!(scene.id, "scene_1");
    let scene = scene.normalize_turns();
    assert!(scene.turns[0].enemy_target.is_none());
}

#[test]
fn advanced_battle_scene_round_trips_rule_groups_and_actions() {
    let scene = AdvancedBattleScene {
        id: "advanced_scene_1".into(),
        enemy_target: Some("enemy_5".into()),
        main_output: Some(AdvancedMainOutput {
            member_id: None,
            servant: Some("servant_1".into()),
            servant_id: None,
            is_support: false,
            output_type: Some(AdvancedOutputType::Np),
            np_card: Some("arts".into()),
        }),
        grand_auto_order_change: Some(true),
        command_conditions: vec![AdvancedCommandCardCondition {
            slot: 0,
            servant: "servant_1".into(),
            suit: "buster".into(),
            min_crit_chance: Some(80),
            member_id: None,
            servant_id: None,
            is_support: false,
        }],
        control_actions: vec![Action::Servant {
            id: "sa_control".into(),
            servant: Some("servant_1".into()),
            servant_member_id: None,
            servant_id: None,
            servant_is_support: false,
            skill: Some("skill_1".into()),
            skill_form_id: None,
            skill_selection: None,
            target: None,
            target_member_id: None,
            target_servant_id: None,
            target_is_support: false,
        }],
        turns: vec![
            AdvancedBattleTurn {
                id: "turn_1".into(),
                attack_mode: Default::default(),
                attack_priority: Vec::new(),
                grand_card_strategy: None,
                actions: vec![Action::Equipment {
                    id: "eq_start".into(),
                    skill: Some("skill_2".into()),
                    target: None,
                    target_member_id: None,
                    target_servant_id: None,
                    target_is_support: false,
                    order_change: None,
                }],
            },
            AdvancedBattleTurn {
                id: "turn_2".into(),
                attack_mode: Default::default(),
                attack_priority: Vec::new(),
                grand_card_strategy: None,
                actions: Vec::new(),
            },
        ],
        startup_actions: Vec::new(),
        rules: vec![AdvancedRule {
            id: "rule_1".into(),
            np_condition_groups: vec![AdvancedNpConditionGroup {
                id: "np_group_1".into(),
                slots: vec![AdvancedNpSlotCondition {
                    servant: "servant_1".into(),
                    ready: true,
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            }],
            command_condition_groups: vec![AdvancedCommandConditionGroup {
                id: "cmd_group_1".into(),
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
            actions: vec![
                AdvancedAction::Servant {
                    id: "sa_1".into(),
                    servant: Some("servant_1".into()),
                    servant_member_id: None,
                    servant_id: None,
                    servant_is_support: false,
                    skill: Some("skill_1".into()),
                    skill_form_id: None,
                    skill_selection: None,
                    target: None,
                    target_member_id: None,
                    target_servant_id: None,
                    target_is_support: false,
                },
                AdvancedAction::Attack {
                    id: "atk_1".into(),
                    card: Some("servant_1_buster".into()),
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                },
            ],
        }],
    };

    let json = serde_json::to_value(&scene).unwrap();
    assert_eq!(json["enemyTarget"], serde_json::json!("enemy_5"));
    assert_eq!(
        json["rules"][0]["npConditionGroups"][0]["slots"][0]["ready"],
        true
    );
    assert_eq!(
        json["rules"][0]["commandConditionGroups"][0]["cards"][0]["minCritChance"],
        serde_json::json!(80)
    );
    assert_eq!(
        json["rules"][0]["actions"][1]["type"],
        serde_json::json!("attack")
    );
    assert_eq!(json["turns"][0]["actions"][0]["id"], "eq_start");

    let parsed: AdvancedBattleScene = serde_json::from_value(json).unwrap();
    assert_eq!(parsed.enemy_target.as_deref(), Some("enemy_5"));
    assert_eq!(parsed.grand_auto_order_change, Some(true));
    assert_eq!(parsed.rules.len(), 1);
    assert_eq!(parsed.rules[0].actions.len(), 2);
    assert_eq!(parsed.turns.len(), 2);
}

#[test]
fn advanced_battle_scene_defaults_missing_enemy_target_to_none() {
    let scene: AdvancedBattleScene = serde_json::from_value(serde_json::json!({
        "id": "advanced_scene_legacy",
        "mainOutput": null,
        "commandConditions": [],
        "controlActions": [],
        "startupActions": [],
        "rules": []
    }))
    .unwrap();

    assert!(scene.enemy_target.is_none());
    assert!(scene.turns.is_empty());
}
