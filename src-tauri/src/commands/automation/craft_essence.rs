//! An independent CE task owns the run. Summon cleanup calls the runner directly.

use super::*;
use crate::automation_control::AutomationControl;
use crate::automation_error::{AutomationError, AutomationResult};
use crate::automation_protocol::ControlPublisher;
use crate::craft_essence_enhancement_runner::{
    lifecycle_transition, server_supported, CraftEssenceCompletion,
    CraftEssenceEnhancementAutomationEvent as Event, CraftEssenceEnhancementMode as Mode,
    CraftEssenceEnhancementRunner, CraftEssenceEnhancementRunnerHandle as Handle,
    CraftEssenceEnhancementRunnerState as State, CraftEssenceEnhancementStatus, LifecycleEvent,
    EVENT_NAME,
};
use crate::device::DeviceTarget;
use crate::device_operation::DeviceOperationLease;

const KIND: AutomationKind = AutomationKind::CraftEssenceEnhancement;
const OPERATION: DeviceOperation = DeviceOperation::Automation(KIND);

fn event(state: &State, mode: Mode, screen: &str, message: &str) -> Event {
    Event {
        state: format!("{state:?}"),
        status: state.status(),
        mode,
        current_screen: screen.into(),
        message: message.into(),
        level: LogLevel::Info,
    }
}

fn emit(app: &crate::ProfileApp, event: Event) {
    let _ = app.emit(EVENT_NAME, event);
}

impl Handle {
    pub(super) fn status(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    fn transition(&self, action: LifecycleEvent) -> State {
        let mut state = self.state.lock().unwrap();
        *state = lifecycle_transition(state.clone(), action);
        state.clone()
    }

    fn stop(&self) {
        if let Some(control) = &self.control {
            control.request_stop();
        }
    }

    fn finish(
        &mut self,
        run: AutomationRun,
        result: AutomationResult<CraftEssenceCompletion>,
        record_startup: impl FnOnce(&str),
    ) -> Event {
        let starting = self.status() == State::Starting;
        let (action, screen, message) = match result {
            Ok(done) => (LifecycleEvent::Finished, done.screen, done.message),
            Err(err) if err.is_cancelled() => (
                LifecycleEvent::StopRequested,
                "",
                "概念礼装强化自动化已停止".to_string(),
            ),
            Err(err) => {
                let message = err.to_string();
                let text = if starting {
                    format!("启动失败: {message}")
                } else {
                    message.clone()
                };
                (LifecycleEvent::Failed { message }, err.screen(), text)
            }
        };
        // The next task can start a new diagnostic buffer once the lease is released.
        if starting {
            record_startup(&message);
        }
        self.control = None;
        drop(run);
        event(&self.transition(action), self.mode, screen, &message)
    }
}

fn start(
    handle: &Mutex<Handle>,
    coordinator: &DeviceOperationCoordinator,
    publisher: &ControlPublisher,
    mode: Option<Mode>,
    server: impl FnOnce() -> Server,
    target: impl FnOnce() -> Result<DeviceTarget, String>,
    spawn: impl FnOnce(AutomationRun, DeviceTarget, Server) -> std::io::Result<()>,
    notify: impl FnOnce(Event),
) -> Result<(), String> {
    let run = AutomationRun::new(coordinator.reserve(OPERATION)?);
    let server = server();
    if !server_supported(server) {
        return Err("当前仅支持国服概念礼装强化自动化".into());
    }
    let device = target()?;
    let mode = mode.unwrap_or_default();
    let mut handle = handle.lock().unwrap();
    *handle = Handle::starting(mode, publisher.bind(KIND, run.control()));
    if let Err(error) = spawn(run, device, server) {
        let message = format!("无法启动概念礼装强化任务：{error}");
        handle.control = None;
        let state = handle.transition(LifecycleEvent::Failed {
            message: message.clone(),
        });
        notify(event(&state, mode, "", &format!("启动失败: {message}")));
        return Err(message);
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn start_craft_essence_enhancement_automation(
    app: crate::ProfileApp,
    handle_state: crate::ProfileState<Mutex<Handle>>,
    coordinator: crate::ProfileState<DeviceOperationCoordinator>,
    debug_state: crate::ProfileState<debug::DebugSidecar>,
    mode: Option<Mode>,
) -> Result<(), String> {
    start(
        &handle_state,
        &coordinator,
        app.automation_controls(),
        mode,
        || *app.state::<Mutex<Server>>().lock().unwrap(),
        || DeviceTarget::current(&app),
        |run, device, server| {
            let app = app.clone();
            std::thread::Builder::new()
                .name("ce-enhancement".into())
                .spawn(move || worker(app, debug_state, run, device, server))?;
            Ok(())
        },
        |event| emit(&app, event),
    )
}

fn worker(
    app: crate::ProfileApp,
    debug: crate::ProfileState<debug::DebugSidecar>,
    run: AutomationRun,
    device: DeviceTarget,
    server: Server,
) {
    let handle = app.command_state::<Mutex<Handle>>();
    execute(
        &handle,
        run,
        |lease, cancelled, feedback| {
            prepare_automation_session(
                &app,
                server,
                device,
                lease,
                &debug,
                cancelled,
                feedback,
                |_| Ok(()),
            )
        },
        |mut session, control, mode| {
            startup::with_sidecar(session.sidecar, &debug, |sidecar| {
                CraftEssenceEnhancementRunner::new(
                    session.touch.as_mut(),
                    sidecar,
                    control,
                    session.input_size,
                    mode,
                    &|screen, message| emit(&app, event(&State::Running, mode, screen, message)),
                )
                .run()
            })
        },
        |message| crate::recognition_diagnostics::logs::record(&app, "", message),
        |event| emit(&app, event),
    );
}

fn execute<T>(
    handle: &Mutex<Handle>,
    run: AutomationRun,
    prepare: impl FnOnce(&DeviceOperationLease, &dyn Fn() -> bool, StartupFeedback<'_>) -> Option<T>,
    enhance: impl FnOnce(T, AutomationControl, Mode) -> AutomationResult<CraftEssenceCompletion>,
    record_startup: impl Fn(&str),
    notify: impl Fn(Event),
) {
    let mode = handle.lock().unwrap().mode;
    let result = (|| {
        let session = startup::prepare_for_run(&run, "ce-enhancement", prepare, |message| {
            record_startup(message);
            notify(event(&State::Starting, mode, "", message));
        })?;
        let control = run.control();
        {
            let current = handle.lock().unwrap();
            if control.is_cancelled() {
                return Err(AutomationError::Cancelled);
            }
            let state = current.transition(LifecycleEvent::WorkerStarted);
            control.notify_change();
            notify(event(&state, mode, "", mode.start_message()));
        }
        enhance(session, control, mode)
    })();

    // Serialize the terminal event and installation of the next task.
    let mut handle = handle.lock().unwrap();
    notify(handle.finish(run, result, record_startup));
}

#[tauri::command]
pub(crate) fn stop_craft_essence_enhancement_automation(
    handle_state: crate::ProfileState<Mutex<Handle>>,
) -> Result<(), String> {
    handle_state.lock().unwrap().stop();
    Ok(())
}

#[tauri::command]
pub(crate) fn get_craft_essence_enhancement_automation_status(
    handle_state: crate::ProfileState<Mutex<Handle>>,
) -> CraftEssenceEnhancementStatus {
    handle_state.lock().unwrap().snapshot()
}

#[cfg(test)]
mod tests;
