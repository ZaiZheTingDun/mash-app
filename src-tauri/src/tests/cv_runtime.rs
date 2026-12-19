use super::*;

#[path = "../../build_support.rs"]
mod build_support;

fn build_runtime_manifest(
    runtime_version: &str,
    platform: &str,
    runtime_sha256: &str,
) -> RuntimeManifest {
    parse_runtime_manifest(&format!(
        r#"{{
                "platforms": {{
                    "{platform}": {{
                        "runtimeVersion": "{runtime_version}",
                        "runtimeUrl": "https://cdn.example.com/runtime.zip",
                        "runtimeSha256": "{runtime_sha256}"
                    }}
                }}
            }}"#
    ))
    .unwrap()
}

fn sha256_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn runtime_manifest_selects_platform_artifact() {
    let manifest = build_runtime_manifest("2026.05.08-runtime1", "darwin-aarch64", "runtime-sha");
    let artifact = manifest.platforms.get("darwin-aarch64").unwrap();
    assert_eq!(artifact.runtime_version, "2026.05.08-runtime1");
    assert_eq!(artifact.runtime_url, "https://cdn.example.com/runtime.zip");
    assert_eq!(artifact.runtime_sha256, "runtime-sha");
    assert!(manifest.platforms.get("darwin-x86_64").is_none());
}

#[test]
fn runtime_platform_key_normalizes_macos_to_darwin() {
    assert_eq!(
        runtime_platform_key_from("macos", "aarch64"),
        "darwin-aarch64"
    );
    assert_eq!(
        runtime_platform_key_from("macos", "x86_64"),
        "darwin-x86_64"
    );
    assert_eq!(runtime_platform_key_from("linux", "x86_64"), "linux-x86_64");
    assert_eq!(
        runtime_platform_key_from("windows", "x86_64"),
        "windows-x86_64"
    );
    assert_eq!(
        runtime_platform_key_from("windows", "aarch64"),
        "windows-aarch64"
    );
}

#[test]
fn windows_runtime_manifest_and_installer_are_configured() {
    let manifest = parse_runtime_manifest(RUNTIME_MANIFEST_JSON).unwrap();
    let artifact = manifest.platforms.get("windows-x86_64").unwrap();
    assert!(artifact
        .runtime_url
        .starts_with("https://mash.xiaotongx.com/"));
    assert_eq!(artifact.runtime_sha256.len(), 64);
    assert!(artifact
        .runtime_sha256
        .chars()
        .all(|c| c.is_ascii_hexdigit()));
    assert_ne!(artifact.runtime_sha256, "0".repeat(64));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("tauri.windows.conf.json")).unwrap())
            .unwrap();
    assert_eq!(config["bundle"]["targets"], serde_json::json!(["nsis"]));
    assert_eq!(
        config["bundle"]["windows"]["nsis"]["installMode"],
        "currentUser"
    );
    assert_eq!(
        config["plugins"]["updater"]["endpoints"],
        serde_json::json!(["https://mash.xiaotongx.com/mash/releases/windows-stable/latest.json"])
    );
    assert!(config["plugins"]["updater"]["pubkey"]
        .as_str()
        .is_some_and(|key| !key.is_empty()));
    for name in ["adb.exe", "AdbWinApi.dll", "AdbWinUsbApi.dll"] {
        let contents = fs::read(root.join("resources/adb").join(name)).unwrap();
        assert!(
            contents.starts_with(b"MZ"),
            "invalid Windows binary: {name}"
        );
    }
}

#[test]
fn runtime_status_reports_missing_matching_and_stale_versions() {
    let tmp = tempfile::tempdir().unwrap();
    let platform = "darwin-aarch64";
    let manifest = build_runtime_manifest("runtime-v2", platform, "abc");

    let missing = runtime_status_from_manifest(&manifest, tmp.path(), platform);
    assert!(!missing.installed);
    assert!(!missing.runtime_installed);
    assert_eq!(missing.installed_runtime_version, None);

    fs::create_dir_all(runtime_version_path(tmp.path()).parent().unwrap()).unwrap();
    fs::write(
        runtime_version_path(tmp.path()),
        r#"{"version":"runtime-v1","platform":"darwin-aarch64"}"#,
    )
    .unwrap();
    let stale = runtime_status_from_manifest(&manifest, tmp.path(), platform);
    assert!(!stale.installed);
    assert_eq!(
        stale.installed_runtime_version.as_deref(),
        Some("runtime-v1")
    );

    let exe = runtime_executable_path(tmp.path(), "runtime-v2");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, b"exe").unwrap();
    fs::write(
        runtime_version_path(tmp.path()),
        r#"{"version":"runtime-v2","platform":"darwin-aarch64"}"#,
    )
    .unwrap();
    let matching = runtime_status_from_manifest(&manifest, tmp.path(), platform);
    assert!(matching.installed);
    assert_eq!(
        matching.installed_runtime_version.as_deref(),
        Some("runtime-v2")
    );
    assert!(matching.executable_path.ends_with(runtime_exe_name()));
}

#[test]
fn runtime_install_and_status_use_independent_platform_versions() {
    let tmp = tempfile::tempdir().unwrap();
    let exe_entry = format!("mash-cv-runtime/{}", runtime_exe_name());
    let bytes = build_zip(&[(exe_entry.as_str(), b"runtime executable")]);
    let zip_path = tmp.path().join("runtime.zip");
    fs::write(&zip_path, &bytes).unwrap();
    let mut manifest = build_runtime_manifest(
        "2026.05.08-runtime1",
        "darwin-aarch64",
        &sha256_bytes(&bytes),
    );
    let windows = build_runtime_manifest("0.1.0", "windows-x86_64", &sha256_bytes(&bytes));
    manifest.platforms.extend(windows.platforms);

    for (platform, version) in [
        ("darwin-aarch64", "2026.05.08-runtime1"),
        ("windows-x86_64", "0.1.0"),
    ] {
        let root = tmp.path().join(platform);
        let result =
            import_runtime_bundle_from_zip_path(&zip_path, &manifest, &root, platform).unwrap();
        assert_eq!(result.installed_version, version);
        assert_eq!(read_runtime_version(&root).unwrap().version, version);
        let status = runtime_status_from_manifest(&manifest, &root, platform);
        assert_eq!(status.required_runtime_version, version);
        assert!(status.runtime_installed);
        assert_eq!(
            PathBuf::from(status.executable_path),
            runtime_executable_path(&root, version)
        );

        let other = if platform == "darwin-aarch64" {
            "windows-x86_64"
        } else {
            "darwin-aarch64"
        };
        let mut updated = manifest.clone();
        updated.platforms.get_mut(other).unwrap().runtime_version = "9.0.0".to_string();
        assert!(runtime_status_from_manifest(&updated, &root, platform).runtime_installed);

        fs::write(
            runtime_version_path(&root),
            serde_json::to_vec(&RuntimeVersionRecord {
                version: version.to_string(),
                platform: other.to_string(),
            })
            .unwrap(),
        )
        .unwrap();
        assert!(!runtime_status_from_manifest(&manifest, &root, platform).runtime_installed);
        assert!(!runtime_status_from_manifest(&manifest, &root, "linux-x86_64").runtime_installed);
    }
}

#[test]
fn import_runtime_bundle_rejects_sha_mismatch() {
    let tmp = tempfile::tempdir().unwrap();
    let zip_path = tmp.path().join("runtime.zip");
    fs::write(
        &zip_path,
        build_zip(&[("mash-cv-runtime/mash-cv", b"runtime executable")]),
    )
    .unwrap();
    let manifest = build_runtime_manifest("runtime-v1", "darwin-aarch64", "bad-runtime-sha");

    let err = import_runtime_bundle_from_zip_path(
        &zip_path,
        &manifest,
        &tmp.path().join("runtime"),
        "darwin-aarch64",
    )
    .expect_err("import should fail");
    assert!(err.contains("sha256 不匹配"));
}

#[test]
fn import_runtime_bundle_rejects_missing_executable() {
    let tmp = tempfile::tempdir().unwrap();
    let zip_path = tmp.path().join("runtime.zip");
    let bytes = build_zip(&[("mash-cv-runtime/readme.txt", b"no exe")]);
    fs::write(&zip_path, &bytes).unwrap();
    let manifest = build_runtime_manifest("runtime-v1", "darwin-aarch64", &sha256_bytes(&bytes));

    let err = import_runtime_bundle_from_zip_path(
        &zip_path,
        &manifest,
        &tmp.path().join("runtime"),
        "darwin-aarch64",
    )
    .expect_err("import should fail");
    assert!(err.contains("未找到 mash-cv"));
}

#[test]
fn import_runtime_bundle_rejects_path_traversal_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let zip_path = tmp.path().join("runtime.zip");
    let bytes = build_zip(&[
        ("mash-cv-runtime/mash-cv", b"runtime executable"),
        ("../evil.txt", b"evil"),
    ]);
    fs::write(&zip_path, &bytes).unwrap();
    let manifest = build_runtime_manifest("runtime-v1", "darwin-aarch64", &sha256_bytes(&bytes));

    let err = import_runtime_bundle_from_zip_path(
        &zip_path,
        &manifest,
        &tmp.path().join("runtime"),
        "darwin-aarch64",
    )
    .expect_err("import should fail");
    assert!(err.contains("非法路径"));
    assert!(!tmp.path().join("evil.txt").exists());
}

#[test]
fn import_runtime_bundle_installs_version_record_and_executable() {
    let tmp = tempfile::tempdir().unwrap();
    let zip_path = tmp.path().join("runtime.zip");
    let exe_entry = format!("mash-cv-runtime/{}", runtime_exe_name());
    let bytes = build_zip(&[(exe_entry.as_str(), b"runtime executable")]);
    fs::write(&zip_path, &bytes).unwrap();
    let manifest = build_runtime_manifest("runtime-v1", "darwin-aarch64", &sha256_bytes(&bytes));
    let runtime_root = tmp.path().join("runtime");

    let result =
        import_runtime_bundle_from_zip_path(&zip_path, &manifest, &runtime_root, "darwin-aarch64")
            .expect("import should work");

    assert_eq!(result.installed_kind, "runtime");
    assert_eq!(result.installed_version, "runtime-v1");
    let exe = runtime_executable_path(&runtime_root, "runtime-v1");
    assert!(exe.is_file());
    let record = read_runtime_version(&runtime_root).unwrap();
    assert_eq!(record.version, "runtime-v1");
    assert_eq!(record.platform, "darwin-aarch64");
}

#[cfg(unix)]
#[test]
fn import_runtime_bundle_preserves_unix_symlinked_dylibs() {
    let tmp = tempfile::tempdir().unwrap();
    let zip_path = tmp.path().join("runtime.zip");
    let exe_entry = format!("mash-cv-runtime/{}", runtime_exe_name());
    let bytes = build_zip_with_options(&[
        (exe_entry.as_str(), b"runtime executable", Some(0o755)),
        (
            "mash-cv-runtime/_internal/cv2/.dylibs/libavif.16.3.0.dylib",
            b"real dylib bytes",
            Some(0o644),
        ),
        (
            "mash-cv-runtime/_internal/libavif.16.3.0.dylib",
            b"cv2/.dylibs/libavif.16.3.0.dylib",
            Some(0o120755),
        ),
    ]);
    fs::write(&zip_path, &bytes).unwrap();
    let manifest = build_runtime_manifest("runtime-v1", "darwin-aarch64", &sha256_bytes(&bytes));
    let runtime_root = tmp.path().join("runtime");

    import_runtime_bundle_from_zip_path(&zip_path, &manifest, &runtime_root, "darwin-aarch64")
        .expect("import should work");

    let link = runtime_version_dir(&runtime_root, "runtime-v1")
        .join("mash-cv-runtime")
        .join("_internal")
        .join("libavif.16.3.0.dylib");
    let meta = fs::symlink_metadata(&link).unwrap();
    assert!(
        meta.file_type().is_symlink(),
        "expected symlink, got {:?}",
        meta.file_type()
    );
    assert_eq!(
        fs::read_link(&link).unwrap(),
        PathBuf::from("cv2/.dylibs/libavif.16.3.0.dylib")
    );
    let target = link.parent().unwrap().join(fs::read_link(&link).unwrap());
    assert!(target.is_file());
}

#[test]
fn bundled_code_resolution_requires_app_resources_and_ignores_old_external_code() {
    let root = tempfile::tempdir().unwrap();
    let external = root
        .path()
        .join("runtime/mash-cv/code/old/mash-cv-code/mash_cv");
    fs::create_dir_all(&external).unwrap();
    fs::write(external.join("__init__.py"), b"old code").unwrap();
    assert!(bundled_code_dir(root.path()).is_none());
    let package = root.path().join("resources/mash-cv-code/mash_cv");
    fs::create_dir_all(&package).unwrap();
    assert!(bundled_code_dir(root.path()).is_none());
    fs::write(package.join("__init__.py"), b"bundled code").unwrap();
    assert_eq!(
        bundled_code_dir(root.path()).unwrap(),
        package.parent().unwrap()
    );
}

#[test]
fn bundled_code_staging_preserves_assets_and_excludes_models_caches_and_stale_files() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    let output = root.path().join("output");
    for dir in ["models", "__pycache__", "assets/digit_classifier"] {
        fs::create_dir_all(source.join(dir)).unwrap();
    }
    fs::write(source.join("__init__.py"), b"line\r\n").unwrap();
    fs::write(source.join("models/ocr.onnx"), b"heavy").unwrap();
    fs::write(source.join("__pycache__/cache.pyc"), b"cache").unwrap();
    fs::write(source.join("module.pyc"), b"cache").unwrap();
    fs::write(
        source.join("assets/digit_classifier/weights.npz"),
        b"light model",
    )
    .unwrap();
    fs::create_dir_all(&output).unwrap();
    fs::write(output.join("stale.py"), b"stale").unwrap();
    build_support::stage_cv_code(&source, &output).unwrap();
    assert_eq!(fs::read(output.join("__init__.py")).unwrap(), b"line\n");
    assert_eq!(
        fs::read(output.join("assets/digit_classifier/weights.npz")).unwrap(),
        b"light model"
    );
    for excluded in ["models", "__pycache__", "module.pyc", "stale.py"] {
        assert!(!output.join(excluded).exists());
    }
}

#[test]
fn online_runtime_checks_selected_platform_once_before_install_and_can_redownload() {
    use crate::commands::resource_download::{Artifact, DownloadIo, Progress};
    use std::sync::atomic::AtomicBool;

    struct RuntimeFixture {
        bytes: Vec<u8>,
        phases: Vec<&'static str>,
    }
    impl DownloadIo for RuntimeFixture {
        fn emit(&mut self, p: Progress) {
            assert_eq!(p.kind, "runtime");
            self.phases.push(p.phase);
        }
        fn transfer(
            &mut self,
            item: &Artifact<'_>,
            file: &mut fs::File,
            _: &AtomicBool,
        ) -> Result<(u64, Option<u64>), String> {
            assert!(item.size.is_none() && item.timeout.is_none());
            std::io::Write::write_all(file, &self.bytes).unwrap();
            Ok((self.bytes.len() as u64, None))
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let entry = format!("mash-cv-runtime/{}", runtime_exe_name());
    let bytes = build_zip(&[(&entry, b"test")]);
    let cancel = AtomicBool::new(false);
    for platform in ["darwin-aarch64", "windows-x86_64"] {
        let root = dir.path().join(platform);
        let manifest = build_runtime_manifest("1.2.3", platform, &sha256_bytes(&bytes));
        let mut io = RuntimeFixture {
            bytes: vec![],
            phases: vec![],
        };
        let run = |io: &mut RuntimeFixture, force| {
            install_online_runtime(&manifest, &root, platform, force, &cancel, io)
        };
        assert!(run(&mut io, false).unwrap_err().contains("sha256"));
        assert!(!runtime_version_path(&root).exists());
        assert!(!io.phases.contains(&"installing"));
        io.bytes = bytes.clone();
        for force in [false, true] {
            io.phases.clear();
            assert_eq!(run(&mut io, force).unwrap().installed.len(), 1);
            assert_eq!(
                io.phases,
                [
                    "connecting",
                    "downloaded",
                    "verifying",
                    "installing",
                    "installed"
                ]
            );
            assert!(runtime_status_from_manifest(&manifest, &root, platform).runtime_installed);
        }
        io.phases.clear();
        assert!(run(&mut io, false).unwrap().installed.is_empty());
        assert!(io.phases.is_empty());
    }
}
