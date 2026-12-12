use super::*;

// --- app data identifier migration --------------------------------

#[test]
fn migrate_legacy_app_data_copies_old_identifier_when_current_is_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let legacy = tmp.path().join("com.mash.app");
    let current = tmp.path().join("com.xiaotongx.mash");
    fs::create_dir_all(legacy.join("runtime/mash-cv/code/code-v1")).unwrap();
    fs::write(legacy.join("projects.json"), b"[]").unwrap();
    fs::write(
        legacy.join("runtime/mash-cv/code/code-v1/code-version.json"),
        br#"{"version":"code-v1","platform":"darwin-aarch64"}"#,
    )
    .unwrap();

    let migrated = migrate_legacy_app_data_dir(&current, &[legacy.clone()]).unwrap();

    assert_eq!(migrated.as_deref(), Some(legacy.as_path()));
    assert!(current.join("projects.json").is_file());
    assert!(current
        .join("runtime/mash-cv/code/code-v1/code-version.json")
        .is_file());
    assert!(current.join("identifier-migration.json").is_file());
}

#[test]
fn migrate_legacy_app_data_skips_when_current_has_data() {
    let tmp = tempfile::tempdir().unwrap();
    let legacy = tmp.path().join("com.mash.app");
    let current = tmp.path().join("com.xiaotongx.mash");
    fs::create_dir_all(&legacy).unwrap();
    fs::create_dir_all(&current).unwrap();
    fs::write(legacy.join("projects.json"), b"[]").unwrap();
    fs::write(current.join("projects.json"), br#"[{"id":"new"}]"#).unwrap();

    let migrated = migrate_legacy_app_data_dir(&current, &[legacy]).unwrap();

    assert_eq!(migrated, None);
    assert_eq!(
        fs::read_to_string(current.join("projects.json")).unwrap(),
        r#"[{"id":"new"}]"#
    );
    assert!(!current.join("identifier-migration.json").exists());
}

#[test]
fn migrate_legacy_app_data_allows_empty_current_scaffolding() {
    let tmp = tempfile::tempdir().unwrap();
    let legacy = tmp.path().join("com.mash.app");
    let current = tmp.path().join("com.xiaotongx.mash");
    fs::create_dir_all(&current).unwrap();
    fs::create_dir_all(current.join("assets")).unwrap();
    let _startup_lock = crate::storage::open_lock_file(&current.join(crate::profiles::STARTUP_LOCK_FILE)).unwrap();
    let _instance_lock = crate::storage::open_lock_file(
        &current.join(crate::profiles::instance::APPLICATION_INSTANCE_DIR).join("instance.lock"),
    ).unwrap();
    fs::create_dir_all(legacy.join("runtime")).unwrap();
    fs::write(legacy.join("projects.json"), b"[]").unwrap();

    let migrated = migrate_legacy_app_data_dir(&current, &[legacy.clone()]).unwrap();

    assert_eq!(migrated.as_deref(), Some(legacy.as_path()));
    assert!(current.join("assets").is_dir());
    assert!(current.join("projects.json").is_file());
}

#[cfg(unix)]
#[test]
fn migrate_legacy_app_data_preserves_symlinks() {
    use std::os::unix::fs::symlink;

    let tmp = tempfile::tempdir().unwrap();
    let legacy = tmp.path().join("com.mash.app");
    let current = tmp.path().join("com.xiaotongx.mash");
    fs::create_dir_all(legacy.join("runtime/mash-cv/runtime/runtime-v1/lib")).unwrap();
    fs::write(
        legacy.join("runtime/mash-cv/runtime/runtime-v1/lib/real.dylib"),
        b"lib",
    )
    .unwrap();
    symlink(
        "real.dylib",
        legacy.join("runtime/mash-cv/runtime/runtime-v1/lib/link.dylib"),
    )
    .unwrap();

    migrate_legacy_app_data_dir(&current, &[legacy]).unwrap();

    let migrated_link = current.join("runtime/mash-cv/runtime/runtime-v1/lib/link.dylib");
    assert!(fs::symlink_metadata(&migrated_link)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        fs::read_link(migrated_link).unwrap(),
        PathBuf::from("real.dylib")
    );
}

// --- app UI settings ----------------------------------------------

#[test]
fn app_ui_settings_persist_active_project_id() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("app_ui_settings.json");

    let initial = read_app_ui_settings_from_path(&path).unwrap();
    assert!(initial.active_project_id.is_none());
    assert_eq!(initial.battle_start_panel, BattleStartPanel::OperationLog);

    write_app_ui_settings_to_path(
        &path,
        &AppUiSettings {
            active_project_id: Some("project-2".into()),
            theme: Some("system".into()),
            ..Default::default()
        },
    )
    .unwrap();

    let saved = read_app_ui_settings_from_path(&path).unwrap();
    assert_eq!(saved.active_project_id.as_deref(), Some("project-2"));
    assert_eq!(saved.theme.as_deref(), Some("system"));
    assert_eq!(saved.battle_start_panel, BattleStartPanel::OperationLog);
}

#[test]
fn app_ui_settings_round_trip_battle_start_panel() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("app_ui_settings.json");
    let settings = AppUiSettings {
        battle_start_panel: BattleStartPanel::RunStatus,
        ..Default::default()
    };

    write_app_ui_settings_to_path(&path, &settings).unwrap();

    let saved = read_app_ui_settings_from_path(&path).unwrap();
    assert_eq!(saved.battle_start_panel, BattleStartPanel::RunStatus);
}

#[test]
fn app_color_theme_preserves_legacy_preferences_and_defaults_to_violet() {
    let settings: AppUiSettings = serde_json::from_str(
        r#"{"activeProjectId":"existing-project","theme":"dark","battleStartPanel":"runStatus"}"#,
    )
    .unwrap();
    assert_eq!(settings.color_theme, crate::paths::AppColorTheme::Violet);
    assert_eq!(
        settings.active_project_id.as_deref(),
        Some("existing-project")
    );
    assert_eq!(settings.theme.as_deref(), Some("dark"));
    assert_eq!(settings.battle_start_panel, BattleStartPanel::RunStatus);
}

#[test]
fn app_color_themes_round_trip_on_disk_with_camel_case_wire_name() {
    use crate::paths::AppColorTheme;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("app_ui_settings.json");
    for (color_theme, wire_value) in [
        (AppColorTheme::Blue, "blue"),
        (AppColorTheme::Violet, "violet"),
        (AppColorTheme::Gold, "gold"),
    ] {
        let settings = AppUiSettings {
            color_theme,
            theme: Some("dark".into()),
            active_project_id: Some("existing-project".into()),
            ..Default::default()
        };
        write_app_ui_settings_to_path(&path, &settings).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["colorTheme"], wire_value);
        let saved = read_app_ui_settings_from_path(&path).unwrap();
        assert_eq!(saved.color_theme, color_theme);
        assert_eq!(saved.theme.as_deref(), Some("dark"));
        assert_eq!(saved.active_project_id.as_deref(), Some("existing-project"));
    }
    assert!(serde_json::from_str::<AppColorTheme>(r#""neon""#).is_err());
}

#[test]
fn app_ui_settings_round_trip_home_master_figure_id() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("app_ui_settings.json");
    let initial = read_app_ui_settings_from_path(&path).unwrap();
    assert_eq!(initial.home_master_figure_id, None);

    let settings = AppUiSettings {
        home_master_figure_id: Some(470),
        ..Default::default()
    };
    write_app_ui_settings_to_path(&path, &settings).unwrap();

    let saved = read_app_ui_settings_from_path(&path).unwrap();
    assert_eq!(saved.home_master_figure_id, Some(470));
}
