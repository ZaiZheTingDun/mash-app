use crate::storage::{open_lock_file, write_bytes_atomic};
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::Emitter;

#[derive(Clone, Copy)]
pub(crate) enum Resource {
    Assets,
    Runtime,
    Application,
}

impl Resource {
    fn key(self) -> &'static str {
        match self {
            Self::Assets => "assets",
            Self::Runtime => "runtime",
            Self::Application => "application",
        }
    }

    fn busy(self) -> &'static str {
        match self {
            Self::Assets => "Mash 正在安装或更新素材，请稍后重试",
            Self::Runtime => "Mash 正在安装或更新 CV 运行时，请稍后重试",
            Self::Application => "Mash 正在安装应用更新，请稍后重试",
        }
    }

    fn lock_file(self, root: &Path) -> Result<File, String> {
        open_lock_file(
            &root
                .join("resource-locks")
                .join(format!("{}.lock", self.key())),
        )
        .map_err(|error| format!("打开资源操作锁失败：{error}"))
    }

    fn lease(self, root: &Path) -> Result<File, String> {
        let lock = self.lock_file(root)?;
        match lock.try_lock() {
            Ok(()) => Ok(lock),
            Err(TryLockError::WouldBlock) => Err(self.busy().into()),
            Err(TryLockError::Error(error)) => Err(format!("锁定资源操作失败：{error}")),
        }
    }
}

#[derive(Default)]
struct PendingWork {
    closing: bool,
    count: usize,
}

#[derive(Default)]
pub(crate) struct ProfileWork {
    pending: Arc<Mutex<PendingWork>>,
    application: Mutex<Option<ProfileWorkLease>>,
}

pub(crate) struct ProfileWorkLease {
    lock: Option<File>,
    pending: Arc<Mutex<PendingWork>>,
}

impl Drop for ProfileWorkLease {
    fn drop(&mut self) {
        drop(self.lock.take());
        self.pending.lock().unwrap().count -= 1;
    }
}

impl ProfileWork {
    pub(crate) fn reserve(
        app: &crate::ProfileApp,
        resource: Resource,
    ) -> Result<ProfileWorkLease, String> {
        app.state::<Self>()
            .track(|| resource.lease(&crate::paths::app_data_dir(app)).map(Some))
    }

    pub(crate) fn reserve_io(&self) -> Result<ProfileWorkLease, String> {
        self.track(|| Ok(None))
    }

    fn track(
        &self,
        reserve_lock: impl FnOnce() -> Result<Option<File>, String>,
    ) -> Result<ProfileWorkLease, String> {
        let mut pending = self.pending.lock().unwrap();
        if pending.closing {
            return Err("当前账号窗口正在关闭".into());
        }
        let lock = reserve_lock()?;
        pending.count += 1;
        Ok(ProfileWorkLease {
            lock,
            pending: self.pending.clone(),
        })
    }

    pub(crate) fn set_closing(&self, closing: bool) {
        self.pending.lock().unwrap().closing = closing;
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.pending.lock().unwrap().count != 0
    }
}

pub(crate) fn reserve_window_start(root: &Path) -> Result<Option<File>, String> {
    if !crate::platform::app_update_needs_closed_windows() {
        return Ok(None);
    }
    let lock = Resource::Application.lock_file(root)?;
    match lock.try_lock_shared() {
        Ok(()) => Ok(Some(lock)),
        Err(TryLockError::WouldBlock) => Err(Resource::Application.busy().into()),
        Err(TryLockError::Error(error)) => Err(format!("读取应用更新状态失败：{error}")),
    }
}

#[tauri::command]
pub(crate) fn begin_application_update(app: crate::ProfileApp) -> Result<(), String> {
    let work = app.state::<ProfileWork>();
    let mut active = work.application.lock().unwrap();
    let lease = ProfileWork::reserve(&app, Resource::Application)?;
    if crate::platform::app_update_needs_closed_windows() {
        app.state::<crate::device_operation::DeviceOperationCoordinator>()
            .require_idle()?;
        let others = super::windows::other_open_profiles(&app)?;
        if !others.is_empty() {
            return Err(format!(
                "Windows 安装更新前，请先关闭账号窗口：{}",
                others.join("、")
            ));
        }
    }
    *active = Some(lease);
    Ok(())
}

#[tauri::command]
pub(crate) fn finish_application_update(
    work: crate::ProfileState<ProfileWork>,
) -> Result<(), String> {
    let lease = work.application.lock().unwrap().take();
    drop(lease);
    Ok(())
}

pub(crate) struct ResourceChanges {
    root: PathBuf,
    assets: Option<String>,
    runtime: Option<String>,
}

impl ResourceChanges {
    pub(crate) fn new(root: PathBuf) -> Self {
        let assets = read_change(&root, Resource::Assets);
        let runtime = read_change(&root, Resource::Runtime);
        Self {
            root,
            assets,
            runtime,
        }
    }

    pub(crate) fn refresh(&mut self, app: &tauri::AppHandle) {
        let assets = read_change(&self.root, Resource::Assets);
        if assets.is_some() && assets != self.assets {
            self.assets = assets;
            drop(crate::commands::catalog::reset_picker_cache_on_drop());
            if let Err(error) = crate::refresh_asset_protocol_scope(app) {
                eprintln!("[profile-resources] {error}");
            }
            let _ = app.emit("catalogs-updated", ());
        }
        let runtime = read_change(&self.root, Resource::Runtime);
        if runtime.is_some() && runtime != self.runtime {
            self.runtime = runtime;
            let _ = app.emit("runtime-updated", ());
        }
    }
}

fn change_path(root: &Path, resource: Resource) -> PathBuf {
    root.join("resource-locks")
        .join(format!("{}.change", resource.key()))
}

fn read_change(root: &Path, resource: Resource) -> Option<String> {
    fs::read_to_string(change_path(root, resource)).ok()
}

pub(crate) enum ResourceChange {
    Assets,
    Runtime,
}

pub(crate) fn publish_change(app: &crate::ProfileApp, change: ResourceChange) {
    let (resource, event) = match change {
        ResourceChange::Assets => (Resource::Assets, "catalogs-updated"),
        ResourceChange::Runtime => (Resource::Runtime, "runtime-updated"),
    };
    let path = change_path(&crate::paths::app_data_dir(app), resource);
    let revision = uuid::Uuid::new_v4().to_string();
    if let Err(error) = write_bytes_atomic(&path, revision.as_bytes(), "共享资源更新状态") {
        eprintln!("[profile-resources] {error}");
        let _ = app.emit(event, ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_drains_accepted_profile_writes_and_blocks_new_writes_until_cancelled() {
        let work = ProfileWork::default();
        let history_write = work.reserve_io().unwrap();
        work.set_closing(true);
        assert!(work.is_busy());
        assert!(work.reserve_io().is_err());
        drop(history_write);
        assert!(!work.is_busy());
        work.set_closing(false);
        assert!(work.reserve_io().is_ok());
    }

    #[test]
    fn windows_exclude_peer_writes_without_locking_unrelated_resources() {
        let root = tempfile::tempdir().unwrap();
        let assets = Resource::Assets.lease(root.path()).unwrap();
        assert!(Resource::Assets.lease(root.path()).is_err());
        assert!(Resource::Runtime.lease(root.path()).is_ok());
        drop(assets);
        assert!(Resource::Assets.lease(root.path()).is_ok());
    }
}
