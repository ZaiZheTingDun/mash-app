//! Servant enhancement automation commands and startup lifecycle handling.

use super::*;
use crate::automation_control::AutomationControl;
use crate::automation_protocol::ControlPublisher;
use crate::device::DeviceTarget;
use crate::device_operation::DeviceOperationLease;
use crate::enhancement_runner::{EnhancementOutcome, EnhancementTarget};
use std::cell::Cell;

const KIND: AutomationKind = AutomationKind::ServantEnhancement;
const OPERATION: DeviceOperation = DeviceOperation::Automation(KIND);

fn event(
    state: &EnhancementRunnerState,
    screen: &str,
    message: &str,
) -> EnhancementAutomationEvent {
    EnhancementAutomationEvent {
        state: format!("{state:?}"),
        status: state.status(),
        current_screen: screen.into(),
        message: message.into(),
        level: LogLevel::Info,
    }
}

fn emit(app: &crate::ProfileApp, event: EnhancementAutomationEvent) {
    let _ = app.emit("enhancement-automation-status", event);
}

impl EnhancementRunnerHandle {
    pub(super) fn status(&self) -> EnhancementRunnerState {
        self.state.lock().unwrap().clone()
    }

    fn stop(&self) {
        if let Some(control) = &self.control {
            control.request_stop();
        }
    }

    fn transition(&self, action: EnhancementLifecycleEvent) -> EnhancementRunnerState {
        let mut state = self.state.lock().unwrap();
        *state = enhancement_lifecycle_transition(state.clone(), action).next;
        state.clone()
    }

    fn finish(
        &mut self,
        run: AutomationRun,
        outcome: EnhancementOutcome,
        record_startup: impl FnOnce(&str),
    ) -> EnhancementAutomationEvent {
        let starting = self.status() == EnhancementRunnerState::Starting;
        let (action, screen, message) = match outcome {
            EnhancementOutcome::Stopped => (
                EnhancementLifecycleEvent::StopRequested,
                "",
                "强化自动化已停止".to_owned(),
            ),
            EnhancementOutcome::Finished { message } => (
                EnhancementLifecycleEvent::Finished,
                "ServantEnhance",
                message,
            ),
            EnhancementOutcome::Failed { screen, message } => {
                let text = if starting {
                    format!("启动失败: {message}")
                } else {
                    message.clone()
                };
                (EnhancementLifecycleEvent::Failed { message }, screen, text)
            }
        };
        // A different mode can start a new diagnostic buffer as soon as the lease ends.
        if starting {
            record_startup(&message);
        }
        self.control = None;
        drop(run);
        event(&self.transition(action), screen, &message)
    }
}

fn start(
    handle: &Mutex<EnhancementRunnerHandle>,
    coordinator: &DeviceOperationCoordinator,
    publisher: &ControlPublisher,
    config: EnhancementConfig,
    device: impl FnOnce() -> Result<(DeviceTarget, Server), String>,
    load: impl FnOnce(&str) -> Result<EnhancementTarget, String>,
    spawn: impl FnOnce(AutomationRun, DeviceTarget, Server, EnhancementTarget) -> std::io::Result<()>,
    notify: impl FnOnce(EnhancementAutomationEvent),
) -> Result<(), String> {
    let run = AutomationRun::new(coordinator.reserve(OPERATION)?);
    let (device, server) = device()?;
    if !enhancement_server_supported(server) {
        return Err("当前仅支持日服强化自动化".into());
    }
    let target = load(&config.target_servant_variant_key)?;
    if target.id != config.target_servant_id {
        return Err("目标从者 id 与 variantKey 不匹配".into());
    }

    let mut handle = handle.lock().unwrap();
    handle.state = Arc::new(Mutex::new(EnhancementRunnerState::Starting));
    handle.control = Some(publisher.bind(KIND, run.control()));
    if let Err(error) = spawn(run, device, server, target) {
        let message = format!("无法启动从者强化任务：{error}");
        handle.control = None;
        // No worker ran, so no diagnostic buffer belongs to this attempt.
        let state = handle.transition(EnhancementLifecycleEvent::Failed {
            message: message.clone(),
        });
        notify(event(&state, "", &format!("启动失败: {message}")));
        return Err(message);
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn start_enhancement_automation(
    app: crate::ProfileApp,
    config: EnhancementConfig,
    handle_state: crate::ProfileState<Mutex<EnhancementRunnerHandle>>,
    coordinator: crate::ProfileState<DeviceOperationCoordinator>,
    debug_state: crate::ProfileState<debug::DebugSidecar>,
) -> Result<(), String> {
    start(
        &handle_state,
        &coordinator,
        app.automation_controls(),
        config,
        || {
            Ok((
                DeviceTarget::current(&app)?,
                *app.state::<Mutex<Server>>().lock().unwrap(),
            ))
        },
        |variant| load_enhancement_target(&app, variant),
        |run, device, server, target| {
            let app = app.clone();
            std::thread::Builder::new()
                .name("servant-enhancement".into())
                .spawn(move || worker(app, debug_state, run, device, server, target))?;
            Ok(())
        },
        |event| emit(&app, event),
    )
}

fn worker(
    app: crate::ProfileApp,
    debug_state: crate::ProfileState<debug::DebugSidecar>,
    run: AutomationRun,
    device: DeviceTarget,
    server: Server,
    target: EnhancementTarget,
) {
    let handle = app.command_state::<Mutex<EnhancementRunnerHandle>>();
    execute(
        &handle,
        run,
        target,
        |lease, cancelled, feedback| {
            prepare_automation_session(
                &app,
                server,
                device,
                lease,
                &debug_state,
                cancelled,
                feedback,
                |_| Ok(()),
            )
        },
        |session, control, target| {
            let app = app.clone();
            EnhancementRunner::new(
                session.touch,
                session.sidecar,
                control,
                session.input_size,
                target,
                Some(debug_state.0.clone()),
                move |screen, message| {
                    emit(
                        &app,
                        event(&EnhancementRunnerState::Running, screen, message),
                    )
                },
            )
            .run()
        },
        |message| crate::recognition_diagnostics::logs::record(&app, "", message),
        |event| emit(&app, event),
    );
}

fn execute<T>(
    handle: &Mutex<EnhancementRunnerHandle>,
    run: AutomationRun,
    target: EnhancementTarget,
    prepare: impl FnOnce(&DeviceOperationLease, &dyn Fn() -> bool, StartupFeedback<'_>) -> Option<T>,
    enhance: impl FnOnce(T, AutomationControl, EnhancementTarget) -> EnhancementOutcome,
    record_startup: impl Fn(&str),
    notify: impl Fn(EnhancementAutomationEvent),
) {
    let control = run.control();
    // Shared startup decides cancellation versus failure. Delay only the terminal event.
    let outcome = (|| {
        let failure = Cell::new(None);
        let Some(session) = prepare(
            run.lease(),
            &|| control.is_cancelled(),
            StartupFeedback {
                scope: "enhancement",
                progress: &|message| {
                    record_startup(message);
                    notify(event(&EnhancementRunnerState::Starting, "", message))
                },
                failed: &|message| failure.set(Some(message)),
                cancelled: &|| {},
            },
        ) else {
            return match failure.into_inner() {
                Some(message) => EnhancementOutcome::Failed {
                    screen: "",
                    message,
                },
                None => EnhancementOutcome::Stopped,
            };
        };
        {
            let handle = handle.lock().unwrap();
            if control.is_cancelled() {
                return EnhancementOutcome::Stopped;
            }
            let state = handle.transition(EnhancementLifecycleEvent::WorkerStarted);
            control.notify_change();
            let message = format!(
                "强化自动化已启动，目标: {} / {} / {}星 / {}",
                target.name_jp, target.class_name, target.rarity, target.variant_key
            );
            notify(event(&state, "", &message));
        }
        enhance(session, control, target)
    })();

    // Session and runner cleanup have returned. Serialize publication with the next start.
    let mut handle = handle.lock().unwrap();
    notify(handle.finish(run, outcome, record_startup));
}

#[tauri::command]
pub(crate) fn stop_enhancement_automation(
    handle_state: crate::ProfileState<Mutex<EnhancementRunnerHandle>>,
) -> Result<(), String> {
    handle_state.lock().unwrap().stop();
    Ok(())
}

#[tauri::command]
pub(crate) fn get_enhancement_automation_status(
    handle_state: crate::ProfileState<Mutex<EnhancementRunnerHandle>>,
) -> EnhancementRunnerState {
    handle_state.lock().unwrap().status()
}

#[cfg(test)]
mod tests;
