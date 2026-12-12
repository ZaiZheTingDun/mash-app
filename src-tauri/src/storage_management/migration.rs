use super::{Location, Snapshot, StorageKind, MARKER};
use crate::commands::{
    assets::{ASSET_DIRS, ASSET_INCOMPLETE_MARKER, ASSET_VERSION_FILE},
    runtime::sha256_file,
};
use crate::storage::write_json_atomic;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(super) struct FileInfo {
    pub(super) relative: PathBuf,
    pub(super) bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) modified_ns: Option<u64>,
}

impl FileInfo {
    pub(super) fn same_path_and_size(&self, other: &Self) -> bool {
        self.relative == other.relative && self.bytes == other.bytes
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(super) struct StoredFile {
    #[serde(flatten)]
    pub(super) info: FileInfo,
    pub(super) sha256: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Phase {
    Preparing,
    Copying,
    Verifying,
    Switching,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Progress {
    pub(super) phase: Phase,
    pub(super) percent: Option<u8>,
    pub(super) eta_seconds: Option<u64>,
}

pub(super) fn io_error(path: &Path, error: io::Error) -> String {
    format!("无法访问 {}：{error}", path.display())
}

fn managed(kind: StorageKind, name: &str) -> bool {
    match kind {
        StorageKind::Assets => {
            ASSET_DIRS.contains(&name)
                || matches!(name, ASSET_VERSION_FILE | ASSET_INCOMPLETE_MARKER)
        }
        StorageKind::Captures => {
            name == "index.json"
                || name
                    .strip_suffix(".json")
                    .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
        }
    }
}

fn collect(root: &Path, relative: &Path, files: &mut Vec<FileInfo>) -> Result<(), String> {
    let path = root.join(relative);
    let meta = fs::symlink_metadata(&path).map_err(|error| io_error(&path, error))?;
    if meta.is_dir() {
        for entry in fs::read_dir(&path).map_err(|error| io_error(&path, error))? {
            let entry = entry.map_err(|error| io_error(&path, error))?;
            collect(root, &relative.join(entry.file_name()), files)?;
        }
    } else if meta.is_file() {
        files.push(FileInfo {
            relative: relative.to_path_buf(),
            bytes: meta.len(),
            modified_ns: meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .and_then(|elapsed| u64::try_from(elapsed.as_nanos()).ok()),
        });
    } else {
        return Err(format!("无法迁移链接或特殊文件：{}", path.display()));
    }
    Ok(())
}

pub(super) fn file_infos(root: &Path, kind: StorageKind) -> Result<Vec<FileInfo>, String> {
    let mut files = Vec::new();
    match fs::symlink_metadata(root) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(format!("存储位置不是文件夹：{}", root.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(files),
        Err(error) => return Err(io_error(root, error)),
    }
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(files),
        Err(error) => return Err(io_error(root, error)),
    };
    for entry in entries {
        let entry = entry.map_err(|error| io_error(root, error))?;
        let name = entry.file_name();
        if name.to_str().is_some_and(|name| managed(kind, name)) {
            collect(root, Path::new(&name), &mut files)?;
        }
    }
    files.sort_by(|a, b| a.relative.cmp(&b.relative));
    Ok(files)
}

pub(super) fn inventory(root: &Path, kind: StorageKind) -> Result<Vec<StoredFile>, String> {
    file_infos(root, kind)?
        .into_iter()
        .map(|info| {
            let sha256 = sha256_file(&root.join(&info.relative))?;
            Ok(StoredFile { info, sha256 })
        })
        .collect()
}

fn verified_digest(
    source: &Path,
    target: &Path,
    bytes: u64,
    buffers: &mut [[u8; 64 * 1024]; 2],
    advance: &mut impl FnMut(u64),
) -> Result<String, String> {
    let mut source_file = fs::File::open(source).map_err(|error| io_error(source, error))?;
    let mut target_file = fs::File::open(target).map_err(|error| io_error(target, error))?;
    let [source_buffer, target_buffer] = buffers;
    let mut digest = Sha256::new();
    let mut remaining = bytes;
    while remaining > 0 {
        let len = remaining.min(source_buffer.len() as u64) as usize;
        let expected = &mut source_buffer[..len];
        let copied = &mut target_buffer[..len];
        source_file
            .read_exact(expected)
            .map_err(|error| io_error(source, error))?;
        target_file
            .read_exact(copied)
            .map_err(|error| io_error(target, error))?;
        if expected != copied {
            return Err(format!("文件复制校验失败，请重试：{}", target.display()));
        }
        digest.update(expected);
        remaining -= len as u64;
        advance((len as u64) * 2);
    }
    if source_file
        .read(&mut source_buffer[..1])
        .map_err(|error| io_error(source, error))?
        != 0
        || target_file
            .read(&mut target_buffer[..1])
            .map_err(|error| io_error(target, error))?
            != 0
    {
        return Err(format!("文件大小在校验期间已变更：{}", source.display()));
    }
    Ok(format!("{digest:x}", digest = digest.finalize()))
}

fn remaining_seconds(elapsed: Duration, processed: u128, total: u128) -> Option<u64> {
    if elapsed < Duration::from_secs(1) || processed == 0 || processed >= total {
        return None;
    }
    Some((elapsed.as_secs_f64() * (total - processed) as f64 / processed as f64).ceil() as u64)
}

fn track_progress(phase: Phase, bytes: u128, mut report: impl FnMut(Progress)) -> impl FnMut(u64) {
    let (offset, phase_total) = if phase == Phase::Copying {
        (0, bytes)
    } else {
        (bytes, bytes * 2)
    };
    let started = Instant::now();
    let mut last_time = Duration::ZERO;
    let mut processed = 0;
    let mut last = None;
    move |delta| {
        processed = (processed + u128::from(delta)).min(phase_total);
        let elapsed = started.elapsed();
        let percent = if bytes > 0 {
            Some(((offset + processed) * 99 / (bytes * 3)) as u8)
        } else {
            None
        };
        let progress = Progress {
            phase,
            percent,
            eta_seconds: remaining_seconds(elapsed, processed, phase_total),
        };
        if last.is_none_or(|old: Progress| {
            old.percent != progress.percent
                || (old != progress && elapsed - last_time >= Duration::from_secs(1))
        }) {
            report(progress);
            last = Some(progress);
            last_time = elapsed;
        }
    }
}

pub(super) struct Source {
    pub(super) path: PathBuf,
    destination: PathBuf,
    profile_id: Option<uuid::Uuid>,
    marker: Option<(PathBuf, String)>,
}

impl Source {
    pub(super) fn assets(path: PathBuf, location: &Location) -> Self {
        Self {
            marker: location
                .marker
                .as_ref()
                .map(|marker| (path.clone(), marker.clone())),
            path,
            destination: PathBuf::new(),
            profile_id: None,
        }
    }

    pub(super) fn account(
        path: PathBuf,
        id: uuid::Uuid,
        marker: Option<(PathBuf, String)>,
    ) -> Self {
        Self {
            path,
            destination: PathBuf::from(id.to_string()),
            profile_id: Some(id),
            marker,
        }
    }

    fn ensure_available(&self) -> Result<(), String> {
        if let Some((root, owner)) = &self.marker {
            super::ensure_managed_directory(root, owner)?;
        }
        Ok(())
    }
}

pub(super) fn move_checked(
    mut location: Location,
    config: &Path,
    parent: &Path,
    name: &str,
    kind: StorageKind,
    sources: &[Source],
    mut report: impl FnMut(Progress),
) -> Result<Location, String> {
    report(Progress {
        phase: Phase::Preparing,
        percent: None,
        eta_seconds: None,
    });
    location.ensure_available()?;
    let parent = parent
        .canonicalize()
        .map_err(|error| io_error(parent, error))?;
    if location
        .active
        .as_ref()
        .is_some_and(|active| parent.starts_with(active))
    {
        return Err("请选择原目录之外的位置".into());
    }
    let destination = parent.join(format!("{name}-{}", uuid::Uuid::new_v4()));
    let stage = tempfile::Builder::new()
        .prefix(".mash-migration-")
        .tempdir_in(&parent)
        .map_err(|error| io_error(&parent, error))?;
    let mut copies = Vec::new();
    for source in sources {
        source.ensure_available()?;
        let real_source = match source.path.canonicalize() {
            Ok(path) => path,
            Err(error) if error.kind() == io::ErrorKind::NotFound => source.path.clone(),
            Err(error) => return Err(io_error(&source.path, error)),
        };
        if parent.starts_with(&real_source) {
            return Err("请选择原目录之外的位置".into());
        }
        let before = file_infos(&source.path, kind)?;
        copies.push((source, real_source, before));
    }

    let total_bytes = copies
        .iter()
        .flat_map(|(_, _, files)| files)
        .map(|file| u128::from(file.bytes))
        .sum();
    {
        let mut copied = track_progress(Phase::Copying, total_bytes, &mut report);
        copied(0);
        for (source, _, before) in &copies {
            for file in before {
                let target = stage.path().join(&source.destination).join(&file.relative);
                if let Some(directory) = target.parent() {
                    fs::create_dir_all(directory).map_err(|error| io_error(directory, error))?;
                }
                let bytes = fs::copy(source.path.join(&file.relative), &target)
                    .map_err(|error| io_error(&target, error))?;
                copied(bytes);
            }
        }
    }

    let mut manifests = Vec::with_capacity(copies.len());
    {
        let mut verified = track_progress(Phase::Verifying, total_bytes, &mut report);
        verified(0);
        let mut buffers = [[0; 64 * 1024]; 2];
        for (source, _, before) in &copies {
            let target = stage.path().join(&source.destination);
            let staged = file_infos(&target, kind)?;
            if staged.len() != before.len()
                || staged
                    .iter()
                    .zip(before)
                    .any(|(target, source)| !target.same_path_and_size(source))
            {
                return Err("文件复制校验失败，请重试".into());
            }
            let mut manifest = Vec::with_capacity(before.len());
            for info in before {
                let sha256 = verified_digest(
                    &source.path.join(&info.relative),
                    &target.join(&info.relative),
                    info.bytes,
                    &mut buffers,
                    &mut verified,
                )?;
                manifest.push(StoredFile {
                    info: info.clone(),
                    sha256,
                });
            }
            manifests.push(manifest);
        }
    }
    for (source, _, before) in &copies {
        source.ensure_available()?;
        if file_infos(&source.path, kind)? != *before {
            return Err("文件在迁移期间已变更，请重试".into());
        }
    }
    location.ensure_available()?;
    report(Progress {
        phase: Phase::Switching,
        percent: (total_bytes > 0).then_some(99),
        eta_seconds: None,
    });
    let owner = uuid::Uuid::new_v4().to_string();
    write_json_atomic(&stage.path().join(MARKER), &owner, "存储目录标记")?;
    let mut manifest_paths = Vec::new();
    let result = (|| {
        for ((source, real_source, _), files) in copies.into_iter().zip(manifests) {
            if files.is_empty() {
                continue;
            }
            let manifest = uuid::Uuid::new_v4();
            let manifest_path = super::snapshot_manifest(config, manifest);
            write_json_atomic(&manifest_path, &files, "迁移副本清单")?;
            manifest_paths.push(manifest_path);
            location.backups.push(Snapshot {
                path: real_source,
                manifest,
                marker: source.marker.as_ref().map(|(_, owner)| owner.clone()),
                marker_root: source.marker.as_ref().map(|(root, _)| root.clone()),
                profile_id: source.profile_id,
            });
        }
        fs::rename(stage.path(), &destination).map_err(|error| io_error(&destination, error))?;
        location.active = Some(destination.clone());
        location.marker = Some(owner);
        if let Err(error) = write_json_atomic(config, &location, "存储设置") {
            if fs::rename(&destination, stage.path()).is_err() {
                return Err(format!("{error}。迁移副本保留于 {}", destination.display()));
            }
            return Err(error);
        }
        Ok(location)
    })();
    if result.is_err() {
        for path in manifest_paths {
            let _ = fs::remove_file(path);
        }
    }
    result
}

fn children(root: &Path) -> Result<Option<fs::ReadDir>, String> {
    match fs::read_dir(root) {
        Ok(entries) => Ok(Some(entries)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(root, error)),
    }
}

fn bytes(path: &Path) -> Result<u64, String> {
    let meta = fs::symlink_metadata(path).map_err(|error| io_error(path, error))?;
    if meta.is_file() {
        return Ok(meta.len());
    }
    if !meta.is_dir() {
        return Ok(0);
    }
    let Some(mut entries) = children(path)? else {
        return Ok(0);
    };
    entries.try_fold(0_u64, |total, entry| {
        let entry = entry.map_err(|error| io_error(path, error))?;
        Ok(total.saturating_add(bytes(&entry.path())?))
    })
}

pub(super) fn has_managed_entries(root: &Path, kind: StorageKind) -> Result<bool, String> {
    let Some(entries) = children(root)? else {
        return Ok(false);
    };
    for entry in entries {
        let entry = entry.map_err(|error| io_error(root, error))?;
        let name = entry.file_name();
        if !name.to_str().is_some_and(|name| managed(kind, name)) {
            continue;
        }
        let path = entry.path();
        let file_type = entry.file_type().map_err(|error| io_error(&path, error))?;
        if file_type.is_file()
            || (file_type.is_dir()
                && children(&path)?.is_some_and(|mut entries| entries.next().is_some()))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn managed_usage(root: &Path, kind: StorageKind) -> Result<u64, String> {
    let Some(mut entries) = children(root)? else {
        return Ok(0);
    };
    entries.try_fold(0_u64, |total, entry| {
        let entry = entry.map_err(|error| io_error(root, error))?;
        let included = entry.file_name().to_str().is_some_and(|name| {
            managed(kind, name) || matches!(kind, StorageKind::Assets) && name == ".downloads"
        });
        if included {
            Ok(total.saturating_add(bytes(&entry.path())?))
        } else {
            Ok(total)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_waits_for_data_and_uses_the_current_phase_throughput() {
        assert_eq!(remaining_seconds(Duration::from_millis(900), 15, 60), None);
        assert_eq!(remaining_seconds(Duration::from_secs(3), 0, 60), None);
        assert_eq!(remaining_seconds(Duration::from_secs(3), 15, 60), Some(9));
        assert_eq!(remaining_seconds(Duration::from_secs(1), 40, 60), Some(1));
        assert_eq!(remaining_seconds(Duration::from_secs(3), 60, 60), None);
    }
}
