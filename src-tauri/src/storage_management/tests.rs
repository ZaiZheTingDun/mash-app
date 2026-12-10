use super::*;
use crate::packet_capture::HistoryStore;

#[test]
fn assets_migrate_with_metadata_and_preserve_original_for_cleanup() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let config = source.path().join(ASSET_CONFIG);
    let assets = source.path().join("assets");
    fs::create_dir_all(assets.join("catalogs")).unwrap();
    fs::write(assets.join("catalogs/servants.json"), b"[24]").unwrap();
    fs::write(assets.join("assets-version.json"), b"{\"version\":24}").unwrap();
    fs::write(destination.path().join("unrelated"), b"keep").unwrap();

    fs::create_dir(assets.join(".downloads")).unwrap();
    fs::write(assets.join(".downloads/asset.zip"), b"cache").unwrap();
    assert_eq!(
        migration::managed_usage(&assets, StorageKind::Assets).unwrap(),
        23
    );
    let initial = Location::default();
    let data = migration::Source::assets(assets.clone(), &initial);
    let mut progress = Vec::new();
    let migrated = migration::move_checked(
        initial,
        &config,
        destination.path(),
        "Mash-assets",
        StorageKind::Assets,
        &[data],
        |update| progress.push(update),
    )
    .unwrap();
    use migration::{Phase, Progress};
    assert_eq!(
        progress.first(),
        Some(&Progress {
            phase: Phase::Preparing,
            percent: None,
            eta_seconds: None,
        })
    );
    assert!(progress.contains(&Progress {
        phase: Phase::Copying,
        percent: Some(33),
        eta_seconds: None,
    }));
    assert!(progress.contains(&Progress {
        phase: Phase::Verifying,
        percent: Some(99),
        eta_seconds: None,
    }));
    assert_eq!(
        progress.last(),
        Some(&Progress {
            phase: Phase::Switching,
            percent: Some(99),
            eta_seconds: None,
        })
    );
    assert!(progress
        .windows(2)
        .all(|pair| pair[0].percent <= pair[1].percent));

    let active = checked_assets_path(source.path()).unwrap();
    assert_eq!(migrated.active.as_ref(), Some(&active));
    assert_eq!(
        fs::read(active.join("catalogs/servants.json")).unwrap(),
        b"[24]"
    );
    assert_eq!(
        fs::read(active.join("assets-version.json")).unwrap(),
        b"{\"version\":24}"
    );
    assert!(assets.join("catalogs/servants.json").is_file());
    assert!(destination.path().join("unrelated").is_file());

    fs::rename(&active, active.with_extension("disconnected")).unwrap();
    assert!(checked_assets_path(source.path())
        .unwrap_err()
        .contains("重新连接"));
    assert!(!active.exists());
}

#[test]
fn migration_rejects_a_staged_file_with_different_bytes() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let file = "assets-version.json";
    let config = source.path().join(ASSET_CONFIG);
    fs::write(source.path().join(file), b"original").unwrap();
    let initial = Location::default();
    let data = migration::Source::assets(source.path().to_path_buf(), &initial);
    let result = migration::move_checked(
        initial,
        &config,
        destination.path(),
        "Mash-assets",
        StorageKind::Assets,
        &[data],
        |progress| {
            if progress.phase == migration::Phase::Verifying && progress.percent == Some(33) {
                let staged = fs::read_dir(destination.path())
                    .unwrap()
                    .next()
                    .unwrap()
                    .unwrap()
                    .path();
                fs::write(staged.join(file), b"tampered").unwrap();
            }
        },
    );
    assert!(matches!(result, Err(error) if error.contains("文件复制校验失败")));
    assert_eq!(fs::read(source.path().join(file)).unwrap(), b"original");
    assert!(!config.exists());
    assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 0);
}

#[test]
fn failed_config_write_keeps_source_and_removes_the_uncommitted_copy() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    fs::write(source.path().join("assets-version.json"), b"original").unwrap();
    let blocked_config = source.path().join("blocked");
    fs::create_dir(&blocked_config).unwrap();

    let initial = Location::default();
    let data = migration::Source::assets(source.path().to_path_buf(), &initial);
    let mut last_update = None;
    assert!(migration::move_checked(
        initial,
        &blocked_config,
        destination.path(),
        "Mash-assets",
        StorageKind::Assets,
        &[data],
        |update| last_update = Some(update),
    )
    .is_err());
    assert_eq!(
        last_update,
        Some(migration::Progress {
            phase: migration::Phase::Switching,
            percent: Some(99),
            eta_seconds: None,
        })
    );
    assert!(source.path().join("assets-version.json").exists());
    assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 0);
}

#[test]
fn shared_capture_move_keeps_open_profiles_and_records_separate() {
    let root = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let profiles = [uuid::Uuid::new_v4(), uuid::Uuid::new_v4()]
        .map(|id| (id, root.path().join(id.to_string())));
    let history_ids = [
        uuid::Uuid::new_v4().to_string(),
        uuid::Uuid::new_v4().to_string(),
    ];
    let raw = r#"{"response":[{"nid":"login","resCode":"00"}],"cache":{"replaced":{"userGame":[{"costMax":114}]}}}"#;
    let stores = profiles.each_ref().map(|(id, profile)| {
        let path = profile.join("packet-capture");
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("api-keys.json"), "{}").unwrap();
        fs::write(path.join("clients.json"), "[]").unwrap();
        HistoryStore::for_profile(CaptureLocation::new(
            root.path().to_path_buf(),
            profile.clone(),
            *id,
        ))
    });
    let mut total = 0;
    for ((_, profile), id) in profiles.iter().zip(&history_ids) {
        let path = profile.join("packet-capture");
        write_legacy_capture(&path, id, raw);
        total += fs::metadata(path.join(format!("{id}.json"))).unwrap().len();
    }
    assert_eq!(
        captures::usage(&Location::default(), &profiles).unwrap(),
        total
    );
    stores[0].sync(&Default::default()).unwrap();

    let lease = captures::reserve_read(root.path()).unwrap();
    assert!(captures::reserve_move(root.path()).is_err());
    drop(lease);
    captures::relocate(root.path(), &profiles, destination.path(), |_| {}).unwrap();
    let shared = load(&root.path().join(captures::CONFIG)).unwrap();
    let active = shared.active.as_ref().unwrap();
    assert_eq!(shared.backups.len(), profiles.len());
    assert!(captures::usage(&shared, &profiles).unwrap() >= total);
    for (index, ((id, profile), store)) in profiles.iter().zip(&stores).enumerate() {
        let history = active.join(id.to_string());
        assert!(history
            .join(format!("{}.json", history_ids[index]))
            .is_file());
        assert!(!history.join("api-keys.json").exists());
        let original = profile.join("packet-capture");
        let file = format!("{}.json", history_ids[index]);
        assert_eq!(
            fs::read(original.join(&file)).unwrap(),
            fs::read(history.join(&file)).unwrap()
        );
        assert!(original.join("api-keys.json").is_file());
        assert!(profile.join("packet-capture/clients.json").is_file());
        assert_eq!(store.body(&history_ids[index]).unwrap(), raw);
        assert!(store.body(&history_ids[1 - index]).is_err());
        assert_eq!(
            store
                .account_inventory(&history_ids[index], crate::Server::Jp)
                .unwrap()
                .cost_max,
            Some(114)
        );
        assert_eq!(store.autofill_sources(crate::Server::Jp).unwrap().len(), 1);
    }
    let disconnected = active.with_extension("disconnected");
    fs::rename(active, &disconnected).unwrap();
    assert!(stores[0]
        .body(&history_ids[0])
        .err()
        .unwrap()
        .contains("重新连接"));
    assert!(!active.exists());
    fs::rename(disconnected, active).unwrap();
    assert_eq!(stores[0].body(&history_ids[0]).unwrap(), raw);
}

#[test]
fn partial_capture_migration_does_not_publish_a_shared_root() {
    let root = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let profiles = [uuid::Uuid::new_v4(), uuid::Uuid::new_v4()]
        .map(|id| (id, root.path().join(id.to_string())));
    let first = profiles[0].1.join("packet-capture");
    fs::create_dir_all(&first).unwrap();
    fs::write(first.join("index.json"), b"existing").unwrap();
    fs::create_dir_all(&profiles[1].1).unwrap();
    fs::write(profiles[1].1.join("packet-capture"), b"invalid directory").unwrap();

    assert!(captures::relocate(root.path(), &profiles, destination.path(), |_| {}).is_err());
    assert!(!root.path().join(captures::CONFIG).exists());
    assert_eq!(fs::read(first.join("index.json")).unwrap(), b"existing");
    assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 0);
}

fn write_legacy_capture(source: &Path, id: &str, body: &str) {
    let record = serde_json::json!({
        "entry": {
            "id": id, "capturedAt": 5, "serial": null,
            "imported": { "server": "JP", "importedAt": 5, "loginAt": null }
        },
        "response": {
            "captureId": id, "capturedAt": 5, "recordId": null,
            "url": null, "statusCode": null, "byteLength": body.len(),
            "format": "原始响应", "body": body, "items": []
        }
    });
    fs::write(source.join(format!("{id}.json")), record.to_string()).unwrap();
}
