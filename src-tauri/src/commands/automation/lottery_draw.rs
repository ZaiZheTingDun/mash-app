use crate::adb::Adb;
use crate::device_operation::{
    AutomationKind, DeviceOperation, DeviceOperationCoordinator, DeviceOperationLease,
    OperationCancellation,
};
use crate::{AdbDeviceSettings, ProfileApp, ProfileState};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::sync::Mutex;

mod position;
mod runner;

pub(crate) use position::*;

const STATUS_EVENT: &str = "lottery-draw-status";
const OPERATION: DeviceOperation = DeviceOperation::Automation(AutomationKind::LotteryDraw);

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub(crate) enum LotteryDrawStatus {
    #[default]
    Idle,
    Starting,
    Running,
    Stopping,
    Stopped,
    Error {
        message: String,
    },
}

#[derive(Default)]
pub(crate) struct LotteryDrawHandle {
    status: LotteryDrawStatus,
    cancellation: Option<OperationCancellation>,
}

impl LotteryDrawHandle {
    fn update(&mut self, status: LotteryDrawStatus, notify: &impl Fn(LotteryDrawStatus)) {
        self.status = status;
        notify(self.status.clone());
    }

    fn stop(&mut self, notify: &impl Fn(LotteryDrawStatus)) {
        if matches!(
            self.status,
            LotteryDrawStatus::Starting | LotteryDrawStatus::Running
        ) {
            if let Some(cancellation) = &self.cancellation {
                cancellation.cancel();
                self.update(LotteryDrawStatus::Stopping, notify);
            }
        }
    }
}

fn selected_device_serial(app: &ProfileApp) -> Option<String> {
    app.state::<Mutex<AdbDeviceSettings>>()
        .lock()
        .unwrap()
        .selected_adb_serial
        .clone()
}

#[tauri::command]
pub(crate) async fn capture_lottery_draw_screen(app: ProfileApp) -> Result<String, String> {
    let selected_serial = selected_device_serial(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let mut adb = Adb::new(&app, selected_serial);
        adb.connect_for_automation_preview()?;
        let png = adb.screenshot_png()?;
        Ok(format!("data:image/png;base64,{}", STANDARD.encode(png)))
    })
    .await
    .map_err(|error| format!("读取奖池画面失败：{error}"))?
}

#[tauri::command]
pub(crate) fn start_lottery_draw(
    app: ProfileApp,
    handle: ProfileState<Mutex<LotteryDrawHandle>>,
    coordinator: ProfileState<DeviceOperationCoordinator>,
) -> Result<(), String> {
    let selected_serial = selected_device_serial(&app);
    let point = get_lottery_draw_position(app.clone()).unwrap_or_else(|error| {
        eprintln!("[lottery-draw] {error}");
        None
    });
    let mut current = handle.lock().unwrap();
    let lease = coordinator.reserve(OPERATION)?;
    current.cancellation = Some(lease.cancellation());
    current.update(LotteryDrawStatus::Starting, &|status| {
        emit_status(&app, status)
    });

    let worker_handle = app.command_state::<Mutex<LotteryDrawHandle>>();
    let worker_app = app.clone();
    let worker = std::thread::Builder::new()
        .name("lottery-draw".into())
        .spawn(move || {
            execute(
                &worker_handle,
                lease,
                |status| emit_status(&worker_app, status),
                |cancellation| {
                    let mut adb = Adb::new(&worker_app, selected_serial);
                    adb.connect_for_automation()?;
                    cancellation.bind_device(adb.serial().ok_or("ADB 尚未连接")?)?;
                    let size = adb
                        .screen_size()
                        .filter(|&(w, h)| w > 0 && h > 0)
                        .map(runner::landscape_size)
                        .ok_or("无法读取设备触控尺寸，请检查设备连接后重新开始")?;
                    let mut touch = crate::touch::build_adb_input(&adb, size);
                    Ok(move |cancellation: &OperationCancellation| {
                        runner::run(touch.as_mut(), size, point, cancellation)
                    })
                },
            );
        });
    if let Err(error) = worker {
        let message = format!("无法启动奖池抽取任务：{error}");
        current.cancellation = None;
        current.update(
            LotteryDrawStatus::Error {
                message: message.clone(),
            },
            &|status| {
                emit_status(&app, status);
            },
        );
        return Err(message);
    }
    Ok(())
}

fn execute<R>(
    handle: &Mutex<LotteryDrawHandle>,
    lease: DeviceOperationLease,
    notify: impl Fn(LotteryDrawStatus),
    prepare: impl FnOnce(&OperationCancellation) -> Result<R, String>,
) where
    R: FnOnce(&OperationCancellation) -> Result<(), String>,
{
    let cancellation = lease.cancellation();
    let result = (|| {
        cancellation.check()?;
        let run = prepare(&cancellation)?;
        {
            let mut handle = handle.lock().unwrap();
            cancellation.check()?;
            handle.update(LotteryDrawStatus::Running, &notify);
        }
        run(&cancellation)
    })();

    let mut handle = handle.lock().unwrap();
    let status = match result {
        Err(message) if !cancellation.is_cancelled() => LotteryDrawStatus::Error { message },
        _ => LotteryDrawStatus::Stopped,
    };
    handle.cancellation = None;
    drop(cancellation);
    drop(lease);
    handle.update(status, &notify);
}

fn emit_status(app: &ProfileApp, status: LotteryDrawStatus) {
    let _ = app.emit(STATUS_EVENT, status);
}

#[tauri::command]
pub(crate) fn stop_lottery_draw(
    app: ProfileApp,
    handle: ProfileState<Mutex<LotteryDrawHandle>>,
) -> Result<(), String> {
    handle
        .lock()
        .unwrap()
        .stop(&|status| emit_status(&app, status));
    Ok(())
}

#[tauri::command]
pub(crate) fn get_lottery_draw_status(
    handle: ProfileState<Mutex<LotteryDrawHandle>>,
) -> Result<LotteryDrawStatus, String> {
    Ok(handle.lock().unwrap().status.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn start(
        coordinator: &DeviceOperationCoordinator,
    ) -> (Mutex<LotteryDrawHandle>, DeviceOperationLease) {
        let lease = coordinator.reserve(OPERATION).unwrap();
        let handle = LotteryDrawHandle {
            status: LotteryDrawStatus::Starting,
            cancellation: Some(lease.cancellation()),
        };
        (Mutex::new(handle), lease)
    }

    #[test]
    fn stopping_during_startup_does_not_run_the_click_loop() {
        let coordinator = DeviceOperationCoordinator::default();
        let (handle, lease) = start(&coordinator);
        let statuses = RefCell::new(Vec::new());
        let notify = |status| statuses.borrow_mut().push(status);
        execute(&handle, lease, notify, |_| {
            handle.lock().unwrap().stop(&notify);
            Ok(|_: &OperationCancellation| panic!("cancelled startup sent a click"))
        });
        assert_eq!(
            *statuses.borrow(),
            [LotteryDrawStatus::Stopping, LotteryDrawStatus::Stopped]
        );
        assert!(coordinator.reserve(OPERATION).is_ok());
    }

    #[test]
    fn stop_preserves_device_ownership_until_an_in_flight_click_returns() {
        let root = tempfile::tempdir().unwrap();
        let coordinator =
            DeviceOperationCoordinator::for_profile(root.path(), uuid::Uuid::new_v4());
        let other_profile =
            DeviceOperationCoordinator::for_profile(root.path(), uuid::Uuid::new_v4());
        let (handle, lease) = start(&coordinator);
        let statuses = RefCell::new(Vec::new());
        let notify = |status| statuses.borrow_mut().push(status);
        execute(&handle, lease, notify, |cancellation| {
            cancellation.bind_device("device")?;
            Ok(|cancellation: &OperationCancellation| {
                handle.lock().unwrap().stop(&notify);
                assert!(cancellation.is_cancelled());
                assert!(other_profile
                    .reserve(OPERATION)?
                    .bind_device("device")
                    .is_err());
                Ok(())
            })
        });
        assert_eq!(
            *statuses.borrow(),
            [
                LotteryDrawStatus::Running,
                LotteryDrawStatus::Stopping,
                LotteryDrawStatus::Stopped,
            ]
        );
        assert!(other_profile
            .reserve(OPERATION)
            .unwrap()
            .bind_device("device")
            .is_ok());
    }

    #[test]
    fn a_device_error_releases_ownership_before_reporting_failure() {
        let coordinator = DeviceOperationCoordinator::default();
        let (handle, lease) = start(&coordinator);
        let notify = |status| {
            if matches!(status, LotteryDrawStatus::Error { .. }) {
                assert!(coordinator.reserve(OPERATION).is_ok());
            }
        };
        execute(&handle, lease, notify, |_| {
            Ok(|_: &OperationCancellation| Err("device offline".into()))
        });
        assert_eq!(
            handle.lock().unwrap().status,
            LotteryDrawStatus::Error {
                message: "device offline".into()
            }
        );
    }
}
