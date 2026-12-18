use super::*;
use std::io::Cursor;
use zip::write::SimpleFileOptions;

mod app_data;
mod asset_bundle;
mod asset_update;
mod battle_scenes;
mod catalog;
mod config_transfer;
mod cv_runtime;
mod devices;
mod localization;
mod project_catalog;
mod projects;
mod recognition;
mod resource_config;

fn test_project(id: &str, name: &str, advanced_mode: bool) -> Project {
    Project {
        id: id.into(),
        name: name.into(),
        advanced_mode,
        support_servant_id: None,
        support_servant_variant_key: None,
        support_grand_mode: false,
        support_grand_craft_essence_ids: default_support_grand_craft_essence_ids(),
        support_grand_craft_essence_id_lists: default_support_grand_craft_essence_id_lists(),
        support_grand_craft_essence_mlb_required: default_support_grand_craft_essence_mlb_required(
        ),
        support_grand_bond_ce_mode: SupportGrandBondCeMode::Any,
        grand_class: GrandClass::Saber,
        grand_servants: Vec::new(),
        grand_card_strategy: GrandCardStrategy::default(),
        support_servant_level_min: None,
        support_noble_phantasm_level_min: None,
        support_star_map_score_min: None,
        support_grand_star_map_score_min: None,
        support_skill_level_mins: default_support_skill_level_mins(),
        support_append_skill_level_mins: default_support_append_skill_level_mins(),
        recognition_settings: None,
        disable_auto_skill_target_recognition: false,
        mystic_code_id: None,
        prefer_higher_critical_chance: false,
        slots: default_project_slots(),
        repeat_mission: false,
        repeat_mode: Some(ProjectRepeatMode::Single),
        repeat_count: None,
        ap_recovery_items: Vec::new(),
        ap_recovery_limits: Default::default(),
        auto_battle_takeover: false,
        auto_battle_profile_id: None,
    }
}

fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    build_zip_with_options(
        &entries
            .iter()
            .map(|(name, contents)| (*name, *contents, None))
            .collect::<Vec<_>>(),
    )
}

fn build_zip_with_options(entries: &[(&str, &[u8], Option<u32>)]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        for (name, contents, unix_permissions) in entries {
            if unix_permissions.is_some_and(|mode| (mode & 0o170000) == 0o120000) {
                writer
                    .add_symlink(
                        name,
                        String::from_utf8_lossy(contents),
                        SimpleFileOptions::default(),
                    )
                    .unwrap();
                continue;
            }
            let options = unix_permissions.map_or(SimpleFileOptions::default(), |mode| {
                SimpleFileOptions::default().unix_permissions(mode)
            });
            if name.ends_with('/') {
                writer.add_directory(*name, options).unwrap();
            } else {
                writer.start_file(name, options).unwrap();
                writer.write_all(contents).unwrap();
            }
        }
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

// The CV and app release workflows run this ignored test by its exact path.
#[cfg(any(windows, target_os = "macos"))]
#[test]
#[ignore = "requires locally built native CV ZIPs; run explicitly in CV CI"]
fn locally_built_platform_bundles_install_and_report_ready() {
    let mut manifest = parse_runtime_manifest(RUNTIME_MANIFEST_JSON).unwrap();
    let dist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sidecar/cv-runtime/dist");
    let platform = runtime_platform_key();
    let runtime = dist.join(format!(
        "mash-cv-runtime-{}-v{}.zip",
        platform, manifest.platforms[&platform].runtime_version
    ));
    assert!(runtime.is_file(), "missing runtime: {}", runtime.display());
    // Native runtime builds embed host-specific paths/timestamps. Validate a
    // fresh local build against its own artifact hashes, as release tooling
    // does, rather than requiring byte identity with the published build.
    let artifact = manifest.platforms.get_mut(&platform).unwrap();
    artifact.runtime_sha256 = sha256_file(&runtime).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("中文 runtime");
    import_runtime_bundle_from_zip_path(&runtime, &manifest, &root, &platform).unwrap();
    let resources = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/mash-cv-code");
    assert!(resources.join("mash_cv/__init__.py").is_file());
    let status = runtime_status_from_manifest(&manifest, &root, &platform);
    assert!(status.installed);
    assert!(status.executable_path.ends_with(runtime_exe_name()));
    assert!(runtime_models_path(&root, &manifest.platforms[&platform].runtime_version).is_dir());
}
