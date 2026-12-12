//! Craft Essence enhancement automation commands and startup lifecycle handling.

use super::*;
use crate::craft_essence_enhancement_runner::CraftEssenceEnhancementStatus;

fn apply_ce_lifecycle_event(
    state: &Arc<Mutex<CraftEssenceEnhancementRunnerState>>,
    event: CeLifecycleEvent,
) {
    let mut guard = state.lock().unwrap();
    *guard = ce_lifecycle_transition(guard.clone(), event);
}

fn emit_ce_enhancement_status(
    app: &crate::ProfileApp,
    handle: &CraftEssenceEnhancementRunnerHandle,
    screen: &str,
    message: &str,
) {
    let (state_str, status) = {
        let state = handle.state.lock().unwrap();
        (format!("{:?}", *state), state.status())
    };
    crate::recognition_diagnostics::logs::record(app, screen, message);
    let _ = app.emit(
        CE_EVENT_NAME,
        CraftEssenceEnhancementAutomationEvent {
            state: state_str,
            status,
            mode: handle.mode,
            current_screen: screen.into(),
            message: message.into(),
            level: LogLevel::Info,
        },
    );
}

fn fail_ce_enhancement_start(
    app: &crate::ProfileApp,
    handle: &CraftEssenceEnhancementRunnerHandle,
    message: String,
) {
    apply_ce_lifecycle_event(
        &handle.state,
        CeLifecycleEvent::Failed {
            message: message.clone(),
        },
    );
    emit_ce_enhancement_status(app, handle, "", &format!("启动失败: {message}"));
}

fn stop_ce_enhancement_start(
    app: &crate::ProfileApp,
    handle: &CraftEssenceEnhancementRunnerHandle,
) {
    apply_ce_lifecycle_event(&handle.state, CeLifecycleEvent::StopRequested);
    emit_ce_enhancement_status(app, handle, "", "概念礼装强化自动化已停止");
}

#[tauri::command]
pub(crate) fn start_craft_essence_enhancement_automation(
    app: crate::ProfileApp,
    handle_state: crate::ProfileState<Mutex<CraftEssenceEnhancementRunnerHandle>>,
    coordinator: crate::ProfileState<DeviceOperationCoordinator>,
    debug_state: crate::ProfileState<debug::DebugSidecar>,
    mode: Option<CraftEssenceEnhancementMode>,
) -> Result<(), String> {
    let automation_lease = coordinator.reserve(DeviceOperation::Automation(
        AutomationKind::CraftEssenceEnhancement,
    ))?;

    let server = *app.state::<Mutex<Server>>().lock().unwrap();
    if !ce_server_supported(server) {
        return Err("当前仅支持国服概念礼装强化自动化".into());
    }
    let selected_adb_serial = app
        .state::<Mutex<AdbDeviceSettings>>()
        .lock()
        .unwrap()
        .selected_adb_serial
        .clone();
    let handle = CraftEssenceEnhancementRunnerHandle::starting(mode.unwrap_or_default());
    *handle_state.lock().unwrap() = handle.clone();

    let debug_sidecar = debug_state.0.clone();
    std::thread::spawn(move || {
        let automation_lease = automation_lease;
        let Some(AutomationSession {
            adb: adb_dev,
            sidecar,
            input_size,
            ..
        }) = prepare_automation_session(
            &app,
            server,
            selected_adb_serial,
            &automation_lease,
            &debug::DebugSidecar(debug_sidecar.clone()),
            &handle.cancel,
            StartupFeedback {
                scope: "ce-enhancement",
                progress: &|message| emit_ce_enhancement_status(&app, &handle, "", message),
                failed: &|message| fail_ce_enhancement_start(&app, &handle, message),
                cancelled: &|| stop_ce_enhancement_start(&app, &handle),
            },
            |_| Ok(()),
        )
        else {
            return;
        };
        let runner = CraftEssenceEnhancementRunner::new(
            adb_dev,
            sidecar,
            app,
            handle.state,
            handle.cancel,
            input_size,
            Some(debug_sidecar),
            handle.mode,
        );
        runner.run();
    });
    Ok(())
}

#[tauri::command]
pub(crate) fn stop_craft_essence_enhancement_automation(
    handle_state: crate::ProfileState<Mutex<CraftEssenceEnhancementRunnerHandle>>,
) -> Result<(), String> {
    let handle = handle_state.lock().unwrap();
    handle.cancel.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub(crate) fn get_craft_essence_enhancement_automation_status(
    handle_state: crate::ProfileState<Mutex<CraftEssenceEnhancementRunnerHandle>>,
) -> CraftEssenceEnhancementStatus {
    handle_state.lock().unwrap().snapshot()
}
