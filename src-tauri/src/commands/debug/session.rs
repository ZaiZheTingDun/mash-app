//! Shared process and stream lifecycle for Debug CV commands.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::commands::stream::validate_stream_resolution;
use crate::craft_essence_enhancement_runner::{
    CraftEssenceEnhancementRunnerHandle, CraftEssenceEnhancementRunnerState,
};
use crate::enhancement_runner::{EnhancementRunnerHandle, EnhancementRunnerState};
use crate::friend_point_summon_runner::{
    FriendPointSummonRunnerHandle, FriendPointSummonRunnerState,
};
use crate::profiles::shared_resources::ProfileWork;
use crate::runner::RunnerHandle;
use crate::screen::SidecarClient;
use crate::{profile_data_dir, resolve_cv_config_paths, resolve_template_dirs, Server};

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
    ensure_debug_sidecar_with(debug_state, server, |server| {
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
        crate::commands::automation::spawn_configured_sidecar(app, server)
    })
}

fn ensure_debug_sidecar_with(
    debug_state: &DebugSidecar,
    server: Server,
    spawn: impl FnOnce(Server) -> Result<SidecarClient, String>,
) -> Result<(), String> {
    let mut guard = debug_state.0.lock().unwrap();
    if guard.as_ref().is_some_and(|client| !client.is_healthy()) {
        *guard = None;
    }
    if guard.is_none() {
        let client = spawn(server).map_err(|err| {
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

/// Ensure the debug sidecar has a live device stream. Idempotent.
pub(super) fn ensure_debug_stream(
    app: &crate::ProfileApp,
    debug_state: &DebugSidecar,
    server: Server,
    device: &crate::device::DeviceSession,
) -> Result<(), String> {
    with_debug_client(app, debug_state, server, |client| {
        reuse_or_start(
            client,
            |client| device.matches_stream(client),
            probe_stream,
            |client| start_debug_stream(app, client, device),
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
    matches: impl FnOnce(&SidecarClient) -> bool,
    read_cached: impl FnOnce(&mut SidecarClient) -> Result<T, String>,
    start: impl FnOnce(&mut SidecarClient) -> Result<T, String>,
) -> Result<T, String> {
    if client.stream_size().is_some() {
        if matches(client) {
            if let Ok(result) = read_cached(client) {
                return Ok(result);
            }
        }
        if let Err(e) = client.stop_stream() {
            if !client.is_healthy() {
                return Err(format!("设备视频流停止失败，请重新连接：{e}"));
            }
            eprintln!("[debug] stop low-resolution/stale stream failed: {e}");
        }
    }
    start(client)
}

pub(super) fn start_debug_stream(
    app: &crate::ProfileApp,
    client: &mut SidecarClient,
    device: &crate::device::DeviceSession,
) -> Result<(), String> {
    let (w, h) = device.frame_source(app)?.start(app, client, None)?;
    validate_stream_resolution(app, client, device, (w, h))?;
    Ok(())
}

pub(super) fn ensure_debug_stream_for_current_device(
    app: &crate::ProfileApp,
    server_state: &Mutex<Server>,
    debug_state: &DebugSidecar,
) -> Result<(), String> {
    let _work = app.state::<ProfileWork>().reserve_io()?;
    let (server, device) = current_device(app, server_state)?;
    ensure_debug_stream(app, debug_state, server, &device)
}

pub(super) fn current_device(
    app: &crate::ProfileApp,
    server_state: &Mutex<Server>,
) -> Result<(Server, crate::device::DeviceSession), String> {
    let server = current_server(server_state);
    let device = crate::device::DeviceTarget::current(app)?
        .connect(app, crate::device::ConnectionPurpose::Capture)?;
    Ok((server, device))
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
    if handle
        .current
        .as_ref()
        .is_some_and(|run| run.state.lock().unwrap().is_active())
    {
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
    fn debug_can_run_before_the_first_battle() {
        require_automation_idle(
            &Mutex::new(RunnerHandle::new_idle()),
            &Mutex::new(EnhancementRunnerHandle::new_idle()),
            &Mutex::new(CraftEssenceEnhancementRunnerHandle::new_idle()),
            &Mutex::new(FriendPointSummonRunnerHandle::new_idle()),
        )
        .unwrap();
    }

    #[test]
    fn jp_debug_cv_startup_preserves_version_and_resource_errors_and_reuses_client() {
        let debug = DebugSidecar::new();
        let error = ensure_debug_sidecar_with(&debug, Server::Jp, |server| {
            assert_eq!(server, Server::Jp);
            SidecarClient::spawn_on_old_macos(server)
        })
        .unwrap_err();
        assert_eq!(
            error,
            "当前系统为 macOS 13.6，CV 运行时需要 macOS 14 或更高版本。请升级系统后重试。"
        );

        let missing =
            ensure_debug_sidecar_with(&debug, Server::Jp, SidecarClient::spawn_without_catalog)
                .unwrap_err();
        assert!(missing.starts_with("未找到从者元数据文件 ("));
        assert!(missing.ends_with("servants.json)"));
        ensure_debug_sidecar_with(&debug, Server::Jp, |_| Ok(SidecarClient::scripted([]))).unwrap();
        ensure_debug_sidecar_with(&debug, Server::Jp, |_| panic!("unexpected startup check"))
            .unwrap();
    }

    #[test]
    fn regular_capture_probes_a_cached_stream_without_waiting_and_keeps_its_own_frame() {
        let mut client = SidecarClient::scripted([
            json!({"ok":true,"jpegB64":"YWJj"}),
            json!({"ok":true,"jpegB64":"ZGVm"}),
        ]);
        client.set_scripted_stream("device", 0, (1280, 720), TouchControlMode::Scrcpy);
        reuse_or_start(
            &mut client,
            |c| c.can_reuse_stream(Some("device"), 0),
            probe_stream,
            |_| panic!("unexpected restart"),
        )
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
