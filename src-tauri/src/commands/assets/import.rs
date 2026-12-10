//! Local ZIP import and shared asset-tree installation helpers.

use super::*;
use crate::profiles::shared_resources::{publish_change, ProfileWork, Resource, ResourceChange};

#[derive(serde::Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetBundleImportResult {
    pub(crate) imported_servants: bool,
    pub(crate) imported_craft_essences: bool,
    pub(crate) servant_files: u64,
    pub(crate) craft_essence_files: u64,
    pub(crate) install_dir: String,
    pub(crate) installed_version: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileCopyStats {
    pub(crate) files: u64,
    pub(crate) bytes: u64,
}

impl std::ops::AddAssign for FileCopyStats {
    fn add_assign(&mut self, rhs: Self) {
        self.files += rhs.files;
        self.bytes += rhs.bytes;
    }
}

fn read_import_asset_version(extracted_root: &Path, import_root: &Path) -> Result<u32, String> {
    let mut candidates = vec![import_root.join("assets-version.json")];
    let root_record = extracted_root.join("assets-version.json");
    if root_record != candidates[0] {
        candidates.push(root_record);
    }

    for path in candidates {
        if !path.exists() {
            continue;
        }
        let contents =
            fs::read_to_string(&path).map_err(|e| format!("读取素材包版本记录失败: {e}"))?;
        let record: AssetVersionRecord =
            serde_json::from_str(&contents).map_err(|e| format!("解析素材包版本记录失败: {e}"))?;
        return Ok(record.version);
    }

    Err("文件不是素材包文件".to_string())
}

pub(super) fn ensure_asset_import_not_cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("导入已取消".to_string())
    } else {
        Ok(())
    }
}

fn extract_zip_archive_inner(
    zip_path: &Path,
    destination: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<(), String> {
    let file = fs::File::open(zip_path).map_err(|e| format!("无法打开压缩包: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("无法读取 zip 压缩包: {e}"))?;

    for index in 0..archive.len() {
        if let Some(cancel) = cancel {
            ensure_asset_import_not_cancelled(cancel)?;
        }
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("读取 zip 条目失败: {e}"))?;
        let Some(relative) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let output = destination.join(relative);
        if entry.name_raw().ends_with(b"/") {
            fs::create_dir_all(&output).map_err(|e| format!("创建目录失败: {e}"))?;
            continue;
        }
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
        }
        let mut out = fs::File::create(&output).map_err(|e| format!("写入解压文件失败: {e}"))?;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            if let Some(cancel) = cancel {
                ensure_asset_import_not_cancelled(cancel)?;
            }
            let read = entry
                .read(&mut buffer)
                .map_err(|e| format!("解压文件失败: {e}"))?;
            if read == 0 {
                break;
            }
            out.write_all(&buffer[..read])
                .map_err(|e| format!("解压文件失败: {e}"))?;
        }
        out.flush().map_err(|e| format!("写入解压文件失败: {e}"))?;
    }

    Ok(())
}

pub(crate) fn extract_zip_archive(zip_path: &Path, destination: &Path) -> Result<(), String> {
    extract_zip_archive_inner(zip_path, destination, None)
}

pub(crate) fn locate_import_root(extracted_root: &Path) -> PathBuf {
    let nested_assets = extracted_root.join("assets");
    if nested_assets.is_dir() {
        nested_assets
    } else {
        extracted_root.to_path_buf()
    }
}

fn copy_asset_tree(source: &Path, destination: &Path) -> Result<FileCopyStats, String> {
    let mut stats = FileCopyStats::default();
    fs::create_dir_all(destination).map_err(|e| format!("创建素材目录失败: {e}"))?;
    let entries = fs::read_dir(source).map_err(|e| format!("读取素材目录失败: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("读取素材目录失败: {e}"))?;
        let file_type = entry
            .file_type()
            .map_err(|e| format!("读取素材类型失败: {e}"))?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        if file_type.is_dir() {
            stats += copy_asset_tree(&source_path, &destination_path)?;
        } else if file_type.is_file() {
            if let Some(parent) = destination_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建素材目录失败: {e}"))?;
            }
            let bytes = fs::copy(&source_path, &destination_path)
                .map_err(|e| format!("复制素材文件失败: {e}"))?;
            stats += FileCopyStats { files: 1, bytes };
        }
    }
    Ok(stats)
}

pub(crate) fn merge_asset_tree(source: &Path, destination: &Path) -> Result<FileCopyStats, String> {
    copy_asset_tree(source, destination)
}

pub(crate) fn cleanup_replaced_asset_trees(assets_root: &Path) {
    let Ok(entries) = fs::read_dir(assets_root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let is_replaced_asset_tree = ASSET_DIRS
            .iter()
            .any(|dir| name.starts_with(&format!("{dir}.replaced-")));
        if !is_replaced_asset_tree || !path.is_dir() {
            continue;
        }
        if let Err(err) = fs::remove_dir_all(&path) {
            eprintln!(
                "[assets] cleanup stale replaced asset tree failed: {}: {err}",
                path.display()
            );
        }
    }
}

fn replace_asset_tree(source: &Path, destination: &Path) -> Result<FileCopyStats, String> {
    let staging = destination.with_extension(format!("import-{}", uuid::Uuid::new_v4()));
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| format!("清理临时目录失败: {e}"))?;
    }
    let stats = copy_asset_tree(source, &staging)?;

    let replaced = destination.with_extension(format!("replaced-{}", uuid::Uuid::new_v4()));
    if replaced.exists() {
        fs::remove_dir_all(&replaced).map_err(|e| format!("清理旧素材临时目录失败: {e}"))?;
    }
    if destination.exists() {
        fs::rename(destination, &replaced).map_err(|e| format!("替换旧素材失败: {e}"))?;
    }
    if let Err(err) = fs::rename(&staging, destination) {
        if replaced.exists() {
            let _ = fs::rename(&replaced, destination);
        }
        return Err(format!("安装素材失败: {err}"));
    }
    if replaced.exists() {
        if let Err(err) = fs::remove_dir_all(&replaced) {
            eprintln!(
                "[assets] cleanup replaced asset tree failed: {}: {err}",
                replaced.display()
            );
        }
    }
    Ok(stats)
}

pub(crate) fn install_asset_directories(
    import_root: &Path,
    assets_root: &Path,
    replace_existing: bool,
) -> Result<(bool, bool, FileCopyStats, FileCopyStats), String> {
    let any_present = ASSET_DIRS
        .iter()
        .any(|name| import_root.join(name).is_dir());
    if !any_present {
        return Err(format!("压缩包内未找到素材目录 ({})", ASSET_DIRS.join("/")));
    }

    // Invalidate before and after any writes, including failed or same-version
    // installs. A picker opened during installation must not retain partial data.
    let _picker_cache_reset = crate::commands::catalog::reset_picker_cache_on_drop();

    fs::create_dir_all(assets_root).map_err(|e| format!("创建素材目录失败: {e}"))?;
    let install_tree = |source: &Path, destination: PathBuf| {
        if replace_existing {
            replace_asset_tree(source, &destination)
        } else {
            merge_asset_tree(source, &destination)
        }
    };

    let mut servant_stats = FileCopyStats::default();
    let mut ce_stats = FileCopyStats::default();
    let mut has_servants = false;
    let mut has_ces = false;
    for &name in ASSET_DIRS {
        let source = import_root.join(name);
        if !source.is_dir() {
            continue;
        }
        let stats = install_tree(&source, assets_root.join(name))?;
        match name {
            "servants" => {
                has_servants = true;
                servant_stats = stats;
            }
            "ces" => {
                has_ces = true;
                ce_stats = stats;
            }
            _ => {}
        }
    }
    Ok((has_servants, has_ces, servant_stats, ce_stats))
}

#[cfg(test)]
pub(crate) fn import_asset_bundle_from_zip_path(
    zip_path: &Path,
    assets_root: &Path,
) -> Result<AssetBundleImportResult, String> {
    let cancel = AtomicBool::new(false);
    import_asset_bundle_from_zip_path_with_cancel(zip_path, assets_root, &cancel)
}

#[cfg(test)]
pub(crate) fn import_asset_bundle_from_zip_path_with_cancel(
    zip_path: &Path,
    assets_root: &Path,
    cancel: &AtomicBool,
) -> Result<AssetBundleImportResult, String> {
    let paths = [zip_path.to_path_buf()];
    let manifest = super::import_validation::fixture_manual_import_manifest(&paths);
    import_asset_bundles_from_zip_paths(&paths, assets_root, &manifest, cancel)
}

pub(crate) fn import_asset_bundles_from_zip_paths(
    zip_paths: &[PathBuf],
    assets_root: &Path,
    manifest: &ManualAssetImportManifest,
    cancel: &AtomicBool,
) -> Result<AssetBundleImportResult, String> {
    if zip_paths.is_empty() {
        return Err("请选择素材包或升级包".to_string());
    }
    cleanup_replaced_asset_trees(assets_root);
    ensure_asset_import_not_cancelled(cancel)?;
    let temp = tempfile::Builder::new()
        .prefix("asset-import-")
        .tempdir_in(
            assets_root
                .parent()
                .ok_or_else(|| "无法定位素材根目录".to_string())?,
        )
        .map_err(|e| format!("创建临时目录失败: {e}"))?;
    let mut roots = Vec::new();
    let mut patches = Vec::new();
    for (index, zip_path) in zip_paths.iter().enumerate() {
        let snapshot = temp.path().join(format!("verified-{index}.zip"));
        let verified = super::import_validation::stage_verified_archive(
            zip_path, &snapshot, manifest, cancel,
        )?;
        let extracted_root = temp.path().join(format!("unzipped-{index}"));
        fs::create_dir_all(&extracted_root).map_err(|e| format!("创建临时目录失败: {e}"))?;
        extract_zip_archive_inner(&snapshot, &extracted_root, Some(cancel))?;
        let import_root = locate_import_root(&extracted_root);
        let version = if let Some(patch) =
            super::patches::read_patch(&extracted_root, &import_root)?
        {
            verified.verify_metadata(super::import_validation::VerifiedManualRelease::Patch {
                from: patch.from_version(),
                to: patch.to_version(),
            })?;
            patches.push(patch);
            None
        } else {
            let version = read_import_asset_version(&extracted_root, &import_root)?;
            verified.verify_metadata(super::import_validation::VerifiedManualRelease::Base(
                version,
            ))?;
            Some(version)
        };
        roots.push((import_root, version));
    }
    if !patches.is_empty() {
        if patches.len() != roots.len() {
            return Err("完整素材包与升级包不能混合导入".to_string());
        }
        return super::patches::install_patches(patches, assets_root, temp.path(), cancel);
    }
    if roots.len() != 1 {
        return Err("完整素材包请单独导入；多选仅支持连续升级包".to_string());
    }
    let (import_root, imported_version) = roots.remove(0);
    let imported_version = imported_version.ok_or("文件不是素材包文件")?;
    ensure_asset_import_not_cancelled(cancel)?;
    let (has_servants, has_ces, servant_stats, ce_stats) =
        install_asset_directories(&import_root, assets_root, true)?;
    write_asset_version(assets_root, imported_version)?;
    cleanup_replaced_asset_trees(assets_root);

    Ok(AssetBundleImportResult {
        imported_servants: has_servants,
        imported_craft_essences: has_ces,
        servant_files: servant_stats.files,
        craft_essence_files: ce_stats.files,
        install_dir: assets_root.to_string_lossy().into_owned(),
        installed_version: imported_version,
    })
}

#[tauri::command]
pub(crate) async fn pick_asset_bundle(
    app: crate::ProfileApp,
) -> Result<Option<Vec<String>>, String> {
    let picked = app
        .file_dialog()
        .add_filter("ZIP", &["zip"])
        .set_title("选择素材包或升级包（可多选升级包）")
        .blocking_pick_files();
    let Some(paths) = picked else {
        return Ok(None);
    };
    paths
        .into_iter()
        .map(|path| {
            path.into_path()
                .map(|path| path.to_string_lossy().into_owned())
                .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

#[tauri::command]
pub(crate) async fn import_asset_bundle(
    app: crate::ProfileApp,
    zip_paths: Vec<String>,
    cancel_state: crate::ProfileState<Arc<ResourceDownloadCancelState>>,
) -> Result<AssetBundleImportResult, String> {
    let zip_paths: Vec<_> = zip_paths.into_iter().map(PathBuf::from).collect();
    if zip_paths.iter().any(|path| !path.is_file()) {
        return Err("选择的压缩包不存在".to_string());
    }
    let manifest = assets_app_manifest(&app)?.manual_import;
    let lease = ProfileWork::reserve(&app, Resource::Assets)?;
    let assets_root = app_assets_dir(&app)?;
    let cancel_state = cancel_state.inner().clone();
    cancel_state.assets.store(false, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        let result = import_asset_bundles_from_zip_paths(
            &zip_paths,
            &assets_root,
            &manifest,
            &cancel_state.assets,
        )?;
        publish_change(&app, ResourceChange::Assets);
        refresh_asset_protocol_scope(&app)?;
        Ok(result)
    })
    .await
    .map_err(|e| format!("素材包导入任务失败: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_installed_merged_and_replaced() {
        let temp = tempfile::tempdir().unwrap();
        let import_root = temp.path().join("import");
        let assets_root = temp.path().join("assets");
        fs::create_dir_all(import_root.join("events")).unwrap();
        fs::write(import_root.join("events/catalog.json"), b"first").unwrap();
        install_asset_directories(&import_root, &assets_root, true).unwrap();
        assert_eq!(
            fs::read(assets_root.join("events/catalog.json")).unwrap(),
            b"first"
        );
        fs::write(assets_root.join("events/stale.json"), b"stale").unwrap();
        fs::write(import_root.join("events/catalog.json"), b"patched").unwrap();
        install_asset_directories(&import_root, &assets_root, false).unwrap();
        assert_eq!(
            fs::read(assets_root.join("events/catalog.json")).unwrap(),
            b"patched"
        );
        assert!(assets_root.join("events/stale.json").exists());
        install_asset_directories(&import_root, &assets_root, true).unwrap();
        assert!(!assets_root.join("events/stale.json").exists());
    }

    #[test]
    fn catalogs_only_pack_is_installed_patched_and_replaced() {
        let temp = tempfile::tempdir().unwrap();
        let import_root = temp.path().join("import");
        let assets_root = temp.path().join("assets");
        fs::create_dir_all(import_root.join("catalogs")).unwrap();
        fs::write(import_root.join("catalogs/servants.json"), b"[19]").unwrap();
        let (has_servants, has_ces, _, _) =
            install_asset_directories(&import_root, &assets_root, true).unwrap();
        assert!(!has_servants && !has_ces);
        assert_eq!(
            fs::read(assets_root.join("catalogs/servants.json")).unwrap(),
            b"[19]"
        );
        fs::write(assets_root.join("catalogs/events.json"), b"{}").unwrap();
        fs::write(import_root.join("catalogs/servants.json"), b"[20]").unwrap();
        install_asset_directories(&import_root, &assets_root, false).unwrap();
        assert_eq!(
            fs::read(assets_root.join("catalogs/servants.json")).unwrap(),
            b"[20]"
        );
        assert!(assets_root.join("catalogs/events.json").is_file());
        install_asset_directories(&import_root, &assets_root, true).unwrap();
        assert!(!assets_root.join("catalogs/events.json").exists());
    }

    #[test]
    fn install_asset_directories_accepts_skills_without_servants_or_ces() {
        let temp = tempfile::tempdir().unwrap();
        let import_root = temp.path().join("import");
        let assets_root = temp.path().join("assets");
        fs::create_dir_all(import_root.join("skills").join("2477450")).unwrap();
        fs::write(
            import_root
                .join("skills")
                .join("2477450")
                .join("skill.json"),
            b"{}",
        )
        .unwrap();

        let (has_servants, has_ces, servant_stats, ce_stats) =
            install_asset_directories(&import_root, &assets_root, true).unwrap();

        assert!(!has_servants);
        assert!(!has_ces);
        assert_eq!(servant_stats, FileCopyStats::default());
        assert_eq!(ce_stats, FileCopyStats::default());
        assert!(assets_root
            .join("skills")
            .join("2477450")
            .join("skill.json")
            .is_file());
    }

    #[test]
    fn install_asset_directories_rejects_archives_without_known_asset_dirs() {
        let temp = tempfile::tempdir().unwrap();
        let import_root = temp.path().join("import");
        let assets_root = temp.path().join("assets");
        fs::create_dir_all(import_root.join("other")).unwrap();

        let err = install_asset_directories(&import_root, &assets_root, true).unwrap_err();

        assert!(err.contains("servants/ces/icons/skills/mystic-codes/events/catalogs"));
    }

    #[test]
    fn cleanup_replaced_asset_trees_removes_all_managed_asset_dirs() {
        let temp = tempfile::tempdir().unwrap();
        let assets_root = temp.path();
        let stale_icons = assets_root.join("icons.replaced-123");
        let stale_skills = assets_root.join("skills.replaced-234");
        let stale_codes = assets_root.join("mystic-codes.replaced-456");
        let stale_events = assets_root.join("events.replaced-567");
        let stale_catalogs = assets_root.join("catalogs.replaced-678");
        let keep = assets_root.join("other.replaced-789");
        fs::create_dir_all(&stale_icons).unwrap();
        fs::create_dir_all(&stale_skills).unwrap();
        fs::create_dir_all(&stale_codes).unwrap();
        fs::create_dir_all(&stale_events).unwrap();
        fs::create_dir_all(&stale_catalogs).unwrap();
        fs::create_dir_all(&keep).unwrap();

        cleanup_replaced_asset_trees(assets_root);

        assert!(!stale_icons.exists());
        assert!(!stale_skills.exists());
        assert!(!stale_codes.exists());
        assert!(!stale_events.exists());
        assert!(!stale_catalogs.exists());
        assert!(keep.exists());
    }
}
