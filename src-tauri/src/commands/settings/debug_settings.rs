//! Application debug settings persistence and IPC commands for dev and Beta builds.

use super::update_persisted_state;
use crate::paths::profile_data_dir;
use crate::storage::{read_json_or_default, write_json_atomic};
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImageRecognitionDebugMode {
    Enabled,
    Shadow,
    #[default]
    Disabled,
}

impl ImageRecognitionDebugMode {
    pub(crate) fn as_sidecar_value(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::Shadow => "shadow",
            Self::Disabled => "disabled",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugSettings {
    #[serde(default)]
    pub image_recognition_debug_mode: ImageRecognitionDebugMode,
    #[serde(default)]
    pub sequence_recognition_debug_mode: ImageRecognitionDebugMode,
    #[serde(default)]
    pub auto_capture_battle_before_attack: bool,
    #[serde(default)]
    pub auto_capture_battle_result_loot: bool,
    #[serde(default)]
    pub auto_capture_skill_use_probe: bool,
    #[serde(default)]
    pub auto_capture_unrecognized_critical_chance: bool,
    #[serde(default)]
    pub simulate_stuck_attack_selection: bool,
}

pub(crate) fn load_debug_settings(root: &Path) -> Result<DebugSettings, String> {
    load_profile_debug_settings(root, current_build_allows_debug_settings())
}

fn load_profile_debug_settings(
    root: &Path,
    allow_debug_settings: bool,
) -> Result<DebugSettings, String> {
    let path = root.join("debug_settings.json");
    let settings = read_json_or_default(&path, "调试设置")?;
    Ok(debug_settings_for_runtime(settings, allow_debug_settings))
}

fn save_debug_settings(root: &Path, settings: &DebugSettings) -> Result<(), String> {
    let path = root.join("debug_settings.json");
    write_json_atomic(&path, settings, "调试设置")
}

fn current_build_allows_debug_settings() -> bool {
    build_allows_debug_settings(cfg!(debug_assertions), env!("CARGO_PKG_VERSION_PRE"))
}

fn build_allows_debug_settings(debug_assertions: bool, prerelease: &str) -> bool {
    debug_assertions
        || prerelease.strip_prefix("beta.").is_some_and(|build| {
            matches!(build.as_bytes().first(), Some(b'1'..=b'9'))
                && build.bytes().all(|digit| digit.is_ascii_digit())
        })
}

fn debug_settings_for_runtime(
    settings: DebugSettings,
    allow_debug_settings: bool,
) -> DebugSettings {
    if allow_debug_settings {
        settings
    } else {
        DebugSettings::default()
    }
}

fn update_debug_settings(
    app: &crate::ProfileApp,
    state: &Mutex<DebugSettings>,
    update: impl FnOnce(&mut DebugSettings),
) -> Result<DebugSettings, String> {
    update_profile_debug_settings(
        &profile_data_dir(app),
        state,
        current_build_allows_debug_settings(),
        update,
    )
}

fn update_profile_debug_settings(
    root: &Path,
    state: &Mutex<DebugSettings>,
    allow_debug_settings: bool,
    update: impl FnOnce(&mut DebugSettings),
) -> Result<DebugSettings, String> {
    update_persisted_state(
        state,
        |settings| {
            update(settings);
            *settings = debug_settings_for_runtime(*settings, allow_debug_settings);
        },
        |settings| save_debug_settings(root, settings),
    )
}

#[tauri::command]
pub(crate) fn get_debug_settings(
    state: crate::ProfileState<Mutex<DebugSettings>>,
) -> DebugSettings {
    debug_settings_for_runtime(
        *state.lock().unwrap(),
        current_build_allows_debug_settings(),
    )
}

#[tauri::command]
pub(crate) fn set_auto_capture_battle_result_loot(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<DebugSettings>>,
    value: bool,
) -> Result<DebugSettings, String> {
    update_debug_settings(&app, state.inner(), |settings| {
        *settings = debug_settings_with_auto_capture_battle_result_loot(*settings, value);
    })
}

fn debug_settings_with_auto_capture_battle_result_loot(
    mut settings: DebugSettings,
    value: bool,
) -> DebugSettings {
    settings.auto_capture_battle_result_loot = value;
    settings
}

fn debug_settings_with_image_recognition_debug_mode(
    mut settings: DebugSettings,
    value: ImageRecognitionDebugMode,
) -> DebugSettings {
    settings.image_recognition_debug_mode = value;
    settings
}

fn debug_settings_with_sequence_recognition_debug_mode(
    mut settings: DebugSettings,
    value: ImageRecognitionDebugMode,
) -> DebugSettings {
    settings.sequence_recognition_debug_mode = value;
    settings
}

fn debug_settings_with_auto_capture_battle_before_attack(
    mut settings: DebugSettings,
    value: bool,
) -> DebugSettings {
    settings.auto_capture_battle_before_attack = value;
    settings
}

fn debug_settings_with_auto_capture_skill_use_probe(
    mut settings: DebugSettings,
    value: bool,
) -> DebugSettings {
    settings.auto_capture_skill_use_probe = value;
    settings
}

fn debug_settings_with_auto_capture_unrecognized_critical_chance(
    mut settings: DebugSettings,
    value: bool,
) -> DebugSettings {
    settings.auto_capture_unrecognized_critical_chance = value;
    settings
}

fn debug_settings_with_simulate_stuck_attack_selection(
    mut settings: DebugSettings,
    value: bool,
) -> DebugSettings {
    settings.simulate_stuck_attack_selection = value;
    settings
}

#[tauri::command]
pub(crate) fn set_auto_capture_battle_before_attack(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<DebugSettings>>,
    value: bool,
) -> Result<DebugSettings, String> {
    update_debug_settings(&app, state.inner(), |settings| {
        *settings = debug_settings_with_auto_capture_battle_before_attack(*settings, value);
    })
}

#[tauri::command]
pub(crate) fn set_image_recognition_debug_mode(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<DebugSettings>>,
    value: ImageRecognitionDebugMode,
) -> Result<DebugSettings, String> {
    update_debug_settings(&app, state.inner(), |settings| {
        *settings = debug_settings_with_image_recognition_debug_mode(*settings, value);
    })
}

#[tauri::command]
pub(crate) fn set_sequence_recognition_debug_mode(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<DebugSettings>>,
    value: ImageRecognitionDebugMode,
) -> Result<DebugSettings, String> {
    update_debug_settings(&app, state.inner(), |settings| {
        *settings = debug_settings_with_sequence_recognition_debug_mode(*settings, value);
    })
}

#[tauri::command]
pub(crate) fn set_auto_capture_skill_use_probe(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<DebugSettings>>,
    value: bool,
) -> Result<DebugSettings, String> {
    update_debug_settings(&app, state.inner(), |settings| {
        *settings = debug_settings_with_auto_capture_skill_use_probe(*settings, value);
    })
}

#[tauri::command]
pub(crate) fn set_auto_capture_unrecognized_critical_chance(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<DebugSettings>>,
    value: bool,
) -> Result<DebugSettings, String> {
    update_debug_settings(&app, state.inner(), |settings| {
        *settings = debug_settings_with_auto_capture_unrecognized_critical_chance(*settings, value);
    })
}

#[tauri::command]
pub(crate) fn set_simulate_stuck_attack_selection(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<DebugSettings>>,
    value: bool,
) -> Result<DebugSettings, String> {
    update_debug_settings(&app, state.inner(), |settings| {
        *settings = debug_settings_with_simulate_stuck_attack_selection(*settings, value);
    })
}

fn take_simulate_stuck_attack_selection(
    state: &Mutex<DebugSettings>,
    persist: impl FnOnce(&DebugSettings) -> Result<(), String>,
) -> Result<bool, String> {
    let mut guard = state.lock().unwrap();
    let current = debug_settings_for_runtime(*guard, current_build_allows_debug_settings());
    if !current.simulate_stuck_attack_selection {
        return Ok(false);
    }

    let next = debug_settings_with_simulate_stuck_attack_selection(current, false);
    persist(&next)?;
    *guard = next;
    Ok(true)
}

pub(crate) fn consume_simulate_stuck_attack_selection(
    app: &crate::ProfileApp,
) -> Result<bool, String> {
    let state = app.state::<Mutex<DebugSettings>>();
    take_simulate_stuck_attack_selection(state.inner(), |next| {
        save_debug_settings(&profile_data_dir(app), next)
    })
}

#[cfg(test)]
mod tests;
