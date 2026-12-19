//! Backend selection lives outside Android settings. A read lease pins the
//! transport across blocking IPC. A transition excludes readers without holding
//! the configuration mutex while waiting for the device.
use super::{mumu, DeviceTarget};
use crate::commands::{adb, debug::DebugSidecar, emulator, settings::AdbDeviceSettings};
use crate::profiles::shared_resources::ProfileWork;
use crate::ProfileApp;
use crate::{device_operation::DeviceOperationCoordinator, packet_capture::ResponseStore, storage};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DevicePreview {
    pub(crate) serial: String,
    pub(crate) description: String,
    pub(crate) preview_path: String,
    pub(crate) selected: bool,
    pub(crate) selected_mumu: bool,
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeviceStatus {
    pub(crate) connected: bool,
    pub(crate) device_name: Option<String>,
}

const CAPTURE_NOTICE: &str = "MuMu 原生连接暂不支持抓包，抓包功能很快会上线。";
const BUSY: &str = "设备正在使用，请稍后重试";
const STALE: &str = "设备选择已变化，请刷新后重试";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Backend {
    #[default]
    Adb,
    Mumu,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Selection {
    backend: Backend,
    install_path: Option<PathBuf>,
    vm_index: Option<u32>,
    #[serde(default)]
    mumu_window_fallback: bool,
    #[serde(default)]
    revision: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Connection {
    #[serde(flatten)]
    selection: Selection,
    choices: Vec<Backend>,
    capabilities: Capabilities,
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct Capabilities {
    manual_connect: bool,
    reset_connection: bool,
    touch_settings: bool,
    resolution: bool,
    installations: bool,
    packet_capture: bool,
    capture_notice: Option<&'static str>,
}

enum CaptureProvider {
    Android,
}
mod backend;
pub(crate) mod screenshot;
use backend::DeviceBackend;

impl Backend {
    fn driver(self) -> &'static dyn DeviceBackend {
        match self {
            Self::Adb => &backend::Android,
            Self::Mumu => &backend::MuMu,
        }
    }

    // Keep capability queries pure. They do not construct a device, load
    // platform libraries or resolve paths to external programs.
    fn descriptor(self) -> (Capabilities, Option<CaptureProvider>) {
        fn describe(driver: impl DeviceBackend) -> (Capabilities, Option<CaptureProvider>) {
            let mut tools = driver.tools();
            let provider = driver.capture_provider();
            tools.packet_capture = provider.is_some();
            (tools, provider)
        }
        match self {
            Self::Adb => describe(backend::Android),
            Self::Mumu => describe(backend::MuMu),
        }
    }

    fn capabilities(self) -> Capabilities {
        self.descriptor().0
    }
}

impl Selection {
    fn connection(&self) -> Connection {
        let mut choices = vec![Backend::Adb];
        if crate::platform::supports_emulator_selection() {
            choices.push(Backend::Mumu);
        }
        Connection {
            selection: self.clone(),
            choices,
            capabilities: self.backend.capabilities(),
        }
    }

    fn root(&self) -> Result<&std::path::Path, String> {
        self.install_path
            .as_deref()
            .ok_or("请选择 MuMu 安装目录".into())
    }
}

#[derive(Default)]
struct State {
    selected: Selection,
    users: usize,
    changing: bool,
}

#[derive(Clone, Default)]
pub(crate) struct DeviceManager(Arc<Mutex<State>>);

impl DeviceManager {
    pub(crate) fn load(root: &std::path::Path) -> Result<Self, String> {
        let selected =
            storage::read_json_or_default(&root.join("device_connection.json"), "设备连接设置")?;
        Ok(Self(Arc::new(Mutex::new(State {
            selected,
            ..State::default()
        }))))
    }
    fn begin(&self, exclusive: bool, expected: Option<u64>) -> Result<Lease, String> {
        let mut state = self.0.lock().unwrap();
        if state.changing || exclusive && state.users > 0 {
            return Err(BUSY.into());
        }
        if expected.is_some_and(|revision| revision != state.selected.revision) {
            return Err(STALE.into());
        }
        state.changing = exclusive;
        state.users += 1;
        Ok(Lease {
            manager: self.clone(),
            selected: state.selected.clone(),
            exclusive,
            notify: None,
        })
    }
}

pub(crate) struct Lease {
    manager: DeviceManager,
    selected: Selection,
    exclusive: bool,
    notify: Option<Box<dyn FnOnce() + Send + Sync>>,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut state = self.manager.0.lock().unwrap();
        state.users -= 1;
        if self.exclusive {
            state.changing = false;
        }
        drop(state);
        if let Some(notify) = self.notify.take() {
            notify();
        }
    }
}

impl Lease {
    pub(crate) fn native(&self) -> bool {
        self.selected.backend == Backend::Mumu
    }

    pub(crate) fn target(&self, app: &ProfileApp) -> Result<DeviceTarget, String> {
        self.selected.backend.driver().target(app, &self.selected)
    }

    fn commit(&mut self, app: &ProfileApp) -> Result<Connection, String> {
        let mut state = self.manager.0.lock().unwrap();
        if state.selected.revision != self.selected.revision {
            return Err(STALE.into());
        }
        self.selected.revision = self.selected.revision.checked_add(1).ok_or(STALE)?;
        storage::write_json_atomic(
            &app.data_root().join("device_connection.json"),
            &self.selected,
            "设备连接设置",
        )?;
        state.selected = self.selected.clone();
        let connection = state.selected.connection();
        drop(state);
        let app = app.clone();
        let event = connection.clone();
        self.notify = Some(Box::new(move || {
            let _ = app.emit("device-connection-changed", event);
        }));
        Ok(connection)
    }

    fn native_list(&mut self, app: &ProfileApp) -> Result<Vec<mumu::Instance>, String> {
        let instances = mumu::instances(self.selected.root()?)?;
        if self.selected.vm_index.is_none() {
            if let Some(index) = unique_running(&instances) {
                self.selected.vm_index = Some(index);
                self.commit(app)?;
            }
        }
        Ok(instances)
    }
}

fn unique_running(instances: &[mumu::Instance]) -> Option<u32> {
    let mut running = instances.iter().filter(|vm| vm.running);
    let first = running.next()?;
    running.next().is_none().then_some(first.index)
}

pub(crate) fn acquire(app: &ProfileApp) -> Result<Lease, String> {
    app.state::<DeviceManager>().begin(false, None)
}

pub(crate) fn general(app: &ProfileApp) -> Result<Lease, String> {
    let lease = acquire(app)?;
    if lease.selected.backend != Backend::Adb {
        return Err("unsupportedCapability: 当前连接方式不支持此操作".into());
    }
    Ok(lease)
}

#[cfg(test)]
pub(crate) fn test_capture() -> super::capture::CaptureSession {
    super::capture::android(
        DeviceManager::default().begin(false, None).unwrap(),
        "unused-adb".into(),
        Some("selected-device".into()),
    )
}

pub(crate) fn capture(app: &ProfileApp) -> Result<super::capture::CaptureSession, String> {
    let lease = acquire(app)?;
    let (tools, provider) = lease.selected.backend.descriptor();
    match provider {
        Some(CaptureProvider::Android) => {
            let DeviceTarget::Adb { serial } = lease.target(app)? else {
                return Err("抓包能力与所选设备不匹配".into());
            };
            Ok(super::capture::android(
                lease,
                crate::adb::resolve_adb_path(app),
                serial,
            ))
        }
        None => Err(format!(
            "unsupportedCapability: {}",
            tools.capture_notice.unwrap_or("当前连接方式不支持抓包")
        )),
    }
}

async fn change(app: &ProfileApp, revision: u64) -> Result<Lease, String> {
    // Let a short status request finish instead of randomly rejecting a
    // click on every three-second tick. Long operations remain exclusive.
    app.state::<DeviceOperationCoordinator>().require_idle()?;
    let manager = app.state::<DeviceManager>().inner().clone();
    let lease = tauri::async_runtime::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            match manager.begin(true, Some(revision)) {
                Err(error) if error == BUSY && std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(40))
                }
                result => return result,
            }
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    app.state::<DeviceOperationCoordinator>().require_idle()?;
    if app
        .state::<DeviceOperationCoordinator>()
        .capture_needs_stop()
        || app
            .state::<ResponseStore>()
            .interrupted_stop_target()
            .is_some()
        || app.state::<ResponseStore>().has_watch_polls()
    {
        return Err("请先停止抓包，再切换设备或连接方式".into());
    }
    Ok(lease)
}

fn close_debug(app: &ProfileApp) -> Result<(), String> {
    let debug = app.state::<DebugSidecar>();
    let mut slot = debug.0.lock().unwrap();
    if let Some(client) = slot.as_mut() {
        if client.stream_size().is_some() {
            if let Err(e) = client.stop_stream() {
                *slot = None;
                return Err(format!("停止调试流失败: {e}"));
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn get_device_connection(app: ProfileApp) -> Connection {
    app.state::<DeviceManager>()
        .0
        .lock()
        .unwrap()
        .selected
        .connection()
}

// Only new bindings read this preference. Saving it does not switch devices
// or interrupt an already running automation.
#[tauri::command]
pub(crate) fn set_mumu_window_fallback(app: ProfileApp, value: bool) -> Result<Connection, String> {
    let _work = app.state::<ProfileWork>().reserve_io()?;
    let mut lease = acquire(&app)?;
    lease.selected.mumu_window_fallback = value;
    lease.commit(&app)
}

// Previously selected or manually added directories can outlive an installation.
// Failed automatic discovery must leave the native file picker accessible.
fn choose_installation(
    requested: Option<String>,
    known: &[String],
    validate: impl Fn(&std::path::Path) -> Result<(), String>,
) -> Result<Option<PathBuf>, String> {
    match (requested, known) {
        (Some(path), _) if known.contains(&path) => {
            let root = PathBuf::from(path);
            validate(&root)?;
            Ok(Some(root))
        }
        (Some(_), _) => Err("请选择已发现或手动添加的 MuMu 安装目录".into()),
        (None, [path]) => {
            let root = PathBuf::from(path);
            Ok(validate(&root).ok().map(|_| root))
        }
        (None, _) => Ok(None),
    }
}

#[tauri::command]
pub(crate) async fn set_device_backend(
    app: ProfileApp,
    backend: Backend,
    expected_revision: u64,
    install_path: Option<String>,
) -> Result<Connection, String> {
    let _work = app.state::<ProfileWork>().reserve_io()?;
    let mut lease = change(&app, expected_revision).await?;
    if !lease.selected.connection().choices.contains(&backend) {
        return Err("本机不支持该连接方式".into());
    }
    lease.selected.backend = backend;
    if backend.capabilities().installations
        && (install_path.is_some() || lease.selected.install_path.is_none())
    {
        let options = emulator::get_emulator_options(app.command_state()).await?;
        let root = choose_installation(
            install_path,
            &options.installations,
            crate::platform::validate_mumu_installation,
        )?;
        if lease.selected.install_path != root {
            lease.selected.install_path = root;
            lease.selected.vm_index = None;
        }
    }
    close_debug(&app)?;
    lease.commit(&app)
}

#[tauri::command]
pub(crate) async fn check_device(app: ProfileApp) -> Result<Option<DeviceStatus>, String> {
    let lease = acquire(&app)?;
    lease.selected.backend.driver().status(app, lease).await
}

#[tauri::command]
pub(crate) async fn refresh_devices(
    app: ProfileApp,
    expected_revision: u64,
) -> Result<Vec<DevicePreview>, String> {
    let lease = app
        .state::<DeviceManager>()
        .begin(false, Some(expected_revision))?;
    lease.selected.backend.driver().discover(app, lease).await
}

#[tauri::command]
pub(crate) async fn select_device(
    app: ProfileApp,
    serial: String,
    expected_revision: u64,
) -> Result<DeviceStatus, String> {
    let _work = app.state::<ProfileWork>().reserve_io()?;
    let mut lease = change(&app, expected_revision).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let status = lease
            .selected
            .backend
            .driver()
            .select(&app, &mut lease, serial)?;
        lease.commit(&app)?;
        Ok(status)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_defaults_to_general_and_invalid_config_never_falls_back() {
        assert_eq!(Selection::default().backend, Backend::Adb);
        assert!(serde_json::from_str::<Selection>(r#"{"backend":"unknown"}"#).is_err());
        let selected: Selection =
            serde_json::from_str(r#"{"backend":"mumu","installPath":"MuMu","vmIndex":0}"#).unwrap();
        assert_eq!(selected.vm_index, Some(0));
        let wire = serde_json::to_value(selected.connection()).unwrap();
        assert_eq!(wire["revision"], 0);
        assert_eq!(wire["mumuWindowFallback"], false);
        assert_eq!(wire["backend"], "mumu");
        assert_eq!(wire["capabilities"]["packetCapture"], false);
        assert!(Backend::Mumu.descriptor().1.is_none());
        assert!(Backend::Adb.descriptor().1.is_some());
        let tools = selected.connection().capabilities;
        assert!(
            !tools.packet_capture
                && !tools.manual_connect
                && !tools.touch_settings
                && !tools.reset_connection
                && !tools.resolution
        );
        assert_eq!(tools.capture_notice, Some(CAPTURE_NOTICE));
    }
    #[test]
    fn profile_selection_survives_reload_without_affecting_other_accounts() {
        let primary = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let config = primary.path().join("device_connection.json");
        let selection = Selection {
            backend: Backend::Mumu,
            install_path: Some("MuMu".into()),
            vm_index: Some(3),
            revision: 5,
            mumu_window_fallback: true,
        };
        storage::write_json_atomic(&config, &selection, "设备连接设置").unwrap();
        let active = DeviceManager::load(primary.path())
            .unwrap()
            .begin(false, Some(5))
            .unwrap();
        let legacy = DeviceManager::load(other.path())
            .unwrap()
            .begin(false, Some(0))
            .unwrap();
        assert!(active.native());
        assert_eq!(active.selected.vm_index, Some(3));
        assert!(active.selected.mumu_window_fallback);
        assert!(!legacy.selected.mumu_window_fallback);
        assert!(!legacy.native());
        std::fs::write(&config, r#"{"backend":"unknown"}"#).unwrap();
        assert!(DeviceManager::load(primary.path()).is_err());
    }
    #[test]
    fn stale_automatic_installation_does_not_block_browsing_for_a_replacement() {
        let known = vec!["old".into()];
        let missing = |_: &std::path::Path| Err("missing".to_owned());
        assert_eq!(choose_installation(None, &known, missing).unwrap(), None);
        assert!(choose_installation(Some("old".into()), &known, missing).is_err());
        assert!(choose_installation(Some("unknown".into()), &known, |_| Ok(())).is_err());
        assert_eq!(
            choose_installation(None, &known, |_| Ok(())).unwrap(),
            Some("old".into())
        );
        assert_eq!(
            choose_installation(None, &["a".into(), "b".into()], |_| Ok(())).unwrap(),
            None
        );
    }
    #[test]
    fn only_a_single_running_instance_can_be_selected_automatically() {
        use serde_json::json;
        let mut data = json!({"1":{"index":1,"is_process_started":false},"2":{"index":2,"is_process_started":true,"is_android_started":true}});
        assert_eq!(
            unique_running(&mumu::parse_instances(data.clone()).unwrap()),
            Some(2)
        );
        data["1"]["is_process_started"] = json!(true);
        data["1"]["is_android_started"] = json!(true);
        assert!(unique_running(&mumu::parse_instances(data).unwrap()).is_none());
        assert!(unique_running(&[]).is_none());
    }
    #[test]
    fn capture_watch_keeps_the_original_backend_pinned_until_its_last_worker_exits() {
        let manager = DeviceManager::default();
        let lease = manager.begin(false, None).unwrap();
        let provider = super::super::capture::android(lease, "unused".into(), None);
        let poll = provider.clone();
        drop(provider);
        assert!(manager.begin(true, Some(0)).is_err());
        drop(poll);
        assert!(manager.begin(true, Some(0)).is_ok());
    }
    #[test]
    fn switches_exclude_operations_and_reject_late_selection() {
        let manager = DeviceManager::default();
        let reader = manager.begin(false, None).unwrap();
        assert!(manager.begin(true, Some(0)).is_err());
        drop(reader);
        let transition = manager.begin(true, Some(0)).unwrap();
        assert!(manager.begin(false, None).is_err());
        drop(transition);
        assert!(manager.begin(true, Some(1)).is_err());
    }
}
