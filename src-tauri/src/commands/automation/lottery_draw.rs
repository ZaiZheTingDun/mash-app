use crate::device::{ConnectionPurpose, DeviceTarget};
use crate::device_operation::{
    AutomationKind, DeviceOperation, DeviceOperationCoordinator, DeviceOperationLease,
    OperationCancellation,
};
use crate::{ProfileApp, ProfileState};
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

#[tauri::command]
pub(crate) async fn capture_lottery_draw_screen(app: ProfileApp) -> Result<String, String> {
    let connection = crate::device::manager::acquire(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _work = app
            .state::<crate::profiles::shared_resources::ProfileWork>()
            .reserve_io()?;
        let device = connection
            .target(&app)?
            .connect(&app, ConnectionPurpose::Preview)?;
        let png = device.screenshot_png(&app)?;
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
    let point = get_lottery_draw_position(app.clone()).unwrap_or_else(|error| {
        eprintln!("[lottery-draw] {error}");
        None
    });
    let mut current = handle.lock().unwrap();
    let lease = coordinator.reserve(OPERATION)?;
    let target = DeviceTarget::current(&app)?;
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
                    let device = target.connect(&worker_app, ConnectionPurpose::Automation)?;
                    device.reserve(cancellation)?;
                    let mut input = device.tap_session(&worker_app)?;
                    Ok(move |cancellation: &OperationCancellation| {
                        let _stream = input._stream;
                        let size = input.size;
                        let touch = &mut input.touch;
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
