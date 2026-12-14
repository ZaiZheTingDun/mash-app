use super::*;

#[test]
fn import_asset_bundle_from_zip_path_accepts_assets_wrapper() {
    let tmp = tempfile::tempdir().unwrap();
    let zip_path = tmp.path().join("bundle.zip");
    fs::write(
        &zip_path,
        build_zip(&[
            ("assets/assets-version.json", br#"{"version":2}"#),
            ("assets/servants/1/", b""),
            ("assets/servants/1/narrow_servant_4.png", b"portrait"),
            ("assets/ces/2/card_ce.png", b"ce"),
        ]),
    )
    .unwrap();

    let result = import_asset_bundle_from_zip_path(&zip_path, &tmp.path().join("installed"))
        .expect("import should succeed");

    assert!(result.imported_servants);
    assert!(result.imported_craft_essences);
    assert_eq!(result.servant_files, 1);
    assert_eq!(result.craft_essence_files, 1);
    assert!(tmp
        .path()
        .join("installed")
        .join("servants")
        .join("1")
        .join("narrow_servant_4.png")
        .is_file());
    assert!(tmp
        .path()
        .join("installed")
        .join("ces")
        .join("2")
        .join("card_ce.png")
        .is_file());
}

#[test]
fn import_asset_bundle_from_zip_path_writes_nested_version_record() {
    let tmp = tempfile::tempdir().unwrap();
    let install_root = tmp.path().join("installed");
    let zip_path = tmp.path().join("bundle.zip");
    fs::write(
        &zip_path,
        build_zip(&[
            ("assets/assets-version.json", br#"{"version":2}"#),
            ("assets/servants/1/narrow_servant_4.png", b"portrait"),
            ("assets/ces/2/card_ce.png", b"ce"),
        ]),
    )
    .unwrap();

    import_asset_bundle_from_zip_path(&zip_path, &install_root).unwrap();

    assert_eq!(read_asset_version(&install_root).unwrap().version, 2);
}

#[test]
fn import_asset_bundle_from_zip_path_writes_root_version_record() {
    let tmp = tempfile::tempdir().unwrap();
    let install_root = tmp.path().join("installed");
    let zip_path = tmp.path().join("bundle.zip");
    fs::write(
        &zip_path,
        build_zip(&[
            ("assets-version.json", br#"{"version":2}"#),
            ("servants/1/narrow_servant_4.png", b"portrait"),
            ("ces/2/card_ce.png", b"ce"),
        ]),
    )
    .unwrap();

    import_asset_bundle_from_zip_path(&zip_path, &install_root).unwrap();

    assert_eq!(read_asset_version(&install_root).unwrap().version, 2);
}

#[test]
fn import_asset_bundle_from_zip_path_rejects_missing_version_record() {
    let tmp = tempfile::tempdir().unwrap();
    let install_root = tmp.path().join("installed");
    let zip_path = tmp.path().join("bundle.zip");
    fs::write(
        &zip_path,
        build_zip(&[
            ("servants/1/narrow_servant_4.png", b"portrait"),
            ("ces/2/card_ce.png", b"ce"),
        ]),
    )
    .unwrap();

    let err = import_asset_bundle_from_zip_path(&zip_path, &install_root).unwrap_err();

    assert_eq!(err, "文件不是素材包文件");
    assert!(!asset_version_path(&install_root).exists());
    assert!(!install_root.join("servants").exists());
    assert!(!install_root.join("ces").exists());
}

#[test]
fn import_asset_bundle_from_zip_path_honors_cancellation() {
    let tmp = tempfile::tempdir().unwrap();
    let install_root = tmp.path().join("installed");
    let zip_path = tmp.path().join("bundle.zip");
    fs::write(
        &zip_path,
        build_zip(&[
            ("assets-version.json", br#"{"version":2}"#),
            ("servants/1/narrow_servant_4.png", b"portrait"),
            ("ces/2/card_ce.png", b"ce"),
        ]),
    )
    .unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(true);

    let err = import_asset_bundle_from_zip_path_with_cancel(&zip_path, &install_root, &cancel)
        .unwrap_err();

    assert_eq!(err, "导入已取消");
    assert!(!asset_version_path(&install_root).exists());
    assert!(!install_root.join("servants").exists());
    assert!(!install_root.join("ces").exists());
}

#[test]
fn import_asset_bundle_from_zip_path_rejects_invalid_version_record() {
    let tmp = tempfile::tempdir().unwrap();
    let install_root = tmp.path().join("installed");
    let zip_path = tmp.path().join("bundle.zip");
    fs::write(
        &zip_path,
        build_zip(&[
            ("assets/assets-version.json", br#"{"version":"bad"}"#),
            ("assets/servants/1/narrow_servant_4.png", b"portrait"),
            ("assets/ces/2/card_ce.png", b"ce"),
        ]),
    )
    .unwrap();

    let err = import_asset_bundle_from_zip_path(&zip_path, &install_root).unwrap_err();

    assert!(err.contains("解析素材包版本记录失败"));
    assert!(!asset_version_path(&install_root).exists());
    assert!(!install_root.join("servants").exists());
    assert!(!install_root.join("ces").exists());
}

#[test]
fn import_asset_bundle_from_zip_path_replaces_existing_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let install_root = tmp.path().join("installed");
    let existing = install_root.join("servants").join("1");
    fs::create_dir_all(&existing).unwrap();
    fs::write(existing.join("old.png"), b"old").unwrap();

    let zip_path = tmp.path().join("bundle.zip");
    fs::write(
        &zip_path,
        build_zip(&[
            ("assets-version.json", br#"{"version":2}"#),
            ("servants/1/new.png", b"new"),
        ]),
    )
    .unwrap();

    let result =
        import_asset_bundle_from_zip_path(&zip_path, &install_root).expect("import should work");

    assert!(result.imported_servants);
    assert_eq!(result.servant_files, 1);
    assert!(!install_root
        .join("servants")
        .join("1")
        .join("old.png")
        .exists());
    assert!(install_root
        .join("servants")
        .join("1")
        .join("new.png")
        .is_file());
}

#[test]
fn import_asset_bundle_from_zip_path_rejects_zip_without_asset_dirs() {
    let tmp = tempfile::tempdir().unwrap();
    let zip_path = tmp.path().join("bundle.zip");
    fs::write(
        &zip_path,
        build_zip(&[
            ("assets-version.json", br#"{"version":2}"#),
            ("docs/readme.txt", b"no assets"),
        ]),
    )
    .unwrap();

    let err = import_asset_bundle_from_zip_path(&zip_path, &tmp.path().join("installed"))
        .expect_err("import should fail");
    assert!(err.contains("servants/ces/icons/skills/mystic-codes"));
}

#[test]
fn asset_bundle_status_requires_servants_and_craft_essences() {
    let tmp = tempfile::tempdir().unwrap();
    let assets_root = tmp.path().join("assets");
    let app_manifest = build_assets_app_manifest(2);
    let missing = asset_bundle_status_from_root(&assets_root, &app_manifest);
    assert!(!missing.installed);
    assert!(!missing.imported_servants);
    assert!(!missing.imported_craft_essences);
    assert_eq!(missing.current_version, None);

    fs::create_dir_all(assets_root.join("servants").join("1")).unwrap();
    fs::write(
        assets_root
            .join("servants")
            .join("1")
            .join("face_servant_1.png"),
        b"face",
    )
    .unwrap();
    let partial = asset_bundle_status_from_root(&assets_root, &app_manifest);
    assert!(!partial.installed);
    assert!(partial.imported_servants);
    assert!(!partial.imported_craft_essences);
    assert_eq!(partial.servant_files, 1);
    assert_eq!(partial.current_version, Some(1));

    fs::create_dir_all(assets_root.join("ces").join("2")).unwrap();
    fs::write(assets_root.join("ces").join("2").join("card_ce.png"), b"ce").unwrap();
    let stale = asset_bundle_status_from_root(&assets_root, &app_manifest);
    assert!(!stale.installed);
    assert_eq!(stale.servant_files, 1);
    assert_eq!(stale.craft_essence_files, 1);
    assert_eq!(stale.current_version, Some(1));
    assert_eq!(stale.target_version, Some(2));
    assert!(stale.update_available);
    assert_eq!(stale.update_download_size, 0);
    assert_eq!(stale.update_plan, "pending");
    assert_eq!(stale.remote_latest_version, None);

    write_asset_version(&assets_root, 2).unwrap();
    let installed = asset_bundle_status_from_root(&assets_root, &app_manifest);
    assert!(installed.installed);
    assert_eq!(installed.current_version, Some(2));
    assert_eq!(installed.target_version, None);
    assert!(!installed.update_available);

    write_asset_version(&assets_root, 3).unwrap();
    let newer = asset_bundle_status_from_root(&assets_root, &app_manifest);
    assert!(newer.installed);
    assert_eq!(newer.current_version, Some(3));
    assert_eq!(newer.target_version, None);
    assert!(!newer.update_available);
}

#[test]
fn self_check_asset_group_reports_empty_missing_dirs() {
    let tmp = tempfile::tempdir().unwrap();
    let status = scan_self_check_asset_group(&tmp.path().join("servants"));

    assert_eq!(status.entries, 0);
    assert!(!status.has_image);
    assert!(!status.has_json);
}

#[test]
fn self_check_asset_group_counts_only_top_level_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let servants = tmp.path().join("servants");
    fs::create_dir_all(servants.join("1").join("nested")).unwrap();
    fs::create_dir_all(servants.join("2")).unwrap();
    fs::write(servants.join("1").join("face_servant_1.png"), b"png").unwrap();
    fs::write(servants.join("1").join("nested").join("extra.json"), b"{}").unwrap();
    fs::write(servants.join("loose.json"), b"{}").unwrap();

    let status = scan_self_check_asset_group(&servants);

    assert_eq!(status.entries, 2);
    assert!(status.has_image);
    assert!(status.has_json);
}

#[test]
fn self_check_asset_group_scans_servants_and_ces_independently() {
    let tmp = tempfile::tempdir().unwrap();
    let assets_root = tmp.path().join("assets");
    let servants = assets_root.join("servants");
    let ces = assets_root.join("ces");
    fs::create_dir_all(servants.join("1")).unwrap();
    fs::create_dir_all(ces.join("10")).unwrap();
    fs::write(servants.join("1").join("servant.json"), b"{}").unwrap();
    fs::write(ces.join("10").join("card_ce.webp"), b"webp").unwrap();

    let servant_status = scan_self_check_asset_group(&servants);
    let ce_status = scan_self_check_asset_group(&ces);

    assert_eq!(servant_status.entries, 1);
    assert!(!servant_status.has_image);
    assert!(servant_status.has_json);
    assert_eq!(ce_status.entries, 1);
    assert!(ce_status.has_image);
    assert!(!ce_status.has_json);
}

fn build_assets_app_manifest(version: u32) -> AssetsAppManifest {
    parse_assets_app_manifest(&format!(
        r#"{{
                "assetsVersion": {version},
                "latestUrl": "https://mash.xiaotongx.com/mash/assets/latest.json"
            }}"#
    ))
    .unwrap()
}

#[test]
fn cleanup_replaced_asset_trees_removes_only_asset_replaced_dirs() {
    let tmp = tempfile::tempdir().unwrap();
    let assets_root = tmp.path().join("assets");
    fs::create_dir_all(assets_root.join("servants.replaced-old")).unwrap();
    fs::create_dir_all(assets_root.join("ces.replaced-old")).unwrap();
    fs::create_dir_all(assets_root.join("servants")).unwrap();
    fs::create_dir_all(assets_root.join("other.replaced-old")).unwrap();
    fs::write(assets_root.join("servants.replaced-file"), b"file").unwrap();

    cleanup_replaced_asset_trees(&assets_root);

    assert!(!assets_root.join("servants.replaced-old").exists());
    assert!(!assets_root.join("ces.replaced-old").exists());
    assert!(assets_root.join("servants").is_dir());
    assert!(assets_root.join("other.replaced-old").is_dir());
    assert!(assets_root.join("servants.replaced-file").is_file());
}

#[test]
fn install_asset_zip_merge_copies_json_and_png_without_deleting_old_files() {
    let tmp = tempfile::tempdir().unwrap();
    let assets_root = tmp.path().join("assets");
    fs::create_dir_all(assets_root.join("servants").join("1")).unwrap();
    fs::write(
        assets_root.join("servants").join("1").join("old.png"),
        b"old",
    )
    .unwrap();
    let zip_path = tmp.path().join("patch.zip");
    fs::write(
        &zip_path,
        build_zip(&[
            ("assets/servants/1/servant.json", br#"{"name":"test"}"#),
            ("assets/servants/1/new.png", b"new"),
            ("assets/ces/2/card_ce.png", b"ce"),
        ]),
    )
    .unwrap();

    let stats = install_asset_zip_merge(&zip_path, &assets_root, &std::sync::atomic::AtomicBool::new(false)).unwrap();

    assert_eq!(stats.files, 3);
    assert!(assets_root
        .join("servants")
        .join("1")
        .join("old.png")
        .is_file());
    assert!(assets_root
        .join("servants")
        .join("1")
        .join("servant.json")
        .is_file());
    assert!(assets_root
        .join("servants")
        .join("1")
        .join("new.png")
        .is_file());
    assert!(assets_root
        .join("ces")
        .join("2")
        .join("card_ce.png")
        .is_file());
}
