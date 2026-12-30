use super::{availability, startup::Prepared};
use crate::automation_control::{run::AutomationRun, AutomationControl};
use crate::automation_protocol::{ControlPublisher, RegisteredControl};
use crate::device::{ConnectionPurpose, DeviceTarget};
use crate::device_operation::{AutomationKind, DeviceOperation, DeviceOperationCoordinator};
use crate::{ProfileApp, ProfileState};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::sync::Mutex;

mod position;
mod runner;

pub(crate) use position::*;

const STATUS_EVENT: &str = "lottery-draw-status";
const KIND: AutomationKind = AutomationKind::LotteryDraw;
const OPERATION: DeviceOperation = DeviceOperation::Automation(KIND);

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
    pub(super) status: LotteryDrawStatus,
    pub(super) control: Option<RegisteredControl>,
}

impl LotteryDrawHandle {
    fn update(&mut self, status: LotteryDrawStatus, notify: &impl Fn(LotteryDrawStatus)) {
        self.status = status;
        notify(self.status.clone());
    }

    fn start(
        &mut self,
        coordinator: &DeviceOperationCoordinator,
        publisher: &ControlPublisher,
        target: impl FnOnce() -> Result<DeviceTarget, String>,
        notify: impl Fn(LotteryDrawStatus),
        spawn: impl FnOnce(AutomationRun, DeviceTarget) -> std::io::Result<()>,
    ) -> Result<(), String> {
        let run = AutomationRun::new(coordinator.reserve(OPERATION)?);
        let target = target()?;
        self.control = Some(publisher.bind(KIND, run.control()));
        self.update(LotteryDrawStatus::Starting, &notify);

        if let Err(error) = spawn(run, target) {
            let message = format!("无法启动奖池抽取任务：{error}");
            self.control = None;
            self.update(
                LotteryDrawStatus::Error {
                    message: message.clone(),
                },
                &notify,
            );
            return Err(message);
        }
        Ok(())
    }

    fn stop(&mut self, notify: &impl Fn(LotteryDrawStatus)) {
        if matches!(
            self.status,
            LotteryDrawStatus::Starting | LotteryDrawStatus::Running
        ) {
            if let Some(control) = &self.control {
                control.request_stop();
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
    handle.lock().unwrap().start(
        &coordinator,
        app.automation_controls(),
        || DeviceTarget::current(&app),
        |status| emit_status(&app, status),
        |run, target| spawn_worker(app.clone(), target, point, run),
    )
}

fn spawn_worker(
    app: ProfileApp,
    target: DeviceTarget,
    point: Option<LotteryDrawPosition>,
    run: AutomationRun,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("lottery-draw".into())
        .spawn(move || {
            let handle = app.command_state::<Mutex<LotteryDrawHandle>>();
            execute(
                &handle,
                run,
                |status| emit_status(&app, status),
                |run| {
                    let device = target.connect(&app, ConnectionPurpose::Automation)?;
                    let operation = run.lease().cancellation();
                    device.reserve(&operation)?;
                    operation.check()?;
                    let binding =
                        availability::bind(device.automation_availability(), &run.control());
                    operation.check()?;
                    Ok(Prepared::new(device.tap_session(&app)?, binding))
                },
                |mut session, control| {
                    runner::run(session.touch.as_mut(), session.size, point, control)
                },
            );
        })?;
    Ok(())
}

fn execute<T>(
    handle: &Mutex<LotteryDrawHandle>,
    run: AutomationRun,
    notify: impl Fn(LotteryDrawStatus),
    prepare: impl FnOnce(&AutomationRun) -> Result<Prepared<T>, String>,
    draw: impl FnOnce(T, &AutomationControl) -> Result<(), String>,
) {
    let control = run.control();
    let result = (|| {
        if control.is_cancelled() {
            return Ok(());
        }
        let prepared = prepare(&run)?;
        {
            let mut handle = handle.lock().unwrap();
            if control.is_cancelled() {
                return Ok(());
            }
            handle.update(LotteryDrawStatus::Running, &notify);
            control.notify_change();
        }
        draw(prepared.session, &control)
    })();

    let mut handle = handle.lock().unwrap();
    let status = match result {
        Err(message) if !control.is_cancelled() => LotteryDrawStatus::Error { message },
        _ => LotteryDrawStatus::Stopped,
    };
    // Release the device before publishing the terminal event, still serialized with start.
    handle.control = None;
    drop(run);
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
pub(super) mod tests;
