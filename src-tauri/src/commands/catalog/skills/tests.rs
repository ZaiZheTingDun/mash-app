use super::*;
use serde_json::json;

#[test]
fn parse_servant_skill_maps_prefers_cn_names_and_extracts_icon_filenames() {
    let jp = json!({
        "skills": [
            { "id": 11, "name": "JP 一技", "icon": "https://cdn.example.com/icons/skill_11.png" },
            { "id": 22, "name": "JP 二技", "icon": "skill_22.png" }
        ]
    });
    let cn = json!({
        "skills": [
            { "id": 11, "name": "CN 一技" }
        ]
    });

    let maps = parse_servant_skill_maps(&jp, Some(&cn));

    assert_eq!(
        maps.icon_map.get(&11).map(String::as_str),
        Some("skill_11.png")
    );
    assert_eq!(
        maps.icon_map.get(&22).map(String::as_str),
        Some("skill_22.png")
    );
    assert_eq!(maps.name_map.get(&11).map(String::as_str), Some("CN 一技"));
    assert_eq!(maps.name_map.get(&22).map(String::as_str), Some("JP 二技"));
}

#[test]
fn parse_servant_skill_maps_extracts_ally_target_skill_types() {
    let jp = json!({
        "skills": [
            {
                "id": 11,
                "name": "target ally",
                "functions": [
                    { "funcTargetType": "ptOneOther" },
                    { "funcTargetType": "enemy" },
                    { "funcTargetType": "ptOne" },
                    { "funcTargetType": "ptOne" }
                ]
            },
            {
                "id": 22,
                "name": "no ally target",
                "functions": [
                    { "funcTargetType": "enemy" },
                    { "funcTargetType": "ptAll" }
                ]
            },
            { "id": 33, "name": "no functions" }
        ]
    });

    let maps = parse_servant_skill_maps(&jp, None);

    assert_eq!(
        maps.targeting_map
            .get(&11)
            .map(|info| &info.func_target_types),
        Some(&vec!["ptOne".to_string(), "ptOneOther".to_string()])
    );
    assert!(maps.targeting_map.get(&11).unwrap().needs_target);
    for id in [22, 33] {
        let info = maps.targeting_map.get(&id).unwrap();
        assert!(info.func_target_types.is_empty());
        assert!(!info.needs_target);
    }
}

#[test]
fn parse_servant_skill_maps_extracts_select_add_info_and_prefers_cn_labels() {
    let jp = json!({
        "skills": [
            {
                "id": 11,
                "name": "JP skill",
                "script": {
                    "SelectAddInfo": [
                        { "btn": [{ "name": "JP A" }, { "name": "JP B" }] },
                        { "btn": [{ "name": "JP ignored" }] }
                    ]
                }
            }
        ]
    });
    let cn = json!({
        "skills": [
            {
                "id": 11,
                "script": {
                    "SelectAddInfo": [
                        { "btn": [{ "name": "CN A" }, { "name": "CN B" }] }
                    ]
                }
            }
        ]
    });

    let maps = parse_servant_skill_maps(&jp, Some(&cn));
    let entry = maps.selection_map.get(&11).unwrap();

    assert_eq!(entry.selection_type, "SelectAddInfo");
    assert_eq!(
        entry.options,
        vec![
            SkillSelectionOption {
                index: 0,
                label: "CN A".into(),
            },
            SkillSelectionOption {
                index: 1,
                label: "CN B".into(),
            },
        ]
    );
}

#[test]
fn parse_servant_skill_maps_prefers_treasure_device_ui_over_command_type() {
    let jp = json!({
        "skills": [
            {
                "id": 22,
                "name": "NP selector",
                "script": {
                    "selectTreasureDeviceInfo": [
                        {
                            "treasureDevices": [
                                { "message": "攻击" },
                                { "message": "防御" }
                            ]
                        }
                    ]
                },
                "functions": [
                    {
                        "funcTargetType": "commandTypeSelfTreasureDevice",
                        "funcPopupText": "Arts",
                        "svals": [{ "ActSet": 1 }, { "ActSet": 2 }]
                    }
                ]
            }
        ]
    });

    let maps = parse_servant_skill_maps(&jp, None);
    let entry = maps.selection_map.get(&22).unwrap();

    assert_eq!(entry.selection_type, "selectTreasureDeviceInfo");
    assert_eq!(
        entry.supplementary_types,
        vec!["commandTypeSelfTreasureDevice"]
    );
    assert_eq!(entry.options[0].label, "攻击");
    assert_eq!(entry.options[1].label, "防御");
}

#[test]
fn parse_servant_skill_maps_extracts_command_type_act_sets() {
    let jp = json!({
        "skills": [
            {
                "id": 33,
                "name": "Card switch",
                "functions": [
                    {
                        "funcTargetType": "commandTypeSelfTreasureDevice",
                        "funcPopupText": "Arts",
                        "svals": [{ "ActSet": "arts" }]
                    },
                    {
                        "funcTargetType": "commandTypeSelfTreasureDevice",
                        "funcPopupText": "Quick",
                        "svals": [{ "ActSet": "quick" }]
                    },
                    {
                        "funcTargetType": "commandTypeSelfTreasureDevice",
                        "buffs": [{ "name": "Buster" }],
                        "svals": [{ "ActSet": "buster" }, { "ActSet": "buster" }]
                    }
                ]
            }
        ]
    });

    let maps = parse_servant_skill_maps(&jp, None);
    let entry = maps.selection_map.get(&33).unwrap();

    assert_eq!(entry.selection_type, "commandTypeSelfTreasureDevice");
    assert_eq!(
        entry.options,
        vec![
            SkillSelectionOption {
                index: 0,
                label: "Quick".into(),
            },
            SkillSelectionOption {
                index: 1,
                label: "Arts".into(),
            },
            SkillSelectionOption {
                index: 2,
                label: "Buster".into(),
            },
        ]
    );
}

#[test]
fn variant_skill_ids_uses_last_static_entry_for_each_slot() {
    let variants = HashMap::from([(
        42,
        vec![json!({
            "skills": {
                "1": [
                    { "id": 1001 },
                    { "id": 1002 },
                    { "id": 1003, "runtime": true }
                ],
                "2": [{ "id": 2001 }],
                "3": [{ "id": 3001, "runtime": true }]
            }
        })],
    )]);

    let ids = variant_skill_ids(&variants, 42, "42:1").unwrap();

    assert_eq!(ids, [Some(1002), Some(2001), None]);
}

#[test]
fn variant_skill_ids_returns_none_for_missing_variant() {
    let variants = HashMap::from([(42, vec![json!({ "skills": {} })])]);

    assert!(variant_skill_form_ids(&variants, 42, "42:1").is_none());
    assert!(variant_skill_ids(&variants, 42, "42:2").is_none());
    assert!(variant_skill_ids(&variants, 7, "7:1").is_none());
}

#[test]
fn mash_runtime_skill_does_not_replace_the_latest_static_icon_form() {
    let static_ids = variant_skill_ids(&variants_raw_data(Server::Jp).unwrap(), 1, "1:3").unwrap();
    let form_ids =
        variant_skill_form_ids(&variants_raw_data(Server::Jp).unwrap(), 1, "1:3").unwrap();

    // Asset v9 adds a later non-runtime skill form (2550) after 970660.
    // Keep choosing that latest static form while retaining the runtime
    // form for targeting metadata.
    assert_eq!(static_ids[1], Some(2550));
    assert!(form_ids[1].contains(&2477450));
}

#[test]
fn variant_skill_form_ids_returns_every_form_in_each_slot() {
    let variants = HashMap::from([(
        42,
        vec![json!({
            "skills": {
                "1": [{ "id": 1001 }, { "id": 1002 }, { "id": 1001 }],
                "2": [{ "id": 2001, "runtime": true }],
                "3": []
            }
        })],
    )]);

    let ids = variant_skill_form_ids(&variants, 42, "42:1").unwrap();

    assert_eq!(ids, [vec![1001, 1002], vec![2001], vec![]]);
}

#[test]
fn azrael_second_skill_requires_a_target_despite_empty_functions() {
    let maps = parse_servant_skill_maps(
        &json!({
            "skills": [{
                "id": 2660550,
                "num": 2,
                "name": "三十羽の鳥 A",
                "targetingMode": "singleAllyIncludingSelf",
                "functions": [],
                "script": {
                    "condBranchSkillInfo": [
                        { "condType": "isSelfTarget", "condValue": [0], "skillId": 970921 },
                        { "condType": "isSelfTarget", "condValue": [1], "skillId": 970922 }
                    ]
                }
            }]
        }),
        None,
    );
    let temp = tempfile::tempdir().unwrap();

    let entry =
        resolve_skill_targeting_entry(474, 2, &[2660550], &maps, temp.path(), Server::Jp).unwrap();

    assert_eq!(entry.targeting_mode, SkillTargetingMode::NeedsTarget);
    assert!(entry.func_target_types.is_empty());
    let wire = serde_json::to_value(entry).unwrap();
    assert_eq!(wire["targetingMode"], "needsTarget");
}

#[test]
fn resolve_skill_targeting_entry_honors_compact_targeting_modes() {
    let temp = tempfile::tempdir().unwrap();
    for (mode, expected) in [
        ("singleAlly", SkillTargetingMode::NeedsTarget),
        ("singleAllyExceptSelf", SkillTargetingMode::NeedsTarget),
        ("singleAllyIncludingSelf", SkillTargetingMode::NeedsTarget),
        // Resource "mixed" combines ptOne and ptOneOther; both need a target.
        ("mixed", SkillTargetingMode::NeedsTarget),
        ("Other", SkillTargetingMode::NoTarget),
    ] {
        let maps = parse_servant_skill_maps(
            &json!({ "skills": [{ "id": 11, "targetingMode": mode, "functions": [] }] }),
            None,
        );
        let entry =
            resolve_skill_targeting_entry(42, 2, &[11], &maps, temp.path(), Server::Jp).unwrap();
        assert_eq!(entry.targeting_mode, expected, "{mode}");
    }
}

#[test]
fn resolve_skill_targeting_entry_recognizes_legacy_self_target_branches() {
    let temp = tempfile::tempdir().unwrap();
    for (branches, expected) in [
        (
            json!([
                { "condType": "isSelfTarget", "condValue": [0] },
                { "condType": "isSelfTarget", "condValue": [1] }
            ]),
            SkillTargetingMode::NeedsTarget,
        ),
        (
            json!([{ "condType": "isSelfTarget", "condValue": [1] }]),
            SkillTargetingMode::NoTarget,
        ),
        (
            json!([{ "condType": "otherCondition", "condValue": [0, 1] }]),
            SkillTargetingMode::NoTarget,
        ),
    ] {
        let maps = parse_servant_skill_maps(
            &json!({ "skills": [{
                "id": 11,
                "functions": [],
                "script": { "condBranchSkillInfo": branches }
            }] }),
            None,
        );
        let entry =
            resolve_skill_targeting_entry(42, 2, &[11], &maps, temp.path(), Server::Jp).unwrap();
        assert_eq!(entry.targeting_mode, expected);
    }
}

#[test]
fn resolve_skill_targeting_entry_reads_targeting_mode_from_runtime_asset() {
    let maps = parse_servant_skill_maps(
        &json!({ "skills": [{ "id": 11, "targetingMode": "Other", "functions": [] }] }),
        None,
    );
    let temp = tempfile::tempdir().unwrap();
    let runtime_dir = temp.path().join("22");
    fs::create_dir_all(&runtime_dir).unwrap();
    fs::write(
        runtime_dir.join("skill.json"),
        serde_json::to_vec(&json!({
            "id": 22,
            "targetingMode": "singleAllyIncludingSelf",
            "functions": []
        }))
        .unwrap(),
    )
    .unwrap();

    let targeted =
        resolve_skill_targeting_entry(42, 2, &[22], &maps, temp.path(), Server::Jp).unwrap();
    assert_eq!(targeted.targeting_mode, SkillTargetingMode::NeedsTarget);
    let mixed =
        resolve_skill_targeting_entry(42, 2, &[11, 22], &maps, temp.path(), Server::Jp).unwrap();
    assert_eq!(mixed.targeting_mode, SkillTargetingMode::Mixed);
}

#[test]
fn resolve_skill_targeting_entry_reads_runtime_skill_and_marks_mixed() {
    let maps = parse_servant_skill_maps(
        &json!({
            "skills": [{
                "id": 2550,
                "functions": [{ "funcTargetType": "ptOne" }]
            }]
        }),
        None,
    );
    let temp = tempfile::tempdir().unwrap();
    let runtime_dir = temp.path().join("2477450");
    fs::create_dir_all(&runtime_dir).unwrap();
    fs::write(
        runtime_dir.join("skill.json"),
        serde_json::to_vec(&json!({
            "id": 2477450,
            "functions": [{ "funcTargetType": "self" }]
        }))
        .unwrap(),
    )
    .unwrap();

    let entry =
        resolve_skill_targeting_entry(1, 2, &[2550, 2477450], &maps, temp.path(), Server::Jp)
            .unwrap();

    assert_eq!(entry.skill_id, 2477450);
    assert_eq!(entry.skill_num, 2);
    assert_eq!(entry.func_target_types, vec!["ptOne"]);
    assert_eq!(entry.targeting_mode, SkillTargetingMode::Mixed);
}

#[test]
fn runtime_skill_targeting_uses_only_the_selected_server() {
    let maps = parse_servant_skill_maps(&json!({"skills": []}), None);
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("2477450");
    fs::create_dir(&dir).unwrap();
    let targeting = |server| {
        resolve_skill_targeting_entry(1, 2, &[2477450], &maps, temp.path(), server).unwrap()
    };
    for (file, target) in [
        ("skill.json", "self"),
        ("skill_cn.json", "ptOne"),
        ("skill_tw.json", "ptOneOther"),
    ] {
        let detail = json!({"id": 2477450, "functions": [{"funcTargetType": target}]});
        fs::write(dir.join(file), detail.to_string()).unwrap();
    }

    assert_eq!(
        targeting(Server::Jp).targeting_mode,
        SkillTargetingMode::NoTarget
    );
    for (server, file, target) in [
        (Server::Cn, "skill_cn.json", "ptOne"),
        (Server::Tw, "skill_tw.json", "ptOneOther"),
    ] {
        let entry = targeting(server);
        assert_eq!(entry.targeting_mode, SkillTargetingMode::NeedsTarget);
        assert_eq!(entry.func_target_types, vec![target]);
        fs::remove_file(dir.join(file)).unwrap();
        assert_eq!(
            targeting(server).targeting_mode,
            SkillTargetingMode::Unknown
        );
    }
}

#[test]
fn resolve_skill_targeting_entry_stays_unknown_when_a_form_is_missing() {
    let maps = parse_servant_skill_maps(
        &json!({
            "skills": [{
                "id": 2550,
                "functions": [{ "funcTargetType": "ptOne" }]
            }]
        }),
        None,
    );
    let temp = tempfile::tempdir().unwrap();

    let entry =
        resolve_skill_targeting_entry(1, 2, &[2550, 2477450], &maps, temp.path(), Server::Jp)
            .unwrap();

    assert_eq!(entry.targeting_mode, SkillTargetingMode::Unknown);
}

#[test]
fn skill_details_use_the_selected_server_for_icons_and_targeting() {
    let dir = tempfile::tempdir().unwrap();
    for (file, label, target) in [
        ("servant.json", "JP", "enemy"),
        ("servant-cn.json", "CN", "ptOne"),
        ("servant-tw.json", "TW", "ptOneOther"),
    ] {
        let detail = json!({"skills": [{
            "id": 11, "name": label, "icon": format!("{label}.png"),
            "functions": [{"funcTargetType": target}]
        }]});
        fs::write(dir.path().join(file), detail.to_string()).unwrap();
    }
    for (server, name, target) in [
        (Server::Jp, "CN", None),
        (Server::Cn, "CN", Some("ptOne")),
        (Server::Tw, "TW", Some("ptOneOther")),
    ] {
        let maps = load_skill_maps(dir.path(), server).unwrap();
        assert_eq!(maps.icon_map[&11], format!("{server}.png"));
        assert_eq!(maps.name_map[&11], name);
        assert_eq!(
            maps.targeting_map[&11]
                .func_target_types
                .first()
                .map(String::as_str),
            target
        );
    }
    fs::remove_file(dir.path().join("servant-cn.json")).unwrap();
    assert!(load_skill_maps(dir.path(), Server::Cn).is_none());
    assert_eq!(
        load_skill_maps(dir.path(), Server::Jp).unwrap().name_map[&11],
        "JP"
    );
}

#[test]
fn translations_cannot_add_or_replace_regional_skill_choices() {
    let primary = json!({"skills": [
        {"id": 11, "name": "JP"},
        {"id": 22, "script": {"SelectAddInfo": [{"btn": [{"name": "A"}, {"name": "B"}]}]}}
    ]});
    let translation = json!({"skills": [
        {"id": 11, "script": {"SelectAddInfo": [{"btn": [{"name": "C"}]}]}},
        {"id": 22, "script": {"SelectAddInfo": [{"btn": [{"name": "C"}]}]}},
        {"id": 33, "name": "CN only"}
    ]});
    let maps = parse_servant_skill_maps(&primary, Some(&translation));
    assert!(!maps.selection_map.contains_key(&11));
    assert_eq!(maps.selection_map[&22].options.len(), 2);
    assert!(!maps.name_map.contains_key(&33));
}

#[test]
fn missing_regional_form_does_not_inherit_the_next_forms_skills() {
    let forms = HashMap::from([(
        42,
        vec![serde_json::Value::Null, json!({"skills":{"1":[{"id":91}]}})],
    )]);
    assert!(variant_skill_ids(&forms, 42, "42:1").is_none());
    assert!(variant_skill_form_ids(&forms, 42, "42:1").is_none());
    assert_eq!(variant_skill_ids(&forms, 42, "42:2").unwrap()[0], Some(91));
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("servant.json"), r#"{"skills":[]}"#).unwrap();
    assert!(load_skill_maps(dir.path(), Server::Tw).is_none());
}

#[test]
fn the_same_form_key_keeps_each_servers_skill_ids_after_reordering() {
    use super::super::variants::regional_variant;
    let shared = [json!({"ids":[1]}), json!({"ids":[2,3]})];
    for skill in [110, 220] {
        let local = [
            json!({"ids":[3,2], "skills":{"1":[{"id":skill}]}}),
            json!({"ids":[1], "skills":{"1":[{"id":99}]}}),
        ];
        let rows = (0..shared.len())
            .map(|index| regional_variant(&shared, index, &local).unwrap().clone())
            .collect();
        let forms = HashMap::from([(42, rows)]);
        assert_eq!(variant_skill_ids(&forms, 42, "42:2").unwrap()[0], Some(skill));
        assert_eq!(variant_skill_form_ids(&forms, 42, "42:2").unwrap()[0], [skill]);
    }
}

#[test]
fn plain_id_uses_only_an_unambiguous_regional_skill_record() {
    use super::super::variants::{align_regional_variants, Variants};
    for shared in [Variants::new(), Variants::from([(42, vec![])])] {
        let row = json!({"skills":{"1":[{"id":91},{"id":92}]}});
        let mut single = Variants::from([(42, vec![row.clone()])]);
        align_regional_variants(&shared, &mut single);
        assert_eq!(variant_skill_ids(&single, 42, "42").unwrap()[0], Some(92));
        assert_eq!(
            variant_skill_form_ids(&single, 42, "42").unwrap()[0],
            [91, 92]
        );
        let mut ambiguous = Variants::from([(42, vec![row, json!({"skills":{"1":[{"id":93}]}})])]);
        align_regional_variants(&shared, &mut ambiguous);
        assert!(variant_skill_ids(&ambiguous, 42, "42").is_none());
        assert!(variant_skill_form_ids(&ambiguous, 42, "42").is_none());
    }
}
