//! Shared process and stream lifecycle for Debug CV commands.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::adb;
use crate::commands::settings::AdbDeviceSettings;
use crate::commands::stream::validate_stream_resolution;
use crate::craft_essence_enhancement_runner::{
    CraftEssenceEnhancementRunnerHandle, CraftEssenceEnhancementRunnerState,
};
use crate::enhancement_runner::{EnhancementRunnerHandle, EnhancementRunnerState};
use crate::friend_point_summon_runner::{
    FriendPointSummonRunnerHandle, FriendPointSummonRunnerState,
};
use crate::profiles::shared_resources::ProfileWork;
use crate::runner::{RunnerHandle, RunnerState};
use crate::screen::SidecarClient;
use crate::{
    profile_data_dir, resolve_cv_config_paths, resolve_scrcpy_jar, resolve_template_dirs, Server,
};

// ---------------------------------------------------------------------------
// Debug: CV probe + coordinate visualization
// ---------------------------------------------------------------------------

pub struct DebugSidecar(pub Arc<Mutex<Option<SidecarClient>>>);

impl DebugSidecar {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(None)))
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DebugScreenSize {
    pub(super) w: u32,
    pub(super) h: u32,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugCaptureResult {
    pub(super) image_path: String,
    pub(super) screen: String,
    pub(super) score: f64,
    pub(super) screen_size: Option<DebugScreenSize>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugStreamStatus {
    pub(super) connected: bool,
    screen_size: Option<DebugScreenSize>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugStreamFrameResult {
    pub(super) jpeg_base64: String,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) screen: Option<String>,
    pub(super) score: Option<f64>,
    pub(super) timestamp_ms: u128,
}

pub(super) fn debug_image_path(app: &crate::ProfileApp) -> PathBuf {
    let dir = profile_data_dir(app).join("debug");
    fs::create_dir_all(&dir).ok();
    dir.join("last.jpg")
}

pub(super) fn current_server(server_state: &Mutex<Server>) -> Server {
    *server_state.lock().unwrap()
}

pub(crate) fn ensure_debug_sidecar(
    app: &crate::ProfileApp,
    debug_state: &DebugSidecar,
    server: Server,
) -> Result<(), String> {
    let mut guard = debug_state.0.lock().unwrap();
    if guard.as_ref().is_some_and(|client| !client.is_healthy()) {
        *guard = None;
    }
    if guard.is_none() {
        let tdirs = resolve_template_dirs(app, server);
        let cfgs = resolve_cv_config_paths(app, server);
        eprintln!(
            "[debug] spawning mash-cv sidecar (server={server}, templates_dirs={}, configs={})",
            tdirs
                .iter()
                .map(|spec| match spec.key_prefix.as_deref() {
                    Some(prefix) => format!("{}=>{}", spec.dir.display(), prefix),
                    None => spec.dir.display().to_string(),
                })
                .collect::<Vec<_>>()
                .join(","),
            cfgs.iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join(","),
        );
        let client =
            crate::commands::automation::spawn_configured_sidecar(app, server).map_err(|err| {
                if let Some(user_message) = crate::screen::sidecar_startup_user_message(&err) {
                    eprintln!("[debug] sidecar startup detail: {err}");
                    user_message.to_string()
                } else {
                    err
                }
            })?;
        eprintln!("[debug] sidecar ready");
        *guard = Some(client);
    }
    Ok(())
}

/// Ensure the debug sidecar has a live scrcpy stream. Idempotent.
pub(super) fn ensure_debug_stream(
    app: &crate::ProfileApp,
    debug_state: &DebugSidecar,
    server: Server,
    adb_dev: &adb::Adb,
) -> Result<(), String> {
    with_debug_client(app, debug_state, server, |client| {
        reuse_or_start(
            client,
            adb_dev.serial(),
            adb_dev.display_id(),
            probe_stream,
            |client| start_debug_stream(app, client, adb_dev),
        )
    })
}

pub(super) fn with_debug_client<T>(
    app: &crate::ProfileApp,
    debug_state: &DebugSidecar,
    server: Server,
    operation: impl FnOnce(&mut SidecarClient) -> Result<T, String>,
) -> Result<T, String> {
    ensure_debug_sidecar(app, debug_state, server)?;
    let mut guard = debug_state.0.lock().unwrap();
    let client = guard
        .as_mut()
        .ok_or_else(|| "debug sidecar not initialized".to_string())?;
    operation(client)
}

fn probe_stream(client: &mut SidecarClient) -> Result<(), String> {
    client.get_frame_jpeg(0.0)?;
    Ok(())
}

/// Restart once when a cached stream does not match or no longer yields frames.
/// A fresh stream already waited for its first decoded frame during startup.
pub(super) fn reuse_or_start<T>(
    client: &mut SidecarClient,
    serial: Option<&str>,
    display_id: u32,
    read_cached: impl FnOnce(&mut SidecarClient) -> Result<T, String>,
    start: impl FnOnce(&mut SidecarClient) -> Result<T, String>,
) -> Result<T, String> {
    if client.stream_size().is_some() {
        if client.can_reuse_stream(serial, display_id) {
            if let Ok(result) = read_cached(client) {
                return Ok(result);
            }
        }
        if let Err(e) = client.stop_stream() {
            eprintln!("[debug] stop low-resolution/stale stream failed: {e}");
        }
    }
    start(client)
}

pub(super) fn start_debug_stream(
    app: &crate::ProfileApp,
    client: &mut SidecarClient,
    adb_dev: &adb::Adb,
) -> Result<(), String> {
    let jar = resolve_scrcpy_jar(app).ok_or_else(|| "找不到 scrcpy-server.jar 资源".to_string())?;
    if !jar.exists() {
        return Err(format!("scrcpy-server.jar 不存在: {}", jar.display()));
    }

    eprintln!(
        "[debug] starting scrcpy stream (serial={}, jar={})",
        adb_dev.serial().unwrap_or("<auto>"),
        jar.display()
    );
    let (w, h) = client.start_stream(app, adb_dev, &jar, None)?;
    eprintln!("[debug] scrcpy stream started: {w}x{h}");
    validate_stream_resolution(app, client, adb_dev, (w, h))?;
    Ok(())
}

pub(super) fn ensure_debug_stream_for_current_device(
    app: &crate::ProfileApp,
    adb_settings_state: &Mutex<AdbDeviceSettings>,
    server_state: &Mutex<Server>,
    debug_state: &DebugSidecar,
) -> Result<(), String> {
    let _work = app.state::<ProfileWork>().reserve_io()?;
    let (server, adb_dev) = current_device(app, adb_settings_state, server_state)?;
    ensure_debug_stream(app, debug_state, server, &adb_dev)
}

pub(super) fn current_device(
    app: &crate::ProfileApp,
    adb_settings_state: &Mutex<AdbDeviceSettings>,
    server_state: &Mutex<Server>,
) -> Result<(Server, adb::Adb), String> {
    let selected_adb_serial = adb_settings_state
        .lock()
        .unwrap()
        .selected_adb_serial
        .clone();
    let server = current_server(server_state);
    let mut adb_dev = adb::Adb::new(app, selected_adb_serial);
    adb_dev.connect_for_game()?;
    Ok((server, adb_dev))
}

pub(super) fn debug_stream_status(debug_state: &DebugSidecar) -> DebugStreamStatus {
    let screen_size = debug_state
        .0
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|client| client.stream_size())
        .map(|(w, h)| DebugScreenSize { w, h });
    DebugStreamStatus {
        connected: screen_size.is_some(),
        screen_size,
    }
}

/// Returns Err with a user-facing message when automation is currently
/// running. Debug commands route through this so we don't end up with two
/// scrcpy servers + sidecars touching the same device at the same time.
pub(super) fn require_automation_idle(
    handle_state: &Mutex<RunnerHandle>,
    enhancement_handle_state: &Mutex<EnhancementRunnerHandle>,
    ce_enhancement_handle_state: &Mutex<CraftEssenceEnhancementRunnerHandle>,
    friend_point_summon_handle_state: &Mutex<FriendPointSummonRunnerHandle>,
) -> Result<(), String> {
    let handle = handle_state.lock().unwrap();
    let state = handle.current.state.lock().unwrap().clone();
    if matches!(
        state,
        RunnerState::Starting | RunnerState::Running | RunnerState::Paused
    ) {
        return Err("自动化正在运行中，请先停止后再使用调试功能".into());
    }
    let handle = enhancement_handle_state.lock().unwrap();
    let state = handle.state.lock().unwrap().clone();
    if matches!(
        state,
        EnhancementRunnerState::Starting | EnhancementRunnerState::Running
    ) {
        return Err("强化自动化正在运行中，请先停止后再使用调试功能".into());
    }
    let handle = ce_enhancement_handle_state.lock().unwrap();
    let state = handle.state.lock().unwrap().clone();
    if matches!(
        state,
        CraftEssenceEnhancementRunnerState::Starting | CraftEssenceEnhancementRunnerState::Running
    ) {
        return Err("概念礼装强化自动化正在运行中，请先停止后再使用调试功能".into());
    }
    let handle = friend_point_summon_handle_state.lock().unwrap();
    let state = handle.state.lock().unwrap().clone();
    if matches!(
        state,
        FriendPointSummonRunnerState::Starting | FriendPointSummonRunnerState::Running
    ) {
        return Err("友情点抽取自动化正在运行中，请先停止后再使用调试功能".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings::TouchControlMode;
    use serde_json::json;

    #[test]
    fn regular_capture_probes_a_cached_stream_without_waiting_and_keeps_its_own_frame() {
        let mut client = SidecarClient::scripted([
            json!({"ok":true,"jpegB64":"YWJj"}),
            json!({"ok":true,"jpegB64":"ZGVm"}),
        ]);
        client.set_scripted_stream("device", 0, (1280, 720), TouchControlMode::Scrcpy);
        reuse_or_start(&mut client, Some("device"), 0, probe_stream, |_| {
            panic!("unexpected restart")
        })
        .unwrap();
        assert_eq!(client.get_frame_jpeg(2.0).unwrap(), b"def");
        assert_eq!(
            client.scripted_requests(),
            &[
                json!({"cmd":"get_frame","waitSeconds":0.0}),
                json!({"cmd":"get_frame","waitSeconds":2.0}),
            ]
        );
    }
}
