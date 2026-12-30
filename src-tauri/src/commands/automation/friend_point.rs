//! Profile-scoped ownership of the summon run, including inventory cleanup.

use super::*;
use crate::automation_control::AutomationControl;
use crate::automation_error::{AutomationError, AutomationResult};
use crate::automation_protocol::ControlPublisher;
use crate::device::DeviceTarget;
use crate::device_operation::DeviceOperationLease;
use crate::friend_point_summon_runner::{
    lifecycle_transition, server_supported, FriendPointSummonAutomationEvent as Event,
    FriendPointSummonRunner, FriendPointSummonRunnerHandle as Handle,
    FriendPointSummonRunnerState as State, HomeReferenceSlot, LifecycleEvent, SummonOptions,
    EVENT_NAME,
};

const KIND: AutomationKind = AutomationKind::FriendPointSummon;
const OPERATION: DeviceOperation = DeviceOperation::Automation(KIND);

fn event(state: &State, screen: &str, message: &str, completed_batches: u32) -> Event {
    Event {
        state: format!("{state:?}"),
        status: state.status(),
        current_screen: screen.into(),
        message: message.into(),
        level: LogLevel::Info,
        completed_batches,
        summoned_count: completed_batches.saturating_mul(100),
    }
}

fn emit(app: &crate::ProfileApp, event: Event) {
    let _ = app.emit(EVENT_NAME, event);
}

// The last committed batch count belongs to every exit, including a failed cleanup.
struct Outcome {
    batches: u32,
    result: AutomationResult<(&'static str, String)>,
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
        outcome: Outcome,
        record_startup: impl FnOnce(&str),
    ) -> Event {
        let starting = self.status() == State::Starting;
        let (action, screen, message) = match outcome.result {
            Ok((screen, message)) => (LifecycleEvent::Finished, screen, message),
            Err(err) if err.is_cancelled() => (
                LifecycleEvent::StopRequested,
                "",
                "友情点抽取自动化已停止".to_string(),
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
        if starting {
            record_startup(&message);
        }
        // Keep this generation's home reference until the next accepted start.
        self.control = None;
        drop(run);
        event(&self.transition(action), screen, &message, outcome.batches)
    }
}

fn start(
    handle: &Mutex<Handle>,
    coordinator: &DeviceOperationCoordinator,
    publisher: &ControlPublisher,
    options: Option<SummonOptions>,
    server: impl FnOnce() -> Server,
    target: impl FnOnce() -> Result<DeviceTarget, String>,
    spawn: impl FnOnce(AutomationRun, DeviceTarget, Server, SummonOptions) -> std::io::Result<()>,
    notify: impl FnOnce(Event),
) -> Result<(), String> {
    let options = options.unwrap_or_default();
    options.validate()?;
    let run = AutomationRun::new(coordinator.reserve(OPERATION)?);
    let server = server();
    if !server_supported(server) {
        return Err("当前仅支持国服友情点抽取自动化".into());
    }
    let device = target()?;
    let mut handle = handle.lock().unwrap();
    handle.state = Arc::new(Mutex::new(State::Starting));
    handle.control = Some(publisher.bind(KIND, run.control()));
    handle.begin_manual_start();
    if let Err(error) = spawn(run, device, server, options) {
        let message = format!("无法启动友情点召唤任务：{error}");
        handle.control = None;
        let state = handle.transition(LifecycleEvent::Failed {
            message: message.clone(),
        });
        notify(event(&state, "", &format!("启动失败: {message}"), 0));
        return Err(message);
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn start_friend_point_summon_automation(
    options: Option<SummonOptions>,
    app: crate::ProfileApp,
    handle_state: crate::ProfileState<Mutex<Handle>>,
    coordinator: crate::ProfileState<DeviceOperationCoordinator>,
    debug_state: crate::ProfileState<debug::DebugSidecar>,
) -> Result<(), String> {
    start(
        &handle_state,
        &coordinator,
        app.automation_controls(),
        options,
        || *app.state::<Mutex<Server>>().lock().unwrap(),
        || DeviceTarget::current(&app),
        |run, device, server, options| {
            let app = app.clone();
            std::thread::Builder::new()
                .name("friend-point-summon".into())
                .spawn(move || worker(app, debug_state, run, device, server, options))?;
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
    options: SummonOptions,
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
        |mut session, control, home| {
            startup::with_sidecar(session.sidecar, &debug, |sidecar| {
                let progress = |screen: &str, message: &str, batches| {
                    emit(&app, event(&State::Running, screen, message, batches))
                };
                let mut runner = FriendPointSummonRunner::new(
                    session.touch.as_mut(),
                    sidecar,
                    control,
                    session.input_size,
                    home,
                    options,
                    &progress,
                );
                let result = runner.run();
                Outcome {
                    batches: runner.completed_batches(),
                    result,
                }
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
    summon: impl FnOnce(T, AutomationControl, HomeReferenceSlot) -> Outcome,
    record_startup: impl Fn(&str),
    notify: impl Fn(Event),
) {
    let outcome = (|| {
        let session = startup::prepare_for_run(&run, "friend-point-summon", prepare, |message| {
            record_startup(message);
            notify(event(&State::Starting, "", message, 0));
        })?;
        let control = run.control();
        let home = {
            let current = handle.lock().unwrap();
            if control.is_cancelled() {
                return Err(AutomationError::Cancelled);
            }
            current.transition(LifecycleEvent::WorkerStarted);
            control.notify_change();
            current.home_reference.clone()
        };
        Ok(summon(session, control, home))
    })()
    .unwrap_or_else(|error| Outcome {
        batches: 0,
        result: Err(error),
    });

    let mut handle = handle.lock().unwrap();
    notify(handle.finish(run, outcome, record_startup));
}

#[tauri::command]
pub(crate) fn stop_friend_point_summon_automation(
    handle_state: crate::ProfileState<Mutex<Handle>>,
) -> Result<(), String> {
    handle_state.lock().unwrap().stop();
    Ok(())
}

#[tauri::command]
pub(crate) fn get_friend_point_summon_automation_status(
    handle_state: crate::ProfileState<Mutex<Handle>>,
) -> State {
    handle_state.lock().unwrap().status()
}

#[cfg(test)]
mod tests;
