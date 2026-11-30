use super::shared_resources::SharedResourceWork;
use crate::commands::{automation, debug, packet_capture};
use crate::device_operation::DeviceOperationCoordinator;
use crate::packet_capture::ResponseStore;
use std::time::Duration;
use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

pub(crate) fn request(app: &tauri::AppHandle) -> bool {
    let Some(coordinator) = app.try_state::<DeviceOperationCoordinator>() else {
        return false;
    };
    if coordinator.begin_close() {
        app.state::<SharedResourceWork>().set_closing(true);
        let _ = crate::commands::assets::cancel_resource_downloads(app.state());
        let coordinator = coordinator.inner().clone();
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let responses = app.state::<ResponseStore>().inner().clone();
            // A start command may still be publishing its runner handle when
            // close is requested. Signal it again until its lease is released.
            loop {
                automation::stop_all_for_profile(&app);
                if coordinator.capture_needs_stop()
                    || (coordinator.is_drained() && responses.interrupted_stop_target().is_some())
                {
                    if let Err(error) = packet_capture::stop_packet_capture(app.clone()).await {
                        let message = format!("未能确认当前账号的抓包已停止。{error}");
                        let dialog = app.dialog().message(message).title("抓包停止失败").buttons(
                            MessageDialogButtons::OkCancelCustom(
                                "仍然关闭".into(),
                                "返回重试".into(),
                            ),
                        );
                        let close =
                            tauri::async_runtime::spawn_blocking(move || dialog.blocking_show())
                                .await
                                .unwrap_or(false);
                        if !close {
                            coordinator.abort_close();
                            app.state::<SharedResourceWork>().set_closing(false);
                            return;
                        }
                        break;
                    }
                }
                if coordinator.is_drained() && !app.state::<SharedResourceWork>().is_busy() {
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
            app.exit(0);
        });
    }
    true
}
