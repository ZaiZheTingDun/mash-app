use super::*;

#[test]
fn malformed_projects_file_is_reported_without_overwriting_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("projects.json");
    fs::write(&path, "{broken").unwrap();

    let error = read_projects_from_path(&path).unwrap_err();

    assert!(error.contains("项目配置格式错误"));
    assert_eq!(fs::read_to_string(path).unwrap(), "{broken");
}

#[test]
fn copy_project_dir_recursively_copies_saved_project_files() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    let nested = src.join("nested");
    let dst = tmp.path().join("dst");
    fs::create_dir_all(&nested).unwrap();
    fs::write(src.join("battle_scenes.json"), br#"[{"id":"scene-1"}]"#).unwrap();
    fs::write(nested.join("notes.json"), br#"{"ok":true}"#).unwrap();

    copy_project_dir(&src, &dst).unwrap();

    assert_eq!(
        fs::read_to_string(dst.join("battle_scenes.json")).unwrap(),
        r#"[{"id":"scene-1"}]"#
    );
    assert_eq!(
        fs::read_to_string(dst.join("nested").join("notes.json")).unwrap(),
        r#"{"ok":true}"#
    );
}

#[test]
fn missing_project_catalog_places_existing_projects_in_ungrouped() {
    let tmp = tempfile::tempdir().unwrap();
    let projects = vec![
        new_project("Alpha".to_string(), false, GrandClass::Saber),
        new_project("Beta".to_string(), false, GrandClass::Saber),
    ];

    let catalog =
        read_project_catalog_from_path(&tmp.path().join("missing.json"), &projects).unwrap();

    assert!(catalog.groups.is_empty());
    assert_eq!(
        catalog.ungrouped_project_ids,
        projects
            .iter()
            .map(|project| project.id.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn malformed_project_catalog_is_reported_without_overwriting_the_file() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("project_catalog.json");
    fs::write(&path, "{not valid json").unwrap();

    let error = read_project_catalog_from_path(&path, &[]).unwrap_err();

    assert!(error.contains("项目目录文件格式错误"));
    assert_eq!(fs::read_to_string(path).unwrap(), "{not valid json");
}

#[test]
fn project_catalog_write_atomically_replaces_existing_contents() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("project_catalog.json");
    fs::write(&path, "old contents").unwrap();
    let catalog = ProjectCatalog {
        schema_version: 1,
        groups: vec![ProjectGroup {
            id: "weekly".to_string(),
            name: "周回".to_string(),
            project_ids: vec!["alpha".to_string()],
        }],
        ungrouped_project_ids: vec!["beta".to_string()],
    };

    write_project_catalog_to_path(&path, &catalog).unwrap();

    let saved: ProjectCatalog = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved, catalog);
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
}

#[test]
fn project_catalog_normalization_repairs_duplicates_and_orphans() {
    let projects = vec![
        new_project("Alpha".to_string(), false, GrandClass::Saber),
        new_project("Beta".to_string(), false, GrandClass::Saber),
        new_project("Gamma".to_string(), false, GrandClass::Saber),
    ];
    let catalog = ProjectCatalog {
        schema_version: 99,
        groups: vec![
            ProjectGroup {
                id: "weekly".to_string(),
                name: "  周回  ".to_string(),
                project_ids: vec![
                    projects[0].id.clone(),
                    projects[0].id.clone(),
                    "missing".to_string(),
                ],
            },
            ProjectGroup {
                id: "weekly".to_string(),
                name: "重复 ID".to_string(),
                project_ids: vec![projects[1].id.clone()],
            },
        ],
        ungrouped_project_ids: vec![projects[0].id.clone(), projects[1].id.clone()],
    };

    let normalized = normalize_project_catalog(catalog, &projects);

    assert_eq!(normalized.schema_version, 1);
    assert_eq!(normalized.groups.len(), 1);
    assert_eq!(normalized.groups[0].name, "周回");
    assert_eq!(
        normalized.groups[0].project_ids,
        vec![projects[0].id.clone()]
    );
    assert_eq!(
        normalized.ungrouped_project_ids,
        vec![projects[1].id.clone(), projects[2].id.clone()]
    );
}

#[test]
fn moving_and_deleting_project_groups_preserves_projects() {
    let mut catalog = ProjectCatalog {
        schema_version: 1,
        groups: vec![ProjectGroup {
            id: "weekly".to_string(),
            name: "周回".to_string(),
            project_ids: vec!["alpha".to_string()],
        }],
        ungrouped_project_ids: vec!["beta".to_string()],
    };

    insert_project_into_catalog(&mut catalog, "beta".to_string(), Some("weekly")).unwrap();
    assert!(catalog.ungrouped_project_ids.is_empty());
    assert_eq!(catalog.groups[0].project_ids, vec!["alpha", "beta"]);

    let removed = catalog.groups.remove(0);
    catalog.ungrouped_project_ids.extend(removed.project_ids);
    assert_eq!(catalog.ungrouped_project_ids, vec!["alpha", "beta"]);
}

#[test]
fn catalog_reorder_requires_each_current_id_exactly_once() {
    let mut ids = vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()];

    reorder_catalog_ids(
        &mut ids,
        vec!["gamma".to_string(), "alpha".to_string(), "beta".to_string()],
        "队伍",
    )
    .unwrap();
    assert_eq!(ids, vec!["gamma", "alpha", "beta"]);

    assert!(reorder_catalog_ids(
        &mut ids,
        vec!["gamma".to_string(), "gamma".to_string(), "beta".to_string()],
        "队伍",
    )
    .is_err());
    assert_eq!(ids, vec!["gamma", "alpha", "beta"]);
}
