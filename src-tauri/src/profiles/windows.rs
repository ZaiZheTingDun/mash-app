//! Native account windows and the single desktop application instance.

use super::{runtime::ProfileRuntime, Profile, Profiles, PROFILES_CHANGED};
use crate::device_operation::DeviceOperationCoordinator;
use crate::storage::{open_lock_file, write_json_atomic};
use crate::ProfileApp;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Emitter, LogicalSize, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

pub(crate) const APPLICATION_INSTANCE_DIR: &str = "desktop-instance";

fn window_directory(root: &Path, id: Uuid) -> PathBuf {
    root.join("profiles").join(id.to_string()).join("window")
}

fn try_claim(directory: &Path) -> Result<Option<File>, String> {
    let file = open_lock_file(&directory.join("instance.lock"))
        .map_err(|error| format!("打开账号窗口锁失败：{error}"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(format!("锁定账号窗口失败：{error}")),
    }
}

pub(crate) fn claim(root: &Path, id: Uuid) -> Result<Option<File>, String> {
    let _update = super::shared_resources::reserve_window_start(root)?;
    try_claim(&window_directory(root, id))
}

pub(crate) fn startup_profile_arg(
    args: impl IntoIterator<Item = OsString>,
) -> Result<Option<Uuid>, String> {
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--mash-profile" {
            return args
                .next()
                .and_then(|value| Uuid::parse_str(value.to_str()?).ok())
                .map(Some)
                .ok_or_else(|| "账号窗口参数无效".into());
        }
    }
    Ok(None)
}

struct AccountWindow {
    runtime: Arc<ProfileRuntime>,
    _lease: File,
}

#[derive(Default)]
pub(crate) struct ProfileWindows {
    open_gate: Mutex<()>,
    windows: Mutex<HashMap<String, AccountWindow>>,
    recent: Mutex<Option<String>>,
}

pub(crate) fn is_account_window(label: &str) -> bool {
    label == "main"
        || label
            .strip_prefix("profile-")
            .is_some_and(|id| Uuid::parse_str(id).is_ok())
}

fn account_label(label: &str) -> &str {
    if label == "debug-canvas" {
        "main"
    } else {
        label.strip_prefix("debug-canvas-").unwrap_or(label)
    }
}

fn label_for_profile(id: Uuid, legacy_profile_id: Option<Uuid>) -> String {
    if Some(id) == legacy_profile_id {
        "main".into()
    } else {
        format!("profile-{}", id.simple())
    }
}

pub(crate) fn debug_window_label(label: &str) -> String {
    if label == "main" {
        "debug-canvas".into()
    } else {
        format!("debug-canvas-{label}")
    }
}

impl ProfileWindows {
    pub(crate) fn find(&self, app: &tauri::AppHandle, label: &str) -> Option<ProfileApp> {
        let label = account_label(label);
        let runtime = self.windows.lock().unwrap().get(label)?.runtime.clone();
        Some(ProfileApp::new(app.clone(), runtime, label.into()))
    }

    pub(crate) fn all(&self, app: &tauri::AppHandle) -> Vec<ProfileApp> {
        self.windows
            .lock()
            .unwrap()
            .iter()
            .map(|(label, entry)| {
                ProfileApp::new(app.clone(), entry.runtime.clone(), label.clone())
            })
            .collect()
    }

    pub(crate) fn focused(&self, app: &tauri::AppHandle) -> Option<ProfileApp> {
        let recent = self.recent.lock().unwrap().clone();
        if let Some(window) = app
            .webview_windows()
            .values()
            .find(|window| window.is_focused().unwrap_or(false))
        {
            if let Some(profile) = self.find(app, window.label()) {
                return Some(profile);
            }
        }
        recent
            .as_deref()
            .and_then(|label| self.find(app, label))
            .or_else(|| self.all(app).into_iter().next())
    }

    pub(crate) fn record_focus(&self, label: &str) {
        let label = account_label(label);
        if is_account_window(label) {
            *self.recent.lock().unwrap() = Some(label.into());
        }
    }

    pub(crate) fn remove(&self, label: &str) {
        self.windows.lock().unwrap().remove(label);
    }

    fn focus_existing(&self, app: &tauri::AppHandle, window: &WebviewWindow) -> Result<(), String> {
        if self
            .find(app, window.label())
            .is_none_or(|profile| profile.state::<DeviceOperationCoordinator>().is_closing())
        {
            return Err("该账号窗口正在关闭，请稍后重试".into());
        }
        focus(window).map_err(|error| error.to_string())
    }

    fn open(&self, app: &tauri::AppHandle, requested: Option<Uuid>) -> Result<(), String> {
        let _opening = self.open_gate.lock().unwrap();
        let profiles = app.state::<Profiles>();
        let profile = match requested {
            Some(id) => profiles.find(id)?,
            None => profiles.default_profile()?,
        };
        let label = label_for_profile(profile.id, profiles.legacy_profile_id()?);
        if let Some(window) = app.get_webview_window(&label) {
            return self.focus_existing(app, &window);
        }
        let root = crate::paths::app_data_dir(app);
        let lease = claim(&root, profile.id)?.ok_or_else(|| {
            format!(
                "账号配置「{}」正由另一个 Mash 进程使用，请关闭对应窗口后重试",
                profile.name
            )
        })?;
        let runtime = Arc::new(ProfileRuntime::load(
            &profile,
            profiles.data_root(profile.id)?.0,
            &root,
        )?);
        let context = ProfileApp::new(app.clone(), runtime.clone(), label.clone());
        let mut config = app
            .config()
            .app
            .windows
            .iter()
            .find(|window| window.label == "main")
            .ok_or("找不到主窗口配置")?
            .clone();
        config.label = label.clone();
        config.title = title(&current_profile(context)?);
        self.windows.lock().unwrap().insert(
            label.clone(),
            AccountWindow {
                runtime,
                _lease: lease,
            },
        );

        let result = (|| {
            let window = WebviewWindowBuilder::from_config(app, &config)?.build()?;
            window.show()?;
            let _ = focus(&window);
            Ok::<_, tauri::Error>(())
        })();
        if let Err(error) = result {
            if let Some(window) = app.get_webview_window(&label) {
                let _ = window.destroy();
            }
            self.remove(&label);
            return Err(format!("打开账号窗口失败：{error}"));
        }
        self.record_focus(&label);
        Ok(())
    }
}

fn focus(window: &WebviewWindow) -> tauri::Result<()> {
    window.show()?;
    if window.is_minimized()? {
        window.unminimize()?;
    }
    window.set_focus()
}

fn title(profile: &Profile) -> String {
    let region = match profile.server {
        crate::Server::Cn => "国服",
        crate::Server::Jp => "日服",
    };
    format!("Mash · {} · {region}", profile.name)
}

pub(crate) fn profile_changed(app: &ProfileApp) {
    if let Some(window) = app.get_webview_window(app.label()) {
        if let Ok(profile) = current_profile(app.clone()) {
            let _ = window.set_title(&title(&profile));
            let _ = app.emit("profile-changed", profile);
        }
    }
}

pub(crate) fn refresh_title(app: &tauri::AppHandle, id: Uuid) {
    let windows = app.state::<ProfileWindows>();
    if let Some(profile) = windows
        .all(app)
        .into_iter()
        .find(|profile| profile.id() == id)
    {
        profile_changed(&profile);
    }
}

pub(crate) fn other_open_profiles(app: &ProfileApp) -> Result<Vec<String>, String> {
    let root = crate::paths::app_data_dir(app);
    let mut names = Vec::new();
    for profile in app.global().state::<Profiles>().list()? {
        let directory = window_directory(&root, profile.id);
        if profile.id != app.id()
            && directory.join("instance.lock").exists()
            && try_claim(&directory)?.is_none()
        {
            names.push(profile.name);
        }
    }
    Ok(names)
}

#[tauri::command]
pub(crate) fn current_profile(app: ProfileApp) -> Result<Profile, String> {
    let mut profile = app.global().state::<Profiles>().find(app.id())?;
    profile.server = *app
        .state::<Mutex<crate::Server>>()
        .lock()
        .map_err(|_| "区服状态不可用")?;
    Ok(profile)
}

#[tauri::command]
pub(crate) async fn open_profile(app: tauri::AppHandle, id: Uuid) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || open_requested(&app, Some(id)))
        .await
        .map_err(|error| error.to_string())?
}

fn delete_closed_profile(
    profiles: &Profiles,
    root: &Path,
    id: Uuid,
    confirmation: &str,
) -> Result<(), String> {
    profiles.find(id)?;
    let _lease = try_claim(&window_directory(root, id))?.ok_or("请先关闭该账号窗口，再删除配置")?;
    profiles.delete(id, confirmation)
}

#[tauri::command]
pub(crate) async fn delete_profile(
    app: tauri::AppHandle,
    id: Uuid,
    confirmation: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let windows = app.state::<ProfileWindows>();
        let _opening = windows.open_gate.lock().unwrap();
        let root = crate::paths::app_data_dir(&app);
        delete_closed_profile(&app.state::<Profiles>(), &root, id, &confirmation)?;
        let _ = app.emit(PROFILES_CHANGED, ());
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn open_debug_canvas(app: ProfileApp) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let windows = app.global().state::<ProfileWindows>();
        let _opening = windows.open_gate.lock().unwrap();
        if app
            .state::<crate::device_operation::DeviceOperationCoordinator>()
            .is_closing()
            || app.get_webview_window(app.label()).is_none()
        {
            return Err("账号窗口已关闭".to_string());
        }
        let label = debug_window_label(app.label());
        let result = if let Some(window) = app.get_webview_window(&label) {
            window
                .set_size(LogicalSize::new(1280, 900))
                .and_then(|_| focus(&window))
        } else {
            WebviewWindowBuilder::new(
                app.global(),
                label,
                WebviewUrl::App("index.html#debug-canvas".into()),
            )
            .title("调试画面")
            .inner_size(1280.0, 900.0)
            .build()
            .map(|_| ())
        };
        result.map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(crate) fn open_requested(app: &tauri::AppHandle, profile: Option<Uuid>) -> Result<(), String> {
    let windows = app.state::<ProfileWindows>();
    if profile.is_none() {
        if let Some(window) = windows
            .focused(app)
            .and_then(|profile| app.get_webview_window(profile.label()))
        {
            return windows.focus_existing(app, &window);
        }
    }
    windows.open(app, profile)
}

pub(crate) fn report_open_error(
    app: &tauri::AppHandle,
    error: String,
    on_close: impl FnOnce(bool) + Send + 'static,
) {
    eprintln!("[profile] {error}");
    app.dialog()
        .message(error)
        .title("打开 Mash 窗口失败")
        .show(on_close);
}

pub(crate) fn close_account_windows(app: &ProfileApp) {
    let windows = app.global().state::<ProfileWindows>();
    let _opening = windows.open_gate.lock().unwrap();
    if let Some(debug_window) = app.get_webview_window(&debug_window_label(app.label())) {
        let _ = debug_window.destroy();
    }
    if let Some(window) = app.window() {
        let _ = window.destroy();
    }
}

#[derive(Deserialize, Serialize)]
struct OpenRequest {
    profile: Option<Uuid>,
}

pub(crate) struct ApplicationInstance {
    _lease: File,
    request_directory: PathBuf,
}

pub(crate) fn claim_application(
    root: &Path,
    profile: Option<Uuid>,
) -> Result<Option<ApplicationInstance>, String> {
    let directory = root.join(APPLICATION_INSTANCE_DIR);
    let request_directory = directory.join("open-requests");
    match try_claim(&directory)? {
        Some(lease) => Ok(Some(ApplicationInstance {
            _lease: lease,
            request_directory,
        })),
        None => {
            let path = request_directory.join(format!("{}.json", Uuid::new_v4()));
            write_json_atomic(&path, &OpenRequest { profile }, "Mash 窗口请求")?;
            Ok(None)
        }
    }
}

fn handle_open_requests(
    directory: &Path,
    mut open: impl FnMut(Option<Uuid>) -> Result<(), String>,
    mut report_error: impl FnMut(String),
) -> std::io::Result<()> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json")
            || !entry.file_type()?.is_file()
        {
            continue;
        }
        let result = (|| {
            let bytes =
                fs::read(&path).map_err(|error| format!("读取 Mash 窗口请求失败：{error}"))?;
            let request: OpenRequest = serde_json::from_slice(&bytes)
                .map_err(|error| format!("Mash 窗口请求格式无效：{error}"))?;
            open(request.profile)
        })();
        if let Err(error) = fs::remove_file(&path) {
            eprintln!("[profile] 清理 Mash 窗口请求失败：{error}");
        }
        if let Err(error) = result {
            report_error(error);
        }
    }
    Ok(())
}

pub(crate) fn watch_application(
    app: &tauri::AppHandle,
    instance: ApplicationInstance,
    root: PathBuf,
) {
    let directory = instance.request_directory.clone();
    app.manage(instance);
    let app = app.clone();
    let mut resources = super::shared_resources::ResourceChanges::new(root);
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(500));
        loop {
            interval.tick().await;
            resources.refresh(&app);
            let app = app.clone();
            let directory = directory.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) = handle_open_requests(
                    &directory,
                    |profile| open_requested(&app, profile),
                    |error| report_open_error(&app, error, |_| {}),
                ) {
                    eprintln!("[profile] 读取 Mash 窗口请求队列失败：{error}");
                }
            })
            .await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updater_capability_covers_both_account_window_labels() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../../capabilities/desktop.json")).unwrap();
        assert_eq!(
            capability["windows"],
            serde_json::json!(["main", "profile-*"])
        );
        assert_eq!(
            capability["permissions"],
            serde_json::json!(["updater:default"])
        );
    }

    #[test]
    fn a_foreign_window_lease_does_not_prevent_other_profiles_from_opening() {
        let root = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4();
        let first = claim(root.path(), id).unwrap().unwrap();
        assert!(claim(root.path(), id).unwrap().is_none());
        assert!(claim(root.path(), Uuid::new_v4()).unwrap().is_some());
        drop(first);
        assert!(claim(root.path(), id).unwrap().is_some());
    }

    #[test]
    fn profile_cannot_be_deleted_until_its_window_is_closed() {
        let root = tempfile::tempdir().unwrap();
        let profiles = Profiles::load(root.path(), "默认配置", crate::Server::Jp).unwrap();
        let profile = profiles.create("小号".into(), crate::Server::Cn).unwrap();
        let lease = claim(root.path(), profile.id).unwrap().unwrap();

        assert_eq!(
            delete_closed_profile(&profiles, root.path(), profile.id, &profile.name).unwrap_err(),
            "请先关闭该账号窗口，再删除配置",
        );
        assert!(profiles.find(profile.id).is_ok());
        lease.unlock().unwrap();
        profiles.rename(profile.id, "副号".into()).unwrap();
        assert_eq!(
            delete_closed_profile(&profiles, root.path(), profile.id, &profile.name).unwrap_err(),
            "输入的名称与当前账号配置不一致",
        );
        delete_closed_profile(&profiles, root.path(), profile.id, "副号").unwrap();
        assert!(profiles.find(profile.id).is_err());
    }

    #[test]
    fn invalid_explicit_profile_never_opens_the_default_profile() {
        assert_eq!(startup_profile_arg(["--other".into()]).unwrap(), None);
        assert!(startup_profile_arg(["--mash-profile".into(), "invalid".into()]).is_err());
    }

    #[test]
    fn pending_launches_each_reach_the_application_even_if_the_owner_restarts() {
        let root = tempfile::tempdir().unwrap();
        let initial = claim_application(root.path(), None).unwrap().unwrap();
        let [first, second] = [Uuid::new_v4(), Uuid::new_v4()];
        std::thread::scope(|scope| {
            for id in [first, second] {
                let path = root.path();
                scope.spawn(move || assert!(claim_application(path, Some(id)).unwrap().is_none()));
            }
        });
        drop(initial);
        let restarted = claim_application(root.path(), None).unwrap().unwrap();
        let mut opened = Vec::new();
        let mut errors = Vec::new();
        for _ in 0..2 {
            handle_open_requests(
                &restarted.request_directory,
                |id| {
                    opened.push(id.unwrap());
                    if id == Some(first) {
                        return Err("账号窗口占用，请稍后重试".into());
                    }
                    Ok(())
                },
                |error| errors.push(error),
            )
            .unwrap();
        }
        assert_eq!(opened.len(), 2);
        assert!(opened.contains(&first));
        assert!(opened.contains(&second));
        assert_eq!(errors, ["账号窗口占用，请稍后重试"]);
    }
}
