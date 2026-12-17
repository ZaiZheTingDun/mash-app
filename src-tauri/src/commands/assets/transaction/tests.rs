use super::*;
use crate::profiles::shared_resources::{asset_change_revision, write_change, Resource};

fn put(root: &Path, relative: &str, data: &[u8]) -> PathBuf {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, data).unwrap();
    path
}

fn status(root: &Path) -> AssetBundleStatus {
    let mut manifest = parse_assets_app_manifest(ASSETS_MANIFEST_JSON).unwrap();
    manifest.assets_version = 24;
    asset_bundle_status_from_root(root, &manifest)
}

#[test]
fn failed_file_move_restores_replaced_added_and_deleted_files_before_retry() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let prepared = tempfile::tempdir_in(root).unwrap();
    let old = put(root, "ces/keep", b"v23");
    let stale = put(root, "icons/remove", b"old");
    let last = put(root, "servants/last", b"v23-last");
    write_asset_version(root, 23).unwrap();
    let changes = Changes::from([
        (
            "ces/keep".into(),
            Some(put(prepared.path(), "ces/keep", b"v24")),
        ),
        (
            "icons/nested/new/added".into(),
            Some(put(prepared.path(), "icons/nested/new/added", b"new")),
        ),
        ("icons/remove".into(), None),
        (
            "servants/last".into(),
            Some(prepared.path().join("servants/last")),
        ),
    ]);

    // The last staged file disappeared after validation, while earlier changes
    // and the move of the original last file have already taken effect.
    let error = commit_changes(root, changes.clone(), 24, || Ok(())).unwrap_err();
    assert!(error.contains("移动素材失败"), "{error}");
    assert_eq!(fs::read(&old).unwrap(), b"v23");
    assert_eq!(fs::read(&stale).unwrap(), b"old");
    assert_eq!(fs::read(&last).unwrap(), b"v23-last");
    assert!(!root.join("icons/nested").exists());
    assert_eq!(status(root).current_version, Some(23));
    assert!(status(root).update_available);

    put(prepared.path(), "servants/last", b"v24-last");
    commit_changes(root, changes, 24, || Ok(())).unwrap();
    assert_eq!(fs::read(old).unwrap(), b"v24");
    assert!(!stale.exists());
    assert_eq!(fs::read(last).unwrap(), b"v24-last");
    assert_eq!(
        fs::read(root.join("icons/nested/new/added")).unwrap(),
        b"new"
    );
    assert!(status(root).installed);
}

#[test]
fn failed_version_publication_restores_whole_trees_and_removes_new_tree() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let old = put(root, "ces/old", b"only-in-v24");
    let untouched = put(root, "servants/keep", b"unrelated");
    let version = put(
        root,
        "assets-version.json",
        br#"{ "version": 24, "extra": 7 }"#,
    );
    let bytes = fs::read(&version).unwrap();
    let prepared = tempfile::tempdir_in(root).unwrap();
    put(prepared.path(), "ces/new", b"new");
    put(prepared.path(), "icons/new", b"icon");
    let changes = Changes::from([
        ("ces".into(), Some(prepared.path().join("ces"))),
        ("icons".into(), Some(prepared.path().join("icons"))),
    ]);
    let before = InstallState::capture(root);
    let error = apply(
        root,
        changes,
        || Ok(()),
        || {
            assert!(!old.exists());
            assert_eq!(fs::read(root.join("ces/new")).unwrap(), b"new");
            assert_eq!(fs::read(root.join("icons/new")).unwrap(), b"icon");
            assert_eq!(status(root).current_version, None);
            Err("version write failed".into())
        },
    )
    .unwrap_err();

    before.notify_if_changed(false, || {
        panic!("clean rollback must not invalidate other accounts")
    });
    assert_eq!(error, "version write failed");
    assert_eq!(fs::read(version).unwrap(), bytes);
    assert_eq!(fs::read(old).unwrap(), b"only-in-v24");
    assert_eq!(fs::read(untouched).unwrap(), b"unrelated");
    assert!(!root.join("ces/new").exists());
    assert!(!root.join("icons").exists());
    assert!(status(root).installed);
}

#[test]
fn cancellation_after_publication_restores_raw_version_or_legacy_absence() {
    for version in [None, Some(br#"{ "version": 23, "extra": 7 }"#.as_slice())] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let old = put(root, "servants/old", b"old");
        put(root, "ces/keep", b"keep");
        if let Some(record) = version {
            put(root, "assets-version.json", record);
        }
        let cancel = AtomicBool::new(false);
        let error = apply(
            root,
            Changes::from([("servants/old".into(), None)]),
            || ensure_download_not_cancelled(&cancel),
            || {
                write_asset_version(root, 24)?;
                cancel.store(true, Ordering::Relaxed);
                Ok(())
            },
        )
        .unwrap_err();

        assert!(error.contains("已取消"), "{error}");
        assert_eq!(fs::read(old).unwrap(), b"old");
        assert_eq!(fs::read(asset_version_path(root)).ok().as_deref(), version);
        assert_eq!(
            status(root).current_version,
            Some(if version.is_some() { 23 } else { 1 })
        );
        assert!(status(root).update_available);
    }
}

#[test]
fn failed_restoration_retains_backup_and_hides_version_until_full_retry_succeeds() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let original = put(root, "icons/old", b"save me");
    put(root, "servants/keep", b"old");
    put(root, "ces/keep", b"old");
    write_asset_version(root, 24).unwrap();
    let before = InstallState::capture(root);
    let error = apply(
        root,
        Changes::from([("icons/old".into(), None)]),
        || Ok(()),
        || {
            // A conflicting directory prevents the backed-up file from being put back.
            fs::create_dir(&original).unwrap();
            Err("下载已取消".into())
        },
    )
    .unwrap_err();

    before.notify_if_changed(false, || write_change(root, Resource::Assets));
    let revision =
        asset_change_revision(root).expect("other accounts must refresh after rollback failure");
    assert!(
        error.contains("恢复未完成") && error.contains("重新安装"),
        "{error}"
    );
    assert!(!error.contains("已取消"));
    let backup = fs::read_dir(root)
        .unwrap()
        .flatten()
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".assets-backup-")
        })
        .unwrap()
        .path();
    assert!(error.contains(&backup.display().to_string()));
    assert_eq!(fs::read(backup.join("icons/old")).unwrap(), b"save me");
    assert_eq!(read_asset_version(&backup).unwrap().version, 24);
    assert_eq!(read_asset_version(root), None);
    let current = status(root);
    assert!(!current.installed);
    assert_eq!(current.current_version, None);
    assert!(current.update_check_error.unwrap().contains("重新安装"));

    let prepared = tempfile::tempdir_in(root).unwrap();
    let failed = Changes::from([("icons".into(), Some(prepared.path().join("missing")))]);
    let before = InstallState::capture(root);
    assert!(commit_changes(root, failed, 24, || Ok(())).is_err());
    before.notify_if_changed(false, || panic!("the incomplete state has not changed"));
    assert_eq!(status(root).current_version, None);
    put(prepared.path(), "icons/old", b"repaired");
    let before = InstallState::capture(root);
    commit(root, prepared.path(), 24, true, &AtomicBool::new(false)).unwrap();
    before.notify_if_changed(true, || write_change(root, Resource::Assets));
    assert_ne!(asset_change_revision(root).unwrap(), revision);
    assert_eq!(fs::read(original).unwrap(), b"repaired");
    let current = status(root);
    assert!(current.installed);
    assert_eq!(current.current_version, Some(24));
    assert_eq!(current.update_check_error, None);
    assert_eq!(fs::read(backup.join("icons/old")).unwrap(), b"save me");
}

#[test]
fn moving_an_incomplete_installation_does_not_publish_its_old_version() {
    let home = tempfile::tempdir().unwrap();
    let volume = tempfile::tempdir().unwrap();
    let old = home.path().join("assets");
    put(&old, "servants/keep", b"v23");
    put(&old, "ces/keep", b"v24");
    write_asset_version(&old, 24).unwrap();
    put(&old, ASSET_INCOMPLETE_MARKER, b"pending");
    let backup = put(&old, ".assets-backup-retained/ces/keep", b"saved");
    assert!(!status(&old).installed);

    crate::storage_management::migrate_test_assets(home.path(), volume.path());
    let current = crate::storage_management::checked_assets_path(home.path()).unwrap();
    let moved = status(&current);
    assert!(!moved.installed);
    assert_eq!(moved.current_version, None);
    assert!(moved.update_check_error.unwrap().contains("重新安装"));
    assert!(!current.join(".assets-backup-retained").exists());

    let prepared = tempfile::tempdir_in(&current).unwrap();
    put(prepared.path(), "servants/keep", b"v24");
    put(prepared.path(), "ces/keep", b"v24");
    commit(&current, prepared.path(), 24, true, &AtomicBool::new(false)).unwrap();
    assert_eq!(status(&current).current_version, Some(24));
    assert!(status(&current).installed);
    assert_eq!(fs::read(current.join("servants/keep")).unwrap(), b"v24");
    assert!(!status(&old).installed);
    assert_eq!(fs::read(backup).unwrap(), b"saved");
}

#[cfg(windows)]
#[test]
fn exclusively_open_file_blocks_replacement_until_handle_is_released() {
    use std::os::windows::fs::OpenOptionsExt;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let first = put(root, "ces/first", b"v23");
    let last = put(root, "servants/last", b"locked");
    write_asset_version(root, 23).unwrap();
    let prepared = tempfile::tempdir_in(root).unwrap();
    put(prepared.path(), "ces/first", b"v24");
    put(prepared.path(), "servants/last", b"replaced");
    let handle = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&last)
        .unwrap();
    let cancel = AtomicBool::new(false);
    assert!(commit(root, prepared.path(), 24, false, &cancel).is_err());
    assert_eq!(fs::read(&first).unwrap(), b"v23");
    assert_eq!(status(root).current_version, Some(23));
    assert!(status(root).update_available);
    drop(handle);
    assert_eq!(fs::read(&last).unwrap(), b"locked");
    commit(root, prepared.path(), 24, false, &cancel).unwrap();
    assert_eq!(fs::read(first).unwrap(), b"v24");
    assert_eq!(fs::read(last).unwrap(), b"replaced");
    assert!(status(root).installed);
    assert_eq!(status(root).current_version, Some(24));
}
