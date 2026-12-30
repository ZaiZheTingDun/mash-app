use super::*;
use serde_json::json;

mod chaldea_import;

fn fixture() -> ConfigExportEntry {
    decode_entry(include_str!("../../../formation_share/fixtures/v1.txt")).unwrap()
}

#[test]
fn shared_formation_excludes_recovery_preferences() {
    use crate::runner::ApRecoveryItem::Rainbow;
    let mut entry = fixture();
    entry.project.ap_recovery_order = vec![Rainbow].into();
    entry.project.ap_recovery_items = vec![Rainbow];
    entry.project.ap_recovery_limits.rainbow = Some(2);
    let restored = decode_entry(&code_from_entry(&entry).unwrap())
        .unwrap()
        .project;
    assert_eq!(restored.ap_recovery_order, Default::default());
    assert!(restored.ap_recovery_items.is_empty());
    assert_eq!(restored.ap_recovery_limits, Default::default());
}

#[test]
fn fixed_v1_fixture_deserializes_into_current_models_and_reexports() {
    let entry = fixture();
    let code = code_from_entry(&entry).unwrap();
    let restored = decode_entry(&code).unwrap();
    assert_eq!(restored.project.name, entry.project.name);
    assert_eq!(
        serde_json::to_value(restored.battle_scenes).unwrap(),
        serde_json::to_value(entry.battle_scenes).unwrap()
    );
    assert_eq!(restored.project.slots.len(), 6);
    assert_eq!(restored.project.slots[2].kind, "support");
    assert_eq!(restored.project.support_servant_id, Some(309));
    for slot in &restored.project.slots {
        assert!(!slot.owned_grand_mode);
        assert_eq!(slot.empty_grand_mode, EmptyGrandMode::Normal);
        assert_eq!(slot.owned_grand_bond_craft_essence_id, None);
        assert_eq!(slot.owned_grand_craft_essence_id, None);
    }
    assert!(matches!(
        restored.project.repeat_mode,
        Some(ProjectRepeatMode::Single)
    ));
    assert!(!restored.project.repeat_mission);
    assert!(restored.project.ap_recovery_items.is_empty());
}

#[test]
fn share_preserves_mash_skill_two_forms_in_normal_and_grand_actions() {
    let mut entry = fixture();
    entry.project.slots[0].servant_id = Some(1);
    entry.project.slots[0].servant_variant_key = Some("1:3".into());
    entry.project.disable_auto_skill_target_recognition = true;
    let skill = |form_id: u32| {
        json!({
            "id":format!("skill-{form_id}"), "type":"servant", "servant":"servant_1",
            "servantMemberId":entry.project.slots[0].id, "servantId":1,
            "skill":"skill_2", "skillFormId":form_id, "target":null
        })
    };
    entry.battle_scenes = serde_json::from_value(json!([{
        "id":"normal","turns":[{"id":"turn-1","preparationActions":[skill(2550)]}]
    }]))
    .unwrap();
    entry.advanced_battle_scenes = serde_json::from_value(json!([{
        "id":"grand","turns":[{"id":"turn-2","actions":[skill(2477450)]}]
    }]))
    .unwrap();

    let restored = decode_entry(&code_from_entry(&entry).unwrap()).unwrap();
    let normal = &restored.battle_scenes[0].turns[0].preparation_actions[0];
    let grand = &restored.advanced_battle_scenes[0].turns[0].actions[0];
    assert_eq!(json!(normal)["skillFormId"], 2550);
    assert_eq!(json!(grand)["skillFormId"], 2477450);
}

#[test]
fn empty_grand_modes_survive_sharing_import_and_reload() {
    use EmptyGrandMode::{Auto, Grand, Normal};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("projects.json");
    let mut project = new_project("分享空槽".into(), false, GrandClass::Saber);
    project.slots[0].servant_id = Some(2);
    project.slots[1].empty_grand_mode = Grand;
    project.slots[3].empty_grand_mode = Auto;
    write_projects_to_path(&path, &[project.clone()]).unwrap();
    let code = code_from_entry(&snapshot_from_root(root, &project.id).unwrap()).unwrap();
    let mut pending = HashMap::from([(
        "token".into(),
        PendingPreview {
            expires_at: Instant::now() + PREVIEW_LIFETIME,
            source: PreviewSource::Native(decode_entry(&code).unwrap()),
        },
    )]);
    let imported = import_preview_from_root(
        root,
        &mut pending,
        "token",
        "导入空槽".into(),
        None,
        None,
        None,
    )
    .unwrap();
    let saved = snapshot_from_root(root, &imported.id).unwrap();
    assert_eq!(saved.project.slots[0].servant_id, Some(2));
    assert_eq!(saved.project.slots[2].kind, "support");
    for (i, mode) in [Normal, Grand, Normal, Auto, Normal, Normal]
        .into_iter()
        .enumerate()
    {
        let slot = &saved.project.slots[i];
        assert_eq!(slot.empty_grand_mode, mode);
        assert!(!slot.owned_grand_mode);
        if mode == Normal {
            assert!(json!(slot).get("emptyGrandMode").is_none());
        } else {
            assert!(slot.servant_id.is_none());
        }
    }
}

#[test]
fn share_code_import_preserves_owned_grand_settings_from_the_saved_project() {
    for (enabled, bond_ce, grand_ce) in [
        (true, Some(20), Some(2223)),
        (false, Some(20), Some(2223)),
        (true, None, None),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut entry = fixture();
        let slot = &mut entry.project.slots[0];
        slot.craft_essence_id = Some(10);
        slot.owned_grand_mode = enabled;
        slot.owned_grand_bond_craft_essence_id = bond_ce;
        slot.owned_grand_craft_essence_id = grand_ce;
        let projects_path = root.join("projects.json");
        write_projects_to_path(&projects_path, &[entry.project.clone()]).unwrap();

        let snapshot = snapshot_from_root(root, &entry.project.id).unwrap();
        let code = code_from_entry(&snapshot).unwrap();
        let mut pending = HashMap::from([(
            "token".into(),
            PendingPreview {
                expires_at: Instant::now() + PREVIEW_LIFETIME,
                source: PreviewSource::Native(decode_entry(&code).unwrap()),
            },
        )]);
        let imported = import_preview_from_root(
            root,
            &mut pending,
            "token",
            "导入冠位队伍".into(),
            None,
            None,
            None,
        )
        .unwrap();
        let saved = read_projects_from_path(&projects_path).unwrap();
        let project = saved
            .iter()
            .find(|project| project.id == imported.id)
            .unwrap();
        let slot = &project.slots[0];
        assert_eq!(slot.craft_essence_id, Some(10));
        assert_eq!(slot.owned_grand_mode, enabled);
        assert_eq!(slot.owned_grand_bond_craft_essence_id, bond_ce);
        assert_eq!(slot.owned_grand_craft_essence_id, grand_ce);
    }
}

#[test]
fn grand_share_preserves_both_modes_and_same_servant_owners() {
    let mut entry = fixture();
    entry.project.advanced_mode = true;
    let slots = &entry.project.slots;
    entry.advanced_battle_scenes = serde_json::from_value(json!([{
        "id":"grand","turns":[{
            "id":"normal","attackMode":"normal","attackPriority":[
                {"id":"fixed","card":"servant_3_arts","memberId":slots[2].id,
                 "isSupport":true,"servantId":309,"commandCodeId":8400120}
            ],
            "grandCardStrategy":{"customRules":[{"id":"r","name":"Chaldea 出卡","slots":[
                {"memberId":slots[0].id,"servantId":309,"isSupport":false,"kind":"np"}
            ]}]}
        },{
            "id":"grand","attackPriority":[{"id":"hidden","card":"servant_1_np","memberId":slots[0].id,
                                            "servantId":309,"isSupport":false}]
        }]
    }])).unwrap();
    let restored = decode_entry(&code_from_entry(&entry).unwrap()).unwrap();
    let turns = &restored.advanced_battle_scenes[0].turns;
    let slots = &restored.project.slots;
    assert_eq!(turns[0].attack_mode, crate::GrandAttackMode::Normal);
    let card = &turns[0].attack_priority[0];
    assert_eq!(card.member_id.as_ref(), Some(&slots[2].id));
    assert_eq!(card.command_code_id, Some(8400120));
    assert!(card.is_support);
    let rule = &turns[0].grand_card_strategy.as_ref().unwrap().custom_rules[0];
    assert_eq!(rule.slots[0].member_id.as_ref(), Some(&slots[0].id));
    assert!(!rule.slots[0].is_support);
    assert_eq!(turns[1].attack_mode, crate::GrandAttackMode::Grand);
    assert!(turns[1].grand_card_strategy.is_none());
    assert_eq!(
        turns[1].attack_priority[0].member_id.as_ref(),
        Some(&slots[0].id)
    );

    let mut invalid = serde_json::to_value(entry).unwrap();
    invalid["advancedBattleScenes"][0]["turns"][0]["attackPriority"][0]["isSupport"] = json!(false);
    let error = decode_entry(&transport::encode(&invalid).unwrap()).unwrap_err();
    assert!(error.contains("冠位指令 / 第 1 面 / 第 1 回合 / 第 1 项出卡"));
}

#[test]
fn unknown_execution_fields_and_values_cannot_be_silently_dropped() {
    for (key, value) in [
        ("type", json!("futureAction")),
        ("skill", json!("skill_4")),
        ("grandClass", json!("saber")),
    ] {
        let mut entry = serde_json::to_value(fixture()).unwrap();
        entry["battleScenes"][0]["turns"][0]["preparationActions"][0][key] = value;
        let code = transport::encode(&entry).unwrap();
        assert!(decode_entry(&code).is_err(), "accepted unknown {key}");
    }
}

#[test]
fn support_identity_mismatch_is_rejected_even_with_valid_member_ids() {
    let mut entry = serde_json::to_value(fixture()).unwrap();
    entry["battleScenes"][0]["turns"][0]["preparationActions"][0]["servantIsSupport"] =
        json!(false);
    let error = decode_entry(&transport::encode(&entry).unwrap()).unwrap_err();
    assert!(error.contains("身份不一致"));
    assert!(error.contains("普通指令 / 第 1 面 / 第 1 回合 / 第 1 项技能指令"));
}

#[test]
fn replaced_servants_and_cleared_attacks_are_repaired_before_execution_and_sharing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut entry = fixture();
    let owned = entry.project.slots[1].id.clone();
    let support = entry.project.slots[2].id.clone();
    entry.project.slots[1].servant_id = Some(444);
    entry.project.support_servant_id = Some(444);
    write_projects_to_path(&root.join("projects.json"), &[entry.project.clone()]).unwrap();
    let scenes: Vec<BattleScene> = serde_json::from_value(json!([{
        "id":"scene", "turns":[{"id":"turn", "preparationActions":[{
            "id":"skill", "type":"servant", "servant":"servant_2",
            "servantMemberId":owned, "servantId":444, "servantIsSupport":false,
            "skill":"skill_1", "target":"servant_3", "targetMemberId":support,
            "targetServantId":444, "targetIsSupport":true
        }], "attackPriority":[
            {"id":"active", "card":"servant_2_np", "memberId":owned, "servantId":444},
            {"id":"cleared", "card":null, "memberId":owned, "servantId":444},
            {"id":"deleted-reference", "card":null, "memberId":"removed", "servantId":444, "isSupport":true}
        ]}]
    }])).unwrap();
    write_battle_scenes_to_root(root, &entry.project.id, &scenes).unwrap();

    // Change both the owned and support copies to the same servant, without
    // rewriting any scene on the frontend. Backend reads must resolve by member.
    entry.project.slots[1].servant_id = Some(458);
    entry.project.support_servant_id = Some(458);
    write_projects_to_path(&root.join("projects.json"), &[entry.project.clone()]).unwrap();
    // Reproduce old saved blank rows as well, bypassing the new save normalizer.
    write_json_atomic(
        &project_battle_scenes_path_in_root(root, &entry.project.id),
        &scenes,
        "测试指令",
    )
    .unwrap();
    let loaded = load_battle_scenes_from_root(root, &entry.project.id).unwrap();
    let turn = serde_json::to_value(&loaded[0].turns[0]).unwrap();
    assert_eq!(turn["preparationActions"][0]["servantId"], 458);
    assert_eq!(turn["preparationActions"][0]["servantIsSupport"], false);
    assert_eq!(turn["preparationActions"][0]["targetServantId"], 458);
    assert_eq!(turn["preparationActions"][0]["targetIsSupport"], true);
    assert_eq!(turn["attackPriority"][0]["servantId"], 458);
    for index in [1, 2] {
        assert!(turn["attackPriority"][index]["memberId"].is_null());
        assert!(turn["attackPriority"][index]["servantId"].is_null());
        assert_eq!(turn["attackPriority"][index]["isSupport"], false);
    }
    let snapshot = snapshot_from_root(root, &entry.project.id).unwrap();
    let restored = decode_entry(&code_from_entry(&snapshot).unwrap()).unwrap();
    assert_eq!(
        restored.battle_scenes[0].turns[0].attack_priority[0].servant_id,
        Some(458)
    );
    assert!(restored.battle_scenes[0].turns[0].attack_priority[1]
        .member_id
        .is_none());

    // A stale frontend save also cannot put the old metadata back on disk.
    write_battle_scenes_to_root(root, &entry.project.id, &scenes).unwrap();
    let saved: Value = read_json_or_default(
        &project_battle_scenes_path_in_root(root, &entry.project.id),
        "测试指令",
    )
    .unwrap();
    assert_eq!(saved[0]["turns"][0]["attackPriority"][0]["servantId"], 458);
    assert!(saved[0]["turns"][0]["attackPriority"][1]["memberId"].is_null());
}

#[test]
fn active_unknown_members_are_rejected_with_their_command_location() {
    let dir = tempfile::tempdir().unwrap();
    let entry = fixture();
    write_projects_to_path(&dir.path().join("projects.json"), &[entry.project.clone()]).unwrap();
    let scenes: Vec<BattleScene> = serde_json::from_value(json!([{
        "id":"scene", "turns":[{"id":"turn", "attackPriority":[
            {"id":"active", "card":"servant_2_np", "memberId":"removed", "servantId":444}
        ]}]
    }]))
    .unwrap();
    let error = write_battle_scenes_to_root(dir.path(), &entry.project.id, &scenes).unwrap_err();
    assert!(error.contains("普通指令 / 第 1 面 / 第 1 回合 / 第 1 项出卡"));
    assert!(error.contains("成员引用不存在"));
    assert!(!project_battle_scenes_path_in_root(dir.path(), &entry.project.id).exists());
}

#[test]
fn blank_attack_metadata_is_cleared_but_active_share_mismatches_stay_errors() {
    let mut entry = fixture();
    entry.battle_scenes[0].turns[0].attack_priority = serde_json::from_value(json!([
        {"id":"cleared", "card":null, "memberId":"removed", "servantId":444, "isSupport":true}
    ]))
    .unwrap();
    let restored = decode_entry(&code_from_entry(&entry).unwrap()).unwrap();
    let card = &restored.battle_scenes[0].turns[0].attack_priority[0];
    assert!(card.member_id.is_none());
    assert!(card.servant_id.is_none());
    assert!(!card.is_support);

    entry.battle_scenes[0].turns[0].attack_priority = serde_json::from_value(json!([
        {"id":"active", "card":"servant_3_np", "memberId":"share-3", "servantId":444, "isSupport":true}
    ])).unwrap();
    let error = code_from_entry(&entry).unwrap_err();
    assert!(error.contains("身份不一致"));
    assert!(error.contains("第 1 项出卡"));
}

#[test]
fn advanced_conditions_targets_and_order_changes_follow_member_identity_after_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut entry = fixture();
    let owned = entry.project.slots[0].id.clone();
    let support = entry.project.slots[2].id.clone();
    entry.project.slots[0].servant_id = Some(458);
    entry.project.support_servant_id = Some(458);
    write_projects_to_path(&root.join("projects.json"), &[entry.project.clone()]).unwrap();
    let scenes: Vec<AdvancedBattleScene> = serde_json::from_value(json!([{
        "id":"advanced", "mainOutput":{
            "servant":"servant_1", "memberId":owned, "servantId":444,
            "isSupport":true, "outputType":"np", "npCard":"buster"
        }, "turns":[{"id":"turn", "actions":[{
            "id":"swap", "type":"equipment", "skill":"skill_3", "orderChange":{
                "front":"servant_1", "frontMemberId":owned, "frontServantId":444,
                "frontIsSupport":true, "back":"servant_3", "backMemberId":support,
                "backServantId":444, "backIsSupport":false
            }
        }]}], "rules":[{"id":"rule", "npConditionGroups":[{
            "id":"np", "slots":[{
                "servant":"servant_3", "memberId":support, "servantId":444,
                "isSupport":false, "ready":true
            }]
        }], "actions":[
            {"id":"active", "type":"attack", "card":"servant_1_np", "memberId":owned, "servantId":444, "isSupport":true},
            {"id":"blank", "type":"attack", "card":null, "memberId":"removed", "servantId":444, "isSupport":true}
        ]}]
    }])).unwrap();
    write_advanced_battle_scenes_to_root(root, &entry.project.id, &scenes).unwrap();
    let normalized = load_advanced_battle_scenes_from_root(root, &entry.project.id).unwrap();
    let scene = serde_json::to_value(&normalized[0]).unwrap();
    assert_eq!(scene["mainOutput"]["memberId"], owned);
    assert_eq!(scene["mainOutput"]["servantId"], 458);
    assert_eq!(scene["mainOutput"]["isSupport"], false);
    assert_eq!(scene["mainOutput"]["npCard"], "buster");
    let swap = &scene["turns"][0]["actions"][0]["orderChange"];
    assert_eq!(swap["frontMemberId"], owned);
    assert_eq!(swap["frontServantId"], 458);
    assert_eq!(swap["frontIsSupport"], false);
    assert_eq!(swap["backMemberId"], support);
    assert_eq!(swap["backServantId"], 458);
    assert_eq!(swap["backIsSupport"], true);
    let condition = &scene["rules"][0]["npConditionGroups"][0]["slots"][0];
    assert_eq!(condition["memberId"], support);
    assert_eq!(condition["servantId"], 458);
    assert_eq!(condition["isSupport"], true);
    assert_eq!(condition["ready"], true);
    assert_eq!(scene["rules"][0]["actions"][0]["servantId"], 458);
    assert!(scene["rules"][0]["actions"][1]["memberId"].is_null());
    let snapshot = snapshot_from_root(root, &entry.project.id).unwrap();
    assert!(decode_entry(&code_from_entry(&snapshot).unwrap()).is_ok());
}

#[test]
fn omitted_descriptive_metadata_is_restored_from_member_identity() {
    let mut value = serde_json::to_value(fixture()).unwrap();
    let action = value["battleScenes"][0]["turns"][0]["preparationActions"][0]
        .as_object_mut()
        .unwrap();
    action.remove("servantId");
    action.remove("servantIsSupport");
    let restored = decode_entry(&transport::encode(&value).unwrap()).unwrap();
    let action =
        serde_json::to_value(&restored.battle_scenes[0].turns[0].preparation_actions[0]).unwrap();
    assert_eq!(action["servantId"], 309);
    assert_eq!(action["servantIsSupport"], true);
}

#[test]
fn ordinary_and_advanced_documents_transfer_without_local_recognition_settings() {
    let mut entry = fixture();
    entry.project.advanced_mode = true;
    entry.project.recognition_settings = Some(ProjectRecognitionSettings {
        support_class_filter_mode: Some(SupportClassFilterMode::AllClasses),
        support_ce_threshold: Some(0.98),
        ..Default::default()
    });
    entry.advanced_battle_scenes=serde_json::from_value(json!([{"id":"advanced","mainOutput":{"memberId":"share-3","servant":"servant_3","servantId":309,"isSupport":true,"outputType":"np","npCard":"arts"},"turns":[{"id":"turn","actions":[]}],"rules":[{"id":"rule","npConditionGroups":[{"id":"condition","slots":[{"servant":"servant_3","memberId":"share-3","servantId":309,"isSupport":true,"ready":false}]}],"actions":[{"id":"attack","type":"attack","memberId":"share-3","servantId":309,"isSupport":true,"card":"servant_3_np"}]}]}])).unwrap();
    let restored =
        decode_entry(&transport::encode(&serde_json::to_value(&entry).unwrap()).unwrap()).unwrap();
    assert_eq!(restored.battle_scenes.len(), 1);
    assert_eq!(restored.advanced_battle_scenes.len(), 1);
    assert!(!restored.advanced_battle_scenes[0].rules[0].np_condition_groups[0].slots[0].ready);
    assert!(restored.project.recognition_settings.is_none());
}

#[test]
fn preview_token_is_consumed_only_after_success_and_cannot_import_twice() {
    let dir = tempfile::tempdir().unwrap();
    let mut pending = HashMap::from([(
        "token".into(),
        PendingPreview {
            expires_at: Instant::now() + PREVIEW_LIFETIME,
            source: PreviewSource::Native(fixture()),
        },
    )]);
    assert!(import_preview_from_root(
        dir.path(),
        &mut pending,
        "token",
        "".into(),
        None,
        None,
        None,
    )
    .is_err());
    assert!(pending.contains_key("token"));
    let project = import_preview_from_root(
        dir.path(),
        &mut pending,
        "token",
        "导入队伍".into(),
        None,
        None,
        None,
    )
    .unwrap();
    assert!(!pending.contains_key("token"));
    assert!(import_preview_from_root(
        dir.path(),
        &mut pending,
        "token",
        "重复".into(),
        None,
        None,
        None,
    )
    .is_err());
    let projects = read_projects_from_path(&dir.path().join("projects.json")).unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].id, project.id);
}

#[test]
fn expired_preview_does_not_write_any_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut pending = HashMap::from([(
        "token".into(),
        PendingPreview {
            expires_at: Instant::now(),
            source: PreviewSource::Native(fixture()),
        },
    )]);
    assert!(import_preview_from_root(
        dir.path(),
        &mut pending,
        "token",
        "过期".into(),
        None,
        None,
        None,
    )
    .unwrap_err()
    .contains("过期"));
    assert!(!dir.path().join("projects.json").exists());
}

#[test]
fn code_snapshot_contains_both_saved_documents_and_no_source_identifier() {
    let dir = tempfile::tempdir().unwrap();
    let entry = fixture();
    write_projects_to_path(&dir.path().join("projects.json"), &[entry.project.clone()]).unwrap();
    write_battle_scenes_to_root(dir.path(), &entry.project.id, &entry.battle_scenes).unwrap();
    let code =
        code_from_entry(&snapshot_from_root(dir.path(), &entry.project.id).unwrap()).unwrap();
    let restored = decode_entry(&code).unwrap();
    assert_eq!(restored.battle_scenes.len(), 1);
    let value = transport::decode(&code).unwrap().to_string();
    assert!(!value.contains("server"));
    assert!(!value.contains("sourceAppVersion"));
}

#[test]
fn six_members_six_ces_three_waves_and_twelve_skills_fit_a_chat_message() {
    let mut entry = fixture();
    entry.project.name = "三面十二技能演示".into();
    for (index, slot) in entry.project.slots.iter_mut().enumerate() {
        if slot.kind != "support" {
            slot.servant_id = Some([309, 284, 309, 215, 270, 504][index]);
        }
        slot.craft_essence_id = Some(100 + index as u32);
        slot.craft_essence_ids = vec![100 + index as u32];
    }
    let scenes=(0..3).map(|wave| {
        let actions=(0..4).map(|skill| {
            let actor=(wave+skill)%3;
            let member=&entry.project.slots[actor];
            json!({"id":format!("skill-{wave}-{skill}"),"type":"servant","servant":format!("servant_{}",actor+1),"servantMemberId":member.id,"servantId":if actor==2 {entry.project.support_servant_id} else {member.servant_id},"servantIsSupport":actor==2,"skill":format!("skill_{}",skill%3+1),"target":"servant_1","targetMemberId":entry.project.slots[0].id,"targetServantId":309,"targetIsSupport":false})
        }).collect::<Vec<_>>();
        json!({"id":format!("wave-{wave}"),"turns":[{"id":format!("turn-{wave}"),"preparationActions":actions}]})
    }).collect::<Vec<_>>();
    entry.battle_scenes = serde_json::from_value(json!(scenes)).unwrap();
    let code = transport::encode(&serde_json::to_value(&entry).unwrap()).unwrap();
    let restored = decode_entry(&code).unwrap();
    assert_eq!(
        restored
            .battle_scenes
            .iter()
            .flat_map(|scene| &scene.turns)
            .map(|turn| turn.preparation_actions.len())
            .sum::<usize>(),
        12
    );
    assert!(
        code.len() <= 1024,
        "representative formation grew to {} characters",
        code.len()
    );
    println!(
        "six members / six CEs / three waves / twelve skills: {} Base64 characters",
        code.len()
    );
}

#[test]
fn member_preview_returns_only_avatar_summary_and_import_context() {
    let mut entry = fixture();
    entry.project.slots[0].servant_variant_key = Some("309:1".into());
    entry.project.support_servant_variant_key = Some("309:2".into());
    entry.project.recognition_settings = Some(ProjectRecognitionSettings {
        support_class_filter_mode: Some(SupportClassFilterMode::CorrespondingClass),
        ..Default::default()
    });
    let preview = serde_json::to_value(build_preview(
        &entry.project,
        "token".into(),
        "新队伍".into(),
        Server::Jp,
    ))
    .unwrap();
    assert_eq!(preview["members"].as_array().unwrap().len(), 6);
    assert_eq!(preview["members"][0]["servantId"], 309);
    assert_eq!(preview["members"][0]["servantVariantKey"], "309:1");
    assert_eq!(preview["members"][2]["servantId"], 309);
    assert_eq!(preview["members"][2]["servantVariantKey"], "309:2");
    assert_eq!(preview["members"][2]["isSupport"], true);
    assert!(preview["members"][0].get("faceId").is_some());
    assert_eq!(preview["token"], "token");
    assert_eq!(preview["targetName"], "新队伍");
    for removed in [
        "sourceName",
        "advancedMode",
        "supportRequirements",
        "sections",
        "warnings",
    ] {
        assert!(
            preview.get(removed).is_none(),
            "unused preview field: {removed}"
        );
    }
    for member in preview["members"].as_array().unwrap() {
        assert!(member.get("craftEssences").is_none());
        assert!(member.get("mlbRequired").is_none());
    }
}

#[test]
fn member_preview_preserves_unknown_portraits_and_distinguishes_empty_slots() {
    let mut entry = fixture();
    entry.project.slots[0].servant_id = Some(u32::MAX);
    entry.project.slots[0].servant_variant_key = Some("unknown:1".into());
    entry.project.slots[3].servant_id = None;
    entry.project.slots[3].servant_variant_key = None;
    let preview = serde_json::to_value(build_preview(
        &entry.project,
        "token".into(),
        "新队伍".into(),
        Server::Cn,
    ))
    .unwrap();
    let unknown = &preview["members"][0];
    assert_eq!(unknown["position"], 1);
    assert_eq!(unknown["name"], format!("从者 #{}", u32::MAX));
    assert_eq!(unknown["servantId"], u32::MAX);
    assert_eq!(unknown["servantVariantKey"], "unknown:1");
    assert!(unknown["faceId"].is_null());
    let empty = &preview["members"][3];
    assert_eq!(empty["position"], 4);
    assert_eq!(empty["name"], "空槽位");
    assert!(empty["servantId"].is_null());
    assert!(empty["servantVariantKey"].is_null());
    assert!(empty["faceId"].is_null());
}

#[test]
fn local_owned_ce_tier_is_omitted_from_the_portable_code() {
    let mut entry = fixture();
    entry.project.slots[0].owned_craft_essence_mlb = Some(true);
    entry.project.slots[0].bond_limit_target = Some(14);
    let code = code_from_entry(&entry).unwrap();
    let value = transport::decode(&code).unwrap();
    assert!(value["project"]["slots"][0]
        .get("ownedCraftEssenceMlb")
        .is_none());
    assert!(value["project"]["slots"][0]
        .get("bondLimitTarget")
        .is_none());
    assert!(decode_entry(&code).unwrap().project.slots[0]
        .owned_craft_essence_mlb
        .is_none());
}

#[test]
fn chaldea_preview_roundtrips_through_disk_and_native_share_after_regrouping() {
    let root = tempfile::tempdir().unwrap();
    let mut pending = HashMap::from([(
        "token".into(),
        PendingPreview {
            expires_at: Instant::now() + PREVIEW_LIFETIME,
            source: PreviewSource::Chaldea(chaldea::tests::converted_fixture()),
        },
    )]);
    assert!(import_preview_from_root(
        root.path(),
        &mut pending,
        "token",
        "队伍".into(),
        None,
        Some(&[true]),
        None,
    )
    .is_err());
    let saved = import_preview_from_root(
        root.path(),
        &mut pending,
        "token",
        "队伍".into(),
        None,
        Some(&[true, false]),
        None,
    )
    .unwrap();
    let snapshot = snapshot_from_root(root.path(), &saved.id).unwrap();
    let entry = decode_entry(&code_from_entry(&snapshot).unwrap()).unwrap();
    assert_eq!(entry.project.support_servant_id, Some(2));
    assert_eq!(entry.project.support_star_map_score_min, Some(62));
    assert_eq!(entry.project.support_grand_star_map_score_min, Some(16));
    assert_eq!(
        entry.project.support_grand_craft_essence_ids,
        [Some(41), Some(36), Some(1)]
    );
    assert_eq!(entry.battle_scenes.len(), 1);
    assert_eq!(entry.battle_scenes[0].turns.len(), 2);
    let turn = &entry.battle_scenes[0].turns[0];
    assert_eq!(
        turn.attack_priority[0].member_id.as_deref(),
        Some(entry.project.slots[3].id.as_str())
    );
    assert_eq!(turn.attack_priority[0].servant_id, Some(50));
    assert!(!entry.project.repeat_mission);
    assert!(entry.project.ap_recovery_items.is_empty());
}

#[test]
fn chaldea_grand_import_preserves_swaps_card_owners_and_grouped_turns() {
    let root = tempfile::tempdir().unwrap();
    let mut pending = HashMap::from([(
        "grand".to_string(),
        PendingPreview {
            expires_at: Instant::now() + PREVIEW_LIFETIME,
            source: PreviewSource::Chaldea(chaldea::tests::converted_fixture()),
        },
    )]);
    let saved = import_preview_from_root(
        root.path(),
        &mut pending,
        "grand",
        "戴冠战".into(),
        None,
        None,
        Some(GrandClass::Saber),
    )
    .unwrap();
    assert!(saved.advanced_mode);
    assert_eq!(saved.grand_class, GrandClass::Saber);
    assert_eq!(saved.grand_servants.len(), 1);
    assert!(saved.grand_servants[0].is_support);
    assert_eq!(saved.grand_servants[0].role.as_deref(), Some("main"));
    let snapshot = read_desktop_snapshot_from_root(root.path(), &saved.id).unwrap();
    assert!(snapshot.battle_scenes.is_empty());
    let entry = decode_entry(&code_from_entry(&snapshot).unwrap()).unwrap();
    assert!(entry.project.advanced_mode);
    assert_eq!(entry.advanced_battle_scenes.len(), 1);
    let scene = &entry.advanced_battle_scenes[0];
    assert_eq!(scene.turns.len(), 2);
    assert_eq!(scene.grand_auto_order_change, Some(false));
    let turn = &scene.turns[0];
    assert!(matches!(
        turn.actions[1],
        Action::Equipment {
            order_change: Some(_),
            ..
        }
    ));
    assert_eq!(turn.attack_mode, crate::GrandAttackMode::Normal);
    assert!(turn.grand_card_strategy.is_none());
    let cards = &turn.attack_priority;
    assert_eq!(cards.len(), 3);
    assert_eq!(cards[0].card.as_deref(), Some("servant_3_np"));
    assert_eq!(
        cards[0].member_id.as_ref(),
        Some(&entry.project.slots[3].id)
    );
    assert_eq!(cards[0].servant_id, Some(50));
    assert_eq!(cards[1].card.as_deref(), Some("servant_1_buster"));
    assert!(cards[2].card.is_none());
    assert!(cards[2].member_id.is_none());
    let np = &scene.turns[1].attack_priority[0];
    assert_eq!(np.card.as_deref(), Some("servant_1_np"));
    assert_eq!(np.member_id.as_ref(), Some(&entry.project.slots[0].id));
}

#[test]
fn grand_import_respects_lineup_only_and_does_not_override_native_shares() {
    let recording = chaldea::tests::converted_fixture();
    let native = recording.to_entry(None, None).unwrap();
    for source in [
        PreviewSource::Chaldea(recording),
        PreviewSource::Native(native),
    ] {
        let from_chaldea = matches!(source, PreviewSource::Chaldea(_));
        let root = tempfile::tempdir().unwrap();
        let mut pending = HashMap::from([(
            "preview".to_string(),
            PendingPreview {
                expires_at: Instant::now() + PREVIEW_LIFETIME,
                source,
            },
        )]);
        let saved = import_preview_from_root(
            root.path(),
            &mut pending,
            "preview",
            "队伍".into(),
            None,
            Some(&[]),
            Some(GrandClass::Extra1Earth),
        )
        .unwrap();
        let snapshot = snapshot_from_root(root.path(), &saved.id).unwrap();
        assert_eq!(saved.advanced_mode, from_chaldea);
        if from_chaldea {
            assert_eq!(saved.grand_class, GrandClass::Extra1Earth);
            assert!(snapshot.battle_scenes.is_empty());
            assert!(snapshot.advanced_battle_scenes.is_empty());
            assert_eq!(saved.support_servant_id, Some(2));
        } else {
            assert_eq!(saved.grand_class, GrandClass::Saber);
            assert_eq!(snapshot.battle_scenes.len(), 2);
        }
    }
}

#[test]
fn pinned_support_is_absent_from_storage_duplicate_share_and_zip() {
    use crate::pinned_support::{test_target, PinnedSupports};
    use uuid::Uuid;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut entry = fixture();
    let source = &mut entry.project;
    source.id = Uuid::new_v4().to_string();
    source.support_noble_phantasm_level_min = Some(3);
    let path = root.join("projects.json");
    write_projects_to_path(&path, &[source.clone()]).unwrap();
    write_battle_scenes_to_root(root, &source.id, &entry.battle_scenes).unwrap();
    let before = snapshot_from_root(root, &source.id).unwrap();
    let code = code_from_entry(&before).unwrap();

    let profile = Uuid::new_v4();
    let pins = PinnedSupports::default();
    pins.replace(profile, source.id.clone(), test_target());
    let saved = read_projects_from_path(&path).unwrap().remove(0);
    let duplicate = Project {
        id: Uuid::new_v4().to_string(),
        ..saved.clone()
    };
    copy_project_dir(
        &root.join("projects").join(&saved.id),
        &root.join("projects").join(&duplicate.id),
    )
    .unwrap();
    write_projects_to_path(&path, &[saved.clone(), duplicate.clone()]).unwrap();
    assert!(pins.get(profile, &duplicate.id, Server::Cn).is_none());
    assert_eq!(
        code_from_entry(&snapshot_from_root(root, &duplicate.id).unwrap()).unwrap(),
        code
    );

    let package = export_package_for_project_ids(root, &[source.id.clone()]).unwrap();
    assert_eq!(
        serde_json::to_value(&package.configs[0]).unwrap(),
        serde_json::to_value(&before).unwrap()
    );
    assert_eq!(code_from_entry(&package.configs[0]).unwrap(), code);
    let decoded = decode_entry(&code).unwrap();
    assert_eq!(decoded.project.support_servant_id, Some(309));
    assert_eq!(decoded.project.support_noble_phantasm_level_min, Some(3));
    let zip = root.join("team.zip");
    write_config_package_zip(&package, &zip).unwrap();
    let imported = import_configurations_from_path(root, &zip, &["0".into()])
        .unwrap()
        .imported_projects
        .remove(0);
    assert_ne!(saved.id, imported.id);
    assert!(pins.get(profile, &imported.id, Server::Cn).is_none());
    assert_eq!(imported.support_servant_id, Some(309));
    assert_eq!(imported.support_noble_phantasm_level_min, Some(3));
    for content in [
        fs::read_to_string(&path).unwrap(),
        serde_json::to_string(&decoded).unwrap(),
        String::from_utf8(read_config_package_bytes(&zip).unwrap()).unwrap(),
    ] {
        assert!(!content.contains("测试御主") && !content.contains("secret-pixels"));
    }

    let mut renamed = saved;
    renamed.name = "换位后".into();
    renamed.slots.swap(2, 4);
    write_projects_to_path(&path, &[duplicate, renamed]).unwrap();
    let reloaded = read_projects_from_path(&path).unwrap();
    assert!(pins.get(profile, &reloaded[0].id, Server::Cn).is_none());
    assert!(pins.get(profile, &reloaded[1].id, Server::Cn).is_some());
}

#[test]
fn tw_share_keeps_the_untranslated_second_form_and_legacy_id_only_support() {
    let mut entry = ConfigExportEntry {
        project: new_project("跨服分享".into(), false, GrandClass::Saber),
        battle_scenes: vec![],
        advanced_battle_scenes: vec![],
    };
    entry.project.slots[0].servant_id = Some(444);
    entry.project.slots[0].servant_variant_key = Some("444:2".into());
    entry.project.support_servant_id = Some(2);
    entry.project.support_servant_variant_key = None;
    let project = decode_entry(&code_from_entry(&entry).unwrap()).unwrap().project;
    let preview = build_preview(&project, "t".into(), "test".into(), Server::Tw);
    let members = serde_json::to_value(preview.members).unwrap();
    assert_eq!(members[0]["servantVariantKey"], "444:2");
    assert_eq!(members[0]["name"], "奥尔加玛丽·阿尼姆斯菲亚");
    assert_eq!(members[2]["servantId"], 2);
    assert!(!members[2]["name"].as_str().unwrap().is_empty());
    assert!(project.support_servant_variant_key.is_none());
}
