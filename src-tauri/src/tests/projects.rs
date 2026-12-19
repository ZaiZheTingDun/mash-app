use super::*;
use crate::runner::{ApRecoveryItem, ApRecoveryLimits};

// --- default_project_slots -----------------------------------------

#[test]
fn default_project_slots_yields_six_slots_with_support_at_index_two() {
    let slots = default_project_slots();
    assert_eq!(slots.len(), 6);
    for (i, slot) in slots.iter().enumerate() {
        assert_eq!(slot.id, format!("slot-{i}"));
        assert!(slot.servant_id.is_none());
        assert!(slot.craft_essence_id.is_none());
        assert!(slot.craft_essence_ids.is_empty());
        assert!(!slot.craft_essence_multi_select);
    }
    // Slot 2 is the support pin; everything else is a party slot.
    assert_eq!(slots[2].kind, "support");
    for i in [0, 1, 3, 4, 5] {
        assert_eq!(slots[i].kind, "servant");
    }
}

#[test]
fn clear_project_slot_servant_only_clears_slot_owned_settings() {
    let mut project = test_project("project-1", "删除", false);
    project.slots[0].servant_id = Some(100);
    project.slots[0].servant_variant_key = Some("100:1".into());
    project.slots[0].craft_essence_id = Some(200);
    project.slots[0].craft_essence_ids = vec![200, 201];
    project.slots[0].craft_essence_multi_select = true;
    project.grand_servants.push(GrandServantConfig {
        member_id: Some("slot-0".into()),
        slot_index: 0,
        servant_id: Some(100),
        is_support: false,
        np_card: "auto".into(),
        priority: "damage".into(),
        role: Some("main".into()),
        lancer_role: None,
    });

    clear_project_slot_servant(&mut project, "slot-0").unwrap();

    assert!(project.slots[0].servant_id.is_none());
    assert!(project.slots[0].servant_variant_key.is_none());
    assert!(project.slots[0].craft_essence_id.is_none());
    assert!(project.slots[0].craft_essence_ids.is_empty());
    assert!(!project.slots[0].craft_essence_multi_select);
    assert_eq!(project.grand_servants.len(), 1);
}

#[test]
fn normalize_project_migrates_grand_rule_servant_id_to_first_matching_slot() {
    let mut project = test_project("project-1", "重复从者", true);
    project.support_servant_id = Some(10);
    project.slots[0].servant_id = Some(10);
    project.grand_card_strategy.custom_rules = vec![GrandCardRuleConfig {
        id: "rule-1".into(),
        name: "旧规则".into(),
        slots: vec![
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: None,
                slot_index: None,
                servant_id: Some(10),
                is_support: false,
                grand_servant: false,
                kind: "np".into(),
                color: "any".into(),
            },
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: None,
                slot_index: None,
                servant_id: Some(10),
                is_support: false,
                grand_servant: false,
                kind: "command".into(),
                color: "buster".into(),
            },
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: None,
                slot_index: None,
                servant_id: None,
                is_support: false,
                grand_servant: true,
                kind: "any".into(),
                color: "any".into(),
            },
        ],
    }];

    let normalized = normalize_project(project);
    let slots = &normalized.grand_card_strategy.custom_rules[0].slots;

    assert_eq!(slots[0].slot_index, Some(0));
    assert_eq!(slots[1].slot_index, Some(0));
    assert_eq!(slots[2].slot_index, None);
}

// --- ProjectSlot serde --------------------------------------------

#[test]
fn project_slot_legacy_json_without_ce_field_deserializes_with_none() {
    // Mirrors a row from a pre-CE-picker `projects.json`. The
    // `#[serde(default)]` on `craft_essence_id` is what keeps these
    // legacy rows loading; this test guards against accidentally
    // dropping that attribute.
    let json = serde_json::json!({
        "id": "slot-0",
        "type": "servant",
        "servantId": 284,
    });
    let slot: ProjectSlot = serde_json::from_value(json).unwrap();
    assert_eq!(slot.id, "slot-0");
    assert_eq!(slot.kind, "servant");
    assert_eq!(slot.servant_id, Some(284));
    assert!(slot.craft_essence_id.is_none());
    assert!(slot.craft_essence_ids.is_empty());
    assert!(!slot.craft_essence_multi_select);
    assert_eq!(slot.craft_essence_mlb_required, true);
}

#[test]
fn project_slot_round_trips_craft_essence_id() {
    let json = serde_json::json!({
        "id": "slot-2",
        "type": "support",
        "servantId": 284,
        "craftEssenceId": 1485,
    });
    let slot: ProjectSlot = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(slot.craft_essence_id, Some(1485));
    assert!(slot.craft_essence_ids.is_empty());
    assert!(!slot.craft_essence_multi_select);
    assert_eq!(slot.craft_essence_mlb_required, true);

    // Camel-case rename round-trips on serialize too.
    let serialized = serde_json::to_value(&slot).unwrap();
    assert_eq!(serialized["craftEssenceId"], serde_json::json!(1485));
    assert_eq!(
        serialized["craftEssenceMlbRequired"],
        serde_json::json!(true)
    );
    assert_eq!(serialized["servantId"], serde_json::json!(284));
    assert_eq!(serialized["type"], serde_json::json!("support"));
}

#[test]
fn project_slot_round_trips_multiple_craft_essence_ids() {
    let json = serde_json::json!({
        "id": "slot-2",
        "type": "support",
        "craftEssenceId": 1485,
        "craftEssenceIds": [1485, 1001, 1003],
        "craftEssenceMultiSelect": true,
    });
    let slot: ProjectSlot = serde_json::from_value(json).unwrap();
    assert_eq!(slot.craft_essence_ids, vec![1485, 1001, 1003]);
    assert!(slot.craft_essence_multi_select);

    let serialized = serde_json::to_value(&slot).unwrap();
    assert_eq!(
        serialized["craftEssenceIds"],
        serde_json::json!([1485, 1001, 1003])
    );
    assert_eq!(serialized["craftEssenceMultiSelect"], true);
}

#[test]
fn normalize_project_deduplicates_and_caps_support_craft_essences() {
    let mut project = test_project("project-ce", "多选礼装", false);
    let support = &mut project.slots[2];
    support.craft_essence_id = Some(99);
    support.craft_essence_ids = vec![1, 2, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11];
    support.craft_essence_multi_select = true;

    let normalized = normalize_project(project);
    let support = &normalized.slots[2];
    assert_eq!(
        support.craft_essence_ids,
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    );
    assert_eq!(support.craft_essence_id, Some(1));
    assert!(support.craft_essence_multi_select);
}

#[test]
fn normalize_project_caps_grand_outer_ce_lists_and_keeps_middle_single() {
    let mut project = test_project("project-grand-ce", "冠位多选礼装", true);
    project.support_grand_craft_essence_ids = [Some(99), Some(88), Some(77)];
    project.support_grand_craft_essence_id_lists = [
        vec![1, 2, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        vec![20, 21],
        vec![30, 31],
    ];

    let normalized = normalize_project(project);
    assert_eq!(
        normalized.support_grand_craft_essence_id_lists[0],
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    );
    assert_eq!(normalized.support_grand_craft_essence_id_lists[1], vec![20]);
    assert_eq!(
        normalized.support_grand_craft_essence_id_lists[2],
        vec![30, 31, 77]
    );
    assert_eq!(
        normalized.support_grand_craft_essence_ids,
        [Some(1), Some(20), Some(30)]
    );
}

#[test]
fn project_slot_servant_id_also_defaults_when_missing() {
    // Sanity-check the sibling `#[serde(default)]` on `servant_id`
    // so a slot row with neither id field still parses (legacy
    // empty slots).
    let json = serde_json::json!({
        "id": "slot-0",
        "type": "servant",
    });
    let slot: ProjectSlot = serde_json::from_value(json).unwrap();
    assert!(slot.servant_id.is_none());
    assert!(slot.craft_essence_id.is_none());
    assert!(slot.craft_essence_ids.is_empty());
    assert!(!slot.craft_essence_multi_select);
    assert_eq!(slot.craft_essence_mlb_required, true);
}

// --- Project (top-level legacy JSON) -------------------------------

#[test]
fn project_legacy_json_without_slots_falls_back_to_defaults() {
    // The `#[serde(default = "default_project_slots")]` attribute is
    // what makes pre-team-builder `projects.json` rows continue to
    // load; this test pins that contract.
    let json = serde_json::json!({
        "id": "abc",
        "name": "Legacy",
    });
    let project: Project = serde_json::from_value(json).unwrap();
    assert_eq!(project.slots.len(), 6);
    assert_eq!(project.advanced_mode, false);
    assert!(project.support_servant_id.is_none());
    assert_eq!(project.support_grand_mode, false);
    assert_eq!(project.support_grand_craft_essence_ids, [None; 3]);
    assert!(project
        .support_grand_craft_essence_id_lists
        .iter()
        .all(Vec::is_empty));
    assert_eq!(project.support_grand_craft_essence_mlb_required, [true; 3]);
    assert_eq!(
        project.support_grand_bond_ce_mode,
        SupportGrandBondCeMode::Any
    );
    assert_eq!(project.grand_class, GrandClass::Saber);
    assert!(project.grand_servants.is_empty());
    assert_eq!(
        project.grand_card_strategy.chain_priority,
        default_grand_chain_priority()
    );
    assert!(project.support_servant_level_min.is_none());
    assert!(project.support_noble_phantasm_level_min.is_none());
    assert!(project.support_star_map_score_min.is_none());
    assert!(project.support_grand_star_map_score_min.is_none());
    assert_eq!(project.support_skill_level_mins, [None; 3]);
    assert_eq!(project.support_append_skill_level_mins, [None; 5]);
    assert!(project.recognition_settings.is_none());
    assert!(!project.prefer_higher_critical_chance);
    assert_eq!(project.repeat_mission, false);
    assert!(project.repeat_mode.is_none());
    assert!(project.repeat_count.is_none());
    assert!(project.ap_recovery_items.is_empty());
    assert_eq!(project.ap_recovery_limits, ApRecoveryLimits::default());
}

#[test]
fn project_ap_recovery_limits_round_trip_with_unlimited_items() {
    let mut project = test_project("project-ap-limits", "苹果上限", false);
    project.ap_recovery_items = vec![ApRecoveryItem::Gold, ApRecoveryItem::Silver];
    project.ap_recovery_limits = ApRecoveryLimits {
        gold: Some(5),
        silver: None,
        ..Default::default()
    };

    let json = serde_json::to_value(&project).unwrap();
    assert_eq!(json["apRecoveryLimits"]["gold"], serde_json::json!(5));
    assert_eq!(json["apRecoveryLimits"]["silver"], serde_json::Value::Null);

    let restored: Project = serde_json::from_value(json).unwrap();
    assert_eq!(restored.ap_recovery_limits.gold, Some(5));
    assert_eq!(restored.ap_recovery_limits.silver, None);
}

#[test]
fn project_higher_critical_chance_preference_round_trips_as_camel_case() {
    let mut project = test_project("project-crit-preference", "暴击率优先", false);
    project.prefer_higher_critical_chance = true;

    let serialized = serde_json::to_value(&project).unwrap();
    assert_eq!(serialized["preferHigherCriticalChance"], true);

    let deserialized: Project = serde_json::from_value(serialized).unwrap();
    assert!(deserialized.prefer_higher_critical_chance);
}

#[test]
fn new_advanced_project_enables_grand_support_by_default() {
    let regular = new_project("Regular".to_string(), false, GrandClass::Saber);
    let grand = new_project("Grand".to_string(), true, GrandClass::Berserker);

    assert!(!regular.support_grand_mode);
    assert!(grand.support_grand_mode);
}

#[test]
fn normalize_project_clamps_support_score_thresholds_to_game_maxima() {
    let mut project = test_project("project-score", "分值", true);
    project.support_star_map_score_min = Some(99);
    project.support_grand_star_map_score_min = Some(99);

    let normalized = normalize_project(project);

    assert_eq!(normalized.support_star_map_score_min, Some(62));
    assert_eq!(normalized.support_grand_star_map_score_min, Some(16));
}

#[test]
fn normalize_project_clamps_support_servant_level_to_one_through_120() {
    let mut project = test_project("project-servant-level", "从者等级", false);
    project.support_servant_level_min = Some(121);
    assert_eq!(
        normalize_project(project).support_servant_level_min,
        Some(120)
    );

    let mut project = test_project("project-servant-level-low", "从者等级下限", false);
    project.support_servant_level_min = Some(0);
    assert_eq!(
        normalize_project(project).support_servant_level_min,
        Some(1)
    );
}

#[test]
fn project_extra_class_filter_round_trips_disabled() {
    let mut project = test_project("project-1", "Extra filter", false);
    project.recognition_settings = Some(ProjectRecognitionSettings {
        enable_extra_class_filter: Some(false),
        ..ProjectRecognitionSettings::default()
    });

    let serialized = serde_json::to_value(&project).unwrap();
    assert_eq!(
        serialized["recognitionSettings"]["enableExtraClassFilter"],
        serde_json::json!(false)
    );

    let restored: Project = serde_json::from_value(serialized).unwrap();
    assert_eq!(
        restored
            .recognition_settings
            .unwrap()
            .enable_extra_class_filter,
        Some(false)
    );
}

#[test]
fn project_grand_class_round_trips_as_camel_case() {
    let json = serde_json::json!({
        "id": "abc",
        "name": "Grand",
        "grandClass": "berserker",
    });
    let project: Project = serde_json::from_value(json).unwrap();
    assert_eq!(project.grand_class, GrandClass::Berserker);

    let serialized = serde_json::to_value(&project).unwrap();
    assert_eq!(serialized["grandClass"], serde_json::json!("berserker"));
}

#[test]
fn archer_and_caster_projects_round_trip() {
    for (class, wire) in [
        (GrandClass::Archer, "archer"),
        (GrandClass::Caster, "caster"),
    ] {
        let project = new_project("Grand".into(), true, class);
        let serialized = serde_json::to_value(&project).unwrap();
        assert_eq!(serialized["grandClass"], wire);

        let restored: Project = serde_json::from_value(serialized).unwrap();
        assert!(restored.advanced_mode);
        assert_eq!(restored.grand_class, class);
    }
}

#[test]
fn lancer_project_roles_round_trip_and_normalize_single_before_aoe() {
    let mut project = new_project("Lancer".to_string(), true, GrandClass::Lancer);
    project.slots[0].servant_id = Some(10);
    project.slots[1].servant_id = Some(20);
    project.grand_servants = vec![
        GrandServantConfig {
            member_id: Some(project.slots[1].id.clone()),
            slot_index: 1,
            servant_id: Some(20),
            is_support: false,
            np_card: "arts".into(),
            priority: "damage".into(),
            role: None,
            lancer_role: Some(LancerGrandRole::Aoe),
        },
        GrandServantConfig {
            member_id: Some(project.slots[0].id.clone()),
            slot_index: 0,
            servant_id: Some(10),
            is_support: false,
            np_card: "buster".into(),
            priority: "damage".into(),
            role: None,
            lancer_role: Some(LancerGrandRole::Single),
        },
    ];

    let normalized = normalize_project(project);
    assert_eq!(normalized.grand_servants[0].role.as_deref(), Some("single"));
    assert_eq!(normalized.grand_servants[1].role.as_deref(), Some("aoe"));
    let json = serde_json::to_value(normalized).unwrap();
    assert_eq!(json["grandClass"], serde_json::json!("lancer"));
    assert_eq!(
        json["grandServants"][0]["role"],
        serde_json::json!("single")
    );
    assert_eq!(json["grandServants"][1]["role"], serde_json::json!("aoe"));
}

#[test]
fn normalize_project_migrates_legacy_repeat_flag_to_infinite_mode() {
    let project = normalize_project(Project {
        id: "abc".into(),
        name: "Legacy".into(),
        advanced_mode: false,
        support_servant_id: None,
        support_servant_variant_key: None,
        support_grand_mode: false,
        support_grand_craft_essence_ids: default_support_grand_craft_essence_ids(),
        support_grand_craft_essence_id_lists: default_support_grand_craft_essence_id_lists(),
        support_grand_craft_essence_mlb_required: default_support_grand_craft_essence_mlb_required(
        ),
        support_grand_bond_ce_mode: SupportGrandBondCeMode::Any,
        grand_class: GrandClass::Saber,
        grand_servants: Vec::new(),
        grand_card_strategy: GrandCardStrategy::default(),
        support_servant_level_min: None,
        support_noble_phantasm_level_min: None,
        support_star_map_score_min: None,
        support_grand_star_map_score_min: None,
        support_skill_level_mins: default_support_skill_level_mins(),
        support_append_skill_level_mins: default_support_append_skill_level_mins(),
        recognition_settings: None,
        disable_auto_skill_target_recognition: false,
        mystic_code_id: None,
        prefer_higher_critical_chance: false,
        slots: default_project_slots(),
        repeat_mission: true,
        repeat_mode: None,
        repeat_count: Some(9),
        ap_recovery_items: Vec::new(),
        ap_recovery_limits: Default::default(),
        auto_battle_takeover: false,
        auto_battle_profile_id: None,
    });

    assert_eq!(project.repeat_mission, true);
    assert!(matches!(
        project.repeat_mode,
        Some(ProjectRepeatMode::Infinite)
    ));
    assert_eq!(project.repeat_count, None);
}

#[test]
fn project_support_class_filter_modes_round_trip_and_default_legacy_projects() {
    let old_project: Project = serde_json::from_value(serde_json::json!({
        "id": "legacy", "name": "legacy", "recognitionSettings": { "stopOnFiveStarCeDrop": true }
    }))
    .unwrap();
    assert_eq!(
        old_project
            .recognition_settings
            .unwrap()
            .support_class_filter_mode
            .unwrap_or_default(),
        SupportClassFilterMode::CorrespondingClass
    );
    for wire in ["correspondingClass", "allClasses", "both"] {
        let project: Project = serde_json::from_value(serde_json::json!({
            "id": "test", "name": "test", "recognitionSettings": {
                "supportClassFilterMode": wire, "stopOnFiveStarCeDrop": true, "fiveStarCeDropTargetCount": 3,
            }
        })).unwrap();
        let normalized = normalize_project(project);
        let value = serde_json::to_value(&normalized).unwrap();
        assert_eq!(value["recognitionSettings"]["supportClassFilterMode"], wire);
        assert_eq!(value["recognitionSettings"]["fiveStarCeDropTargetCount"], 3);
    }
    assert!(serde_json::from_value::<ProjectRecognitionSettings>(
        serde_json::json!({ "supportClassFilterMode": "unknown" })
    )
    .is_err());
}
