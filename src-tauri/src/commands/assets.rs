//! Asset bundle status, import, download, and self-check commands.
//! Base packs replace managed asset trees; patches merge without deleting unrelated files.

use super::*;

pub(crate) const ASSETS_MANIFEST_JSON: &str = include_str!("../../resources/assets-manifest.json");
pub(crate) const ASSET_DOWNLOAD_PROGRESS_EVENT: &str = "asset-download-progress";
// These files travel together when the managed assets move. A version
// alone is not authoritative while an interrupted commit is unresolved.
pub(crate) const ASSET_VERSION_FILE: &str = "assets-version.json";
pub(crate) const ASSET_INCOMPLETE_MARKER: &str = ".assets-incomplete";
pub(crate) const ASSET_DIRS: &[&str] = &[
    "servants",
    "ces",
    "icons",
    "skills",
    "mystic-codes",
    "events",
    "catalogs",
];

#[derive(serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetsAppManifest {
    pub(crate) assets_version: u32,
    pub(crate) latest_url: String,
    #[serde(default)]
    pub(crate) manual_import: ManualAssetImportManifest,
}

#[derive(serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ManualAssetImportManifest {
    #[serde(default)]
    pub(crate) bases: Vec<ManualAssetBaseRelease>,
    #[serde(default)]
    pub(crate) patches: Vec<AssetsPatchRelease>,
}

#[derive(serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct ManualAssetBaseRelease {
    pub(crate) version: u32,
    pub(crate) sha256: String,
}

#[derive(serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetsLatestManifest {
    pub(crate) latest: u32,
    pub(crate) latest_base: u32,
    pub(crate) manifest: String,
}

#[derive(serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetsRemoteManifest {
    pub(crate) latest: u32,
    pub(crate) latest_base: u32,
    pub(crate) base: AssetsBaseRelease,
    #[serde(default)]
    pub(crate) patches: Vec<AssetsPatchRelease>,
}

#[derive(serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetsBaseRelease {
    pub(crate) version: u32,
    #[serde(default)]
    pub(crate) packs: Vec<AssetsPackRelease>,
}

#[derive(serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetsPackRelease {
    pub(crate) name: String,
    pub(crate) file: String,
    pub(crate) sha256: String,
    pub(crate) size: u64,
}

#[derive(serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetsPatchRelease {
    pub(crate) from: u32,
    pub(crate) to: u32,
    pub(crate) file: String,
    pub(crate) sha256: String,
    pub(crate) size: u64,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetVersionRecord {
    pub(crate) version: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AssetInstallPlan {
    None,
    Base {
        target_version: u32,
        packs: Vec<AssetsPackRelease>,
        patches: Vec<AssetsPatchRelease>,
    },
    ForceBase {
        target_version: u32,
        packs: Vec<AssetsPackRelease>,
        patches: Vec<AssetsPatchRelease>,
    },
    Patches {
        target_version: u32,
        patches: Vec<AssetsPatchRelease>,
    },
}

const FORCE_BASE_PLAN: &str = "force-base";

impl AssetInstallPlan {
    pub(crate) fn plan_type(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Base { .. } => "base",
            Self::ForceBase { .. } => FORCE_BASE_PLAN,
            Self::Patches { .. } => "patch",
        }
    }

    pub(crate) fn target_version(&self) -> Option<u32> {
        match self {
            Self::None => None,
            Self::Base { target_version, .. }
            | Self::ForceBase { target_version, .. }
            | Self::Patches { target_version, .. } => Some(*target_version),
        }
    }

    #[cfg(test)]
    pub(crate) fn download_size(&self) -> u64 {
        match self {
            Self::None => 0,
            Self::Base { packs, patches, .. } | Self::ForceBase { packs, patches, .. } => {
                packs.iter().map(|item| item.size).sum::<u64>()
                    + patches.iter().map(|item| item.size).sum::<u64>()
            }
            Self::Patches { patches, .. } => patches.iter().map(|item| item.size).sum(),
        }
    }
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetDownloadInstallResult {
    pub(crate) installed: bool,
    pub(crate) installed_version: Option<u32>,
    pub(crate) plan: String,
    pub(crate) servant_files: u64,
    pub(crate) craft_essence_files: u64,
    pub(crate) install_dir: String,
}

pub(crate) fn refresh_asset_protocol_scope(app: &tauri::AppHandle) -> Result<(), String> {
    let asset_scope = app.asset_protocol_scope();
    if let Some(dir) = resolve_servant_assets_dir(app) {
        asset_scope
            .allow_directory(dir, true)
            .map_err(|e| e.to_string())?;
    }
    if let Some(dir) = resolve_ce_assets_dir(app) {
        asset_scope
            .allow_directory(dir, true)
            .map_err(|e| e.to_string())?;
    }
    if let Some(dir) = resolve_mystic_code_assets_dir(app) {
        asset_scope
            .allow_directory(dir, true)
            .map_err(|e| e.to_string())?;
    }
    if let Ok(root) = app_assets_dir(app) {
        for name in ["skills", "icons", "events"] {
            let directory = root.join(name);
            if directory.is_dir() {
                asset_scope
                    .allow_directory(directory, true)
                    .map_err(|error| error.to_string())?;
            }
        }
    }
    Ok(())
}

pub(crate) fn parse_assets_app_manifest(contents: &str) -> Result<AssetsAppManifest, String> {
    serde_json::from_str(contents).map_err(|e| format!("解析素材包配置失败: {e}"))
}

pub(crate) fn assets_app_manifest(app: &tauri::AppHandle) -> Result<AssetsAppManifest, String> {
    let contents = app
        .path()
        .resource_dir()
        .ok()
        .map(|base| base.join("resources").join("assets-manifest.json"))
        .and_then(|path| fs::read_to_string(path).ok())
        .unwrap_or_else(|| ASSETS_MANIFEST_JSON.to_string());
    parse_assets_app_manifest(&contents)
}

pub(crate) fn asset_version_path(assets_root: &Path) -> PathBuf {
    assets_root.join(ASSET_VERSION_FILE)
}

pub(crate) fn read_asset_version(assets_root: &Path) -> Option<AssetVersionRecord> {
    if transaction::incomplete(assets_root) {
        return None;
    }
    fs::read_to_string(asset_version_path(assets_root))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

pub(crate) fn write_asset_version(assets_root: &Path, version: u32) -> Result<(), String> {
    fs::create_dir_all(assets_root).map_err(|e| format!("创建素材目录失败: {e}"))?;
    let record = AssetVersionRecord { version };
    crate::storage::write_json_atomic(&asset_version_path(assets_root), &record, "素材包版本记录")
}

pub(crate) fn local_asset_version(
    assets_root: &Path,
    imported_servants: bool,
    imported_craft_essences: bool,
) -> Option<u32> {
    read_asset_version(assets_root)
        .map(|record| record.version)
        .or_else(|| {
            ((imported_servants || imported_craft_essences)
                && !transaction::incomplete(assets_root))
            .then_some(1)
        })
}

pub(crate) fn http_text(url: &str) -> Result<String, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("创建下载客户端失败: {e}"))?
        .get(url)
        .send()
        .map_err(|e| format!("读取远端素材包配置失败: {e}"))?
        .error_for_status()
        .map_err(|e| format!("读取远端素材包配置失败: {e}"))?
        .text()
        .map_err(|e| format!("读取远端素材包配置失败: {e}"))
}

pub(crate) fn parse_assets_latest_manifest(contents: &str) -> Result<AssetsLatestManifest, String> {
    serde_json::from_str(contents).map_err(|e| format!("解析远端素材 latest.json 失败: {e}"))
}

pub(crate) fn parse_assets_remote_manifest(contents: &str) -> Result<AssetsRemoteManifest, String> {
    serde_json::from_str(contents).map_err(|e| format!("解析远端素材 manifest 失败: {e}"))
}

pub(crate) fn url_dir(url: &str) -> String {
    url.rsplit_once('/')
        .map(|(base, _)| format!("{base}/"))
        .unwrap_or_default()
}

pub(crate) fn join_remote_url(base: &str, path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        path.to_string()
    } else {
        format!("{}{}", base.trim_end_matches('/'), format!("/{path}"))
    }
}

struct AssetDownloadSource {
    target_version: u32,
    base_url: String,
    remote: AssetsRemoteManifest,
}

fn fetch_assets_remote_manifest(
    app: &AssetsAppManifest,
    mut read: impl FnMut(&str) -> Result<String, String>,
) -> Result<AssetDownloadSource, String> {
    let latest = parse_assets_latest_manifest(&read(&app.latest_url)?)?;
    let target_version = app.assets_version.min(latest.latest);
    let base_url = url_dir(&app.latest_url);
    let latest_manifest_url = join_remote_url(&base_url, &latest.manifest);
    let target_url = join_remote_url(
        &base_url,
        &format!("manifests/manifest-v{target_version}.json"),
    );
    let mut fetch = |url: &str| parse_assets_remote_manifest(&read(url)?);

    // A newer release may have replaced the base required for a clean install.
    // Its patch history can still be useful if the target manifest is unavailable.
    let remote = if target_version < latest.latest && target_url != latest_manifest_url {
        match fetch(&target_url) {
            Ok(manifest) if manifest.latest == target_version => manifest,
            _ => fetch(&latest_manifest_url)?,
        }
    } else {
        fetch(&latest_manifest_url)?
    };
    Ok(AssetDownloadSource {
        target_version,
        base_url,
        remote,
    })
}

pub(crate) fn asset_update_plan(
    current_version: Option<u32>,
    assets_complete: bool,
    version_limit: u32,
    remote: &AssetsRemoteManifest,
    force_base: bool,
) -> Result<AssetInstallPlan, String> {
    let target_version = version_limit.min(remote.latest);
    if let Some(version) = current_version.filter(|_| assets_complete && !force_base) {
        if version >= target_version {
            return Ok(AssetInstallPlan::None);
        }
        if let Some(patches) = asset_patch_chain(version, target_version, remote) {
            return Ok(AssetInstallPlan::Patches {
                target_version,
                patches,
            });
        }
    }

    let base = &remote.base;
    if base.version > target_version {
        return Err(format!(
            "素材基础包 v{} 高于可安装的目标版本 v{target_version}，无法安装",
            base.version
        ));
    }
    if base.packs.is_empty() {
        return Err(format!("远端清单缺少 v{} 基础包的下载文件", base.version));
    }

    let patches = asset_patch_chain(base.version, target_version, remote);
    if force_base {
        let patches = patches.ok_or_else(|| {
            format!(
                "缺少从基础包 v{} 到目标版本 v{target_version} 的连续补丁，无法重新下载素材包",
                base.version
            )
        })?;
        return Ok(AssetInstallPlan::ForceBase {
            target_version,
            packs: base.packs.clone(),
            patches,
        });
    }

    // Ordinary installs can fall back to the base release alone.
    let (target_version, patches) = match patches {
        Some(patches) => (target_version, patches),
        None => (base.version, Vec::new()),
    };
    Ok(AssetInstallPlan::Base {
        target_version,
        packs: base.packs.clone(),
        patches,
    })
}

pub(crate) fn asset_patch_chain(
    mut version: u32,
    target_version: u32,
    remote: &AssetsRemoteManifest,
) -> Option<Vec<AssetsPatchRelease>> {
    if version >= target_version {
        return (version == target_version).then(Vec::new);
    }

    // Work backwards through increasing versions. Stable sorting keeps the
    // first viable patch in manifest order when a release has several paths.
    let mut candidates: Vec<_> = remote
        .patches
        .iter()
        .filter(|patch| {
            version <= patch.from && patch.from < patch.to && patch.to <= target_version
        })
        .collect();
    candidates.sort_by_key(|patch| std::cmp::Reverse(patch.from));
    let mut next = HashMap::new();
    for patch in candidates {
        if patch.to == target_version || next.contains_key(&patch.to) {
            next.entry(patch.from).or_insert(patch);
        }
    }

    let mut patches = Vec::new();
    while version < target_version {
        let patch = *next.get(&version)?;
        patches.push(patch.clone());
        version = patch.to;
    }
    Some(patches)
}

mod import;
pub(crate) use import::*;

mod patches;
mod transaction;

mod import_validation;

mod status;
pub(crate) use status::*;

mod download;
pub(crate) use download::*;
