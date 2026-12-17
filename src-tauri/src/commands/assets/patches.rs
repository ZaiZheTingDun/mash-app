//! Offline mash-data patches: validate the entire chain before changing installed files.

use super::*;
use std::collections::BTreeMap;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct PatchManifest {
    from_version: u32,
    to_version: u32,
}

#[derive(serde::Deserialize)]
struct PatchDeletes {
    files: Vec<String>,
}

pub(super) struct PreparedPatch {
    root: PathBuf,
    manifest: PatchManifest,
    deletes: Vec<PathBuf>,
}

impl PreparedPatch {
    pub(super) fn from_version(&self) -> u32 {
        self.manifest.from_version
    }
    pub(super) fn to_version(&self) -> u32 {
        self.manifest.to_version
    }
}

fn metadata_path(extracted: &Path, root: &Path, name: &str) -> PathBuf {
    let nested = root.join(name);
    if nested.exists() {
        nested
    } else {
        extracted.join(name)
    }
}

fn asset_relative_path(value: &str) -> Result<PathBuf, String> {
    let parts: Vec<_> = value.split('/').collect();
    if parts.len() < 2
        || !ASSET_DIRS.contains(&parts[0])
        || parts.iter().any(|part| {
            part.is_empty() || *part == "." || *part == ".." || part.contains(['\\', ':'])
        })
    {
        return Err(format!("升级包包含无效素材路径: {value}"));
    }
    Ok(parts.iter().collect())
}

pub(super) fn read_patch(extracted: &Path, root: &Path) -> Result<Option<PreparedPatch>, String> {
    let path = metadata_path(extracted, root, "patch-manifest.json");
    if !path.exists() {
        return Ok(None);
    }
    let manifest: PatchManifest =
        serde_json::from_slice(&fs::read(path).map_err(|e| format!("读取升级包版本失败: {e}"))?)
            .map_err(|e| format!("解析升级包版本失败: {e}"))?;
    if manifest.to_version <= manifest.from_version {
        return Err("升级包的目标版本必须高于起始版本".to_string());
    }
    let deletes: PatchDeletes = serde_json::from_slice(
        &fs::read(metadata_path(extracted, root, "deletes.json"))
            .map_err(|e| format!("读取升级包删除清单失败: {e}"))?,
    )
    .map_err(|e| format!("解析升级包删除清单失败: {e}"))?;
    Ok(Some(PreparedPatch {
        root: root.to_path_buf(),
        manifest,
        deletes: deletes
            .files
            .iter()
            .map(|path| asset_relative_path(path))
            .collect::<Result<_, _>>()?,
    }))
}

pub(super) fn install_patches(
    mut patches: Vec<PreparedPatch>,
    assets_root: &Path,
    cancel: &AtomicBool,
) -> Result<AssetBundleImportResult, String> {
    let mut version = read_asset_version(assets_root)
        .ok_or("无法确定当前素材版本，请先安装完整素材包")?
        .version;
    if count_files_recursive(&assets_root.join("servants"))? == 0
        || count_files_recursive(&assets_root.join("ces"))? == 0
    {
        return Err("当前素材包不完整，请先安装完整素材包".to_string());
    }
    patches.sort_by_key(|patch| patch.manifest.from_version);
    let mut changes = BTreeMap::new();
    for patch in patches {
        ensure_asset_import_not_cancelled(cancel)?;
        if patch.manifest.from_version != version {
            return Err(format!(
                "升级包无法连续衔接：需要从 v{version} 升级，但所选包为 v{} → v{}",
                patch.manifest.from_version, patch.manifest.to_version
            ));
        }
        for name in ASSET_DIRS {
            if patch.root.join(name).is_dir() {
                transaction::collect_files(&patch.root, Path::new(name), &mut changes, &|| {
                    ensure_asset_import_not_cancelled(cancel)
                })?;
            }
        }
        for path in patch.deletes {
            changes.insert(path, None);
        }
        version = patch.manifest.to_version;
    }
    let mut result = AssetBundleImportResult {
        installed_version: version,
        install_dir: assets_root.to_string_lossy().into_owned(),
        ..Default::default()
    };
    for (path, source) in &changes {
        let value = path
            .to_str()
            .ok_or("升级包素材路径无效")?
            .replace(std::path::MAIN_SEPARATOR, "/");
        asset_relative_path(&value)?;
        if path.starts_with("servants") {
            result.imported_servants = true;
            result.servant_files += u64::from(source.is_some());
        } else if path.starts_with("ces") {
            result.imported_craft_essences = true;
            result.craft_essence_files += u64::from(source.is_some());
        }
    }
    transaction::commit_changes(assets_root, changes, version, || {
        ensure_asset_import_not_cancelled(cancel)
    })?;
    Ok(result)
}

#[cfg(test)]
mod tests;
