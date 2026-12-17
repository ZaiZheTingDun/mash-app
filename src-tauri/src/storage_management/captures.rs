use super::{load, migration, Location, StorageKind};
use crate::profiles::Profiles;
use std::fs::File;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub(super) const CONFIG: &str = "capture-history-storage.json";
pub(super) const LEGACY_CONFIG: &str = "capture-storage.json";
const PROFILE_HISTORY_DIR: &str = "packet-capture";
const MIGRATION_DIR_NAME: &str = "Mash-captures";

pub(super) fn is_history_storage(name: &str) -> bool {
    matches!(name, PROFILE_HISTORY_DIR | CONFIG | LEGACY_CONFIG)
        || name
            .strip_prefix(MIGRATION_DIR_NAME)
            .and_then(|suffix| suffix.strip_prefix('-'))
            .is_some_and(|id| Uuid::parse_str(id).is_ok())
}

pub(crate) struct CaptureLocation {
    app_root: PathBuf,
    profile_root: PathBuf,
    id: Uuid,
}

impl CaptureLocation {
    pub(crate) fn new(app_root: PathBuf, profile_root: PathBuf, id: Uuid) -> Self {
        Self {
            app_root,
            profile_root,
            id,
        }
    }

    pub(crate) fn read(&self) -> Result<(PathBuf, Option<(PathBuf, String)>), String> {
        profile_location(
            &load(&self.app_root.join(CONFIG))?,
            &self.profile_root,
            self.id,
        )
    }

    pub(crate) fn reserve(&self) -> Result<File, String> {
        reserve_read(&self.app_root)
    }
}

fn lock(root: &Path) -> Result<File, String> {
    let path = root.join("resource-locks/capture-storage.lock");
    crate::storage::open_lock_file(&path).map_err(|error| migration::io_error(&path, error))
}

pub(super) fn reserve_read(root: &Path) -> Result<File, String> {
    let lock = lock(root)?;
    lock.try_lock_shared()
        .map_err(|error| format!("正在迁移抓包记录，请稍后重试：{error}"))?;
    Ok(lock)
}

pub(super) fn reserve_move(root: &Path) -> Result<File, String> {
    let lock = lock(root)?;
    lock.try_lock()
        .map_err(|error| format!("正在读取或保存抓包记录，请稍后重试：{error}"))?;
    Ok(lock)
}

type ProfileLocation = (PathBuf, Option<(PathBuf, String)>);

pub(super) fn profile_location(
    shared: &Location,
    profile: &Path,
    id: Uuid,
) -> Result<ProfileLocation, String> {
    if let Some(root) = &shared.active {
        let marker = shared.marker.clone().ok_or("存储目录标记缺失")?;
        return Ok((root.join(id.to_string()), Some((root.clone(), marker))));
    }
    let old = load(&profile.join(LEGACY_CONFIG))?;
    let marker = old
        .active
        .as_ref()
        .map(|root| {
            old.marker
                .clone()
                .map(|marker| (root.clone(), marker))
                .ok_or("存储目录标记缺失")
        })
        .transpose()?;
    Ok((old.path(&profile.join(PROFILE_HISTORY_DIR)), marker))
}

pub(super) fn move_all(
    root: &Path,
    profiles: &Profiles,
    selected: &Path,
    report: impl FnMut(migration::Progress),
) -> Result<(), String> {
    let _guard = reserve_move(root)?;
    relocate(root, &profiles.storage_roots()?, selected, report)
}

pub(super) fn relocate(
    root: &Path,
    profiles: &[(Uuid, PathBuf)],
    selected: &Path,
    report: impl FnMut(migration::Progress),
) -> Result<(), String> {
    let config = root.join(CONFIG);
    let active = load(&config)?;
    let sources = profiles
        .iter()
        .map(|(id, profile)| {
            let (source, marker) = profile_location(&active, profile, *id)?;
            Ok(migration::Source::account(source, *id, marker))
        })
        .collect::<Result<Vec<_>, String>>()?;
    migration::move_checked(
        active,
        &config,
        selected,
        MIGRATION_DIR_NAME,
        StorageKind::Captures,
        &sources,
        report,
    )
    .map(|_| ())
}

pub(super) fn usage(shared: &Location, profiles: &[(Uuid, PathBuf)]) -> Result<u64, String> {
    profiles.iter().try_fold(0_u64, |total, (id, profile)| {
        let (path, marker) = profile_location(shared, profile, *id)?;
        if let Some((root, owner)) = marker {
            super::ensure_managed_directory(&root, &owner)?;
        }
        Ok(total.saturating_add(migration::managed_usage(&path, StorageKind::Captures)?))
    })
}
