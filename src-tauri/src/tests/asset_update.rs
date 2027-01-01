use super::*;

fn build_assets_remote_manifest(latest: u32, patches: &str) -> AssetsRemoteManifest {
    parse_assets_remote_manifest(&format!(
        r#"{{
                "latest": {latest},
                "latestBase": 1,
                "base": {{
                    "version": 1,
                    "packs": [
                        {{
                            "name": "assets-json",
                            "file": "base/v1/assets-json-v1.zip",
                            "sha256": "base-json-sha",
                            "size": 10
                        }},
                        {{
                            "name": "servant-images",
                            "file": "base/v1/servant-images-v1.zip",
                            "sha256": "base-servants-sha",
                            "size": 20
                        }}
                    ]
                }},
                "patches": {patches}
            }}"#
    ))
    .unwrap()
}

#[test]
fn assets_app_manifest_parses_target_version_and_latest_url() {
    let manifest = parse_assets_app_manifest(ASSETS_MANIFEST_JSON).unwrap();
    assert_eq!(manifest.assets_version, 28);
    assert_eq!(
        manifest.latest_url,
        "https://mash.xiaotongx.com/mash/assets/latest.json"
    );
}

#[test]
fn assets_app_manifest_allows_manual_v26_base() {
    let manifest = parse_assets_app_manifest(ASSETS_MANIFEST_JSON).unwrap();
    assert!(manifest.manual_import.bases.iter().any(|base| {
        base.version == 26
            && base.sha256 == "58db0fe8f59523818cc85d983c654c15182a04e9eff3b71ff10d029c0ea57cc2"
    }));
}

#[test]
fn assets_app_manifest_allows_manual_patch_to_target_version() {
    let manifest = parse_assets_app_manifest(ASSETS_MANIFEST_JSON).unwrap();
    for from in 26..manifest.assets_version {
        assert!(manifest
            .manual_import
            .patches
            .iter()
            .any(|patch| patch.from == from && patch.to == from + 1));
    }
}

#[test]
fn asset_update_plan_only_reports_reachable_versions() {
    let mut remote = build_assets_remote_manifest(
        5,
        r#"[
            {"from": 1, "to": 2, "file": "1-2.zip", "sha256": "p12", "size": 7},
            {"from": 3, "to": 4, "file": "3-4.zip", "sha256": "p34", "size": 9}
        ]"#,
    );
    remote.latest_base = 3;
    remote.base.version = 3;

    // The local patch 1 → 2 remains usable even with a newer base.
    // From the base, v4 is reachable but the chain to v5 is broken.
    for (local, cap, force, kind, version, bytes) in [
        (Some(4), 4, false, "none", None, 0),
        (Some(1), 2, false, "patch", Some(2), 7),
        (None, 3, false, "base", Some(3), 30),
        (Some(3), 3, true, "force-base", Some(3), 30),
        (Some(2), 4, false, "base", Some(4), 39),
        (Some(4), 4, true, "force-base", Some(4), 39),
        (None, 5, false, "base", Some(3), 30),
    ] {
        let plan = asset_update_plan(local, local.is_some(), cap, &remote, force).unwrap();
        assert_eq!(
            (
                plan.plan_type(),
                plan.target_version(),
                plan.download_size()
            ),
            (kind, version, bytes),
            "local={local:?}, cap={cap}, force={force}"
        );
    }

    for (local, cap, force) in [(None, 2, false), (Some(2), 2, true), (Some(5), 5, true)] {
        let error = asset_update_plan(local, local.is_some(), cap, &remote, force).unwrap_err();
        assert!(
            error.contains("v3") && error.contains(&format!("v{cap}")),
            "{error}"
        );
    }
}

#[test]
fn asset_update_plan_requires_base_files_only_when_installing_the_base() {
    let mut remote = build_assets_remote_manifest(
        2,
        r#"[{"from": 1, "to": 2, "file": "1-2.zip", "sha256": "p12", "size": 7}]"#,
    );
    remote.base.packs.clear();

    assert!(asset_update_plan(None, false, 2, &remote, false).is_err());
    assert!(asset_update_plan(Some(2), true, 2, &remote, true).is_err());
    for (version, kind) in [(1, "patch"), (2, "none")] {
        let plan = asset_update_plan(Some(version), true, 2, &remote, false).unwrap();
        assert_eq!(plan.plan_type(), kind);
    }
}

#[test]
fn asset_update_plan_follows_the_first_complete_chain_in_manifest_order() {
    let remote = build_assets_remote_manifest(
        5,
        r#"[
            {"from": 1, "to": 2, "file": "1-2.zip", "sha256": "p12", "size": 1},
            {"from": 3, "to": 5, "file": "3-5.zip", "sha256": "p35", "size": 2},
            {"from": 1, "to": 3, "file": "1-3.zip", "sha256": "p13", "size": 3},
            {"from": 1, "to": 5, "file": "1-5.zip", "sha256": "p15", "size": 4}
        ]"#,
    );
    // 1 → 2 is a dead end. Both 1 → 3 → 5 and 1 → 5 work, in that order.
    for (local, force) in [(Some(1), false), (None, false), (Some(5), true)] {
        let plan = asset_update_plan(local, local.is_some(), 5, &remote, force).unwrap();
        let patches = match plan {
            AssetInstallPlan::Patches { patches, .. }
            | AssetInstallPlan::Base { patches, .. }
            | AssetInstallPlan::ForceBase { patches, .. } => patches,
            AssetInstallPlan::None => panic!("missing installation plan"),
        };
        assert_eq!(
            patches,
            [remote.patches[2].clone(), remote.patches[1].clone()]
        );
    }
}

#[test]
fn asset_update_plan_caps_target_to_app_configured_version() {
    let remote = build_assets_remote_manifest(
        3,
        r#"[
                {"from": 1, "to": 2, "file": "patches/v1-to-v2.zip", "sha256": "p12", "size": 7},
                {"from": 2, "to": 3, "file": "patches/v2-to-v3.zip", "sha256": "p23", "size": 9}
            ]"#,
    );

    let plan = asset_update_plan(Some(1), true, 2, &remote, false).unwrap();

    assert_eq!(plan.target_version(), Some(2));
    assert_eq!(plan.plan_type(), "patch");
    assert_eq!(plan.download_size(), 7);
}

#[test]
fn asset_update_plan_installs_base_then_patches_for_missing_assets() {
    let remote = build_assets_remote_manifest(
        2,
        r#"[{"from": 1, "to": 2, "file": "patches/v1-to-v2.zip", "sha256": "p12", "size": 7}]"#,
    );

    let plan = asset_update_plan(None, false, 2, &remote, false).unwrap();

    assert_eq!(plan.target_version(), Some(2));
    assert_eq!(plan.plan_type(), "base");
    assert_eq!(plan.download_size(), 37);
}

#[test]
fn asset_update_plan_reinstalls_base_when_latest_local_assets_are_incomplete() {
    let remote = build_assets_remote_manifest(
        2,
        r#"[{"from": 1, "to": 2, "file": "patches/v1-to-v2.zip", "sha256": "p12", "size": 7}]"#,
    );

    let plan = asset_update_plan(Some(2), false, 2, &remote, false).unwrap();

    assert_eq!(plan.target_version(), Some(2));
    assert_eq!(plan.plan_type(), "base");
    assert_eq!(plan.download_size(), 37);
}

#[test]
fn asset_update_plan_chains_patches_to_target() {
    let remote = build_assets_remote_manifest(
        3,
        r#"[
                {"from": 1, "to": 2, "file": "patches/v1-to-v2.zip", "sha256": "p12", "size": 7},
                {"from": 2, "to": 3, "file": "patches/v2-to-v3.zip", "sha256": "p23", "size": 9}
            ]"#,
    );

    let plan = asset_update_plan(Some(1), true, 3, &remote, false).unwrap();

    assert_eq!(plan.target_version(), Some(3));
    assert_eq!(plan.plan_type(), "patch");
    assert_eq!(plan.download_size(), 16);
}

#[test]
fn asset_update_plan_falls_back_to_base_when_patch_chain_is_missing() {
    let remote = build_assets_remote_manifest(
        3,
        r#"[{"from": 2, "to": 3, "file": "patches/v2-to-v3.zip", "sha256": "p23", "size": 9}]"#,
    );

    let plan = asset_update_plan(Some(1), true, 3, &remote, false).unwrap();

    assert_eq!(plan.target_version(), Some(1));
    assert_eq!(plan.plan_type(), "base");
    assert_eq!(plan.download_size(), 30);
}

#[test]
fn asset_update_plan_force_base_reinstalls_even_when_current_is_latest() {
    let remote = build_assets_remote_manifest(
        2,
        r#"[{"from": 1, "to": 2, "file": "patches/v1-to-v2.zip", "sha256": "p12", "size": 7}]"#,
    );

    let plan = asset_update_plan(Some(2), true, 2, &remote, true).unwrap();

    assert_eq!(plan.target_version(), Some(2));
    assert_eq!(plan.plan_type(), "force-base");
    assert_eq!(plan.download_size(), 37);
}

#[test]
fn verify_asset_artifact_rejects_size_and_sha_mismatches() {
    let tmp = tempfile::tempdir().unwrap();
    let zip_path = tmp.path().join("asset.zip");
    fs::write(&zip_path, b"zip bytes").unwrap();

    let check = |size| {
        crate::commands::resource_download::verify(
            &zip_path,
            &"0".repeat(64),
            Some(size),
            &std::sync::atomic::AtomicBool::new(false),
        )
    };
    let size_err = check(1).unwrap_err();
    assert!(size_err.contains("大小不匹配"));

    let err = check(9).unwrap_err();

    assert!(err.contains("sha256 不匹配"));
    assert!(check(0).is_err());
    assert!(!asset_version_path(tmp.path()).exists());
}
