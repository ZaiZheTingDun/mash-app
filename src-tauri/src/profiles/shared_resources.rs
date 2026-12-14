use crate::device_operation::{DeviceOperation, DeviceOperationCoordinator, DeviceOperationLease};
use crate::packet_capture::ResponseStore;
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
    exclusive_update: bool,
}

#[derive(Default)]
pub(crate) struct ProfileWork {
    pending: Arc<Mutex<PendingWork>>,
    application: Mutex<Option<ApplicationUpdateLease>>,
}

struct ApplicationUpdateLease {
    _devices: Option<DeviceOperationLease>,
    _work: ProfileWorkLease,
}

// Shared by all account windows until the running process exits.
#[derive(Default)]
pub(crate) struct PendingRestart(Mutex<Option<String>>);

impl PendingRestart {
    pub(crate) fn version(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
}

pub(crate) struct ProfileWorkLease {
    lock: Option<File>,
    pending: Arc<Mutex<PendingWork>>,
    exclusive_update: bool,
}

impl Drop for ProfileWorkLease {
    fn drop(&mut self) {
        if let Some(lock) = self.lock.take() {
            let _ = lock.unlock();
        }
        let mut pending = self.pending.lock().unwrap();
        pending.count -= 1;
        if self.exclusive_update {
            pending.exclusive_update = false;
        }
    }
}

impl ProfileWork {
    pub(crate) fn reserve(
        app: &crate::ProfileApp,
        resource: Resource,
    ) -> Result<ProfileWorkLease, String> {
        app.state::<Self>().track(false, || {
            resource.lease(&crate::paths::app_data_dir(app)).map(Some)
        })
    }

    pub(crate) fn reserve_io(&self) -> Result<ProfileWorkLease, String> {
        self.track(false, || Ok(None))
    }

    fn track(
        &self,
        exclusive_update: bool,
        reserve_lock: impl FnOnce() -> Result<Option<File>, String>,
    ) -> Result<ProfileWorkLease, String> {
        let mut pending = self.pending.lock().unwrap();
        if pending.closing {
            return Err("当前账号窗口正在关闭".into());
        }
        if pending.exclusive_update {
            return Err(Resource::Application.busy().into());
        }
        if exclusive_update && pending.count != 0 {
            return Err("当前账号仍有后台操作，请等待完成后重试安装更新".into());
        }
        let lock = reserve_lock()?;
        pending.count += 1;
        pending.exclusive_update = exclusive_update;
        Ok(ProfileWorkLease {
            lock,
            pending: self.pending.clone(),
            exclusive_update,
        })
    }

    pub(crate) fn set_closing(&self, closing: bool) {
        self.pending.lock().unwrap().closing = closing;
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.pending.lock().unwrap().count != 0
    }

    fn begin_application_update(
        &self,
        root: &Path,
        exclusive: bool,
        reserve_devices: impl FnOnce() -> Result<Option<DeviceOperationLease>, String>,
    ) -> Result<(), String> {
        let mut active = self.application.lock().unwrap();
        let application = Resource::Application.lease(root)?;
        let devices = reserve_devices()?;
        // Publish exclusivity only after checking devices. Accepted automation
        // must still be able to read its project if the update is rejected.
        let work = self.track(exclusive, || Ok(Some(application)))?;
        *active = Some(ApplicationUpdateLease {
            _devices: devices,
            _work: work,
        });
        Ok(())
    }

    fn finish_application_update(
        &self,
        installed_version: Option<String>,
        pending: &PendingRestart,
    ) -> Option<String> {
        let _lease = self.application.lock().unwrap().take()?;
        let version = installed_version.filter(|_| crate::platform::app_update_offers_restart())?;
        *pending.0.lock().unwrap() = Some(version.clone());
        Some(version)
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
    let exclusive = crate::platform::app_update_needs_closed_windows();
    work.begin_application_update(&crate::paths::app_data_dir(&app), exclusive, || {
        if !exclusive {
            return Ok(None);
        }
        let devices = reserve_update_devices(
            &app.state::<DeviceOperationCoordinator>(),
            &app.state::<ResponseStore>(),
        )?;
        let others = super::windows::other_open_profiles(&app)?;
        if !others.is_empty() {
            return Err(format!(
                "Windows 安装更新前，请先关闭账号窗口：{}",
                others.join("、")
            ));
        }
        Ok(Some(devices))
    })
}

fn reserve_update_devices(
    coordinator: &DeviceOperationCoordinator,
    responses: &ResponseStore,
) -> Result<DeviceOperationLease, String> {
    let lease = coordinator.reserve(DeviceOperation::UpdateApplication)?;
    if responses.interrupted_stop_target().is_some() {
        return Err("抓包停止尚未确认，请先重试停止，再安装更新".into());
    }
    if responses.has_watch_polls() {
        return Err("抓包结果仍在保存，请稍后重试安装更新".into());
    }
    Ok(lease)
}

#[tauri::command]
pub(crate) fn finish_application_update(
    app: tauri::AppHandle,
    work: crate::ProfileState<ProfileWork>,
    pending: tauri::State<'_, PendingRestart>,
    installed_version: Option<String>,
) -> Result<Option<String>, String> {
    let version = work.finish_application_update(installed_version, &pending);
    if let Some(version) = &version {
        let _ = app.emit("application-restart-pending", version);
    }
    Ok(version)
}

#[tauri::command]
pub(crate) fn pending_restart_version(
    pending: tauri::State<'_, PendingRestart>,
) -> Result<Option<String>, String> {
    Ok(pending.version())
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

pub(crate) fn asset_change_revision(root: &Path) -> Option<String> {
    read_change(root, Resource::Assets)
}

pub(crate) enum ResourceChange {
    Assets,
    Runtime,
}

pub(crate) fn write_change(root: &Path, resource: Resource) -> Result<(), String> {
    let revision = uuid::Uuid::new_v4().to_string();
    write_bytes_atomic(
        &change_path(root, resource),
        revision.as_bytes(),
        "共享资源更新状态",
    )
}

pub(crate) fn publish_change(app: &crate::ProfileApp, change: ResourceChange) {
    let (resource, event) = match change {
        ResourceChange::Assets => (Resource::Assets, "catalogs-updated"),
        ResourceChange::Runtime => (Resource::Runtime, "runtime-updated"),
    };
    if let Err(error) = write_change(&crate::paths::app_data_dir(app), resource) {
        eprintln!("[profile-resources] {error}");
        let _ = app.emit(event, ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_operation::AutomationKind;

    #[test]
    fn rejected_update_leaves_accepted_automation_free_to_read_its_project() {
        let root = tempfile::tempdir().unwrap();
        let work = ProfileWork::default();
        let coordinator = DeviceOperationCoordinator::default();
        let responses = ResponseStore::default();
        let _running = coordinator.reserve(DeviceOperation::Automation(AutomationKind::Battle)).unwrap();

        let result = work.begin_application_update(root.path(), true, || {
            let _project_read = work.reserve_io().unwrap();
            reserve_update_devices(&coordinator, &responses).map(Some)
        });
        assert!(result.unwrap_err().contains("请先停止"));
        assert!(!work.is_busy());
        assert!(work.reserve_io().is_ok());
    }

    #[test]
    fn windows_update_excludes_active_and_new_work_during_installation() {
        let root = tempfile::tempdir().unwrap();
        let work = ProfileWork::default();
        let coordinator = DeviceOperationCoordinator::default();
        let responses = ResponseStore::default();
        let begin = || {
            work.begin_application_update(root.path(), true, || {
                reserve_update_devices(&coordinator, &responses).map(Some)
            })
        };
        let battle = DeviceOperation::Automation(AutomationKind::Battle);
        let running = coordinator.reserve(battle).unwrap();
        assert!(begin().unwrap_err().contains("请先停止"));
        drop(running);
        let capture = coordinator
            .reserve(DeviceOperation::StartPacketCapture)
            .unwrap();
        let running = capture.begin_capture_session().unwrap();
        drop(capture);
        assert!(begin().unwrap_err().contains("请先停止抓包"));
        drop(running);
        responses.mark_stop_failed("device", "设备离线", None);
        assert!(begin().unwrap_err().contains("抓包停止尚未确认"));
        responses.reset();

        let writing = work.reserve_io().unwrap();
        assert!(begin().unwrap_err().contains("仍有后台操作"));
        drop(writing);
        assert!(!work.is_busy());
        begin().unwrap();
        assert!(work.is_busy());
        // Keep the reservation alive through the installer handoff.
        assert!(coordinator.reserve(battle).unwrap_err().contains("更新"));
        assert!(coordinator
            .reserve(DeviceOperation::StartPacketCapture)
            .unwrap_err()
            .contains("更新"));
        assert!(work.reserve_io().is_err());
        let new_window = Resource::Application.lock_file(root.path()).unwrap();
        assert!(matches!(
            new_window.try_lock_shared(),
            Err(TryLockError::WouldBlock)
        ));

        let pending = PendingRestart::default();
        work.finish_application_update(None, &pending);
        assert!(!work.is_busy());
        assert!(coordinator.reserve(battle).is_ok());
        assert!(coordinator
            .reserve(DeviceOperation::StartPacketCapture)
            .is_ok());
        assert!(work.reserve_io().is_ok());
        new_window.try_lock_shared().unwrap();
        new_window.unlock().unwrap();
        begin().unwrap();
        work.finish_application_update(None, &pending);
    }

    #[test]
    fn only_a_successful_mac_install_offers_restart_and_releases_the_update_lease() {
        let root = tempfile::tempdir().unwrap();
        let work = ProfileWork::default();
        let pending = PendingRestart::default();
        let begin = || {
            work.begin_application_update(root.path(), false, || Ok(None))
                .unwrap()
        };
        let version = Some("0.8.0".to_string());
        begin();
        assert_eq!(work.finish_application_update(None, &pending), None);
        assert_eq!(pending.version(), None);
        begin();
        let offered = work.finish_application_update(version.clone(), &pending);
        let expected = version.filter(|_| cfg!(target_os = "macos"));
        assert_eq!(offered, expected);
        assert_eq!(pending.version(), offered);
        assert!(!work.is_busy());
        begin();
        work.finish_application_update(None, &pending);
        assert_eq!(pending.version(), offered);
    }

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
