use super::*;
use crate::profiles::shared_resources::{asset_change_revision, write_change};
use zip::write::SimpleFileOptions;

#[derive(Default)]
struct Fixture {
    source: PathBuf,
    fail: Option<String>,
    cancel_on: Option<String>,
    fail_refresh: bool,
    requests: Vec<String>,
    events: Vec<(String, String)>,
    changes: usize,
}

impl DownloadIo for Fixture {
    fn transfer(
        &mut self,
        item: &Artifact<'_>,
        file: &mut fs::File,
        cancel: &AtomicBool,
    ) -> Result<(u64, Option<u64>), String> {
        let kind = item.kind;
        self.requests.push(kind.to_owned());
        if self.cancel_on.as_deref() == Some(kind) {
            cancel.store(true, Ordering::Relaxed);
        }
        if self.fail.as_deref() == Some(kind) {
            return Err("网络中断".into());
        }
        let source = self
            .source
            .join(item.url.strip_prefix("https://test/").unwrap());
        let bytes = fs::read(source).unwrap();
        file.write_all(&bytes).unwrap();
        Ok((bytes.len() as u64, item.size))
    }
    fn emit(&mut self, event: Progress) {
        self.events.push((event.kind, event.phase.into()));
    }
}
impl InstallIo for Fixture {
    fn changed(&mut self) -> Result<(), String> {
        self.changes += 1;
        write_change(&self.source, Resource::Assets)?;
        if self.fail_refresh {
            return Err("scope".into());
        }
        Ok(())
    }
}

fn pack(dir: &Path, name: &str, entries: &[(&str, &[u8])]) -> AssetsPackRelease {
    let file = format!("{name}.zip");
    let path = dir.join(&file);
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for (entry, bytes) in entries {
        zip.start_file(*entry, SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    AssetsPackRelease {
        name: name.into(),
        file,
        sha256: sha256_file(&path).unwrap(),
        size: path.metadata().unwrap().len(),
    }
}

fn release(dir: &Path) -> AssetsRemoteManifest {
    let packs = vec![
        pack(dir, "core", &[("assets/servants/base", b"v19")]),
        pack(dir, "ce", &[("ces/base", b"v19")]),
    ];
    let patches = (19..24)
        .map(|from| {
            let to = from + 1;
            let item = pack(
                dir,
                &format!("v{to}"),
                &[(&format!("servants/v{to}"), b"new")],
            );
            AssetsPatchRelease {
                from,
                to,
                file: item.file,
                sha256: item.sha256,
                size: item.size,
            }
        })
        .collect();
    AssetsRemoteManifest {
        latest: 24,
        latest_base: 19,
        base: AssetsBaseRelease { version: 19, packs },
        patches,
    }
}

fn installed(root: &Path, version: u32) {
    for name in ["servants", "ces"] {
        fs::create_dir_all(root.join(name)).unwrap();
        fs::write(root.join(name).join(format!("v{version}")), b"old").unwrap();
    }
    write_asset_version(root, version).unwrap();
}

fn manifest() -> AssetsAppManifest {
    AssetsAppManifest {
        assets_version: 24,
        latest_url: "https://test/latest.json".into(),
        manual_import: Default::default(),
    }
}

impl Fixture {
    fn run(
        &mut self,
        root: &Path,
        remote: &AssetsRemoteManifest,
        force: bool,
    ) -> Result<AssetDownloadInstallResult, String> {
        let app = manifest();
        run_install(
            self,
            root,
            &app,
            || {
                Ok(AssetDownloadSource {
                    target_version: app.assets_version,
                    base_url: url_dir(&app.latest_url),
                    remote: remote.clone(),
                })
            },
            force,
            &AtomicBool::new(false),
        )
    }
}

fn fetch_source(
    app: &AssetsAppManifest,
    responses: &[(&str, Result<&str, &str>)],
) -> Result<AssetDownloadSource, String> {
    let mut responses = responses.iter();
    let result = fetch_assets_remote_manifest(app, |url| {
        let &(expected, response) = responses.next().expect("unexpected manifest request");
        assert_eq!(url, expected);
        response.map(String::from).map_err(String::from)
    });
    assert_eq!(responses.len(), 0, "missing manifest request");
    result
}

#[test]
fn older_app_installs_and_reinstalls_from_its_own_manifest() {
    let tmp = tempfile::tempdir().unwrap();
    let app = AssetsAppManifest {
        assets_version: 25,
        ..manifest()
    };
    let base = pack(
        tmp.path(),
        "v25",
        &[("servants/a", b"v25"), ("ces/b", b"v25")],
    );
    let latest = r#"{"latest":26,"latestBase":26,"manifest":"manifests/manifest-v26.json"}"#;
    let v25 = serde_json::json!({
        "latest": 25, "latestBase": 25,
        "base": {"version": 25, "packs": [{
            "name": base.name, "file": base.file, "size": base.size, "sha256": base.sha256
        }]}
    })
    .to_string();
    let responses = [
        ("https://test/latest.json", Ok(latest)),
        ("https://test/manifests/manifest-v25.json", Ok(v25.as_str())),
    ];
    for (scenario, force) in [("fresh", false), ("incomplete", false), ("reinstall", true)] {
        let root = tmp.path().join(scenario);
        if force {
            installed(&root, 25);
        } else if scenario == "incomplete" {
            write_asset_version(&root, 25).unwrap();
        }
        let mut io = Fixture {
            source: tmp.path().into(),
            ..Default::default()
        };
        let result = run_install(
            &mut io,
            &root,
            &app,
            || fetch_source(&app, &responses),
            force,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(result.installed_version, Some(25));
        assert_eq!(result.plan, if force { "force-base" } else { "base" });
        assert_eq!(io.requests, ["v25"]);
        assert_eq!(fs::read(root.join("servants/a")).unwrap(), b"v25");
        assert!(asset_bundle_status_from_root(&root, &app).installed);
    }
}

#[test]
fn unavailable_or_wrong_target_manifest_falls_back_to_the_advertised_patch_chain() {
    let app = AssetsAppManifest {
        assets_version: 25,
        ..manifest()
    };
    let latest = r#"{"latest":26,"latestBase":26,"manifest":"https://mirror/latest-release.json"}"#;
    let v26 = r#"{
        "latest":26, "latestBase":26, "base":{"version":26},
        "patches":[
            {"from":24,"to":25,"file":"25.zip","size":1,"sha256":"p25"},
            {"from":25,"to":26,"file":"26.zip","size":2,"sha256":"p26"}
        ]
    }"#;
    for historical in [
        Err("404"),
        Ok("bad json"),
        Ok(r#"{"latest":24,"latestBase":24,"base":{"version":24}}"#),
    ] {
        let source = fetch_source(
            &app,
            &[
                ("https://test/latest.json", Ok(latest)),
                ("https://test/manifests/manifest-v25.json", historical),
                ("https://mirror/latest-release.json", Ok(v26)),
            ],
        )
        .unwrap();
        let plan = asset_update_plan(Some(24), true, source.target_version, &source.remote, false)
            .unwrap();
        assert_eq!(plan.plan_type(), "patch");
        assert_eq!(plan.target_version(), Some(25));
        assert_eq!(plan.download_size(), 1);
        assert!(
            asset_update_plan(None, false, source.target_version, &source.remote, false).is_err()
        );
    }
}

#[test]
fn latest_and_rolled_back_releases_use_the_advertised_url_and_version_limit() {
    let latest = r#"{"latest":25,"latestBase":25,"manifest":"releases/current.json"}"#;
    let remote = r#"{"latest":26,"latestBase":25,"base":{"version":25}}"#;
    for assets_version in [25, 26] {
        let app = AssetsAppManifest {
            assets_version,
            ..manifest()
        };
        let source = fetch_source(
            &app,
            &[
                ("https://test/latest.json", Ok(latest)),
                ("https://test/releases/current.json", Ok(remote)),
            ],
        )
        .unwrap();
        assert_eq!(source.target_version, 25);
        let plan = asset_update_plan(Some(25), true, source.target_version, &source.remote, false)
            .unwrap();
        assert_eq!(plan, AssetInstallPlan::None);
    }
}

#[test]
fn first_patch_failure_during_reinstallation_keeps_v24() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("assets");
    installed(&root, 24);
    let remote = release(tmp.path());
    let mut io = Fixture {
        source: tmp.path().into(),
        fail: Some("patch-v19-to-v20".into()),
        ..Default::default()
    };
    assert_eq!(
        io.run(&root, &remote, true).unwrap_err(),
        "patch-v19-to-v20：网络中断"
    );
    let status = asset_bundle_status_from_root(&root, &manifest());
    assert_eq!(status.current_version, Some(24));
    assert!(
        root.join("servants/v24").exists(),
        "version={:?}, v19 present={}, v24 missing",
        status.current_version,
        root.join("servants/base").exists()
    );
    assert_eq!(io.changes, 0);
}

#[test]
fn install_asset_zip_base_replace_combines_base_packs_before_replacing() {
    let tmp = tempfile::tempdir().unwrap();
    let assets_root = tmp.path().join("assets");
    fs::create_dir_all(assets_root.join("servants").join("1")).unwrap();
    fs::write(
        assets_root.join("servants").join("1").join("old.png"),
        b"old",
    )
    .unwrap();

    let mut remote = release(tmp.path());
    remote.base.packs = vec![
        pack(
            tmp.path(),
            "json",
            &[("assets/servants/1/servant.json", br#"{"name":"test"}"#)],
        ),
        pack(
            tmp.path(),
            "image",
            &[("assets/servants/1/face_servant_1.png", b"face")],
        ),
    ];
    remote.latest = 19;
    let mut io = Fixture {
        source: tmp.path().into(),
        ..Default::default()
    };
    let result = io.run(&assets_root, &remote, true).unwrap();
    assert_eq!(result.servant_files, 2);
    assert!(!assets_root
        .join("servants")
        .join("1")
        .join("old.png")
        .exists());
    assert!(assets_root
        .join("servants")
        .join("1")
        .join("servant.json")
        .is_file());
    assert!(assets_root
        .join("servants")
        .join("1")
        .join("face_servant_1.png")
        .is_file());
}

#[test]
fn patch_faults_stop_each_plan_before_bad_files_or_progress_are_published() {
    for (version, force) in [(None, false), (Some(24), true), (Some(19), false)] {
        for failure in ["大小", "sha256", "取消", "zip"] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("assets");
            if let Some(version) = version {
                installed(&root, version);
            }
            let mut remote = release(tmp.path());
            let mut io = Fixture {
                source: tmp.path().into(),
                ..Default::default()
            };
            let first = &mut remote.patches[0];
            let kind = "patch-v19-to-v20";
            match failure {
                "大小" => first.size += 1,
                "sha256" => first.sha256 = "wrong".into(),
                "取消" => io.cancel_on = Some(kind.into()),
                _ => {
                    let path = tmp.path().join(&first.file);
                    fs::write(&path, b"broken").unwrap();
                    first.sha256 = sha256_file(&path).unwrap();
                    first.size = 6;
                }
            }
            let error = io.run(&root, &remote, force).unwrap_err();
            assert!(error.contains(failure), "{error}");
            assert_eq!(io.requests.last().unwrap(), kind);
            assert!(!io.events.contains(&(kind.into(), "installed".into())));
            assert_eq!(
                io.events.contains(&(kind.into(), "installing".into())),
                failure == "zip"
            );
            assert!(!root.join("servants/v20").exists());
            assert_eq!(
                read_asset_version(&root).unwrap().version,
                version.unwrap_or(19)
            );
            assert_eq!(io.changes, usize::from(version.is_none()));
            if force {
                assert!(io.events.iter().all(|(_, phase)| phase != "installed"));
                assert_eq!(fs::read(root.join("servants/v24")).unwrap(), b"old");
            }
        }
    }
}

#[test]
fn incomplete_base_never_leaks_the_first_pack_and_retry_preserves_unrelated_files() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("assets");
    fs::create_dir_all(root.join("servants")).unwrap();
    fs::write(root.join("servants/custom"), b"keep").unwrap();
    let mut remote = release(tmp.path());
    let mut io = Fixture {
        source: tmp.path().into(),
        fail: Some("ce".into()),
        ..Default::default()
    };
    assert!(io.run(&root, &remote, false).is_err());
    assert!(!root.join("servants/base").exists());
    assert!(read_asset_version(&root).is_none());
    assert_eq!(io.changes, 0);
    io.fail = None;
    remote.patches.clear();
    let result = io.run(&root, &remote, false).unwrap();
    assert_eq!(result.installed_version, Some(19));
    assert!(asset_bundle_status_from_root(&root, &manifest()).update_available);
    assert_eq!(fs::read(root.join("servants/custom")).unwrap(), b"keep");
    assert_eq!(fs::read(root.join("ces/base")).unwrap(), b"v19");
}

#[test]
fn shared_install_publishes_only_committed_prefix_and_retry_uses_the_configured_volume() {
    let home = tempfile::tempdir().unwrap();
    let volume = std::env::var_os("MASH_TEST_ASSET_VOLUME")
        .map_or_else(tempfile::tempdir, tempfile::tempdir_in)
        .unwrap();
    let old = home.path().join("assets");
    installed(&old, 22);
    crate::storage_management::migrate_test_assets(home.path(), volume.path());
    let revision = || asset_change_revision(home.path()).unwrap();
    for account in ["A", "B"] {
        let path = home.path().join(account);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("app_ui_settings.json"), account).unwrap();
        fs::write(path.join("history.json"), account).unwrap();
    }
    let resolve = || crate::storage_management::checked_assets_path(home.path()).unwrap();
    let root = resolve();
    assert!(root.starts_with(volume.path().canonicalize().unwrap()));
    let remote = release(home.path());
    let mut io = Fixture {
        source: home.path().into(),
        fail: Some("patch-v23-to-v24".into()),
        ..Default::default()
    };
    assert!(io.run(&resolve(), &remote, false).is_err());
    assert_eq!(io.changes, 1);
    let prefix = revision();
    assert_eq!(
        asset_bundle_status_from_root(&resolve(), &manifest()).current_version,
        Some(23)
    );
    assert!(!root.join("servants/v24").exists());
    io.fail = None;
    io.requests.clear();
    io.fail_refresh = true;
    assert_eq!(
        io.run(&resolve(), &remote, false)
            .unwrap()
            .installed_version,
        Some(24)
    );
    assert_eq!(io.requests, ["patch-v23-to-v24"]);
    let complete = revision();
    assert_ne!(prefix, complete);
    assert!(!io.run(&resolve(), &remote, false).unwrap().installed);
    assert_eq!(io.changes, 2);
    io.fail_refresh = false;
    io.cancel_on = Some("patch-v22-to-v23".into());
    assert!(io
        .run(&resolve(), &remote, true)
        .unwrap_err()
        .contains("取消"));
    assert_eq!(io.changes, 2);
    assert_eq!(revision(), complete);
    assert_eq!(read_asset_version(&resolve()).unwrap().version, 24);
    assert_eq!(fs::read(root.join("servants/v22")).unwrap(), b"old");
    // Accept a cancellation after the first staged tree was moved into place.
    let prepared = tempfile::tempdir_in(&root).unwrap();
    fs::create_dir(prepared.path().join("servants")).unwrap();
    fs::write(prepared.path().join("servants/discard"), b"staged").unwrap();
    let cancelled = transaction::commit_tree(&root, prepared.path(), 24, true, || {
        if root.join("servants/discard").exists() {
            Err("cancel".to_owned())
        } else {
            Ok(())
        }
    });
    assert_eq!(cancelled, Err("cancel".into()));
    assert_eq!(fs::read(root.join("servants/v22")).unwrap(), b"old");
    assert_eq!(read_asset_version(&resolve()).unwrap().version, 24);
    assert!(!root.join("servants/discard").exists());
    io.cancel_on = None;
    assert_eq!(
        io.run(&resolve(), &remote, true).unwrap().installed_version,
        Some(24)
    );
    assert_eq!(io.changes, 3);
    assert_ne!(revision(), complete);
    assert_eq!(fs::read(root.join("servants/v22")).unwrap(), b"new");
    assert_eq!(fs::read(old.join("servants/v22")).unwrap(), b"old");
    assert_eq!(read_asset_version(&old).unwrap().version, 22);
    assert!(!old.join(".downloads").exists());
    assert_eq!(read_asset_version(&resolve()).unwrap().version, 24);
    for account in ["A", "B"] {
        for file in ["app_ui_settings.json", "history.json"] {
            assert_eq!(
                fs::read_to_string(home.path().join(account).join(file)).unwrap(),
                account
            );
        }
    }
    eprintln!(
        "active={}, version=24, old={}, version=22",
        root.display(),
        old.display()
    );
}

#[test]
fn broken_reinstall_chain_does_not_start_a_download() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("assets");
    installed(&root, 24);
    let mut remote = release(tmp.path());
    remote.patches.remove(2);
    let mut io = Fixture::default();
    assert!(io.run(&root, &remote, true).is_err());
    assert_eq!(fs::read(root.join("servants/v24")).unwrap(), b"old");
    assert!(io.requests.is_empty());
    assert_eq!(io.changes, 0);
}

#[test]
fn recovery_requires_explicit_reinstall_even_for_a_stale_ordinary_update_request() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("assets");
    installed(&root, 22);
    let custom = root.join("servants/custom");
    fs::write(&custom, b"keep until confirmation").unwrap();
    let remote = release(home.path());
    let mut io = Fixture {
        source: home.path().into(),
        ..Default::default()
    };

    // Another profile observed an ordinary update action before a failed
    // rollback left the old version record next to a mixed installation.
    fs::write(root.join(ASSET_INCOMPLETE_MARKER), b"pending").unwrap();
    let error = run_install(
        &mut io,
        &root,
        &manifest(),
        || panic!("ordinary update must stop before fetching the manifest"),
        false,
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(error.contains("重新下载"), "{error}");
    assert!(io.requests.is_empty());
    assert_eq!(io.changes, 0);
    assert_eq!(fs::read(&custom).unwrap(), b"keep until confirmation");

    assert_eq!(io.run(&root, &remote, true).unwrap().plan, "force-base");
    assert!(!custom.exists());
    assert_eq!(io.changes, 1);
    let repaired = asset_bundle_status_from_root(&root, &manifest());
    assert!(repaired.installed);
    assert_eq!(repaired.update_plan, "none");
    assert_eq!(repaired.current_version, Some(24));
    assert!(repaired.update_check_error.is_none());
}

#[test]
fn recovery_status_exposes_the_reinstall_plan_instead_of_an_ordinary_update() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    installed(root, 22);
    assert_eq!(
        asset_bundle_status_from_root(root, &manifest()).update_plan,
        "pending"
    );
    fs::write(root.join(ASSET_INCOMPLETE_MARKER), b"pending").unwrap();
    let status = serde_json::to_value(asset_bundle_status_from_root(root, &manifest())).unwrap();
    assert_eq!(status["updatePlan"], "force-base");
    assert_eq!(status["installed"], false);
    assert_eq!(status["updateAvailable"], false);
    assert!(status["currentVersion"].is_null());
}

#[test]
fn no_update_skips_io_and_base_verification_precedes_installation() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("assets");
    let remote = release(tmp.path());
    let mut io = Fixture {
        source: tmp.path().into(),
        ..Default::default()
    };
    io.run(&root, &remote, false).unwrap();
    let phases: Vec<_> = io
        .events
        .iter()
        .filter(|(k, _)| k == "core")
        .map(|(_, p)| p.as_str())
        .collect();
    assert_eq!(
        phases,
        [
            "connecting",
            "downloaded",
            "verifying",
            "installing",
            "installed"
        ]
    );
    let mut next = Fixture::default();
    assert!(!next.run(&root, &remote, false).unwrap().installed);
    assert!(next.requests.is_empty() && next.events.is_empty());
    assert_eq!(next.changes, 0);
}
