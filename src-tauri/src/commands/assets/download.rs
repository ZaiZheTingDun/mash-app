//! Remote asset download, verification, and installation commands.

use super::*;
use crate::commands::resource_download::{Artifact, DownloadIo, Progress};
use crate::profiles::shared_resources::{ProfileWork, Resource};

pub(crate) fn asset_downloads_dir(assets_root: &Path) -> PathBuf {
    assets_root.join(".downloads")
}

/// Extract just this archive, then combine only the managed trees into staging.
pub(crate) fn install_asset_zip_merge(
    zip_path: &Path,
    prepared: &Path,
    cancel: &AtomicBool,
) -> Result<FileCopyStats, String> {
    let extracted =
        tempfile::tempdir_in(prepared).map_err(|e| format!("创建素材解压目录失败: {e}"))?;
    import::extract_zip_archive_inner(zip_path, extracted.path(), Some(cancel))
        .map_err(|e| ensure_download_not_cancelled(cancel).err().unwrap_or(e))?;
    let import_root = locate_import_root(extracted.path());
    let (_, _, mut stats, ce_stats) = install_asset_directories(&import_root, prepared)?;
    stats += ce_stats;
    Ok(stats)
}

pub(crate) fn download_and_install_asset_bundles_inner(
    app: crate::ProfileApp,
    force_base: bool,
    cancel: Arc<ResourceDownloadCancelState>,
) -> Result<AssetDownloadInstallResult, String> {
    let app_manifest = assets_app_manifest(&app)?;
    let assets_root = app_assets_dir(&app)?;
    run_install(
        &mut LiveInstall(&app),
        &assets_root,
        &app_manifest,
        || {
            fetch_assets_remote_manifest(&app_manifest, |url| {
                ensure_download_not_cancelled(&cancel.assets)?;
                http_text(url)
            })
        },
        force_base,
        &cancel.assets,
    )
}

trait InstallIo: DownloadIo {
    fn changed(&mut self) -> Result<(), String>;
}

struct LiveInstall<'a>(&'a crate::ProfileApp);

impl DownloadIo for LiveInstall<'_> {
    fn emit(&mut self, event: Progress) {
        let _ = self.0.emit(ASSET_DOWNLOAD_PROGRESS_EVENT, event);
    }
}

impl InstallIo for LiveInstall<'_> {
    fn changed(&mut self) -> Result<(), String> {
        import::notify_asset_change(self.0)
    }
}

fn run_install(
    io: &mut impl InstallIo,
    assets_root: &Path,
    app_manifest: &AssetsAppManifest,
    fetch_manifest: impl FnOnce() -> Result<AssetDownloadSource, String>,
    force_base: bool,
    cancel: &AtomicBool,
) -> Result<AssetDownloadInstallResult, String> {
    let before = transaction::InstallState::capture(assets_root);
    if before.was_incomplete && !force_base {
        return Err("素材恢复未完成，请确认「重新下载」后重新安装完整素材包".into());
    }
    cleanup_replaced_asset_trees(assets_root);
    let source = fetch_manifest()?;
    let local_status = asset_bundle_status_from_root(assets_root, app_manifest);
    let plan = asset_update_plan(
        local_status.current_version,
        local_status.imported_servants && local_status.imported_craft_essences,
        source.target_version,
        &source.remote,
        force_base,
    )?;
    let target_version = plan.target_version();
    let mut install = OnlineInstall {
        root: assets_root,
        base_url: &source.base_url,
        cancel,
        io,
        committed: false,
    };
    let result = install.execute(&plan, source.remote.base.version);
    before.notify_if_changed(install.committed, || install.io.changed());
    result?;
    let final_status = asset_bundle_status_from_root(assets_root, app_manifest);
    Ok(AssetDownloadInstallResult {
        installed: !matches!(plan, AssetInstallPlan::None),
        installed_version: target_version,
        plan: plan.plan_type().to_string(),
        servant_files: final_status.servant_files,
        craft_essence_files: final_status.craft_essence_files,
        install_dir: assets_root.to_string_lossy().into_owned(),
    })
}

struct OnlineInstall<'a, I> {
    root: &'a Path,
    base_url: &'a str,
    cancel: &'a AtomicBool,
    io: &'a mut I,
    committed: bool,
}

impl<I: InstallIo> OnlineInstall<'_, I> {
    fn stage(
        &mut self,
        prepared: &Path,
        kind: &str,
        file: &str,
        sha256: &str,
        size: u64,
    ) -> Result<(), String> {
        ensure_download_not_cancelled(self.cancel)?;
        let url = join_remote_url(self.base_url, file);
        let filename = file
            .rsplit('/')
            .next()
            .filter(|v| !v.is_empty())
            .unwrap_or(kind);
        let zip_path = asset_downloads_dir(self.root).join(filename);
        Artifact {
            kind,
            url: &url,
            destination: &zip_path,
            sha256,
            size: Some(size),
            timeout: Some(Duration::from_secs(60)),
        }
        .download(self.io, self.cancel)?;
        ensure_download_not_cancelled(self.cancel)?;
        self.io.stage(kind, "installing");
        install_asset_zip_merge(&zip_path, prepared, self.cancel)?;
        Ok(())
    }

    fn publish(&mut self, prepared: &Path, version: u32, replace: bool) -> Result<(), String> {
        ensure_download_not_cancelled(self.cancel)?;
        transaction::commit(self.root, prepared, version, replace, self.cancel)?;
        self.committed = true;
        Ok(())
    }

    fn staging(&self) -> Result<tempfile::TempDir, String> {
        fs::create_dir_all(self.root).map_err(|e| format!("创建素材目录失败: {e}"))?;
        tempfile::Builder::new()
            .prefix(".asset-stage-")
            .tempdir_in(self.root)
            .map_err(|e| format!("创建素材暂存目录失败: {e}"))
    }

    fn execute(&mut self, plan: &AssetInstallPlan, base_version: u32) -> Result<(), String> {
        let (packs, patches, replace) = match plan {
            AssetInstallPlan::None => return Ok(()),
            AssetInstallPlan::Base { packs, patches, .. } => (packs.as_slice(), patches, false),
            AssetInstallPlan::ForceBase { packs, patches, .. } => (packs.as_slice(), patches, true),
            AssetInstallPlan::Patches { patches, .. } => (&[][..], patches, false),
        };
        let prepared = self.staging()?;
        for pack in packs {
            self.stage(
                prepared.path(),
                &pack.name,
                &pack.file,
                &pack.sha256,
                pack.size,
            )?;
        }
        if !replace && !packs.is_empty() {
            self.publish(prepared.path(), base_version, false)?;
            for pack in packs {
                self.io.stage(&pack.name, "installed");
            }
        }
        // Reinstall composes every patch into the same staged base. Ordinary updates
        // use an independent staging tree for each retryable version boundary.
        for patch in patches {
            let kind = format!("patch-v{}-to-v{}", patch.from, patch.to);
            let single = if replace { None } else { Some(self.staging()?) };
            let target = single.as_ref().unwrap_or(&prepared).path();
            self.stage(target, &kind, &patch.file, &patch.sha256, patch.size)?;
            if !replace {
                self.publish(target, patch.to, false)?;
                self.io.stage(&kind, "installed");
            }
        }
        if let AssetInstallPlan::ForceBase { target_version, .. } = plan {
            self.io.stage("base", "installing");
            self.publish(prepared.path(), *target_version, true)?;
            self.io.stage("base", "installed");
        }
        Ok(())
    }
}

#[tauri::command]
pub(crate) async fn download_asset_bundles(
    app: crate::ProfileApp,
    force_base: Option<bool>,
    cancel_state: crate::ProfileState<Arc<ResourceDownloadCancelState>>,
) -> Result<AssetDownloadInstallResult, String> {
    let lease = ProfileWork::reserve(&app, Resource::Assets)?;
    let cancel_state = cancel_state.inner().clone();
    cancel_state.assets.store(false, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        download_and_install_asset_bundles_inner(app, force_base.unwrap_or(false), cancel_state)
    })
    .await
    .map_err(|e| format!("素材包下载任务失败: {e}"))?
}

#[tauri::command]
pub(crate) fn cancel_resource_downloads(
    cancel_state: crate::ProfileState<Arc<ResourceDownloadCancelState>>,
) -> Result<(), String> {
    cancel_state.cancel_all();
    Ok(())
}

#[tauri::command]
pub(crate) fn cancel_asset_operation(
    cancel_state: crate::ProfileState<Arc<ResourceDownloadCancelState>>,
) -> Result<(), String> {
    cancel_state.cancel_assets();
    Ok(())
}

#[cfg(test)]
mod tests;
