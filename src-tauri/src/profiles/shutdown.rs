use crate::commands::{automation, debug};
use crate::device_operation::DeviceOperationCoordinator;
use std::time::Duration;
use tauri::Manager;

pub(crate) fn request(app: &tauri::AppHandle) -> bool {
    let Some(coordinator) = app.try_state::<DeviceOperationCoordinator>() else {
        return false;
    };
    if coordinator.begin_close() {
        let coordinator = coordinator.inner().clone();
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            // A start command may still be publishing its runner handle when
            // close is requested. Signal it again until its lease is released.
            loop {
                automation::stop_all_for_profile(&app);
                if coordinator.is_drained() {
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
