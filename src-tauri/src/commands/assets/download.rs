//! Remote asset download, verification, and installation commands.

use super::*;
use crate::profiles::shared_resources::{ProfileWork, Resource};

pub(crate) fn asset_downloads_dir(assets_root: &Path) -> PathBuf {
    assets_root.join(".downloads")
}

pub(crate) fn emit_asset_download_progress(
    app: &crate::ProfileApp,
    kind: &str,
    phase: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    bytes_per_second: Option<f64>,
    eta_seconds: Option<u64>,
) {
    app.emit(
        ASSET_DOWNLOAD_PROGRESS_EVENT,
        AssetDownloadProgress {
            kind: kind.to_string(),
            phase: phase.to_string(),
            downloaded_bytes,
            total_bytes,
            bytes_per_second,
            eta_seconds,
        },
    )
    .ok();
}

pub(crate) fn download_asset_artifact(
    app: &crate::ProfileApp,
    kind: &str,
    url: &str,
    destination: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    ensure_download_not_cancelled(cancel)?;
    let parent = destination
        .parent()
        .ok_or_else(|| "素材包下载路径缺少父目录".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("创建素材包下载目录失败: {e}"))?;
    let partial = destination.with_extension("zip.part");
    if partial.exists() {
        fs::remove_file(&partial).map_err(|e| format!("清理素材包下载临时文件失败: {e}"))?;
    }

    emit_asset_download_progress(app, kind, "connecting", 0, None, None, None);
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("创建素材包下载客户端失败: {e}"))?;
    let mut response = client
        .get(url)
        .send()
        .map_err(|e| format!("下载素材包失败: {e}"))?
        .error_for_status()
        .map_err(|e| format!("下载素材包失败: {e}"))?;
    let total = response.content_length();
    let mut file =
        fs::File::create(&partial).map_err(|e| format!("创建素材包下载文件失败: {e}"))?;
    let mut buffer = [0_u8; 64 * 1024];
    let started = Instant::now();
    let mut downloaded = 0_u64;
    let mut last_emit = Instant::now();
    emit_asset_download_progress(app, kind, "downloading", 0, total, Some(0.0), None);

    loop {
        if let Err(err) = ensure_download_not_cancelled(cancel) {
            let _ = fs::remove_file(&partial);
            return Err(err);
        }
        let read = response
            .read(&mut buffer)
            .map_err(|e| format!("读取素材包下载流失败: {e}"))?;
        if read == 0 {
            break;
        }
        if let Err(err) = ensure_download_not_cancelled(cancel) {
            let _ = fs::remove_file(&partial);
            return Err(err);
        }
        file.write_all(&buffer[..read])
            .map_err(|e| format!("写入素材包下载文件失败: {e}"))?;
        downloaded += read as u64;

        let now = Instant::now();
        if now.duration_since(last_emit).as_millis() >= 250 || total == Some(downloaded) {
            let elapsed = started.elapsed().as_secs_f64().max(0.001);
            let bytes_per_second = downloaded as f64 / elapsed;
            let eta_seconds = total.and_then(|value| {
                if bytes_per_second > 0.0 && value > downloaded {
                    Some(((value - downloaded) as f64 / bytes_per_second).ceil() as u64)
                } else {
                    None
                }
            });
            emit_asset_download_progress(
                app,
                kind,
                "downloading",
                downloaded,
                total,
                Some(bytes_per_second),
                eta_seconds,
            );
            last_emit = now;
        }
    }

    file.flush()
        .map_err(|e| format!("写入素材包下载文件失败: {e}"))?;
    fs::rename(&partial, destination).map_err(|e| format!("保存素材包下载文件失败: {e}"))?;
    emit_asset_download_progress(app, kind, "downloaded", downloaded, total, None, None);
    Ok(())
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

pub(crate) fn verify_asset_artifact(
    zip_path: &Path,
    expected_sha256: &str,
    expected_size: u64,
) -> Result<(), String> {
    let actual_size = fs::metadata(zip_path)
        .map_err(|e| format!("读取素材包文件信息失败: {e}"))?
        .len();
    if actual_size != expected_size {
        return Err(format!(
            "素材包大小不匹配，期望 {expected_size} bytes，实际 {actual_size} bytes"
        ));
    }
    let actual = sha256_file(zip_path)?;
    if actual.eq_ignore_ascii_case(expected_sha256) {
        Ok(())
    } else {
        Err(format!(
            "素材包 sha256 不匹配，期望 {expected_sha256}，实际 {actual}"
        ))
    }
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
            let (_, remote, base_url, _) = fetch_assets_remote_manifest(&app_manifest.latest_url)?;
            Ok((remote, base_url))
        },
        force_base,
        &cancel.assets,
    )
}

trait InstallIo {
    fn download(
        &mut self,
        kind: &str,
        url: &str,
        path: &Path,
        cancel: &AtomicBool,
    ) -> Result<(), String>;
    fn progress(&mut self, kind: &str, phase: &str);
    fn changed(&mut self) -> Result<(), String>;
}

struct LiveInstall<'a>(&'a crate::ProfileApp);

impl InstallIo for LiveInstall<'_> {
    fn download(
        &mut self,
        kind: &str,
        url: &str,
        path: &Path,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        download_asset_artifact(self.0, kind, url, path, cancel)
    }
    fn progress(&mut self, kind: &str, phase: &str) {
        emit_asset_download_progress(self.0, kind, phase, 0, None, None, None);
    }
    fn changed(&mut self) -> Result<(), String> {
        import::notify_asset_change(self.0)
    }
}

fn run_install(
    io: &mut impl InstallIo,
    assets_root: &Path,
    app_manifest: &AssetsAppManifest,
    fetch_manifest: impl FnOnce() -> Result<(AssetsRemoteManifest, String), String>,
    force_base: bool,
    cancel: &AtomicBool,
) -> Result<AssetDownloadInstallResult, String> {
    let before = transaction::InstallState::capture(assets_root);
    if before.was_incomplete && !force_base {
        return Err("素材恢复未完成，请确认「重新下载」后重新安装完整素材包".into());
    }
    cleanup_replaced_asset_trees(assets_root);
    let (remote, latest_base_url) = fetch_manifest()?;
    let local_status = asset_bundle_status_from_root(assets_root, app_manifest);
    let plan = asset_update_plan(
        local_status.current_version,
        local_status.imported_servants && local_status.imported_craft_essences,
        app_manifest.assets_version,
        &remote,
        force_base,
    )?;
    let target_version = plan.target_version();
    let mut install = OnlineInstall {
        root: assets_root,
        base_url: &latest_base_url,
        cancel,
        io,
        committed: false,
    };
    let result = install.execute(&plan, remote.base.version);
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
        self.io.download(kind, &url, &zip_path, self.cancel)?;
        ensure_download_not_cancelled(self.cancel)?;
        verify_asset_artifact(&zip_path, sha256, size)?;
        ensure_download_not_cancelled(self.cancel)?;
        self.io.progress(kind, "installing");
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
                self.io.progress(&pack.name, "installed");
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
                self.io.progress(&kind, "installed");
            }
        }
        if let AssetInstallPlan::ForceBase { target_version, .. } = plan {
            self.io.progress("base", "installing");
            self.publish(prepared.path(), *target_version, true)?;
            self.io.progress("base", "installed");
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
    cancel_state.runtime.store(true, Ordering::Relaxed);
    cancel_state.assets.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub(crate) fn cancel_asset_operation(
    cancel_state: crate::ProfileState<Arc<ResourceDownloadCancelState>>,
) -> Result<(), String> {
    cancel_state.assets.store(true, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests;
