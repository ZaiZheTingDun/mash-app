//! Application-wide storage locations and per-profile capture histories.
mod captures;
pub(crate) mod cleanup;
pub(crate) use captures::CaptureLocation;
mod migration;

use crate::paths::app_data_dir;
use crate::profiles::shared_resources::{publish_change, ProfileWork, Resource, ResourceChange};
use crate::profiles::Profiles;
use crate::storage::read_json_or_default;
use crate::ProfileApp;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{Emitter, Manager};

const ASSET_CONFIG: &str = "asset-storage.json";
const MARKER: &str = ".mash-storage.json";

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum StorageKind {
    Assets,
    Captures,
}

#[derive(Clone, Deserialize, Serialize)]
struct Snapshot {
    path: PathBuf,
    manifest: uuid::Uuid,
    marker: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    marker_root: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile_id: Option<uuid::Uuid>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct Location {
    active: Option<PathBuf>,
    marker: Option<String>,
    backups: Vec<Snapshot>,
}

impl Location {
    fn path(&self, fallback: &Path) -> PathBuf {
        self.active
            .clone()
            .unwrap_or_else(|| fallback.to_path_buf())
    }

    fn ensure_available(&self) -> Result<(), String> {
        if let Some(path) = &self.active {
            ensure_managed_directory(path, self.marker.as_deref().ok_or("存储目录标记缺失")?)?;
        }
        Ok(())
    }
}

pub(crate) fn ensure_managed_directory(path: &Path, owner: &str) -> Result<(), String> {
    let marker = fs::read(path.join(MARKER))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<String>(&bytes).ok());
    if marker.as_deref() == Some(owner) {
        return Ok(());
    }
    Err(format!(
        "存储目录不可用，请重新连接磁盘或恢复原目录：{}",
        path.display()
    ))
}

fn snapshot_manifest(config: &Path, id: uuid::Uuid) -> PathBuf {
    config
        .with_extension("snapshots")
        .join(format!("{id}.json"))
}

fn asset_readers_lock(app: &ProfileApp) -> Result<fs::File, String> {
    let path = app_data_dir(app.global()).join("resource-locks/asset-readers.lock");
    crate::storage::open_lock_file(&path).map_err(|error| migration::io_error(&path, error))
}

pub(crate) fn retain_assets_for_battle(app: &ProfileApp) -> Result<fs::File, String> {
    let lock = asset_readers_lock(app)?;
    lock.try_lock_shared()
        .map_err(|error| format!("正在清理素材旧副本，请稍后重试：{error}"))?;
    Ok(lock)
}

fn reserve_asset_backup_cleanup(app: &ProfileApp) -> Result<fs::File, String> {
    let lock = asset_readers_lock(app)?;
    lock.try_lock()
        .map_err(|error| format!("正在使用素材，请结束当前战斗后重试：{error}"))?;
    Ok(lock)
}

fn load(config: &Path) -> Result<Location, String> {
    read_json_or_default(config, "存储设置")
}

pub(crate) fn checked_assets_path(root: &Path) -> Result<PathBuf, String> {
    let location = load(&root.join(ASSET_CONFIG))?;
    location.ensure_available()?;
    Ok(location.path(&root.join("assets")))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DirectoryView {
    path: Option<PathBuf>,
    used_bytes: Option<u64>,
    unavailable: Option<String>,
}

impl DirectoryView {
    fn new(
        location: Result<Location, String>,
        fallback: &Path,
        used: impl FnOnce(&Location, &Path) -> Result<u64, String>,
    ) -> Self {
        match location {
            Ok(location) => {
                let path = location.path(fallback);
                let unavailable = location.ensure_available().err();
                let used_bytes = if unavailable.is_none() {
                    used(&location, &path).ok()
                } else {
                    None
                };
                Self {
                    path: Some(path),
                    used_bytes,
                    unavailable,
                }
            }
            Err(error) => Self {
                path: None,
                used_bytes: None,
                unavailable: Some(error),
            },
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StorageDirectories {
    assets: DirectoryView,
    captures: DirectoryView,
}

fn directories(app: &ProfileApp) -> StorageDirectories {
    let root = app_data_dir(app.global());
    StorageDirectories {
        assets: DirectoryView::new(
            load(&root.join(ASSET_CONFIG)),
            &root.join("assets"),
            |_, path| migration::managed_usage(path, StorageKind::Assets),
        ),
        captures: DirectoryView::new(load(&root.join(captures::CONFIG)), &root, |location, _| {
            captures::usage(location, &app.global().state::<Profiles>().storage_roots()?)
        }),
    }
}

#[tauri::command]
pub(crate) async fn get_storage_directories(app: ProfileApp) -> Result<StorageDirectories, String> {
    tauri::async_runtime::spawn_blocking(move || directories(&app))
        .await
        .map_err(|error| error.to_string())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MigrationUpdate<'a> {
    migration_id: &'a str,
    #[serde(flatten)]
    progress: migration::Progress,
}

#[tauri::command]
pub(crate) async fn move_storage_directory(
    app: ProfileApp,
    kind: StorageKind,
    migration_id: String,
) -> Result<Option<StorageDirectories>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(folder) = app.file_dialog().blocking_pick_folder() else {
            return Ok(None);
        };
        let selected = folder.into_path().map_err(|error| error.to_string())?;
        let _work = app.state::<ProfileWork>().reserve_io()?;
        let root = app_data_dir(app.global());
        let report = |progress| {
            let _ = app.emit(
                "storage-migration-progress",
                MigrationUpdate {
                    migration_id: &migration_id,
                    progress,
                },
            );
        };
        match kind {
            StorageKind::Assets => {
                let _resource = ProfileWork::reserve(&app, Resource::Assets)?;
                move_assets(&root, &selected, report)?;
                if let Err(error) =
                    crate::commands::assets::refresh_asset_protocol_scope(app.global())
                {
                    eprintln!("刷新素材访问范围失败：{error}");
                }
                crate::commands::catalog::invalidate_catalogs();
                publish_change(&app, ResourceChange::Assets);
            }
            StorageKind::Captures => {
                captures::move_all(&root, &app.global().state::<Profiles>(), &selected, report)?;
            }
        }
        let _ = app.global().emit("storage-directories-changed", ());
        Ok(Some(directories(&app)))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn move_assets(
    root: &Path,
    selected: &Path,
    report: impl FnMut(migration::Progress),
) -> Result<(), String> {
    let config = root.join(ASSET_CONFIG);
    let location = load(&config)?;
    let source = migration::Source::assets(location.path(&root.join("assets")), &location);
    migration::move_checked(
        location,
        &config,
        selected,
        "Mash-assets",
        StorageKind::Assets,
        &[source],
        report,
    )?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn migrate_test_assets(root: &Path, selected: &Path) {
    move_assets(root, selected, |_| {}).unwrap();
}

#[cfg(test)]
mod tests;
