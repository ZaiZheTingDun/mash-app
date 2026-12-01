//! CV runtime bundle installation, status, and download commands.
//! Runtime artifacts remain versioned separately from app assets and project data.

use super::*;
use crate::profiles::shared_resources::{publish_change, ProfileWork, Resource, ResourceChange};

pub(crate) const RUNTIME_MANIFEST_JSON: &str =
    include_str!("../../resources/runtime-manifest.json");
pub(crate) const RUNTIME_DIR_NAME: &str = "mash-cv";
pub(crate) const RUNTIME_DOWNLOAD_PROGRESS_EVENT: &str = "runtime-download-progress";

#[derive(Default)]
pub(crate) struct ResourceDownloadCancelState {
    pub(crate) runtime: AtomicBool,
    pub(crate) assets: AtomicBool,
}

pub(crate) fn cancelled_download_error() -> String {
    "下载已取消".to_string()
}

pub(crate) fn ensure_download_not_cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err(cancelled_download_error())
    } else {
        Ok(())
    }
}

#[derive(serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RuntimeManifest {
    pub(crate) platforms: HashMap<String, RuntimePlatformArtifact>,
}

#[derive(serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RuntimePlatformArtifact {
    pub(crate) runtime_version: String,
    pub(crate) runtime_url: String,
    pub(crate) runtime_sha256: String,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RuntimeVersionRecord {
    pub(crate) version: String,
    pub(crate) platform: String,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RuntimeStatus {
    pub(crate) required_runtime_version: String,
    pub(crate) installed_runtime_version: Option<String>,
    pub(crate) runtime_installed: bool,
    pub(crate) installed: bool,
    pub(crate) platform: String,
    pub(crate) runtime_download_url: Option<String>,
    pub(crate) runtime_expected_sha256: Option<String>,
    pub(crate) runtime_install_dir: String,
    pub(crate) executable_path: String,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RuntimeInstallResult {
    pub(crate) installed_kind: String,
    pub(crate) installed_version: String,
    pub(crate) platform: String,
    pub(crate) install_dir: String,
    pub(crate) executable_path: Option<String>,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RuntimeDownloadProgress {
    pub(crate) kind: String,
    pub(crate) phase: String,
    pub(crate) downloaded_bytes: u64,
    pub(crate) total_bytes: Option<u64>,
    pub(crate) bytes_per_second: Option<f64>,
    pub(crate) eta_seconds: Option<u64>,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RuntimeDownloadInstallResult {
    pub(crate) installed: Vec<RuntimeInstallResult>,
}

#[cfg(test)]
pub(crate) use crate::platform::runtime_platform_key_from;
pub(crate) use crate::platform::{runtime_exe_name, runtime_platform_key};

pub(crate) fn runtime_bundle_root() -> &'static str {
    "mash-cv-runtime"
}

pub(crate) fn parse_runtime_manifest(contents: &str) -> Result<RuntimeManifest, String> {
    serde_json::from_str(contents).map_err(|e| format!("解析 runtime manifest 失败: {e}"))
}

pub(crate) fn runtime_manifest(app: &tauri::AppHandle) -> Result<RuntimeManifest, String> {
    let contents = app
        .path()
        .resource_dir()
        .ok()
        .map(|base| base.join("resources").join("runtime-manifest.json"))
        .and_then(|path| fs::read_to_string(path).ok())
        .unwrap_or_else(|| RUNTIME_MANIFEST_JSON.to_string());
    parse_runtime_manifest(&contents)
}

pub(crate) fn runtime_root_dir(app: &tauri::AppHandle) -> PathBuf {
    let dir = app_data_dir(app).join("runtime").join(RUNTIME_DIR_NAME);
    fs::create_dir_all(&dir).ok();
    dir
}

pub(crate) fn runtime_base_root(runtime_root: &Path) -> PathBuf {
    runtime_root.join("runtime")
}

pub(crate) fn runtime_version_path(runtime_root: &Path) -> PathBuf {
    runtime_root.join("runtime").join("runtime-version.json")
}

pub(crate) fn runtime_version_dir(runtime_root: &Path, version: &str) -> PathBuf {
    runtime_base_root(runtime_root).join(version)
}

pub(crate) fn runtime_executable_path(runtime_root: &Path, version: &str) -> PathBuf {
    runtime_version_dir(runtime_root, version)
        .join(runtime_bundle_root())
        .join(runtime_exe_name())
}

pub(crate) fn read_runtime_version(runtime_root: &Path) -> Option<RuntimeVersionRecord> {
    fs::read_to_string(runtime_version_path(runtime_root))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

pub(crate) fn runtime_models_path(runtime_root: &Path, version: &str) -> PathBuf {
    runtime_version_dir(runtime_root, version)
        .join(runtime_bundle_root())
        .join("_internal")
        .join("mash_cv")
        .join("models")
}

pub(crate) fn runtime_status_from_manifest(
    manifest: &RuntimeManifest,
    runtime_root: &Path,
    platform: &str,
) -> RuntimeStatus {
    let runtime_record = read_runtime_version(runtime_root);
    let installed_runtime_version = runtime_record.as_ref().map(|record| record.version.clone());
    let artifact = manifest.platforms.get(platform);
    let runtime_version = artifact
        .map(|item| item.runtime_version.as_str())
        .unwrap_or("");
    let executable = runtime_executable_path(runtime_root, runtime_version);
    let runtime_installed = artifact.is_some()
        && runtime_record
            .as_ref()
            .is_some_and(|record| record.version == runtime_version && record.platform == platform)
        && executable.is_file();

    RuntimeStatus {
        required_runtime_version: runtime_version.to_string(),
        installed_runtime_version,
        runtime_installed,
        installed: runtime_installed,
        platform: platform.to_string(),
        runtime_download_url: artifact.map(|item| item.runtime_url.clone()),
        runtime_expected_sha256: artifact.map(|item| item.runtime_sha256.clone()),
        runtime_install_dir: runtime_version_dir(runtime_root, runtime_version)
            .to_string_lossy()
            .into_owned(),
        executable_path: executable.to_string_lossy().into_owned(),
    }
}

pub(crate) fn runtime_status_for_app(app: &tauri::AppHandle) -> Result<RuntimeStatus, String> {
    let manifest = runtime_manifest(app)?;
    let platform = runtime_platform_key();
    let runtime_root = runtime_root_dir(app);
    Ok(runtime_status_from_manifest(
        &manifest,
        &runtime_root,
        &platform,
    ))
}

#[tauri::command]
pub(crate) fn get_runtime_status(app: tauri::AppHandle) -> Result<RuntimeStatus, String> {
    runtime_status_for_app(&app)
}

#[tauri::command]
pub(crate) async fn pick_runtime_bundle(app: crate::ProfileApp) -> Result<Option<String>, String> {
    let picked = app
        .file_dialog()
        .add_filter("ZIP", &["zip"])
        .set_title("选择 CV runtime 压缩包")
        .blocking_pick_file();
    let Some(path) = picked else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
pub(crate) async fn import_runtime_bundle(
    app: crate::ProfileApp,
    zip_path: String,
) -> Result<RuntimeInstallResult, String> {
    let lease = ProfileWork::reserve(&app, Resource::Runtime)?;
    let manifest = runtime_manifest(&app)?;
    let platform = runtime_platform_key();
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        let result = import_runtime_bundle_from_zip_path(
            &PathBuf::from(zip_path), &manifest, &runtime_root_dir(&app), &platform,
        )?;
        publish_change(&app, ResourceChange::Runtime);
        Ok(result)
    })
    .await
    .map_err(|error| format!("CV 运行时导入任务失败：{error}"))?
}

#[tauri::command]
pub(crate) async fn download_runtime_bundles(
    app: crate::ProfileApp,
    cancel_state: crate::ProfileState<Arc<ResourceDownloadCancelState>>,
    force: Option<bool>,
) -> Result<RuntimeDownloadInstallResult, String> {
    let lease = ProfileWork::reserve(&app, Resource::Runtime)?;
    let cancel_state = cancel_state.inner().clone();
    cancel_state.runtime.store(false, Ordering::Relaxed);
    let force = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        let result = download_and_install_runtime_bundles_inner(app.clone(), cancel_state, force)?;
        if !result.installed.is_empty() {
            publish_change(&app, ResourceChange::Runtime);
        }
        Ok(result)
    })
    .await
    .map_err(|e| format!("runtime 下载任务失败: {e}"))?
}

mod archive;
pub(crate) use archive::*;
mod download;
pub(crate) use download::*;
mod install;
pub(crate) use install::*;
mod resolution;
pub(crate) use resolution::*;
