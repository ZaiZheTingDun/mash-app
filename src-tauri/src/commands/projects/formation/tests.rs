use super::*;
use serde_json::{json, Value};

mod swap;

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let mut project = new_project("队伍".into(), false, GrandClass::Saber);
    project.id = "team".into();
    project.support_servant_id = Some(444);
    project.support_servant_variant_key = Some("444:borrowed".into());
    project.support_servant_level_min = Some(90);
    project.support_grand_craft_essence_id_lists[0] = vec![2509, 34];
    project.slots[0].servant_id = Some(444);
    project.slots[0].servant_variant_key = Some("444:owned".into());
    project.slots[0].craft_essence_id = Some(2509);
    project.slots[0].owned_craft_essence_mlb = Some(true);
    project.slots[0].owned_grand_mode = true;
    project.slots[0].owned_grand_bond_craft_essence_id = Some(121);
    project.slots[0].owned_grand_craft_essence_id = Some(2223);
    project.slots[1].craft_essence_id = Some(34);
    project.slots[2].craft_essence_ids = vec![2509, 34];
    project.slots[2].craft_essence_multi_select = true;
    project.slots[2].craft_essence_mlb_required = false;
    project.grand_card_strategy = serde_json::from_value(rule("owned", 0, false)).unwrap();
    project.grand_servants = serde_json::from_value(json!([{
        "slotIndex":2, "servantId":444, "isSupport":true, "npCard":"arts"
    }]))
    .unwrap();
    write_projects_to_path(&dir.path().join("projects.json"), &[project]).unwrap();
    dir
}

fn rule(name: &str, index: usize, support: bool) -> Value {
    json!({"customRules":[{"id":name,"slots":[
        {"slotIndex":index,"servantId":444,"isSupport":support,"kind":"command","color":"arts","commandCodeId":8400120},
        {"kind":"any","grandServant":true}
    ]}]})
}

fn save(root: &Path, change: Value) -> Project {
    mutate_formation_at(
        root,
        "team",
        serde_json::from_value(change).unwrap(),
        |_| panic!("unrelated slot edits must not depend on the catalog"),
        publish,
    )
    .unwrap()
}

fn reload(root: &Path) -> Project {
    read_projects_from_path(&root.join("projects.json"))
        .unwrap()
        .remove(0)
}

#[test]
fn edit_one_slot_without_resolving_other_members_or_loading_scenes() {
    let dir = fixture();
    let root = dir.path();
    let scene_path = project_battle_scenes_path_in_root(root, "team");
    fs::create_dir_all(scene_path.parent().unwrap()).unwrap();
    fs::write(&scene_path, "unrelated invalid scene").unwrap();

    let original = reload(root);
    for ids in [vec![123], vec![]] {
        save(
            root,
            json!({"type":"setCraftEssences","slotId":"slot-1","craftEssenceIds":ids}),
        );
        let saved = reload(root);
        assert_eq!(saved.slots[1].craft_essence_id, ids.first().copied());
        assert_eq!(saved.slots[1].craft_essence_ids, ids);
        for index in [0, 2, 3, 4, 5] {
            assert_eq!(json!(saved.slots[index]), json!(original.slots[index]));
        }
        assert_eq!(saved.support_grand_craft_essence_id_lists[0], [2509, 34]);
    }
    save(
        root,
        json!({"type":"setMlbRequired","slotId":"slot-2","required":true}),
    );
    let support = &reload(root).slots[2];
    assert!(support.craft_essence_mlb_required);
    assert_eq!(support.craft_essence_ids, [2509, 34]);
    save(
        root,
        json!({"type":"setCraftEssences","slotId":"slot-2","craftEssenceIds":[2509, 108, 108]}),
    );
    let support = &reload(root).slots[2];
    assert_eq!(support.craft_essence_ids, [2509, 108]);
    assert!(support.craft_essence_multi_select);
    save(
        root,
        json!({"type":"setCraftEssences","slotId":"slot-2","craftEssenceIds":[]}),
    );
    assert!(reload(root).slots[2].craft_essence_id.is_none());
    assert_eq!(
        fs::read_to_string(scene_path).unwrap(),
        "unrelated invalid scene"
    );
}

#[test]
fn sequential_owned_picks_cannot_duplicate_a_servant_and_allow_retry() {
    let dir = fixture();
    let root = dir.path();
    save(
        root,
        json!({"type":"setServant","slotId":"slot-1","servantId":1,"servantVariantKey":"1"}),
    );
    let original = fs::read(root.join("projects.json")).unwrap();
    let result = mutate_formation_at(
        root,
        "team",
        FormationChange::SetServant {
            slot_id: "slot-3".into(),
            servant_id: 1,
            servant_variant_key: Some("1:1".into()),
        },
        |_| Ok(()),
        publish,
    );
    assert!(matches!(result, Err(error) if error == "duplicateOwnedServant"));
    assert_eq!(fs::read(root.join("projects.json")).unwrap(), original);
    save(
        root,
        json!({"type":"setServant","slotId":"slot-3","servantId":284,"servantVariantKey":"284"}),
    );
    let saved = reload(root);
    assert_eq!(saved.slots[1].servant_id, Some(1));
    assert_eq!(saved.slots[3].servant_id, Some(284));
}

#[test]
fn variant_changes_keep_owned_gear_and_replacement_resets_only_grand_gear() {
    let dir = fixture();
    let root = dir.path();
    for id in [444, 555] {
        save(
            root,
            json!({"type":"setServant","slotId":"slot-0","servantId":id,"servantVariantKey":"new-variant"}),
        );
        let p = reload(root);
        let slot = &p.slots[0];
        assert_eq!(slot.servant_id, Some(id));
        assert_eq!(slot.servant_variant_key.as_deref(), Some("new-variant"));
        assert_eq!(slot.owned_grand_mode, id == 444);
        assert_eq!(
            slot.owned_grand_craft_essence_id,
            (id == 444).then_some(2223)
        );
        assert_eq!(slot.craft_essence_id, Some(2509));
        assert_eq!(slot.owned_craft_essence_mlb, Some(true));
        assert_eq!(p.support_servant_id, Some(444));
        assert_eq!(
            p.grand_card_strategy.custom_rules[0].slots[0].servant_id,
            Some(id)
        );
    }

    save(
        root,
        json!({"type":"setServant","slotId":"slot-2","servantId":555,"servantVariantKey":"support"}),
    );
    let p = reload(root);
    assert_eq!(p.support_servant_id, Some(555));
    assert_eq!(p.support_servant_variant_key.as_deref(), Some("support"));
    assert_eq!(p.slots[2].servant_id, None);
    assert_eq!(p.slots[2].craft_essence_ids, [2509, 34]);
    assert_eq!(p.support_servant_level_min, Some(90));
    mutate_formation_at(
        root,
        "team",
        FormationChange::ClearServant {
            slot_id: "slot-2".into(),
        },
        |_| Ok(()),
        publish,
    )
    .unwrap();
    let p = reload(root);
    assert_eq!(p.support_servant_id, None);
    assert_eq!(p.support_servant_level_min, None);
    assert!(p.slots[2].craft_essence_ids.is_empty());
    assert_eq!(p.slots[0].servant_id, Some(555));
    assert_eq!(p.slots[0].craft_essence_id, Some(2509));
}

fn reorder() -> Value {
    json!({"type":"reorder","slotIds":["slot-2","slot-1","slot-0","slot-3","slot-4","slot-5"]})
}

#[test]
fn incomplete_or_duplicate_order_cannot_drop_a_member() {
    let dir = fixture();
    let root = dir.path();
    let original = fs::read(root.join("projects.json")).unwrap();
    for slot_ids in [
        vec!["slot-0"],
        vec!["slot-0", "slot-1", "slot-0", "slot-3", "slot-4", "slot-5"],
    ] {
        assert!(mutate_formation_at(
            root,
            "team",
            FormationChange::Reorder {
                slot_ids: slot_ids.into_iter().map(String::from).collect()
            },
            |_| Ok(()),
            publish
        )
        .is_err());
        assert_eq!(fs::read(root.join("projects.json")).unwrap(), original);
    }
}

fn with_scenes(root: &Path) -> [PathBuf; 3] {
    let normal = project_battle_scenes_path_in_root(root, "team").with_file_name("turns.json");
    let advanced = project_advanced_battle_scenes_path_in_root(root, "team");
    write_json_atomic(&normal, &json!([{
        "id":"legacy", "servantActions":[{"id":"s","type":"servant","servant":"servant_1","target":"servant_3"}],
        "attackPriority":[{"id":"c","card":"servant_3_np"}]
    },{
        "id":"second","turns":[{"id":"t",
            "preparationActions":[{"id":"e","type":"equipment","target":"servant_1","targetMemberId":"slot-2",
                "orderChange":{"front":"servant_3","back":"servant_5"}}],
            "attackPriority":[{"id":"a","card":"servant_1_arts","memberId":"slot-0","servantId":444,"commandCodeId":8400120}],
            "criticalStrategy":{"memberPriority":[{"slotIndex":0,"memberId":"slot-0"}]},
            "advancedCardStrategy":rule("support", 2, true)
        }]
    }]), "测试指令").unwrap();
    write_json_atomic(&advanced, &json!([{
        "id":"grand",
        "mainOutput":{"servant":"servant_3"},
        "controlActions":[{"id":"e","type":"enemyTarget","target":"enemy_2"}],
        "startupActions":[{"id":"s","type":"commandSpell","target":"servant_1"}],
        "turns":[
            {"id":"first","actions":[{"id":"s","type":"servant","servant":"servant_3","target":"servant_1"}],
                "attackMode":"normal","attackPriority":[
                    {"id":"np","card":"servant_3_np","memberId":"slot-2","isSupport":true},
                    {"id":"arts","card":"servant_1_arts","memberId":"slot-0","commandCodeId":8400120},
                    {"id":"blank","card":null,"memberId":"deleted","servantId":444,"isSupport":true,"commandCodeId":8400140}
                ],
                "grandCardStrategy":rule("a", 0, false)},
            {"id":"second","grandCardStrategy":rule("b", 2, true),
                "attackPriority":[{"id":"hidden","card":"servant_3_arts","memberId":"slot-2","commandCodeId":8400140}]},
            {"id":"inherited"}
        ],
        "rules":[{"id":"r","npConditionGroups":[{"id":"g","slots":[{"servant":"servant_1","ready":true}]}],
            "commandConditionGroups":[{"id":"g","cards":[{"slot":1,"servant":"servant_3","suit":"arts"}]}],
            "actions":[{"id":"a","type":"attack","card":"servant_3_np"}]}]
    }]), "测试指令").unwrap();
    [normal, advanced, root.join("projects.json")]
}

#[test]
fn same_servant_owned_and_borrowed_follow_slot_ids_across_waves_and_grand_turns() {
    let dir = fixture();
    let root = dir.path();
    with_scenes(root);
    save(root, reorder());
    let p = reload(root);
    assert_eq!(p.slots[2].id, "slot-0");
    assert_eq!(p.slots[2].owned_grand_craft_essence_id, Some(2223));
    assert_eq!(p.slots[0].craft_essence_ids, [2509, 34]);
    assert_eq!(p.support_servant_level_min, Some(90));
    assert_eq!(p.grand_servants[0].slot_index, 0);
    assert_eq!(p.grand_servants[0].member_id.as_deref(), Some("slot-2"));
    assert_eq!(
        p.grand_card_strategy.custom_rules[0].slots[0].slot_index,
        Some(2)
    );

    let normal = json!(load_battle_scenes_from_root(root, "team").unwrap());
    let wave_one = &normal[0]["turns"][0];
    let skill = &wave_one["preparationActions"][0];
    assert_eq!(skill["servant"], "servant_3");
    assert_eq!(skill["servantMemberId"], "slot-0");
    assert_eq!(skill["servantIsSupport"], false);
    assert_eq!(skill["target"], "servant_1");
    assert_eq!(skill["targetMemberId"], "slot-2");
    assert_eq!(skill["targetIsSupport"], true);
    assert_eq!(wave_one["attackPriority"][0]["card"], "servant_1_np");
    let second = &normal[1]["turns"][0];
    let equipment = &second["preparationActions"][0];
    assert_eq!(equipment["targetMemberId"], "slot-2");
    assert_eq!(equipment["targetIsSupport"], true);
    assert_eq!(equipment["orderChange"]["front"], "servant_1");
    assert_eq!(equipment["orderChange"]["back"], "servant_5");
    assert_eq!(second["attackPriority"][0]["card"], "servant_3_arts");
    assert_eq!(second["attackPriority"][0]["commandCodeId"], 8400120);
    assert_eq!(
        second["criticalStrategy"]["memberPriority"][0]["slotIndex"],
        2
    );
    assert_eq!(
        second["criticalStrategy"]["memberPriority"][1]["memberId"],
        "slot-2"
    );
    assert_eq!(
        second["advancedCardStrategy"]["customRules"][0]["slots"][0]["slotIndex"],
        0
    );

    let grand = &json!(load_advanced_battle_scenes_from_root(root, "team").unwrap())[0];
    assert_eq!(grand["mainOutput"]["servant"], "servant_1");
    assert_eq!(grand["startupActions"][0]["target"], "servant_3");
    assert_eq!(grand["controlActions"][0]["target"], "enemy_2");
    assert_eq!(grand["turns"][0]["actions"][0]["target"], "servant_3");
    assert_eq!(grand["turns"][0]["actions"][0]["servantMemberId"], "slot-2");
    for (index, id, member, position) in [(0, "a", "slot-0", 2), (1, "b", "slot-2", 0)] {
        let rule = &grand["turns"][index]["grandCardStrategy"]["customRules"][0];
        assert_eq!(rule["id"], id);
        assert_eq!(rule["slots"][0]["slotIndex"], position);
        assert_eq!(rule["slots"][0]["memberId"], member);
        assert_eq!(rule["slots"][0]["commandCodeId"], 8400120);
        assert!(rule["slots"][1]["memberId"].is_null());
    }
    assert!(grand["turns"][2].get("grandCardStrategy").is_none());
    let legacy = &grand["rules"][0];
    assert_eq!(
        legacy["npConditionGroups"][0]["slots"][0]["servant"],
        "servant_3"
    );
    assert_eq!(
        legacy["commandConditionGroups"][0]["cards"][0]["servant"],
        "servant_1"
    );
    assert_eq!(legacy["actions"][0]["card"], "servant_1_np");
}

#[test]
fn grand_attack_rows_follow_members_through_reorder_and_reserve_moves() {
    let dir = fixture();
    let root = dir.path();
    with_scenes(root);
    save(root, reorder());
    let scenes = load_advanced_battle_scenes_from_root(root, "team").unwrap();
    let turns = &scenes[0].turns;
    assert_eq!(turns[0].attack_mode, crate::GrandAttackMode::Normal);
    let cards = &turns[0].attack_priority;
    assert_eq!(cards[0].card.as_deref(), Some("servant_1_np"));
    assert_eq!(cards[0].member_id.as_deref(), Some("slot-2"));
    assert_eq!(cards[0].servant_id, Some(444));
    assert!(cards[0].is_support);
    assert_eq!(cards[1].card.as_deref(), Some("servant_3_arts"));
    assert_eq!(cards[1].member_id.as_deref(), Some("slot-0"));
    assert_eq!(cards[1].servant_id, Some(444));
    assert!(!cards[1].is_support);
    assert_eq!(cards[1].command_code_id, Some(8400120));
    assert!(cards[2].member_id.is_none());
    assert!(cards[2].servant_id.is_none());
    assert!(!cards[2].is_support);
    assert!(cards[2].command_code_id.is_none());

    save(
        root,
        json!({"type":"reorder","slotIds":["slot-3","slot-1","slot-0","slot-2","slot-4","slot-5"]}),
    );
    let scenes = load_advanced_battle_scenes_from_root(root, "team").unwrap();
    let turns = &scenes[0].turns;
    assert_eq!(turns[1].attack_mode, crate::GrandAttackMode::Grand);
    let hidden = &turns[1].attack_priority[0];
    assert_eq!(hidden.card.as_deref(), Some("servant_1_arts"));
    assert_eq!(hidden.member_id.as_deref(), Some("slot-2"));
    assert!(hidden.is_support);
    assert_eq!(hidden.command_code_id, Some(8400140));
    let strategy = turns[1].grand_card_strategy.as_ref().unwrap();
    let slot = &strategy.custom_rules[0].slots[0];
    assert_eq!(slot.slot_index, Some(3));
    assert_eq!(slot.member_id, hidden.member_id);
}

#[test]
fn failed_scene_or_project_publication_restores_exact_files_and_allows_retry() {
    for fail_at in 0..3 {
        let dir = fixture();
        let root = dir.path();
        let paths = with_scenes(root);
        let read = || paths.each_ref().map(|path| fs::read(path).unwrap());
        let before = read();
        let error = mutate_formation_at(
            root,
            "team",
            serde_json::from_value(reorder()).unwrap(),
            |_| Ok(()),
            |path, file| {
                if path == paths[fail_at] {
                    return Err("模拟写入失败".into());
                }
                publish(path, file)
            },
        )
        .unwrap_err();
        assert!(error.contains("模拟写入失败"));
        assert_eq!(read(), before);
        assert!(!project_battle_scenes_path_in_root(root, "team").exists());
        assert_eq!(reload(root).slots[0].id, "slot-0");
        save(root, reorder());
        assert_eq!(reload(root).slots[0].id, "slot-2");
        assert_eq!(
            load_battle_scenes_from_root(root, "team").unwrap()[0].turns[0].attack_priority[0]
                .card
                .as_deref(),
            Some("servant_1_np")
        );
    }
}

#[test]
fn reordered_legacy_project_round_trips_through_a_zip_in_another_account() {
    let source = fixture();
    let destination = tempfile::tempdir().unwrap();
    with_scenes(source.path());
    save(source.path(), reorder());
    let package = export_package_for_project_ids(source.path(), &["team".into()]).unwrap();
    let zip = source.path().join("team.zip");
    write_config_package_zip(&package, &zip).unwrap();
    let preview = preview_config_import_from_path(destination.path(), &zip).unwrap();
    let key = preview.valid_configs[0].import_key.clone();
    let imported = import_configurations_from_path(destination.path(), &zip, &[key]).unwrap();
    let id = imported.imported_projects[0].id.clone();
    assert_ne!(id, "team");
    let restored = export_package_for_project_ids(destination.path(), &[id]).unwrap();
    let mut entry = restored.configs.into_iter().next().unwrap();
    assert_eq!(entry.project.name, preview.valid_configs[0].target_name);
    entry.project.name = package.configs[0].project.name.clone();
    entry.project.id = "team".into();
    assert_eq!(json!(entry), json!(package.configs[0]));
}

#[test]
fn bond_limit_target_follows_the_owned_member_and_resets_on_replacement() {
    let dir = fixture();
    let root = dir.path();
    assert!(reload(root).slots.iter().all(|s| s.bond_limit_target.is_none()));
    let set = |servant: u32| json!({"type":"setBondLimitTarget","slotId":"slot-0","servantId":servant,"target":14});
    assert_eq!(save(root, set(444)).slots[0].bond_limit_target, Some(14));
    // Unrelated edits and moves keep the choice on the same member.
    save(
        root,
        json!({"type":"setCraftEssences","slotId":"slot-0","craftEssenceIds":[]}),
    );
    let moved = save(
        root,
        json!({"type":"reorder","slotIds":["slot-3","slot-1","slot-2","slot-0","slot-4","slot-5"]}),
    );
    assert_eq!(moved.slots[3].bond_limit_target, Some(14));
    assert_eq!(moved.slots[0].bond_limit_target, None);

    // A stale request, the support and levels no lantern opens are rejected.
    for (slot, servant, target) in [
        ("slot-0", 555, 14),
        ("slot-2", 444, 14),
        ("slot-0", 444, 10),
        ("slot-0", 444, 16),
    ] {
        let change = FormationChange::SetBondLimitTarget {
            slot_id: slot.into(),
            servant_id: servant,
            target: Some(target),
        };
        assert!(mutate_formation_at(root, "team", change, |_| Ok(()), publish).is_err());
    }
    let replaced = save(
        root,
        json!({"type":"setServant","slotId":"slot-0","servantId":555,"servantVariantKey":"555"}),
    );
    assert_eq!(replaced.slots[3].bond_limit_target, None);

    save(root, set(555));
    let off = json!({"type":"setBondLimitTarget","slotId":"slot-0","servantId":555,"target":null});
    assert_eq!(save(root, off).slots[3].bond_limit_target, None);

    save(root, set(555));
    let mut project = reload(root);
    clear_project_slot_servant(&mut project, "slot-0").unwrap();
    assert_eq!(project.slots[3].bond_limit_target, None);

    project.slots[3].servant_id = Some(555);
    project.slots[3].bond_limit_target = Some(99);
    assert_eq!(normalize_project(project).slots[3].bond_limit_target, None);
}

#[test]
fn empty_modes_round_trip_and_follow_only_empty_owned_cards() {
    let dir = fixture();
    let root = dir.path();
    let original = reload(root);
    assert_eq!(original.slots[1].empty_grand_mode, EmptyGrandMode::Normal);
    for mode in ["auto", "normal", "grand"] {
        save(
            root,
            json!({"type":"setEmptyGrandMode","slotId":"slot-1","mode":mode}),
        );
        let saved = reload(root);
        assert_eq!(json!(saved.slots[1].empty_grand_mode), mode);
        for i in [0, 2] {
            assert_eq!(json!(saved.slots[i]), json!(original.slots[i]));
            assert!(apply_change(
                &saved,
                FormationChange::SetEmptyGrandMode {
                    slot_id: saved.slots[i].id.clone(),
                    mode: EmptyGrandMode::Auto,
                },
                |_| Ok(())
            )
            .is_err());
        }
    }
    save(
        root,
        json!({"type":"setCraftEssences","slotId":"slot-3","craftEssenceIds":[99999]}),
    );
    save(
        root,
        json!({"type":"reorder","slotIds":["slot-0","slot-3","slot-2","slot-1","slot-4","slot-5"]}),
    );
    let saved = reload(root);
    assert_eq!(saved.slots[3].empty_grand_mode, EmptyGrandMode::Grand);
    assert_eq!(saved.slots[1].craft_essence_id, Some(99999));
}

#[test]
fn manual_selection_consumes_the_preset_once() {
    for mode in ["grand", "normal", "auto"] {
        let dir = fixture();
        let root = dir.path();
        let preset = json!({"type":"setEmptyGrandMode","slotId":"slot-3","mode":mode});
        save(root, preset.clone());
        let pick = |id: u32| json!({"type":"setServant","slotId":"slot-3","servantId":id});
        let p = save(root, pick(555));
        assert_eq!(p.slots[3].owned_grand_mode, mode == "grand");
        assert_eq!(p.slots[3].empty_grand_mode, EmptyGrandMode::Normal);
        assert!(apply_change(&p, serde_json::from_value(preset).unwrap(), |_| Ok(())).is_err());
        let cleared = apply_change(
            &p,
            FormationChange::ClearServant {
                slot_id: "slot-3".into(),
            },
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(cleared.slots[3].empty_grand_mode, EmptyGrandMode::Normal);
        assert!(!cleared.slots[3].owned_grand_mode);
        assert!(!save(root, pick(556)).slots[3].owned_grand_mode);
    }
}
