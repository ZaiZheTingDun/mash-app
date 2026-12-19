//! Platform selection and installation for online CV runtime bundles.

use super::{
    ensure_download_not_cancelled, install::install_verified_runtime, runtime_manifest,
    runtime_platform_key, runtime_root_dir, runtime_status_from_manifest,
    ResourceDownloadCancelState, RuntimeDownloadInstallResult, RuntimeManifest,
    RUNTIME_DOWNLOAD_PROGRESS_EVENT,
};
use crate::commands::resource_download::{Artifact, DownloadIo};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

pub(crate) fn runtime_downloads_dir(runtime_root: &Path) -> PathBuf {
    runtime_root.join(".downloads")
}

pub(crate) fn download_and_install_runtime_bundles_inner(
    app: crate::ProfileApp,
    cancel: Arc<ResourceDownloadCancelState>,
    force: bool,
) -> Result<RuntimeDownloadInstallResult, String> {
    let manifest = runtime_manifest(&app)?;
    let platform = runtime_platform_key();
    let runtime_root = runtime_root_dir(&app);
    install_online_runtime(
        &manifest,
        &runtime_root,
        &platform,
        force,
        &cancel.runtime,
        &mut |event| {
            let _ = app.emit(RUNTIME_DOWNLOAD_PROGRESS_EVENT, event);
        },
    )
}

pub(crate) fn install_online_runtime(
    manifest: &RuntimeManifest,
    runtime_root: &Path,
    platform: &str,
    force: bool,
    cancel: &AtomicBool,
    io: &mut impl DownloadIo,
) -> Result<RuntimeDownloadInstallResult, String> {
    let status = runtime_status_from_manifest(manifest, runtime_root, platform);
    let artifact = manifest
        .platforms
        .get(platform)
        .ok_or_else(|| format!("当前平台不支持独立 CV runtime: {platform}"))?;
    let mut installed = Vec::new();
    if force || !status.runtime_installed {
        let filename = format!(
            "mash-cv-runtime-{platform}-v{}.zip",
            artifact.runtime_version
        );
        let zip_path = runtime_downloads_dir(runtime_root).join(filename);
        Artifact {
            kind: "runtime",
            url: &artifact.runtime_url,
            destination: &zip_path,
            sha256: &artifact.runtime_sha256,
            size: None,
            timeout: None,
        }
        .download(io, cancel)?;
        ensure_download_not_cancelled(cancel)?;
        io.stage("runtime", "installing");
        installed.push(install_verified_runtime(
            &zip_path,
            artifact,
            runtime_root,
            platform,
        )?);
        io.stage("runtime", "installed");
    }
    Ok(RuntimeDownloadInstallResult { installed })
}
