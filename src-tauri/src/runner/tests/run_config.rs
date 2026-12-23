use super::*;

#[test]
fn run_config_defaults_support_ce_to_none_when_field_missing() {
    let cfg: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    assert!(cfg.support_craft_essence_id.is_none());
    assert!(cfg.support_craft_essence_ids.is_empty());
    assert_eq!(
        cfg.support_ce_threshold,
        crate::commands::settings::SUPPORT_CE_THRESHOLD_DEFAULT
    );
    assert_eq!(
        cfg.support_ce_full_gate_threshold,
        crate::commands::settings::SUPPORT_CE_FULL_GATE_THRESHOLD_DEFAULT
    );
    assert_eq!(
        cfg.support_mlb_icon_threshold,
        crate::commands::settings::SUPPORT_ICON_THRESHOLD_DEFAULT
    );
    assert_eq!(
        cfg.support_bond_icon_threshold,
        crate::commands::settings::SUPPORT_ICON_THRESHOLD_DEFAULT
    );
    assert!(!cfg.stop_on_bond_level_up);
    assert!(!cfg.stop_on_bond_max_level);
    assert!(!cfg.auto_capture_bond_level_up);
    assert_eq!(cfg.support_craft_essence_mlb_required, true);
    assert_eq!(cfg.support_grand_mode, false);
    assert_eq!(cfg.support_grand_craft_essence_ids, [None; 3]);
    assert!(cfg
        .support_grand_craft_essence_id_lists
        .iter()
        .all(Vec::is_empty));
    assert_eq!(cfg.support_grand_craft_essence_mlb_required, [true; 3]);
    assert_eq!(cfg.support_grand_bond_ce_mode, SupportGrandBondCeMode::Any);
    assert!(cfg.grand_servants.is_empty());
    assert_eq!(
        cfg.grand_card_strategy.chain_priority,
        default_grand_chain_priority()
    );
    assert!(cfg.grand_card_strategy.custom_rules.is_empty());
    // Other defaults travel through the same path; sanity-check
    // them so legacy `projects.json` rows keep deserializing.
    assert!(cfg.support_servant_id.is_none());
    assert!(cfg.support_servant_variant_key.is_none());
    assert!(cfg.enable_extra_class_filter);
    assert!(!cfg.support_full_list_ocr_fallback);
    assert!(cfg.support_slot_index.is_none());
    assert!(cfg.support_servant_level_min.is_none());
    assert!(cfg.support_noble_phantasm_level_min.is_none());
    assert!(cfg.support_star_map_score_min.is_none());
    assert!(cfg.support_grand_star_map_score_min.is_none());
    assert_eq!(cfg.support_skill_level_mins, [None; 3]);
    assert_eq!(cfg.support_append_skill_level_mins, [None; 5]);
    assert_eq!(cfg.repeat_mission, false);
    assert_eq!(cfg.max_mission_runs, None);
    assert!(cfg.ap_recovery_items.is_empty());
    assert_eq!(cfg.ap_recovery_limits, ApRecoveryLimits::default());
    assert!(!cfg.verify_skill_activation);
    assert_eq!(
        cfg.unknown_screen_timeout_count,
        crate::commands::settings::UNKNOWN_SCREEN_TIMEOUT_COUNT_DEFAULT
    );
    assert!(!cfg.auto_capture_battle_before_attack);
    assert!(!cfg.auto_capture_battle_result_loot);
    assert!(!cfg.auto_capture_skill_use_probe);
    assert!(!cfg.auto_capture_unrecognized_critical_chance);
    assert!(!cfg.prefer_higher_critical_chance);
}

#[test]
fn run_config_round_trips_support_craft_essence_id() {
    let mut payload = minimal_run_config_json();
    payload["supportCraftEssenceId"] = serde_json::json!(1485);
    payload["supportCraftEssenceIds"] = serde_json::json!([1485, 1001]);
    payload["supportSlotIndex"] = serde_json::json!(5);
    payload["supportGrandMode"] = serde_json::json!(true);
    payload["supportGrandCraftEssenceIds"] = serde_json::json!([1001, null, 1003]);
    payload["supportGrandCraftEssenceIdLists"] =
        serde_json::json!([[1001, 1002], [], [1003, 1004]]);
    payload["supportCraftEssenceMlbRequired"] = serde_json::json!(false);
    payload["supportCeFullGateThreshold"] = serde_json::json!(0.55);
    payload["supportMlbIconThreshold"] = serde_json::json!(0.76);
    payload["supportBondIconThreshold"] = serde_json::json!(0.78);
    payload["verifySkillActivation"] = serde_json::json!(true);
    payload["supportGrandCraftEssenceMlbRequired"] = serde_json::json!([true, false, true]);
    payload["supportGrandBondCeMode"] = serde_json::json!("bondNp");
    payload["grandServants"] = serde_json::json!([
        { "slotIndex": 0, "npCard": "buster", "priority": "damage" },
        { "slotIndex": 2, "npCard": "auto", "priority": "np" }
    ]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    assert_eq!(cfg.support_craft_essence_id, Some(1485));
    assert_eq!(cfg.support_craft_essence_ids, vec![1485, 1001]);
    assert_eq!(cfg.support_craft_essence_mlb_required, false);
    assert_eq!(cfg.support_ce_full_gate_threshold, 0.55);
    assert_eq!(cfg.support_mlb_icon_threshold, 0.76);
    assert_eq!(cfg.support_bond_icon_threshold, 0.78);
    assert!(cfg.verify_skill_activation);
    assert_eq!(cfg.support_slot_index, Some(5));
    assert_eq!(cfg.support_grand_mode, true);
    assert_eq!(
        cfg.support_grand_craft_essence_ids,
        [Some(1001), None, Some(1003)]
    );
    assert_eq!(
        cfg.support_grand_craft_essence_id_lists,
        [vec![1001, 1002], vec![], vec![1003, 1004]]
    );
    assert_eq!(
        cfg.support_grand_craft_essence_mlb_required,
        [true, false, true]
    );
    assert_eq!(
        cfg.support_grand_bond_ce_mode,
        SupportGrandBondCeMode::BondNp
    );
    assert_eq!(cfg.grand_servants.len(), 2);
    assert_eq!(cfg.grand_servants[0].slot_index, 0);
    assert_eq!(cfg.grand_servants[0].np_card, "buster");
    assert_eq!(cfg.grand_servants[1].priority, "np");

    // Re-serialize and confirm the field round-trips under the
    // camelCase rename rule applied to the whole struct.
    let json = serde_json::to_value(&cfg).unwrap();
    assert_eq!(json["supportCraftEssenceId"], serde_json::json!(1485));
    assert_eq!(
        json["supportCraftEssenceIds"],
        serde_json::json!([1485, 1001])
    );
    assert_eq!(json["supportSlotIndex"], serde_json::json!(5));
    assert_eq!(json["supportGrandMode"], serde_json::json!(true));
    assert_eq!(
        json["supportGrandCraftEssenceIds"],
        serde_json::json!([1001, null, 1003])
    );
    assert_eq!(
        json["supportGrandCraftEssenceIdLists"],
        serde_json::json!([[1001, 1002], [], [1003, 1004]])
    );
    assert_eq!(
        json["supportCraftEssenceMlbRequired"],
        serde_json::json!(false)
    );
    assert_eq!(
        json["supportGrandCraftEssenceMlbRequired"],
        serde_json::json!([true, false, true])
    );
    assert_eq!(json["supportGrandBondCeMode"], serde_json::json!("bondNp"));
    assert_eq!(
        json["grandServants"],
        serde_json::json!([
            { "memberId": null, "slotIndex": 0, "servantId": null, "isSupport": false, "npCard": "buster", "priority": "damage" },
            { "memberId": null, "slotIndex": 2, "servantId": null, "isSupport": false, "npCard": "auto", "priority": "np" }
        ])
    );
}

#[test]
fn run_config_round_trips_support_servant_id_and_repeat_flag() {
    let mut payload = minimal_run_config_json();
    payload["supportServantId"] = serde_json::json!(284);
    payload["supportServantVariantKey"] = serde_json::json!("284:2");
    payload["enableExtraClassFilter"] = serde_json::json!(false);
    payload["supportFullListOcrFallback"] = serde_json::json!(true);
    payload["supportNoblePhantasmLevelMin"] = serde_json::json!(2);
    payload["supportStarMapScoreMin"] = serde_json::json!(40);
    payload["supportGrandStarMapScoreMin"] = serde_json::json!(16);
    payload["supportSkillLevelMins"] = serde_json::json!([10, null, 9]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, 6]);
    payload["repeatMission"] = serde_json::json!(true);
    payload["maxMissionRuns"] = serde_json::json!(3);
    payload["apRecoveryItems"] = serde_json::json!(["gold", "bronze"]);
    payload["apRecoveryLimits"] = serde_json::json!({
        "gold": 2,
        "bronze": null
    });
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    assert_eq!(cfg.support_servant_id, Some(284));
    assert_eq!(cfg.support_servant_variant_key.as_deref(), Some("284:2"));
    assert!(!cfg.enable_extra_class_filter);
    assert!(cfg.support_full_list_ocr_fallback);
    assert_eq!(cfg.grand_class, GrandClass::Saber);
    assert_eq!(cfg.support_noble_phantasm_level_min, Some(2));
    assert_eq!(cfg.support_star_map_score_min, Some(40));
    assert_eq!(cfg.support_grand_star_map_score_min, Some(16));
    assert_eq!(cfg.support_skill_level_mins, [Some(10), None, Some(9)]);
    assert_eq!(
        cfg.support_append_skill_level_mins,
        [None, Some(10), None, None, Some(6)]
    );
    assert_eq!(cfg.repeat_mission, true);
    assert_eq!(cfg.max_mission_runs, Some(3));
    assert_eq!(
        cfg.ap_recovery_items,
        vec![ApRecoveryItem::Gold, ApRecoveryItem::Bronze]
    );
    assert_eq!(cfg.ap_recovery_limits.gold, Some(2));
    assert_eq!(cfg.ap_recovery_limits.bronze, None);
}

#[test]
fn run_config_round_trips_grand_class() {
    let mut payload = minimal_run_config_json();
    payload["grandClass"] = serde_json::json!("berserker");

    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(cfg.grand_class, GrandClass::Berserker);
    let serialized = serde_json::to_value(&cfg).unwrap();
    assert_eq!(serialized["grandClass"], serde_json::json!("berserker"));
}

#[test]
fn run_config_round_trips_rider_grand_class() {
    let mut payload = minimal_run_config_json();
    payload["grandClass"] = serde_json::json!("rider");

    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(cfg.grand_class, GrandClass::Rider);
    let serialized = serde_json::to_value(&cfg).unwrap();
    assert_eq!(serialized["grandClass"], serde_json::json!("rider"));
}

#[test]
fn run_config_round_trips_assassin_grand_class() {
    let mut payload = minimal_run_config_json();
    payload["grandClass"] = serde_json::json!("assassin");

    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(cfg.grand_class, GrandClass::Assassin);
    let serialized = serde_json::to_value(&cfg).unwrap();
    assert_eq!(serialized["grandClass"], serde_json::json!("assassin"));
}

#[test]
fn run_config_round_trips_archer_grand_class() {
    let mut payload = minimal_run_config_json();
    payload["grandClass"] = serde_json::json!("archer");

    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(cfg.grand_class, GrandClass::Archer);
    let serialized = serde_json::to_value(&cfg).unwrap();
    assert_eq!(serialized["grandClass"], serde_json::json!("archer"));
}

#[test]
fn run_config_round_trips_lancer_roles() {
    let mut payload = minimal_run_config_json();
    payload["grandClass"] = serde_json::json!("lancer");
    payload["grandServants"] = serde_json::json!([
        { "slotIndex": 0, "lancerRole": "single" },
        { "slotIndex": 1, "lancerRole": "aoe" }
    ]);

    let mut cfg: RunConfig = serde_json::from_value(payload).unwrap();
    assert_eq!(cfg.grand_class, GrandClass::Lancer);
    grand_strategy(cfg.grand_class).normalize_servants(&mut cfg.grand_servants);
    assert_eq!(cfg.grand_servants[0].role.as_deref(), Some("single"));
    assert_eq!(cfg.grand_servants[1].role.as_deref(), Some("aoe"));
    let serialized = serde_json::to_value(&cfg).unwrap();
    assert_eq!(serialized["grandServants"][0]["role"], "single");
    assert_eq!(serialized["grandServants"][1]["role"], "aoe");
    assert!(serialized["grandServants"][0].get("lancerRole").is_none());
}

#[test]
fn recovery_order_filters_unchecked_items_and_preserves_legacy_card_positions() {
    use ApRecoveryItem::{Bronze, Copper, Gold, Rainbow, Silver};
    let mut project: crate::Project = serde_json::from_value(serde_json::json!({
        "id": "p", "name": "旧队伍",
        "apRecoveryItems": ["rainbow", "copper", "bronze", "gold", "gold"]
    }))
    .unwrap();
    assert_eq!(
        RunConfig::from_project(&project).ap_recovery_items,
        [Gold, Bronze, Copper, Rainbow]
    );
    project.ap_recovery_order = vec![Silver, Rainbow, Copper, Gold, Bronze].into();
    assert_eq!(
        RunConfig::from_project(&project).ap_recovery_items,
        [Rainbow, Copper, Gold, Bronze]
    );
}

#[test]
fn project_run_uses_saved_lineup_repeat_ap_and_stop_settings() {
    let mut project =
        crate::commands::projects::new_project("周回".into(), false, Default::default());
    project.slots.swap(0, 2);
    project.slots[1].servant_id = Some(9);
    project.support_servant_id = Some(9);
    project.slots[0].craft_essence_ids = vec![14, 15];
    project.slots[0].craft_essence_mlb_required = false;
    project.repeat_mode = Some(crate::ProjectRepeatMode::Count);
    project.repeat_count = Some(12);
    project.ap_recovery_items = vec![ApRecoveryItem::Gold, ApRecoveryItem::Rainbow];
    project.ap_recovery_limits.gold = Some(3);
    project.ap_recovery_limits.rainbow = Some(0);
    project.recognition_settings = Some(crate::ProjectRecognitionSettings {
        stop_on_five_star_ce_drop: Some(true),
        five_star_ce_drop_target_count: Some(2),
        ..Default::default()
    });

    let run = RunConfig::from_project(&project);
    assert_eq!(run.support_slot_index, Some(0));
    assert_eq!(run.support_servant_id, Some(9));
    assert_eq!(
        run.support_member_id.as_deref(),
        Some(project.slots[0].id.as_str())
    );
    assert_eq!(run.support_craft_essence_ids, vec![14, 15]);
    assert!(!run.support_craft_essence_mlb_required);
    assert_eq!(run.servant_selections.len(), 1);
    assert_eq!(
        run.servant_selections[0].member_id.as_deref(),
        Some(project.slots[1].id.as_str())
    );
    assert!(!run.repeat_mission);
    assert_eq!(run.max_mission_runs, Some(12));
    assert_eq!(run.ap_recovery_items, project.ap_recovery_items);
    assert_eq!(run.ap_recovery_limits.gold, Some(3));
    assert_eq!(run.ap_recovery_limits.rainbow, None);
    assert!(run.stop_on_five_star_ce_drop);
    assert_eq!(run.five_star_ce_drop_target_count, 2);
}

#[test]
fn project_run_respects_repeat_modes_and_legacy_repeat_flag() {
    use crate::ProjectRepeatMode::{Count, Infinite, Single};

    let mut project =
        crate::commands::projects::new_project("编队".into(), false, Default::default());
    for (mode, count, legacy_repeat, expected_repeat) in [
        (Some(Single), Some(12), true, false),
        (Some(Infinite), Some(12), false, true),
        (Some(Count), Some(0), true, false),
        (None, None, true, true),
        (None, None, false, false),
    ] {
        project.repeat_mode = mode;
        project.repeat_count = count;
        project.repeat_mission = legacy_repeat;
        let normalized = crate::commands::projects::normalize_project(project.clone());
        let run = RunConfig::from_project(&normalized);
        assert_eq!(run.repeat_mission, expected_repeat);
        assert_eq!(run.max_mission_runs, None);
    }
}
