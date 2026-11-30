//! Each Mash window process owns the runtime and data of one profile. The
//! operating-system lock prevents another process from opening the same data.

use super::{Profile, Profiles};
use crate::storage::{open_lock_file, write_bytes_atomic};
use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{Emitter, Manager};
use uuid::Uuid;

pub(crate) struct OpenProfileWindow {
    _lease: File,
    directory: PathBuf,
}

fn window_directory(root: &Path, id: Uuid) -> PathBuf {
    root.join("profiles").join(id.to_string()).join("window")
}

fn try_claim(directory: &Path) -> Result<Option<OpenProfileWindow>, String> {
    let file = open_lock_file(&directory.join("instance.lock"))
        .map_err(|error| format!("打开账号窗口锁失败：{error}"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(OpenProfileWindow {
            _lease: file,
            directory: directory.into(),
        })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(format!("锁定账号窗口失败：{error}")),
    }
}

fn request_focus(directory: &Path) -> Result<(), String> {
    let request = Uuid::new_v4().to_string();
    write_bytes_atomic(
        &directory.join("focus"),
        request.as_bytes(),
        "账号窗口激活请求",
    )
}

pub(crate) fn claim(root: &Path, id: Uuid) -> Result<Option<OpenProfileWindow>, String> {
    let _update = super::shared_resources::reserve_window_start(root)?;
    let directory = window_directory(root, id);
    let window = try_claim(&directory)?;
    if window.is_none() {
        request_focus(&directory)?;
    }
    Ok(window)
}

pub(crate) fn other_open_profiles(app: &tauri::AppHandle) -> Result<Vec<String>, String> {
    let root = crate::paths::app_data_dir(app);
    let current = app.state::<Profile>().id;
    let mut open_profiles = Vec::new();
    for profile in app.state::<Profiles>().list()? {
        let directory = window_directory(&root, profile.id);
        if profile.id != current
            && directory.join("instance.lock").exists()
            && try_claim(&directory)?.is_none()
        {
            open_profiles.push(profile.name);
        }
    }
    Ok(open_profiles)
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

fn focus(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    window.show()?;
    if window.is_minimized()? {
        window.unminimize()?;
    }
    window.set_focus()
}

fn set_title(window: &tauri::WebviewWindow, profile: &Profile) -> tauri::Result<()> {
    let region = match profile.server {
        crate::Server::Cn => "国服",
        crate::Server::Jp => "日服",
    };
    window.set_title(&format!("Mash · {} · {region}", profile.name))
}

pub(crate) fn show(app: &tauri::AppHandle, lease: OpenProfileWindow) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("找不到主窗口")?;
    let mut profile = current_profile(app.clone())?;
    set_title(&window, &profile).map_err(|error| error.to_string())?;
    window.show().map_err(|error| error.to_string())?;
    let directory = lease.directory.clone();
    let mut shared_resources =
        super::shared_resources::ResourceChanges::new(crate::paths::app_data_dir(app));
    app.manage(lease);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let focus_path = directory.join("focus");
        let mut handled = None;
        let mut interval = tokio::time::interval(Duration::from_millis(500));
        loop {
            interval.tick().await;
            let Some(window) = app.get_webview_window("main") else {
                return;
            };
            shared_resources.refresh(&app);
            if let Ok(request) = fs::read(&focus_path) {
                if handled.as_ref() != Some(&request) && focus(&window).is_ok() {
                    handled = Some(request);
                }
            }
            if let Ok(next) = current_profile(app.clone()) {
                if next != profile && set_title(&window, &next).is_ok() {
                    let _ = window.emit("profile-changed", &next);
                    profile = next;
                }
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub(crate) fn current_profile(app: tauri::AppHandle) -> Result<Profile, String> {
    let mut profile = app.state::<Profiles>().find(app.state::<Profile>().id)?;
    profile.server = *app
        .state::<std::sync::Mutex<crate::Server>>()
        .lock()
        .map_err(|_| "区服状态不可用")?;
    Ok(profile)
}

#[tauri::command]
pub(crate) async fn open_profile(app: tauri::AppHandle, id: Uuid) -> Result<(), String> {
    app.state::<Profiles>().find(id)?;
    if id == app.state::<Profile>().id {
        return focus(&app.get_webview_window("main").ok_or("找不到主窗口")?)
            .map_err(|error| error.to_string());
    }
    let directory = window_directory(&crate::paths::app_data_dir(&app), id);
    if try_claim(&directory)?.is_none() {
        return request_focus(&directory);
    }
    let _update = super::shared_resources::reserve_window_start(&crate::paths::app_data_dir(&app))?;
    let mut child = crate::platform::launch_profile_window(id)
        .map_err(|error| format!("打开账号窗口失败：{error}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = child.wait() {
            eprintln!("[profile] Failed to wait for window process: {error}");
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_window_gets_a_focus_request_while_other_profiles_can_open() {
        let root = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4();
        let first = claim(root.path(), id).unwrap().unwrap();
        assert!(claim(root.path(), id).unwrap().is_none());
        assert!(first.directory.join("focus").is_file());
        assert!(claim(root.path(), Uuid::new_v4()).unwrap().is_some());
        drop(first);
        assert!(claim(root.path(), id).unwrap().is_some());
    }

    #[test]
    fn invalid_explicit_profile_never_opens_the_default_profile() {
        assert_eq!(startup_profile_arg(["--other".into()]).unwrap(), None);
        assert!(startup_profile_arg(["--mash-profile".into(), "invalid".into()]).is_err());
    }
}
