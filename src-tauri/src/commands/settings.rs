//! Persisted application settings and related IPC commands.
//!
//! Settings in this module are backend-owned state: commands update the shared
//! Tauri state and persist the matching JSON file in the current profile. Server
//! switches also invalidate idle sidecars so future CV calls load the selected
//! server resources.

use crate::adb::BLUESTACKS_SERIAL;
use crate::commands::debug;
use crate::device_operation::DeviceOperationCoordinator;
use crate::paths::{profile_data_dir, StartupMigrationStatus};
use crate::runner::bond_level_up_screenshot_dir;
use crate::storage::{read_json_or_default, write_json_atomic};
use crate::Server;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Mutex;
use tauri_plugin_opener::OpenerExt;

pub(crate) const SUPPORT_CE_THRESHOLD_DEFAULT: f64 = 0.70;
pub(crate) const SUPPORT_CE_THRESHOLD_MIN: f64 = 0.60;
pub(crate) const SUPPORT_CE_THRESHOLD_MAX: f64 = 0.85;
pub(crate) const SUPPORT_ICON_THRESHOLD_DEFAULT: f64 = 0.70;
pub(crate) const SUPPORT_ICON_THRESHOLD_MIN: f64 = 0.60;
pub(crate) const SUPPORT_ICON_THRESHOLD_MAX: f64 = 0.85;
pub(crate) const SUPPORT_CE_FULL_GATE_THRESHOLD_DEFAULT: f64 = 0.60;
pub(crate) const SUPPORT_CE_FULL_GATE_THRESHOLD_MIN: f64 = 0.40;
pub(crate) const SUPPORT_CE_FULL_GATE_THRESHOLD_MAX: f64 = 0.70;
pub(crate) const AP_RECOVERY_CONFIRM_WAIT_MS_DEFAULT: u32 = 1_000;
pub(crate) const AP_RECOVERY_CONFIRM_WAIT_MS_MIN: u32 = 500;
pub(crate) const AP_RECOVERY_CONFIRM_WAIT_MS_MAX: u32 = 60_000;
pub(crate) const UNKNOWN_SCREEN_TIMEOUT_COUNT_DEFAULT: u32 = 100;
pub(crate) const UNKNOWN_SCREEN_TIMEOUT_COUNT_MIN: u32 = 50;
pub(crate) const UNKNOWN_SCREEN_TIMEOUT_COUNT_MAX: u32 = 1_000;
pub(crate) const UNKNOWN_SCREEN_TIMEOUT_COUNT_UNLIMITED: u32 = 9_999;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoblePhantasmDetectionMode {
    Card,
    Gauge,
    GaugeBeforeAttack,
}

impl Default for NoblePhantasmDetectionMode {
    fn default() -> Self {
        Self::Card
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommandCodeMode {
    #[default]
    Strict,
    Prefer,
}

fn default_noble_phantasm_detection_mode() -> NoblePhantasmDetectionMode {
    NoblePhantasmDetectionMode::Card
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecognitionSettings {
    #[serde(default)]
    pub command_code_mode: CommandCodeMode,
    #[serde(default = "default_noble_phantasm_detection_mode")]
    pub noble_phantasm_detection_mode: NoblePhantasmDetectionMode,
    #[serde(default = "default_support_ce_threshold")]
    pub support_ce_threshold: f64,
    #[serde(default = "default_support_ce_full_gate_threshold")]
    pub support_ce_full_gate_threshold: f64,
    #[serde(default = "default_support_icon_threshold")]
    pub support_mlb_icon_threshold: f64,
    #[serde(default = "default_support_icon_threshold")]
    pub support_bond_icon_threshold: f64,
    #[serde(default)]
    pub stop_on_bond_level_up: bool,
    #[serde(default)]
    pub stop_on_bond_max_level: bool,
    #[serde(default)]
    pub auto_capture_bond_level_up: bool,
    #[serde(default)]
    pub verify_skill_activation: bool,
    #[serde(default = "default_true")]
    pub enable_extra_class_filter: bool,
    /// When anchor-row support OCR cannot find the target, retry with the
    /// slower detector over the full support list.
    #[serde(default)]
    pub support_full_list_ocr_fallback: bool,
    #[serde(default = "default_unknown_screen_timeout_count")]
    pub unknown_screen_timeout_count: u32,
    #[serde(default = "default_ap_recovery_confirm_wait_ms")]
    pub ap_recovery_confirm_wait_ms: u32,
    #[serde(default)]
    pub auto_friend_request: bool,
}

impl Default for RecognitionSettings {
    fn default() -> Self {
        Self {
            command_code_mode: Default::default(),
            noble_phantasm_detection_mode: NoblePhantasmDetectionMode::Card,
            support_ce_threshold: SUPPORT_CE_THRESHOLD_DEFAULT,
            support_ce_full_gate_threshold: SUPPORT_CE_FULL_GATE_THRESHOLD_DEFAULT,
            support_mlb_icon_threshold: SUPPORT_ICON_THRESHOLD_DEFAULT,
            support_bond_icon_threshold: SUPPORT_ICON_THRESHOLD_DEFAULT,
            stop_on_bond_level_up: false,
            stop_on_bond_max_level: false,
            auto_capture_bond_level_up: false,
            verify_skill_activation: false,
            enable_extra_class_filter: true,
            support_full_list_ocr_fallback: false,
            unknown_screen_timeout_count: UNKNOWN_SCREEN_TIMEOUT_COUNT_DEFAULT,
            ap_recovery_confirm_wait_ms: AP_RECOVERY_CONFIRM_WAIT_MS_DEFAULT,
            auto_friend_request: false,
        }
    }
}

fn default_support_ce_threshold() -> f64 {
    SUPPORT_CE_THRESHOLD_DEFAULT
}

fn default_support_icon_threshold() -> f64 {
    SUPPORT_ICON_THRESHOLD_DEFAULT
}

fn default_support_ce_full_gate_threshold() -> f64 {
    SUPPORT_CE_FULL_GATE_THRESHOLD_DEFAULT
}

fn default_ap_recovery_confirm_wait_ms() -> u32 {
    AP_RECOVERY_CONFIRM_WAIT_MS_DEFAULT
}

fn normalize_ap_recovery_confirm_wait_ms(value: u32) -> Result<u32, String> {
    if !(AP_RECOVERY_CONFIRM_WAIT_MS_MIN..=AP_RECOVERY_CONFIRM_WAIT_MS_MAX).contains(&value) {
        return Err(format!(
            "回复道具确认等待时长必须在 {AP_RECOVERY_CONFIRM_WAIT_MS_MIN} 到 {AP_RECOVERY_CONFIRM_WAIT_MS_MAX} 毫秒之间"
        ));
    }
    Ok(value)
}

fn default_unknown_screen_timeout_count() -> u32 {
    UNKNOWN_SCREEN_TIMEOUT_COUNT_DEFAULT
}

fn default_true() -> bool {
    true
}

fn normalize_unknown_screen_timeout_count(value: u32, label: &str) -> Result<u32, String> {
    if value == UNKNOWN_SCREEN_TIMEOUT_COUNT_UNLIMITED {
        return Ok(value);
    }
    if !(UNKNOWN_SCREEN_TIMEOUT_COUNT_MIN..=UNKNOWN_SCREEN_TIMEOUT_COUNT_MAX).contains(&value) {
        return Err(format!(
            "{label}必须在 {UNKNOWN_SCREEN_TIMEOUT_COUNT_MIN} 到 {UNKNOWN_SCREEN_TIMEOUT_COUNT_MAX} 次之间，或关闭限制"
        ));
    }
    Ok(value)
}

/// Serialize a read-modify-write sequence under one lock and publish the new
/// in-memory value only after durable persistence succeeds.
fn update_persisted_state<T: Copy>(
    state: &Mutex<T>,
    update: impl FnOnce(&mut T),
    persist: impl FnOnce(&T) -> Result<(), String>,
) -> Result<T, String> {
    let mut guard = state.lock().unwrap();
    let mut next = *guard;
    update(&mut next);
    persist(&next)?;
    *guard = next;
    Ok(next)
}

fn update_recognition_settings(
    app: &crate::ProfileApp,
    state: &Mutex<RecognitionSettings>,
    update: impl FnOnce(&mut RecognitionSettings),
) -> Result<RecognitionSettings, String> {
    update_persisted_state(state, update, |settings| {
        save_recognition_settings(app, settings)
    })
}

fn normalize_threshold(value: f64, label: &str, min: f64, max: f64) -> Result<f64, String> {
    if !value.is_finite() {
        return Err(format!("{label}必须是有效数字"));
    }
    if !(min..=max).contains(&value) {
        return Err(format!("{label}必须在 {min:.2} 到 {max:.2} 之间"));
    }
    Ok((value * 100.0).round() / 100.0)
}

fn normalize_support_ce_threshold(value: f64) -> Result<f64, String> {
    normalize_threshold(
        value,
        "助战礼装阈值",
        SUPPORT_CE_THRESHOLD_MIN,
        SUPPORT_CE_THRESHOLD_MAX,
    )
}

fn normalize_support_icon_threshold(value: f64, label: &str) -> Result<f64, String> {
    normalize_threshold(
        value,
        label,
        SUPPORT_ICON_THRESHOLD_MIN,
        SUPPORT_ICON_THRESHOLD_MAX,
    )
}

fn normalize_support_ce_full_gate_threshold(value: f64) -> Result<f64, String> {
    normalize_threshold(
        value,
        "完整匹配兜底阈值",
        SUPPORT_CE_FULL_GATE_THRESHOLD_MIN,
        SUPPORT_CE_FULL_GATE_THRESHOLD_MAX,
    )
}

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ThresholdKey {
    SupportCeThreshold,
    SupportCeFullGateThreshold,
    SupportMlbIconThreshold,
    SupportBondIconThreshold,
}

pub(crate) fn normalize_recognition_threshold(
    key: ThresholdKey,
    value: f64,
) -> Result<f64, String> {
    match key {
        ThresholdKey::SupportCeThreshold => normalize_support_ce_threshold(value),
        ThresholdKey::SupportCeFullGateThreshold => normalize_support_ce_full_gate_threshold(value),
        ThresholdKey::SupportMlbIconThreshold => {
            normalize_support_icon_threshold(value, "满破图标阈值")
        }
        ThresholdKey::SupportBondIconThreshold => {
            normalize_support_icon_threshold(value, "牵绊图标阈值")
        }
    }
}

fn apply_stop_on_bond_level_up(settings: &mut RecognitionSettings, value: bool) {
    settings.stop_on_bond_level_up = value;
}

fn apply_stop_on_bond_max_level(settings: &mut RecognitionSettings, value: bool) {
    settings.stop_on_bond_max_level = value;
    if value {
        settings.stop_on_bond_level_up = false;
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdbDeviceSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) selected_adb_serial: Option<String>,
    // Runtime generation invalidates in-flight queries, including A -> B -> A.
    #[serde(skip)]
    pub(crate) selection_revision: u64,
    #[serde(skip)]
    pub(crate) selection_closing: bool,
}

impl AdbDeviceSettings {
    pub(crate) fn set_selection_closing(&mut self, closing: bool) {
        self.selection_closing = closing;
        if closing {
            self.selection_revision = self.selection_revision.wrapping_add(1);
        }
    }
}

fn normalize_adb_serial(value: Option<String>) -> Option<String> {
    value
        .map(|serial| serial.trim().to_string())
        .filter(|serial| !serial.is_empty())
}

fn adb_device_settings_from_value(v: &serde_json::Value) -> AdbDeviceSettings {
    let selected_adb_serial = normalize_adb_serial(
        v.get("selectedAdbSerial")
            .and_then(|value| value.as_str())
            .map(str::to_string),
    )
    .or_else(|| {
        if v.get("useBluestack").and_then(|value| value.as_bool()) == Some(true) {
            Some(BLUESTACKS_SERIAL.to_string())
        } else {
            None
        }
    });
    AdbDeviceSettings {
        selected_adb_serial,
        ..Default::default()
    }
}

fn adb_settings_path(app: &crate::ProfileApp) -> PathBuf {
    profile_data_dir(app).join("adb_settings.json")
}

pub(crate) fn load_adb_device_settings(
    root: &Path,
) -> Result<AdbDeviceSettings, String> {
    let path = root.join("adb_settings.json");
    let value: serde_json::Value = read_json_or_default(&path, "ADB 设置")?;
    Ok(adb_device_settings_from_value(&value))
}

pub(crate) fn save_adb_device_settings(
    app: &crate::ProfileApp,
    settings: &AdbDeviceSettings,
) -> Result<(), String> {
    let path = adb_settings_path(app);
    write_json_atomic(&path, settings, "ADB 设置")
}

fn server_settings_path(app: &crate::ProfileApp) -> PathBuf {
    profile_data_dir(app).join("server_settings.json")
}

fn update_check_settings_path(app: &crate::ProfileApp) -> PathBuf {
    crate::paths::app_data_dir(app).join("update_check_settings.json")
}

fn recognition_settings_path(app: &crate::ProfileApp) -> PathBuf {
    profile_data_dir(app).join("recognition_settings.json")
}

pub(crate) fn load_server_setting_from_root(root: &Path, fallback: Server) -> Result<Server, String> {
    let path = root.join("server_settings.json");
    let value: serde_json::Value = read_json_or_default(&path, "服务器设置")?;
    if value.is_null() {
        return Ok(fallback);
    }
    let server = value
        .get("server")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("服务器设置缺少 server 字段（{}）", path.display()))?;
    Server::from_str(server)
}

pub(crate) fn load_recognition_settings(
    root: &Path,
) -> Result<RecognitionSettings, String> {
    let path = root.join("recognition_settings.json");
    let settings: RecognitionSettings = read_json_or_default(&path, "识别设置")?;
    Ok(RecognitionSettings {
        command_code_mode: settings.command_code_mode,
        noble_phantasm_detection_mode: settings.noble_phantasm_detection_mode,
        support_ce_threshold: normalize_support_ce_threshold(settings.support_ce_threshold)?,
        support_ce_full_gate_threshold: normalize_support_ce_full_gate_threshold(
            settings.support_ce_full_gate_threshold,
        )?,
        support_mlb_icon_threshold: normalize_support_icon_threshold(
            settings.support_mlb_icon_threshold,
            "满破图标阈值",
        )?,
        support_bond_icon_threshold: normalize_support_icon_threshold(
            settings.support_bond_icon_threshold,
            "牵绊图标阈值",
        )?,
        stop_on_bond_level_up: settings.stop_on_bond_level_up && !settings.stop_on_bond_max_level,
        stop_on_bond_max_level: settings.stop_on_bond_max_level,
        auto_capture_bond_level_up: settings.auto_capture_bond_level_up,
        verify_skill_activation: settings.verify_skill_activation,
        enable_extra_class_filter: settings.enable_extra_class_filter,
        support_full_list_ocr_fallback: settings.support_full_list_ocr_fallback,
        unknown_screen_timeout_count: normalize_unknown_screen_timeout_count(
            settings.unknown_screen_timeout_count,
            "识别超时次数",
        )?,
        ap_recovery_confirm_wait_ms: normalize_ap_recovery_confirm_wait_ms(
            settings.ap_recovery_confirm_wait_ms,
        )?,
        auto_friend_request: settings.auto_friend_request,
    })
}

fn save_recognition_settings(
    app: &crate::ProfileApp,
    settings: &RecognitionSettings,
) -> Result<(), String> {
    let path = recognition_settings_path(app);
    write_json_atomic(&path, settings, "识别设置")
}

fn load_last_update_check_date(app: &crate::ProfileApp) -> Result<Option<String>, String> {
    let path = update_check_settings_path(app);
    if !path.exists() {
        return Ok(None);
    }
    read_json_or_default(&path, "更新检查设置").map(Some)
}

#[tauri::command]
pub(crate) fn get_use_bluestack(_state: crate::ProfileState<Mutex<AdbDeviceSettings>>) -> bool {
    false
}

#[tauri::command]
pub(crate) fn set_use_bluestack(
    _app: crate::ProfileApp,
    _state: crate::ProfileState<Mutex<AdbDeviceSettings>>,
    _value: bool,
) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub(crate) fn get_server(state: crate::ProfileState<Mutex<Server>>) -> Server {
    *state.lock().unwrap()
}

#[tauri::command]
pub(crate) fn get_recognition_settings(
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
) -> RecognitionSettings {
    *state.lock().unwrap()
}

#[tauri::command]
pub(crate) fn set_command_code_mode(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: CommandCodeMode,
) -> Result<RecognitionSettings, String> {
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.command_code_mode = value
    })
}

#[tauri::command]
pub(crate) fn set_noble_phantasm_detection_mode(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: NoblePhantasmDetectionMode,
) -> Result<RecognitionSettings, String> {
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.noble_phantasm_detection_mode = value;
    })
}

#[tauri::command]
pub(crate) fn set_support_ce_threshold(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: f64,
) -> Result<RecognitionSettings, String> {
    let value = normalize_support_ce_threshold(value)?;
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.support_ce_threshold = value;
    })
}

#[tauri::command]
pub(crate) fn set_support_ce_full_gate_threshold(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: f64,
) -> Result<RecognitionSettings, String> {
    let value = normalize_support_ce_full_gate_threshold(value)?;
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.support_ce_full_gate_threshold = value;
    })
}

#[tauri::command]
pub(crate) fn set_support_mlb_icon_threshold(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: f64,
) -> Result<RecognitionSettings, String> {
    let value = normalize_support_icon_threshold(value, "满破图标阈值")?;
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.support_mlb_icon_threshold = value;
    })
}

#[tauri::command]
pub(crate) fn set_support_bond_icon_threshold(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: f64,
) -> Result<RecognitionSettings, String> {
    let value = normalize_support_icon_threshold(value, "牵绊图标阈值")?;
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.support_bond_icon_threshold = value;
    })
}

#[tauri::command]
pub(crate) fn set_stop_on_bond_level_up(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: bool,
) -> Result<RecognitionSettings, String> {
    update_recognition_settings(&app, state.inner(), |settings| {
        apply_stop_on_bond_level_up(settings, value);
    })
}

#[tauri::command]
pub(crate) fn set_stop_on_bond_max_level(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: bool,
) -> Result<RecognitionSettings, String> {
    update_recognition_settings(&app, state.inner(), |settings| {
        apply_stop_on_bond_max_level(settings, value);
    })
}

#[tauri::command]
pub(crate) fn set_auto_capture_bond_level_up(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: bool,
) -> Result<RecognitionSettings, String> {
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.auto_capture_bond_level_up = value;
    })
}

#[tauri::command]
pub(crate) fn open_bond_level_up_screenshot_folder(app: crate::ProfileApp) -> Result<(), String> {
    let dir = bond_level_up_screenshot_dir(&app);
    fs::create_dir_all(&dir).map_err(|err| format!("创建牵绊升级截图目录失败: {err}"))?;
    app.opener()
        .open_path(dir.to_string_lossy().into_owned(), None::<String>)
        .map_err(|err| format!("打开牵绊升级截图目录失败: {err}"))
}

#[tauri::command]
pub(crate) fn set_verify_skill_activation(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: bool,
) -> Result<RecognitionSettings, String> {
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.verify_skill_activation = value;
    })
}

#[tauri::command]
pub(crate) fn set_enable_extra_class_filter(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: bool,
) -> Result<RecognitionSettings, String> {
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.enable_extra_class_filter = value;
    })
}

#[tauri::command]
pub(crate) fn set_support_full_list_ocr_fallback(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: bool,
) -> Result<RecognitionSettings, String> {
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.support_full_list_ocr_fallback = value;
    })
}

#[tauri::command]
pub(crate) fn set_auto_friend_request(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: bool,
) -> Result<RecognitionSettings, String> {
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.auto_friend_request = value;
    })
}

#[tauri::command]
pub(crate) fn set_ap_recovery_confirm_wait_ms(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: u32,
) -> Result<RecognitionSettings, String> {
    let value = normalize_ap_recovery_confirm_wait_ms(value)?;
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.ap_recovery_confirm_wait_ms = value;
    })
}

#[tauri::command]
pub(crate) fn set_unknown_screen_timeout_count(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<RecognitionSettings>>,
    value: u32,
) -> Result<RecognitionSettings, String> {
    let value = normalize_unknown_screen_timeout_count(value, "识别超时次数")?;
    update_recognition_settings(&app, state.inner(), |settings| {
        settings.unknown_screen_timeout_count = value;
    })
}

#[tauri::command]
pub(crate) async fn run_startup_migration(
    app: crate::ProfileApp,
    status: tauri::State<'_, StartupMigrationStatus>,
) -> Result<StartupMigrationStatus, String> {
    if let Err(err) = crate::battle_statistics::initialize(&app) {
        eprintln!("[battle-statistics] {err}");
    }
    Ok(status.inner().clone())
}

mod debug_settings;
mod update_notes;
pub(crate) use debug_settings::*;
mod touch_control;
pub(crate) use touch_control::*;

#[cfg(test)]
mod tests;

#[tauri::command]
pub(crate) fn set_server(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<Server>>,
    coordinator: crate::ProfileState<DeviceOperationCoordinator>,
    debug_state: crate::ProfileState<debug::DebugSidecar>,
    value: Server,
) -> Result<(), String> {
    // Refuse to flip mid-run: the runner cached templates / OCR model /
    // localized servant metadata for the *previous* server when it spawned;
    // changing the global setting now would silently desync those caches.
    coordinator
        .require_idle()
        .map_err(|_| "自动化正在运行中，请先停止后再切换服务器".to_string())?;

    save_server(
        &server_settings_path(&app),
        &state,
        &app.state::<super::pinned_support::PendingCapture>(),
        value,
    )?;
    let _ = app.emit("packet-capture-context-changed", ());
    crate::profiles::windows::profile_changed(&app);

    // Tear down any idle sidecar so the next debug or automation call
    // respawns it with the new server's templates / OCR model.
    {
        let mut guard = debug_state.0.lock().unwrap();
        guard.take();
    }

    Ok(())
}

fn save_server(
    path: &Path,
    state: &Mutex<Server>,
    pending: &super::pinned_support::PendingCapture,
    value: Server,
) -> Result<(), String> {
    let json = serde_json::json!({ "server": value.to_string() });
    write_json_atomic(path, &json, "服务器设置")?;
    let mut server = state.lock().unwrap();
    *server = value;
    if value != Server::Cn {
        pending.clear();
    }
    Ok(())
}

#[test]
fn failed_server_switch_keeps_pinned_support_visible() {
    use crate::pinned_support::{test_target, PinnedSupports};
    let tmp = tempfile::tempdir().unwrap();
    let state = Mutex::new(Server::Cn);
    let pending = super::pinned_support::PendingCapture::default();
    let pins = PinnedSupports::default();
    let profile = uuid::Uuid::new_v4();
    pins.replace(profile, "a".into(), test_target());
    let visible = || pins.get(profile, "a", *state.lock().unwrap()).is_some();
    // The destination is a directory so the atomic write cannot be committed.
    assert!(save_server(tmp.path(), &state, &pending, Server::Jp).is_err());
    assert!(visible());
    for server in [Server::Jp, Server::Tw, Server::Cn] {
        save_server(&tmp.path().join("server.json"), &state, &pending, server).unwrap();
        assert_eq!(visible(), server == Server::Cn);
    }
}

#[tauri::command]
pub(crate) async fn check_application_update(
    webview: tauri::Webview,
) -> Result<Option<ApplicationUpdateMetadata>, String> {
    use tauri::Manager;

    if !crate::profiles::windows::is_account_window(webview.label()) {
        return Err("请从账号窗口检查应用更新".into());
    }
    let update = crate::platform::application_updater(&webview)
        .map_err(|error| error.to_string())?
        .check()
        .await
        .map_err(|error| error.to_string())?;
    Ok(update.map(|update| ApplicationUpdateMetadata {
        current_version: update.current_version.clone(),
        version: update.version.clone(),
        body: update_notes::format_update_notes(
            &update.current_version,
            &update.version,
            update.body.as_deref(),
            &update.raw_json["releaseHistory"],
        ),
        raw_json: update.raw_json.clone(),
        rid: webview.resources_table().add(update),
    }))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ApplicationUpdateMetadata {
    rid: tauri::ResourceId,
    current_version: String,
    version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<String>,
    raw_json: serde_json::Value,
}

#[tauri::command]
pub(crate) fn should_check_updates_today(
    app: crate::ProfileApp,
    today: String,
) -> Result<bool, String> {
    Ok(load_last_update_check_date(&app)?.as_deref() != Some(today.as_str()))
}

#[tauri::command]
pub(crate) fn mark_update_checked_today(app: crate::ProfileApp, date: String) -> Result<(), String> {
    let path = update_check_settings_path(&app);
    write_json_atomic(&path, &date, "更新检查设置")
}
