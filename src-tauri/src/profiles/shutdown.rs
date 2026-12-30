use super::shared_resources::{PendingRestart, ProfileWork};
use super::windows::{ProfileWindows, QuitAction};
use crate::commands::{automation, debug, packet_capture, settings::AdbDeviceSettings};
use crate::device_operation::DeviceOperationCoordinator;
use crate::packet_capture::{ResponseStore, StopIntent};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

pub(crate) fn request_quit(app: &tauri::AppHandle) {
    request_shutdown(app, QuitAction::Exit);
}

#[tauri::command]
pub(crate) fn restart_after_update(
    app: crate::ProfileApp,
    pending: tauri::State<'_, PendingRestart>,
) -> Result<(), String> {
    if pending.version().is_none() {
        return Err("没有等待重启的更新".into());
    }
    request_shutdown(app.global(), QuitAction::Restart);
    Ok(())
}

fn request_shutdown(app: &tauri::AppHandle, action: QuitAction) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let windows = app.state::<ProfileWindows>();
        let profiles = windows.begin_quit(&app, action);
        if profiles.is_empty() {
            finish_shutdown(&app, &windows);
        } else {
            for profile in profiles {
                request(profile);
            }
        }
    });
}

fn finish_shutdown(app: &tauri::AppHandle, windows: &ProfileWindows) {
    match windows.drained_quit_action() {
        Some(QuitAction::Restart) => crate::platform::restart_after_update(app),
        Some(QuitAction::Exit) => app.exit(0),
        None => {}
    }
}

pub(crate) fn handle_event(app: &tauri::AppHandle, event: &RunEvent) {
    let Some(windows) = app.try_state::<super::windows::ProfileWindows>() else {
        return;
    };
    match event {
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::Focused(true),
            ..
        } => windows.record_focus(label),
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::CloseRequested { api, .. },
            ..
        } if super::windows::is_account_window(label) => {
            if let Some(profile) = windows.find(app, label) {
                api.prevent_close();
                request(profile);
            }
        }
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::Destroyed,
            ..
        } => {
            windows.remove(label);
            if super::windows::is_account_window(label) {
                finish_shutdown(app, &windows);
            }
        }
        RunEvent::ExitRequested {
            code: None, api, ..
        } => {
            let profiles = windows.all(app);
            if !profiles.is_empty() {
                api.prevent_exit();
                for profile in profiles {
                    request(profile);
                }
            }
        }
        _ => {}
    }
}

fn request(app: crate::ProfileApp) {
    let coordinator = app.state::<DeviceOperationCoordinator>();
    if app.runtime().begin_close() {
        app.state::<Mutex<AdbDeviceSettings>>()
            .lock()
            .unwrap()
            .set_selection_closing(true);
        app.state::<ProfileWork>().set_closing(true);
        let _ = crate::commands::assets::cancel_resource_downloads(app.command_state());
        let coordinator = coordinator.inner().clone();
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let responses = app.state::<ResponseStore>().inner().clone();
            let mut abandon_capture = false;
            // A start command may still be publishing its runner handle when
            // close is requested. Signal it again until its lease is released.
            loop {
                automation::stop_all_for_profile(&app);
                if !abandon_capture
                    && (coordinator.capture_needs_stop()
                        || (coordinator.is_drained()
                            && responses.interrupted_stop_target().is_some()))
                {
                    if let Err(error) =
                        packet_capture::stop_capture(app.clone(), StopIntent::Shutdown).await
                    {
                        let message = format!("未能确认当前账号的抓包已停止。{error}");
                        let dialog = app.dialog().message(message).title("抓包停止失败").buttons(
                            MessageDialogButtons::OkCancelCustom(
                                "仍然关闭".into(),
                                "返回重试".into(),
                            ),
                        );
                        let dialog =
                            crate::platform::with_message_dialog_parent(dialog, app.window());
                        let close =
                            tauri::async_runtime::spawn_blocking(move || dialog.blocking_show())
                                .await
                                .unwrap_or(false);
                        if !close {
                            app.state::<Mutex<AdbDeviceSettings>>()
                                .lock()
                                .unwrap()
                                .set_selection_closing(false);
                            coordinator.abort_close();
                            app.state::<ProfileWork>().set_closing(false);
                            app.global()
                                .state::<super::windows::ProfileWindows>()
                                .cancel_quit();
                            return;
                        }
                        // Invalidate the old watcher without claiming Reqable stopped.
                        // An in-flight poll still owns its lease until its work ends.
                        responses.reset();
                        abandon_capture = true;
                    }
                }
                if coordinator.is_drained()
                    && !responses.has_watch_polls()
                    && !app.state::<ProfileWork>().is_busy()
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            let debug = app.state::<debug::DebugSidecar>().0.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                let sidecar = debug.lock().unwrap().take();
                drop(sidecar);
            })
            .await;
            let _ = crate::mcp::stop_mcp_server(app.command_state()).await;
            let _ = tauri::async_runtime::spawn_blocking(move || {
                super::windows::close_account_windows(&app);
            })
            .await;
        });
    }
}
