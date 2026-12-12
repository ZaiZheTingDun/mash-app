//! A commit owns one verified online step or the entire verified offline import.
//! Prepared content and backups stay on the asset volume. We only move managed
//! entries, never the active root, its storage metadata or the downloads cache.

use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Component;

pub(super) fn incomplete(root: &Path) -> bool {
    root.join(ASSET_INCOMPLETE_MARKER).exists()
}

/// Observe the whole operation, including failed commits and their rollback.
/// Take the snapshot under the shared asset write lease.
pub(super) struct InstallState<'a> {
    root: &'a Path,
    pub(super) was_incomplete: bool,
}

impl<'a> InstallState<'a> {
    pub(super) fn capture(root: &'a Path) -> Self {
        Self {
            root,
            was_incomplete: incomplete(root),
        }
    }

    pub(super) fn notify_if_changed(
        self,
        committed: bool,
        notify: impl FnOnce() -> Result<(), String>,
    ) {
        // A failed rollback also invalidates the displayed version. A clean
        // rollback or a failed download before a repair does not.
        if committed || (!self.was_incomplete && incomplete(self.root)) {
            if let Err(error) = notify() {
                eprintln!("[assets] 刷新素材访问范围失败: {error}");
            }
        }
    }
}

// None is an explicit deletion in an offline patch. Directory entries are
// whole managed trees; all other changes are individual files.
type Changes = BTreeMap<PathBuf, Option<PathBuf>>;

pub(super) fn commit(
    root: &Path,
    prepared: &Path,
    version: u32,
    replace: bool,
    cancel: &AtomicBool,
) -> Result<(), String> {
    commit_tree(root, prepared, version, replace, || {
        ensure_download_not_cancelled(cancel)
    })
}

pub(super) fn commit_tree(
    root: &Path,
    prepared: &Path,
    version: u32,
    replace: bool,
    check: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    let mut changes = Changes::new();
    let mut found = false;
    for name in ASSET_DIRS {
        check()?;
        let source = prepared.join(name);
        if !source.is_dir() {
            continue;
        }
        found = true;
        if replace {
            changes.insert(PathBuf::from(name), Some(source));
        } else {
            collect_files(prepared, Path::new(name), &mut changes, &check)?;
        }
    }
    if !found {
        return Err(format!("压缩包内未找到素材目录 ({})", ASSET_DIRS.join("/")));
    }
    commit_changes(root, changes, version, check)
}

pub(super) fn collect_files(
    root: &Path,
    relative: &Path,
    changes: &mut Changes,
    check: &impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    for entry in fs::read_dir(root.join(relative)).map_err(|e| format!("读取素材失败: {e}"))?
    {
        check()?;
        let entry = entry.map_err(|e| format!("读取素材失败: {e}"))?;
        let path = relative.join(entry.file_name());
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            collect_files(root, &path, changes, check)?;
        } else if kind.is_file() {
            changes.insert(path, Some(entry.path()));
        } else {
            return Err(format!("素材不是普通文件或目录: {}", path.display()));
        }
    }
    Ok(())
}

// Check every ancestor before writing so an installed symlink cannot redirect a change.
fn validate_destination(
    root: &Path,
    relative: &Path,
    missing_parents: &mut BTreeSet<PathBuf>,
) -> Result<(), String> {
    let directory = ASSET_DIRS.iter().any(|name| relative == Path::new(name));
    let mut path = root.to_path_buf();
    let target = root.join(relative);
    for part in relative.components() {
        if !matches!(part, Component::Normal(_)) {
            return Err("升级包包含无效素材路径".to_string());
        }
        path.push(part);
        let needs_directory = path != target || directory;
        match fs::symlink_metadata(&path) {
            Ok(meta) if needs_directory && meta.is_dir() => {}
            Ok(meta) if !needs_directory && meta.is_file() => {}
            Ok(_) => {
                return Err(format!(
                    "素材目标路径不是普通文件或目录: {}",
                    path.display()
                ))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if path != target {
                    missing_parents.insert(path.clone());
                }
            }
            Err(error) => return Err(format!("检查素材目标路径失败: {error}")),
        }
    }
    Ok(())
}

pub(super) fn commit_changes(
    root: &Path,
    changes: Changes,
    version: u32,
    check: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    apply(root, changes, check, || write_asset_version(root, version))
}

struct UndoMove {
    from: PathBuf,
    to: PathBuf,
}

fn move_entry(from: &Path, to: &Path, undo: &mut Vec<UndoMove>) -> Result<(), String> {
    fs::create_dir_all(to.parent().ok_or("无法定位素材目录")?)
        .map_err(|e| format!("创建素材目录失败: {e}"))?;
    fs::rename(from, to).map_err(|e| format!("移动素材失败 ({}): {e}", from.display()))?;
    undo.push(UndoMove {
        from: to.to_owned(),
        to: from.to_owned(),
    });
    Ok(())
}

fn apply(
    root: &Path,
    changes: Changes,
    check: impl Fn() -> Result<(), String>,
    publish_version: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    check()?;
    let mut missing_parents = BTreeSet::new();
    for relative in changes.keys() {
        check()?;
        validate_destination(root, relative, &mut missing_parents)?;
    }
    validate_destination(root, Path::new(ASSET_VERSION_FILE), &mut missing_parents)?;
    fs::create_dir_all(root).map_err(|e| format!("创建素材目录失败: {e}"))?;
    let backup = tempfile::Builder::new()
        .prefix(".assets-backup-")
        .tempdir_in(root)
        .map_err(|e| format!("创建素材备份目录失败: {e}"))?;
    let version = asset_version_path(root);
    let old_version = asset_version_path(backup.path());
    let had_version = version.try_exists().map_err(|e| e.to_string())?;
    if had_version {
        fs::copy(&version, &old_version).map_err(|e| format!("备份素材版本失败: {e}"))?;
    }
    let marker = root.join(ASSET_INCOMPLETE_MARKER);
    // A failed retry must not make a previous incomplete installation look valid.
    let retry = incomplete(root);
    if !retry {
        crate::storage::write_bytes_atomic(&marker, b"pending", "素材安装标记")?;
    }
    let _reset = crate::commands::catalog::reset_picker_cache_on_drop();
    let mut undo = Vec::new();
    let mut published = false;
    let result = (|| {
        for (relative, source) in changes {
            check()?;
            let target = root.join(&relative);
            if target.try_exists().map_err(|e| e.to_string())? {
                move_entry(&target, &backup.path().join(relative), &mut undo)?;
            }
            if let Some(source) = source {
                move_entry(&source, &target, &mut undo)?;
            }
        }
        check()?;
        publish_version()?;
        published = true;
        check()?;
        fs::remove_file(&marker).map_err(|e| format!("清除素材安装标记失败: {e}"))
    })();
    let Err(error) = result else { return Ok(()) };

    // Cancellation must never interrupt restoration. Reversing the moves
    // returns new files to staging before putting the original files back.
    let mut failures = Vec::new();
    if published {
        let restored = if had_version {
            fs::rename(&old_version, &version)
        } else {
            fs::remove_file(&version)
        };
        if let Err(e) = restored {
            failures.push(format!("恢复素材版本失败: {e}"));
        }
    }
    for op in undo.into_iter().rev() {
        // Never overwrite an entry that couldn't be moved out of the way.
        if op.to.exists() {
            failures.push(format!("恢复目标被占用: {}", op.to.display()));
        } else if let Err(e) = fs::rename(&op.from, &op.to) {
            failures.push(format!("{}: {e}", op.from.display()));
        }
    }
    // Only prune directories absent before the commit, deepest first.
    for path in missing_parents.into_iter().rev() {
        if let Err(error) = fs::remove_dir(&path) {
            if error.kind() != std::io::ErrorKind::NotFound {
                failures.push(format!("{}: {error}", path.display()));
            }
        }
    }
    if failures.is_empty() && !retry {
        if let Err(e) = fs::remove_file(&marker) {
            failures.push(format!("清除素材安装标记失败: {e}"));
        }
    }
    if failures.is_empty() {
        return Err(error);
    }
    let retained = backup.keep();
    // The UI collapses ordinary cancellation messages. Recovery instructions
    // take priority when cancellation itself could not be rolled back.
    Err(format!(
        "素材恢复未完成，请重新安装完整素材包。备份位置：{}。{}",
        retained.display(),
        failures.join("；")
    ))
}

#[cfg(test)]
mod tests;
