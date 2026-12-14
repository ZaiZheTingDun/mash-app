use super::*;

fn test_battle_scene(id: &str) -> BattleScene {
    BattleScene {
        id: id.into(),
        turns: Vec::new(),
        preparation_actions: Vec::new(),
        servant_actions: Vec::new(),
        equipment_actions: Vec::new(),
        command_spell_actions: Vec::new(),
        enemy_target: None,
        attack_priority: Vec::new(),
    }
}

fn test_advanced_scene(id: &str) -> AdvancedBattleScene {
    AdvancedBattleScene {
        id: id.into(),
        enemy_target: None,
        main_output: None,
        grand_auto_order_change: None,
        command_conditions: Vec::new(),
        control_actions: Vec::new(),
        turns: Vec::new(),
        startup_actions: Vec::new(),
        rules: Vec::new(),
    }
}

#[test]
fn config_export_package_contains_selected_projects_and_scenes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let projects = vec![
        test_project("project-1", "第一套", false),
        test_project("project-2", "第二套", true),
    ];
    write_projects_to_path(&root.join("projects.json"), &projects).unwrap();
    write_battle_scenes_to_root(root, "project-1", &[test_battle_scene("battle-1")]).unwrap();
    write_advanced_battle_scenes_to_root(root, "project-2", &[test_advanced_scene("advanced-1")])
        .unwrap();

    let package = export_package_for_project_ids(root, &[String::from("project-2")]).unwrap();

    assert_eq!(package.schema_version, 1);
    assert_eq!(package.configs.len(), 1);
    assert_eq!(package.configs[0].project.id, "project-2");
    assert!(package.configs[0].battle_scenes.is_empty());
    assert_eq!(package.configs[0].advanced_battle_scenes.len(), 1);
}

#[test]
fn config_export_selected_across_groups_round_trips_through_import_preview() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let projects = vec![
        test_project("project-1", "第一套", false),
        test_project("project-2", "第二套", false),
        test_project("project-3", "第三套", true),
    ];
    write_projects_to_path(&root.join("projects.json"), &projects).unwrap();
    write_project_catalog_to_path(
        &root.join("project_catalog.json"),
        &ProjectCatalog {
            schema_version: 1,
            groups: vec![
                ProjectGroup {
                    id: "weekly".into(),
                    name: "周回".into(),
                    project_ids: vec!["project-1".into(), "project-2".into()],
                },
                ProjectGroup {
                    id: "event".into(),
                    name: "活动".into(),
                    project_ids: vec!["project-3".into()],
                },
            ],
            ungrouped_project_ids: Vec::new(),
        },
    )
    .unwrap();
    write_battle_scenes_to_root(root, "project-1", &[test_battle_scene("battle-1")]).unwrap();
    write_advanced_battle_scenes_to_root(root, "project-3", &[test_advanced_scene("advanced-1")])
        .unwrap();

    let package = export_package_for_project_ids(
        root,
        &[String::from("project-1"), String::from("project-3")],
    )
    .unwrap();
    let archive_path = root.join("selected.mashconfig.zip");
    write_config_package_zip(&package, &archive_path).unwrap();

    let preview = preview_config_import_from_path(root, &archive_path).unwrap();

    assert_eq!(package.configs.len(), 2);
    assert_eq!(
        package
            .configs
            .iter()
            .map(|config| config.project.id.as_str())
            .collect::<Vec<_>>(),
        vec!["project-1", "project-3"]
    );
    assert_eq!(preview.valid_configs.len(), 2);
    assert_eq!(
        preview
            .valid_configs
            .iter()
            .map(|config| config.source_name.as_str())
            .collect::<Vec<_>>(),
        vec!["第一套", "第三套"]
    );
    assert_eq!(preview.valid_configs[0].battle_scene_count, 1);
    assert_eq!(preview.valid_configs[1].advanced_battle_scene_count, 1);
}

#[test]
fn exportable_config_sections_follow_saved_group_and_team_order() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let projects = vec![
        test_project("project-1", "第一套", false),
        test_project("project-2", "第二套", true),
        test_project("project-3", "第三套", false),
        test_project("project-4", "第四套", false),
    ];
    write_projects_to_path(&root.join("projects.json"), &projects).unwrap();
    write_project_catalog_to_path(
        &root.join("project_catalog.json"),
        &ProjectCatalog {
            schema_version: 1,
            groups: vec![
                ProjectGroup {
                    id: "weekly".into(),
                    name: "周回".into(),
                    project_ids: vec!["project-2".into(), "project-1".into()],
                },
                ProjectGroup {
                    id: "event".into(),
                    name: "活动".into(),
                    project_ids: vec!["project-3".into()],
                },
            ],
            ungrouped_project_ids: vec!["project-4".into()],
        },
    )
    .unwrap();

    let exportable = exportable_configs_from_root(root).unwrap();

    assert_eq!(exportable.catalog_warning, None);
    assert_eq!(
        exportable
            .sections
            .iter()
            .map(|section| (section.group_id.as_deref(), section.name.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (None, "未分组"),
            (Some("weekly"), "周回"),
            (Some("event"), "活动"),
        ]
    );
    assert_eq!(
        exportable.sections[0]
            .configs
            .iter()
            .map(|config| config.id.as_str())
            .collect::<Vec<_>>(),
        vec!["project-4"]
    );
    assert_eq!(
        exportable.sections[1]
            .configs
            .iter()
            .map(|config| config.id.as_str())
            .collect::<Vec<_>>(),
        vec!["project-2", "project-1"]
    );
}

#[test]
fn exportable_config_sections_fallback_to_ungrouped_when_catalog_is_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write_projects_to_path(
        &root.join("projects.json"),
        &[test_project("project-1", "第一套", false)],
    )
    .unwrap();

    let exportable = exportable_configs_from_root(root).unwrap();

    assert_eq!(exportable.catalog_warning, None);
    assert!(exportable.sections[0].group_id.is_none());
    assert_eq!(exportable.sections[0].configs[0].id, "project-1");
}

#[test]
fn exportable_config_sections_warn_and_fallback_when_catalog_is_unreadable() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write_projects_to_path(
        &root.join("projects.json"),
        &[test_project("project-1", "第一套", false)],
    )
    .unwrap();
    let catalog_path = root.join("project_catalog.json");
    fs::write(&catalog_path, "{not valid json").unwrap();

    let exportable = exportable_configs_from_root(root).unwrap();

    assert!(exportable
        .catalog_warning
        .as_deref()
        .unwrap()
        .contains("队伍分组读取失败"));
    assert!(exportable.sections[0].group_id.is_none());
    assert_eq!(exportable.sections[0].configs[0].id, "project-1");
    assert_eq!(fs::read_to_string(catalog_path).unwrap(), "{not valid json");
}

#[test]
fn config_export_timestamp_uses_filename_friendly_utc_format() {
    assert_eq!(format_unix_timestamp_utc(0), "19700101-000000");
    assert_eq!(format_unix_timestamp_utc(1_704_067_199), "20231231-235959");
}

#[test]
fn config_import_preview_reports_valid_and_invalid_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write_projects_to_path(
        &root.join("projects.json"),
        &[test_project("existing", "第一套", false)],
    )
    .unwrap();
    let path = root.join("import.mashconfig.json");
    let valid_project = serde_json::to_value(test_project("source", "第一套", false)).unwrap();
    fs::write(
        &path,
        serde_json::json!({
            "schemaVersion": 1,
            "exportedAt": "test",
            "configs": [
                {
                    "project": valid_project,
                    "battleScenes": [test_battle_scene("battle-1")],
                    "advancedBattleScenes": []
                },
                {
                    "project": { "id": "broken", "name": "" },
                    "battleScenes": []
                }
            ]
        })
        .to_string(),
    )
    .unwrap();

    let preview = preview_config_import_from_path(root, &path).unwrap();

    assert_eq!(preview.valid_configs.len(), 1);
    assert_eq!(preview.valid_configs[0].source_name, "第一套");
    assert_eq!(preview.valid_configs[0].target_name, "第一套（导入）");
    assert_eq!(preview.valid_configs[0].battle_scene_count, 1);
    assert_eq!(preview.invalid_items.len(), 1);
}

#[test]
fn config_import_appends_copies_with_new_ids_and_unique_names() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write_projects_to_path(
        &root.join("projects.json"),
        &[
            test_project("existing-1", "第一套", false),
            test_project("existing-2", "第一套（导入）", false),
        ],
    )
    .unwrap();
    let package = ConfigExportPackage {
        schema_version: 1,
        exported_at: "test".into(),
        app_version: None,
        configs: vec![ConfigExportEntry {
            project: test_project("source", "第一套", false),
            battle_scenes: vec![test_battle_scene("battle-1")],
            advanced_battle_scenes: vec![test_advanced_scene("advanced-1")],
        }],
    };
    let zip_path = root.join("import.mashconfig.zip");
    write_config_package_zip(&package, &zip_path).unwrap();

    let result = import_configurations_from_path(root, &zip_path, &[String::from("0")]).unwrap();

    assert_eq!(result.imported_projects.len(), 1);
    let imported = &result.imported_projects[0];
    assert_ne!(imported.id, "source");
    assert_eq!(imported.name, "第一套（导入 2）");
    let projects = read_projects_from_path(&root.join("projects.json")).unwrap();
    assert_eq!(projects.len(), 3);
    assert_eq!(
        load_battle_scenes_from_root(root, &imported.id)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        load_advanced_battle_scenes_from_root(root, &imported.id)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn config_import_only_imports_selected_keys() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write_projects_to_path(&root.join("projects.json"), &[]).unwrap();
    let package = ConfigExportPackage {
        schema_version: 1,
        exported_at: "test".into(),
        app_version: None,
        configs: vec![
            ConfigExportEntry {
                project: test_project("source-1", "第一套", false),
                battle_scenes: vec![test_battle_scene("battle-1")],
                advanced_battle_scenes: Vec::new(),
            },
            ConfigExportEntry {
                project: test_project("source-2", "第二套", true),
                battle_scenes: Vec::new(),
                advanced_battle_scenes: vec![test_advanced_scene("advanced-1")],
            },
        ],
    };
    let zip_path = root.join("import.mashconfig.zip");
    write_config_package_zip(&package, &zip_path).unwrap();

    let result = import_configurations_from_path(root, &zip_path, &[String::from("1")]).unwrap();

    assert_eq!(result.imported_projects.len(), 1);
    assert_eq!(result.imported_projects[0].name, "第二套（导入）");
    let projects = read_projects_from_path(&root.join("projects.json")).unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(
        load_advanced_battle_scenes_from_root(root, &result.imported_projects[0].id)
            .unwrap()
            .len(),
        1
    );
    assert!(
        load_battle_scenes_from_root(root, &result.imported_projects[0].id)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn config_import_rejects_malformed_json_and_missing_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let bad_json = root.join("bad.mashconfig.json");
    fs::write(&bad_json, "{").unwrap();
    assert!(preview_config_import_from_path(root, &bad_json)
        .unwrap_err()
        .contains("有效 JSON"));
    assert!(export_package_for_project_ids(root, &[])
        .unwrap_err()
        .contains("请选择"));
    assert!(import_configurations_from_path(root, &bad_json, &[])
        .unwrap_err()
        .contains("请选择"));
    assert!(
        export_package_for_project_ids(root, &[String::from("missing")])
            .unwrap_err()
            .contains("未找到配置")
    );
}
