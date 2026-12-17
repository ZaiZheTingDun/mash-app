use super::{captures, load, migration, Location, Snapshot, StorageKind, ASSET_CONFIG};
use crate::commands::runtime;
use crate::paths::{app_data_dir, legacy_app_data_candidates, profile_data_dir};
use crate::profiles::shared_resources::{ProfileWork, Resource};
use crate::ProfileApp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const SCREENSHOT_DIRS: &[&str] = &[
    "battle-before-attack",
    "loot-screenshots",
    "bond-level-up-screenshots",
    "unrecognized-critical-chances",
    "unknown-screen-timeouts",
    "skill-use-probes",
    "rank-up-quest",
    "interlude",
    "interlude-quest",
    "support-capture",
];

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Category {
    AssetDownloads,
    RuntimeDownloads,
    OldRuntimes,
    AssetBackups,
    CaptureBackups,
    Screenshots,
}

impl Category {
    const ALL: [Self; 6] = [
        Self::AssetDownloads,
        Self::RuntimeDownloads,
        Self::OldRuntimes,
        Self::AssetBackups,
        Self::CaptureBackups,
        Self::Screenshots,
    ];

    fn recommended(self) -> bool {
        matches!(
            self,
            Self::AssetDownloads | Self::RuntimeDownloads | Self::OldRuntimes
        )
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    path: PathBuf,
    bytes: u64,
    modified: Option<u64>,
    files: u64,
    directory: bool,
    digest: Option<String>,
}

fn timestamp(meta: &fs::Metadata) -> Option<u64> {
    Some(
        meta.modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_millis() as u64,
    )
}

fn file(path: PathBuf, meta: &fs::Metadata) -> Item {
    Item {
        path,
        bytes: meta.len(),
        modified: timestamp(meta),
        files: 1,
        directory: false,
        digest: None,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupEstimate {
    files: u64,
    bytes: u64,
    fingerprint: String,
}

fn estimate(items: &[Item]) -> Result<CleanupEstimate, String> {
    Ok(CleanupEstimate {
        files: items.iter().map(|item| item.files).sum(),
        bytes: items.iter().map(|item| item.bytes).sum(),
        fingerprint: fingerprint(items)?,
    })
}

fn fingerprint(items: &[Item]) -> Result<String, String> {
    let snapshot = serde_json::to_vec(items).map_err(|error| error.to_string())?;
    Ok(format!("{:x}", Sha256::digest(snapshot)))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupTargets {
    groups: Vec<CleanupTarget>,
    legacy_directories: Vec<LegacyTarget>,
}

#[derive(Serialize)]
struct CleanupTarget {
    category: Category,
    recommended: bool,
}

#[derive(Serialize)]
struct LegacyTarget {
    id: usize,
    path: PathBuf,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum CleanupScope {
    Category { category: Category },
    Legacy { id: usize },
}

#[derive(Default)]
struct LegacyPlan {
    files: Vec<Item>,
    empty_after_cleanup: Vec<PathBuf>,
}

impl LegacyPlan {
    fn scan(path: &Path, protected: &[&Path]) -> Result<Self, String> {
        fn walk(path: PathBuf, protected: &[&Path], plan: &mut LegacyPlan) -> Result<bool, String> {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if protected.contains(&path.as_path()) || captures::is_history_storage(name) {
                return Ok(false);
            }
            let meta =
                fs::symlink_metadata(&path).map_err(|error| migration::io_error(&path, error))?;
            if meta.is_dir() {
                let mut empty = true;
                for child in paths(&path)? {
                    empty &= walk(child, protected, plan)?;
                }
                if empty {
                    plan.empty_after_cleanup.push(path);
                }
                Ok(empty)
            } else if meta.is_file() {
                plan.files.push(file(path, &meta));
                Ok(true)
            } else {
                Ok(false)
            }
        }

        let mut plan = Self::default();
        walk(path.to_path_buf(), protected, &mut plan)?;
        plan.files.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(plan)
    }

    fn execute(self, expected_fingerprint: Option<&str>) -> Result<CleanupResult, String> {
        validate_preview(&self.files, expected_fingerprint)?;
        let mut result = CleanupResult::default();
        if self.files.is_empty() {
            return Ok(result);
        }
        remove_files(self.files, &mut result);
        if result.warnings.is_empty() {
            for path in self.empty_after_cleanup {
                if let Err(error) = fs::remove_dir(&path) {
                    result.warnings.push(migration::io_error(&path, error));
                }
            }
        }
        Ok(result)
    }
}

#[derive(Deserialize)]
pub(crate) struct CleanupSelection {
    category: Category,
    fingerprint: Option<String>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CleanupResult {
    files: u64,
    bytes: u64,
    warnings: Vec<String>,
}

fn paths(root: &Path) -> Result<Vec<PathBuf>, String> {
    let meta = match fs::symlink_metadata(root) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(migration::io_error(root, error)),
    };
    if !meta.is_dir() {
        return Ok(Vec::new());
    }
    fs::read_dir(root)
        .map_err(|error| migration::io_error(root, error))?
        .map(|entry| {
            entry
                .map(|entry| entry.path())
                .map_err(|error| migration::io_error(root, error))
        })
        .collect()
}

fn directory_item(path: PathBuf) -> Result<Item, String> {
    // PyInstaller can contain symlinks. Count them as entries without reading
    // targets. Tree deletion also leaves symlink targets alone.
    fn walk(path: PathBuf, items: &mut Vec<Item>) -> Result<(), String> {
        let meta =
            fs::symlink_metadata(&path).map_err(|error| migration::io_error(&path, error))?;
        if meta.is_dir() {
            for child in paths(&path)? {
                walk(child, items)?;
            }
        } else {
            items.push(file(path, &meta));
        }
        Ok(())
    }
    let mut items = Vec::new();
    walk(path.clone(), &mut items)?;
    items.sort_by(|a, b| a.path.cmp(&b.path));
    let tree = estimate(&items)?;
    Ok(Item {
        path,
        bytes: tree.bytes,
        modified: None,
        files: tree.files,
        directory: true,
        digest: Some(tree.fingerprint),
    })
}

fn downloads(root: &Path) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    for path in paths(&root.join(".downloads"))? {
        let meta =
            fs::symlink_metadata(&path).map_err(|error| migration::io_error(&path, error))?;
        if meta.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        {
            items.push(file(path, &meta));
        }
    }
    Ok(items)
}

fn screenshot_files(root: &Path, items: &mut Vec<Item>, first_only: bool) -> Result<(), String> {
    for path in paths(root)? {
        let meta =
            fs::symlink_metadata(&path).map_err(|error| migration::io_error(&path, error))?;
        if meta.is_dir() {
            screenshot_files(&path, items, first_only)?;
        } else if meta.is_file()
            && matches!(
                path.extension().and_then(|ext| ext.to_str()),
                Some("png" | "jpg" | "jpeg")
            )
        {
            items.push(file(path, &meta));
        }
        if first_only && !items.is_empty() {
            break;
        }
    }
    Ok(())
}

fn old_runtimes(
    root: &Path,
    required: &str,
    recorded: Option<&str>,
    scan: CleanupScan,
) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    for path in paths(&runtime::runtime_base_root(root))? {
        let Some(version) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if version == required
            || recorded == Some(version)
            || !meta.is_dir()
            || !runtime::runtime_executable_path(root, version).is_file()
        {
            continue;
        }
        if scan == CleanupScan::Discover {
            return Ok(vec![file(path, &meta)]);
        }
        items.push(directory_item(path)?);
    }
    Ok(items)
}

fn backup_available(snapshot: &Snapshot) -> bool {
    snapshot.path.canonicalize().ok().as_ref() == Some(&snapshot.path)
        && snapshot.marker.as_deref().is_none_or(|marker| {
            let root = snapshot.marker_root.as_deref().unwrap_or(&snapshot.path);
            super::ensure_managed_directory(root, marker).is_ok()
        })
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum CleanupScan {
    // Discovery only checks existence. Its item metadata is never used for totals.
    Discover,
    Plan,
}

fn contains_files(inventory: &[migration::StoredFile], files: &[migration::StoredFile]) -> bool {
    files.iter().all(|entry| {
        inventory
            .binary_search_by(|file| file.info.relative.cmp(&entry.info.relative))
            .is_ok_and(|index| {
                inventory[index].info.same_path_and_size(&entry.info)
                    && inventory[index].sha256 == entry.sha256
            })
    })
}

fn backup_entries(
    path: &Path,
    files: Vec<migration::StoredFile>,
) -> impl Iterator<Item = Item> + '_ {
    files.into_iter().map(|entry| Item {
        path: path.join(entry.info.relative),
        bytes: entry.info.bytes,
        modified: None,
        files: 1,
        directory: false,
        digest: Some(entry.sha256),
    })
}

fn snapshot_items(
    config: &Path,
    snapshot: &Snapshot,
    kind: StorageKind,
    scan: CleanupScan,
) -> Result<Vec<Item>, String> {
    let Ok(meta) = fs::symlink_metadata(&snapshot.path) else {
        return Ok(Vec::new());
    };
    if !meta.is_dir() || !backup_available(snapshot) {
        return Ok(Vec::new());
    }
    if scan == CleanupScan::Discover {
        return Ok(migration::has_managed_entries(&snapshot.path, kind)?
            .then(|| file(snapshot.path.clone(), &meta))
            .into_iter()
            .collect());
    }
    let manifest = super::snapshot_manifest(config, snapshot.manifest);
    let mut original: Vec<migration::StoredFile> =
        crate::storage::read_json_or_default(&manifest, "迁移副本清单")?;
    original.sort_by(|left, right| left.info.relative.cmp(&right.info.relative));
    // A committed migration identifies the old copy. The manifest limits
    // deletion to paths that belonged to it, even if other files were added.
    let candidates = migration::file_infos(&snapshot.path, kind)?
        .into_iter()
        .filter(|info| {
            original
                .binary_search_by(|file| file.info.relative.cmp(&info.relative))
                .is_ok()
        })
        .map(|info| Item {
            path: snapshot.path.join(info.relative),
            bytes: info.bytes,
            modified: info.modified_ns.map(|nanos| nanos / 1_000_000),
            files: 1,
            directory: false,
            digest: None,
        })
        .collect();
    Ok(candidates)
}

fn asset_backups(
    config: &Path,
    location: &Location,
    scan: CleanupScan,
) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    for snapshot in &location.backups {
        if location.active.as_ref() != Some(&snapshot.path) {
            items.extend(snapshot_items(config, snapshot, StorageKind::Assets, scan)?);
            if scan == CleanupScan::Discover && !items.is_empty() {
                break;
            }
        }
    }
    Ok(items)
}

fn capture_backups(
    root: &Path,
    profile: &Path,
    id: uuid::Uuid,
    scan: CleanupScan,
) -> Result<Vec<Item>, String> {
    let config = root.join(captures::CONFIG);
    let shared = load(&config)?;
    let legacy_config = profile.join(captures::LEGACY_CONFIG);
    let legacy = load(&legacy_config)?;
    let (active, _) = captures::profile_location(&shared, profile, id)?;
    let active = active.canonicalize().unwrap_or(active);
    let is_active = |path: &Path| {
        path.starts_with(&active)
            || active.starts_with(path)
            || shared
                .active
                .as_ref()
                .is_some_and(|root| path.starts_with(root) || root.starts_with(path))
    };

    let mut snapshots = shared
        .backups
        .iter()
        .filter(|snapshot| snapshot.profile_id == Some(id))
        .map(|snapshot| (&config, snapshot))
        .chain(
            legacy
                .backups
                .iter()
                .filter(|snapshot| snapshot.profile_id.is_none_or(|owner| owner == id))
                .map(|snapshot| (&legacy_config, snapshot)),
        );
    let mut items = Vec::new();
    for (config, snapshot) in snapshots.clone() {
        if !is_active(&snapshot.path) {
            items.extend(snapshot_items(
                config,
                snapshot,
                StorageKind::Captures,
                scan,
            )?);
            if scan == CleanupScan::Discover && !items.is_empty() {
                return Ok(items);
            }
        }
    }

    // Early shared migrations could leave the original profile directory
    // without a manifest. Only offer it when the live history contains
    // identical copies of every managed file there.
    if shared.active.is_none() || shared.ensure_available().is_err() {
        return Ok(items);
    }
    let (source, marker) = captures::profile_location(&Location::default(), profile, id)?;
    if !fs::symlink_metadata(&source).is_ok_and(|meta| meta.is_dir())
        || marker
            .as_ref()
            .is_some_and(|(root, marker)| super::ensure_managed_directory(root, marker).is_err())
    {
        return Ok(items);
    }
    let source = source
        .canonicalize()
        .map_err(|error| migration::io_error(&source, error))?;
    if is_active(&source) || snapshots.any(|(_, snapshot)| snapshot.path == source) {
        return Ok(items);
    }
    if scan == CleanupScan::Discover {
        if migration::has_managed_entries(&source, StorageKind::Captures)? {
            let meta = fs::symlink_metadata(&source)
                .map_err(|error| migration::io_error(&source, error))?;
            items.push(file(source, &meta));
        }
        return Ok(items);
    }
    let previous = migration::inventory(&source, StorageKind::Captures)?;
    if !previous.is_empty()
        && contains_files(
            &migration::inventory(&active, StorageKind::Captures)?,
            &previous,
        )
    {
        items.extend(backup_entries(&source, previous));
    }
    Ok(items)
}

fn screenshots(profile_root: &Path, first_only: bool) -> Result<Vec<Item>, String> {
    let debug = profile_root.join("debug");
    let mut items = Vec::new();
    if fs::symlink_metadata(&debug).is_ok_and(|meta| meta.is_dir()) {
        for directory in SCREENSHOT_DIRS {
            screenshot_files(&debug.join(directory), &mut items, first_only)?;
            if first_only && !items.is_empty() {
                break;
            }
        }
    }
    Ok(items)
}

fn items(app: &ProfileApp, category: Category, scan: CleanupScan) -> Result<Vec<Item>, String> {
    let mut items = match category {
        Category::AssetDownloads => {
            let root = app_data_dir(app.global());
            let location = load(&root.join(ASSET_CONFIG))?;
            let mut candidates = Vec::new();
            if location.ensure_available().is_ok() {
                candidates.extend(downloads(&location.path(&root.join("assets")))?);
            }
            for backup in &location.backups {
                if backup_available(backup) {
                    candidates.extend(downloads(&backup.path)?);
                }
            }
            candidates
        }
        Category::RuntimeDownloads => downloads(
            &app_data_dir(app.global())
                .join("runtime")
                .join(runtime::RUNTIME_DIR_NAME),
        )?,
        Category::OldRuntimes => {
            let manifest = runtime::runtime_manifest(app.global())?;
            let platform = runtime::runtime_platform_key();
            let artifact = manifest
                .platforms
                .get(&platform)
                .ok_or("无法确认当前运行库的版本")?;
            let root = app_data_dir(app.global())
                .join("runtime")
                .join(runtime::RUNTIME_DIR_NAME);
            let installed = runtime::read_runtime_version(&root);
            old_runtimes(
                &root,
                &artifact.runtime_version,
                installed.as_ref().map(|it| it.version.as_str()),
                scan,
            )?
        }
        Category::AssetBackups => {
            let config = app_data_dir(app.global()).join(ASSET_CONFIG);
            asset_backups(&config, &load(&config)?, scan)?
        }
        Category::CaptureBackups => capture_backups(
            &app_data_dir(app.global()),
            &profile_data_dir(app),
            app.id(),
            scan,
        )?,
        Category::Screenshots => {
            screenshots(&profile_data_dir(app), scan == CleanupScan::Discover)?
        }
    };
    items.sort_by(|a, b| a.path.cmp(&b.path));
    items.dedup_by(|a, b| a.path == b.path);
    Ok(items)
}

fn legacy_dirs(current: &Path) -> Vec<(usize, PathBuf)> {
    legacy_app_data_candidates(current)
        .into_iter()
        .enumerate()
        .filter(|(_, path)| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir()))
        .collect()
}

fn legacy_plan(current: &Path, path: &Path) -> Result<LegacyPlan, String> {
    let current_root = current
        .canonicalize()
        .map_err(|error| migration::io_error(current, error))?;
    let parent = path.parent().ok_or("找不到旧应用数据目录")?;
    let name = path.file_name().ok_or("找不到旧应用数据目录")?;
    let path = parent
        .canonicalize()
        .map_err(|error| migration::io_error(parent, error))?
        .join(name);
    let assets = load(&current.join(ASSET_CONFIG))?.path(&current_root.join("assets"));
    LegacyPlan::scan(&path, &[&current_root, &assets])
}

#[tauri::command]
pub(crate) async fn list_storage_cleanup(app: ProfileApp) -> Result<CleanupTargets, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let groups = Category::ALL
            .into_iter()
            .filter_map(
                |category| match items(&app, category, CleanupScan::Discover) {
                    Ok(items) if items.is_empty() => None,
                    Ok(_) => Some(CleanupTarget {
                        category,
                        recommended: category.recommended(),
                    }),
                    // Leave a failed probe available for a fresh check on confirmation.
                    Err(_) => Some(CleanupTarget {
                        category,
                        recommended: false,
                    }),
                },
            )
            .collect();
        let legacy_directories = legacy_dirs(&app_data_dir(app.global()))
            .into_iter()
            .map(|(id, path)| LegacyTarget { id, path })
            .collect();
        CleanupTargets {
            groups,
            legacy_directories,
        }
    })
    .await
    .map_err(|error| error.to_string())
}

fn legacy_items_path(current: &Path, id: usize) -> Result<PathBuf, String> {
    legacy_dirs(current)
        .into_iter()
        .find(|(candidate, _)| *candidate == id)
        .map(|(_, path)| path)
        .ok_or_else(|| "找不到旧应用数据目录，请重新扫描".into())
}

#[tauri::command]
pub(crate) async fn preview_storage_cleanup(
    app: ProfileApp,
    target: CleanupScope,
) -> Result<CleanupEstimate, String> {
    tauri::async_runtime::spawn_blocking(move || match target {
        CleanupScope::Category { category } => estimate(&items(&app, category, CleanupScan::Plan)?),
        CleanupScope::Legacy { id } => {
            let current = app_data_dir(app.global());
            let path = legacy_items_path(&current, id)?;
            estimate(&legacy_plan(&current, &path)?.files)
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

fn remove_item(item: &Item) -> Result<(), String> {
    let meta =
        fs::symlink_metadata(&item.path).map_err(|error| migration::io_error(&item.path, error))?;
    if item.directory && meta.is_dir() {
        return fs::remove_dir_all(&item.path)
            .map_err(|error| migration::io_error(&item.path, error));
    }
    if !item.directory
        && meta.is_file()
        && item.bytes == meta.len()
        && item
            .modified
            .is_none_or(|modified| timestamp(&meta) == Some(modified))
    {
        return fs::remove_file(&item.path).map_err(|error| migration::io_error(&item.path, error));
    }
    Err(format!("文件已变更，请重新预览：{}", item.path.display()))
}

fn validate_preview(items: &[Item], expected: Option<&str>) -> Result<(), String> {
    if let Some(expected) = expected {
        if fingerprint(items)? != expected {
            return Err("可清理的数据已变化，请重新预览后确认".into());
        }
    }
    Ok(())
}

fn execute_group(
    app: &ProfileApp,
    selection: CleanupSelection,
    result: &mut CleanupResult,
) -> Result<(), String> {
    let category = selection.category;
    let _resource = match category {
        Category::AssetDownloads | Category::AssetBackups => {
            Some(ProfileWork::reserve(app, Resource::Assets)?)
        }
        Category::RuntimeDownloads | Category::OldRuntimes => {
            Some(ProfileWork::reserve(app, Resource::Runtime)?)
        }
        Category::CaptureBackups | Category::Screenshots => None,
    };
    let _capture_location = if category == Category::CaptureBackups {
        Some(captures::reserve_read(&app_data_dir(app.global()))?)
    } else {
        None
    };
    let _asset_reader_guard = if category == Category::AssetBackups {
        Some(super::reserve_asset_backup_cleanup(app)?)
    } else {
        None
    };
    let items = items(app, category, CleanupScan::Plan)?;
    validate_preview(&items, selection.fingerprint.as_deref())?;
    remove_files(items, result);
    Ok(())
}

fn remove_files(items: Vec<Item>, result: &mut CleanupResult) {
    for item in items {
        match remove_item(&item) {
            Ok(()) => {
                result.files += item.files;
                result.bytes += item.bytes;
            }
            Err(error) => result.warnings.push(error),
        }
    }
}

#[tauri::command]
pub(crate) async fn clean_storage(
    app: ProfileApp,
    selections: Vec<CleanupSelection>,
) -> Result<CleanupResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _work = app.state::<ProfileWork>().reserve_io()?;
        let mut result = CleanupResult::default();
        for selection in selections {
            if let Err(error) = execute_group(&app, selection, &mut result) {
                result.warnings.push(error);
            }
        }
        Ok(result)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn clean_legacy_storage(
    app: ProfileApp,
    id: usize,
    expected_fingerprint: Option<String>,
) -> Result<CleanupResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _assets = ProfileWork::reserve(&app, Resource::Assets)?;
        let current = app_data_dir(app.global());
        let path = legacy_items_path(&current, id)?;
        legacy_plan(&current, &path)?.execute(expected_fingerprint.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_preview_only_selects_completed_zip_files() {
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join(".downloads");
        fs::create_dir(&cache).unwrap();
        fs::write(cache.join("old.zip"), b"completed zip").unwrap();
        fs::write(cache.join("downloading.zip.part"), b"partial").unwrap();
        fs::write(cache.join("readme.txt"), b"unrelated").unwrap();
        let items = downloads(temp.path()).unwrap();
        let preview = estimate(&items).unwrap();
        assert_eq!(preview.files, 1);
        assert_eq!(preview.bytes, 13);
        assert!(cache.join("old.zip").exists());
        remove_item(&items[0]).unwrap();
        assert!(!cache.join("old.zip").exists());
        assert!(cache.join("downloading.zip.part").is_file());
        assert!(cache.join("readme.txt").is_file());
    }

    #[test]
    fn excludes_required_and_recorded_runtime_versions() {
        let temp = tempfile::tempdir().unwrap();
        for version in ["required", "recorded", "old"] {
            let path = runtime::runtime_executable_path(temp.path(), version);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"runtime").unwrap();
        }
        let unrelated = runtime::runtime_base_root(temp.path()).join("notes");
        fs::create_dir(&unrelated).unwrap();
        let candidates =
            old_runtimes(temp.path(), "required", Some("recorded"), CleanupScan::Plan).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].path.file_name().unwrap(), "old");
        remove_item(&candidates[0]).unwrap();
        assert!(runtime::runtime_executable_path(temp.path(), "required").is_file());
        assert!(runtime::runtime_executable_path(temp.path(), "recorded").is_file());
        assert!(unrelated.is_dir());
    }

    #[test]
    fn preview_scans_all_managed_debug_screenshots_and_ignores_other_files() {
        let temp = tempfile::tempdir().unwrap();
        let debug = temp.path().join("debug/battle-before-attack");
        let loot = temp.path().join("debug/loot-screenshots");
        let keepsake = temp.path().join("screenshots/bond-level-up");
        for directory in [&debug, &loot, &keepsake] {
            fs::create_dir_all(directory).unwrap();
        }
        let keepsake = keepsake.join("outside.png");
        fs::write(&keepsake, b"keep").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(keepsake.parent().unwrap(), debug.join("link")).unwrap();

        let old = debug.join("old.png");
        let recent = loot.join("recent.jpg");
        fs::write(&old, b"old").unwrap();
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(UNIX_EPOCH + std::time::Duration::from_secs(5))
            .unwrap();
        fs::write(&recent, b"recent").unwrap();
        let notes = debug.join("old.json");
        fs::write(&notes, b"keep").unwrap();

        let discovery = screenshots(temp.path(), true).unwrap();
        assert_eq!(discovery.len(), 1);
        let items = screenshots(temp.path(), false).unwrap();
        let preview = estimate(&items).unwrap();
        assert_eq!(preview.files, 2);
        assert_eq!(preview.bytes, 9);
        assert!(old.is_file() && recent.is_file());
        for item in &items {
            remove_item(item).unwrap();
        }
        assert!(!old.exists() && !recent.exists());
        assert!(notes.is_file() && keepsake.is_file());
    }

    #[test]
    fn legacy_cleanup_preserves_capture_history_and_live_storage() {
        let temp = tempfile::tempdir().unwrap();
        let current = temp.path().join("com.xiaotongx.mash");
        let legacy = temp.path().join("com.mash.app");
        let managed_assets = legacy.join("storage").join("Mash-assets-example");
        let migrated_captures = legacy.join(format!("Mash-captures-{}", uuid::Uuid::new_v4()));
        let default_captures = legacy.join("profiles/account/packet-capture");
        for path in [
            &current,
            &managed_assets,
            &migrated_captures,
            &default_captures,
        ] {
            fs::create_dir_all(path).unwrap();
        }
        crate::storage::write_json_atomic(
            &current.join(ASSET_CONFIG),
            &Location {
                active: Some(managed_assets.canonicalize().unwrap()),
                ..Location::default()
            },
            "存储设置",
        )
        .unwrap();
        let project = legacy.join("projects.json");
        fs::write(&project, b"old project").unwrap();
        let keep = [
            current.join("projects.json"),
            managed_assets.join("assets-version.json"),
            migrated_captures.join("index.json"),
            default_captures.join("index.json"),
            legacy.join("capture-history-storage.json"),
        ];
        for file in &keep {
            fs::write(file, b"keep").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&current, legacy.join("link")).unwrap();

        let roots = legacy_dirs(&current);
        assert!(roots.iter().any(|(_, path)| *path == legacy));
        let result = legacy_plan(&current, &legacy)
            .unwrap()
            .execute(None)
            .unwrap();
        assert_eq!(result.files, 1);
        assert_eq!(result.bytes, 11);
        assert!(result.warnings.is_empty());
        assert!(!project.exists());
        assert!(keep.iter().all(|file| file.is_file()));
    }

    #[test]
    fn legacy_cleanup_rejects_changes_after_preview_and_removes_confirmed_directories() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("mash");
        let folder = path.join("cache");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("old.zip"), b"cache").unwrap();
        let preview = LegacyPlan::scan(&path, &[]).unwrap();
        let initial = fingerprint(&preview.files).unwrap();

        let added = path.join("another.zip");
        fs::write(&added, b"other").unwrap();
        let changed = LegacyPlan::scan(&path, &[]).unwrap();
        assert!(changed.execute(Some(&initial)).is_err());
        assert!(added.is_file() && folder.join("old.zip").is_file());

        let updated = LegacyPlan::scan(&path, &[]).unwrap();
        let confirmed = fingerprint(&updated.files).unwrap();
        let result = updated.execute(Some(&confirmed)).unwrap();
        assert_eq!(result.files, 2);
        assert!(result.warnings.is_empty());
        assert!(!path.exists());
    }

    #[test]
    fn only_registered_capture_backup_files_from_the_current_profile_are_removed() {
        let root = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let profiles = [uuid::Uuid::new_v4(), uuid::Uuid::new_v4()]
            .map(|id| (id, root.path().join(id.to_string())));
        let filename = format!("{}.json", uuid::Uuid::new_v4());
        for (_, profile) in &profiles {
            let history = profile.join("packet-capture");
            fs::create_dir_all(&history).unwrap();
            fs::write(history.join("index.json"), b"index").unwrap();
            fs::write(history.join(&filename), b"record").unwrap();
            fs::write(history.join("clients.json"), b"settings").unwrap();
        }

        captures::relocate(root.path(), &profiles, destination.path(), |_| {}).unwrap();
        let config = root.path().join(captures::CONFIG);
        let first = load(&config).unwrap().active.unwrap();
        captures::relocate(root.path(), &profiles, destination.path(), |_| {}).unwrap();
        let second = load(&config).unwrap().active.unwrap();
        let (id, profile) = &profiles[0];
        let first_history = first.join(id.to_string());
        let original_history = profile.join("packet-capture");
        fs::write(first_history.join("api-keys.json"), b"keep").unwrap();

        let candidates = capture_backups(root.path(), profile, *id, CleanupScan::Plan).unwrap();
        assert_eq!(candidates.len(), 4);
        assert!(candidates
            .iter()
            .all(|item| item.path.starts_with(&first_history)
                || item
                    .path
                    .starts_with(&original_history.canonicalize().unwrap())));

        fs::write(original_history.join(&filename), b"edited").unwrap();
        let added = original_history.join(format!("{}.json", uuid::Uuid::new_v4()));
        fs::write(&added, b"new data").unwrap();
        let mut result = CleanupResult::default();
        remove_files(
            capture_backups(root.path(), profile, *id, CleanupScan::Plan).unwrap(),
            &mut result,
        );
        assert_eq!(result.files, 4);
        assert!(result.warnings.is_empty());
        assert!(!first_history.join("index.json").exists());
        assert!(!first_history.join(&filename).exists());
        assert!(first_history.join("api-keys.json").is_file());
        assert!(!original_history.join(&filename).exists());
        assert!(!original_history.join("index.json").exists());
        assert_eq!(fs::read(&added).unwrap(), b"new data");
        assert!(original_history.join("clients.json").is_file());
        assert!(second.join(id.to_string()).join(&filename).is_file());

        let (other, profile) = &profiles[1];
        assert!(profile.join("packet-capture").join(&filename).is_file());
        assert!(first.join(other.to_string()).join(&filename).is_file());
        assert!(second.join(other.to_string()).join(&filename).is_file());
    }

    #[test]
    fn an_original_capture_folder_without_a_manifest_requires_an_identical_live_copy() {
        let root = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let id = uuid::Uuid::new_v4();
        let profile = root.path().join(id.to_string());
        let history = profile.join("packet-capture");
        fs::create_dir_all(&history).unwrap();
        fs::write(history.join("index.json"), b"index").unwrap();

        captures::relocate(
            root.path(),
            &[(id, profile.clone())],
            destination.path(),
            |_| {},
        )
        .unwrap();
        let config = root.path().join(captures::CONFIG);
        let mut location = load(&config).unwrap();
        location.backups.clear();
        crate::storage::write_json_atomic(&config, &location, "存储设置").unwrap();

        assert_eq!(
            capture_backups(root.path(), &profile, id, CleanupScan::Plan)
                .unwrap()
                .len(),
            1
        );
        let current = location.active.unwrap().join(id.to_string());
        fs::write(current.join("index.json"), b"other").unwrap();
        assert!(
            capture_backups(root.path(), &profile, id, CleanupScan::Plan)
                .unwrap()
                .is_empty()
        );
        assert!(history.join("index.json").is_file());
    }

    #[test]
    fn rejects_active_capture_selections_from_older_cleanup_previews() {
        let selection =
            serde_json::json!({ "category": "captureRecords", "fingerprint": "preview" });
        assert!(serde_json::from_value::<CleanupSelection>(selection).is_err());
    }

    #[test]
    fn selects_recorded_asset_backup_paths_without_rehashing_contents() {
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("assets");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("notes.txt"), b"keep").unwrap();
        let version = old.join("assets-version.json");
        fs::write(&version, b"original version").unwrap();
        let config = temp.path().join(ASSET_CONFIG);
        let location = Location::default();
        let source = migration::Source::assets(old.clone(), &location);
        let location = migration::move_checked(
            location,
            &config,
            temp.path(),
            "assets",
            StorageKind::Assets,
            &[source],
            |_| {},
        )
        .unwrap();
        let candidates = asset_backups(&config, &location, CleanupScan::Plan).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].path, version.canonicalize().unwrap());
        let manifest = super::super::snapshot_manifest(&config, location.backups[0].manifest);
        let original_manifest = fs::read(&manifest).unwrap();
        fs::write(&manifest, b"unreadable manifest format").unwrap();
        assert_eq!(
            asset_backups(&config, &location, CleanupScan::Discover)
                .unwrap()
                .len(),
            1
        );
        assert!(asset_backups(&config, &location, CleanupScan::Plan).is_err());
        fs::write(manifest, original_manifest).unwrap();

        fs::write(&version, b"changed and longer version").unwrap();
        let added = old.join("catalogs/extra.json");
        fs::create_dir(added.parent().unwrap()).unwrap();
        fs::write(&added, b"new data").unwrap();
        let candidates = asset_backups(&config, &location, CleanupScan::Plan).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].bytes, 26);
        let mut result = CleanupResult::default();
        validate_preview(&candidates, None).unwrap();
        remove_files(candidates, &mut result);
        assert_eq!(result.files, 1);
        assert!(!version.exists());
        assert_eq!(fs::read(&added).unwrap(), b"new data");
        assert!(old.join("notes.txt").is_file());
    }
}
