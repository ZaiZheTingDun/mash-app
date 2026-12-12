//! Persisted application UI preferences and their Tauri commands.

use super::*;
use crate::commands::runtime::resolve_mystic_code_assets_dir;
use crate::profiles::windows::debug_window_label;
use tauri::{Emitter, EventTarget};

pub(crate) const DEFAULT_HOME_MASTER_FIGURE_ID: u32 = 470;

fn home_master_figure_exists(root: &Path, id: u32) -> bool {
    let code_dir = root.join(id.to_string());
    code_dir.join("master-figure-female.png").is_file()
        && code_dir.join("master-figure-male.png").is_file()
}

pub(crate) fn read_app_ui_settings_from_path(path: &Path) -> Result<AppUiSettings, String> {
    read_json_or_default(path, "界面设置")
}

pub(crate) fn write_app_ui_settings_to_path(
    path: &Path,
    settings: &AppUiSettings,
) -> Result<(), String> {
    write_json_atomic(path, settings, "界面设置")
}

pub(crate) fn update_app_ui_settings(
    app: &crate::ProfileApp,
    state: &Mutex<AppUiSettings>,
    update: impl FnOnce(&mut AppUiSettings),
) -> Result<AppUiSettings, String> {
    update_app_ui_settings_at(&app_ui_settings_path(app), state, update)
}

pub(crate) fn update_app_ui_settings_at(
    path: &Path,
    state: &Mutex<AppUiSettings>,
    update: impl FnOnce(&mut AppUiSettings),
) -> Result<AppUiSettings, String> {
    update_app_ui_settings_if(
        state,
        |_, next| {
            update(next);
            true
        },
        |settings| write_app_ui_settings_to_path(path, settings),
    )
}

/// Decide whether to save against the same locked snapshot we update.
/// Publish to memory only after the atomic write has succeeded.
pub(super) fn update_app_ui_settings_if(
    state: &Mutex<AppUiSettings>,
    update: impl FnOnce(&AppUiSettings, &mut AppUiSettings) -> bool,
    write: impl FnOnce(&AppUiSettings) -> Result<(), String>,
) -> Result<AppUiSettings, String> {
    let mut guard = state.lock().map_err(|error| error.to_string())?;
    let mut next = guard.clone();
    if update(&guard, &mut next) {
        write(&next)?;
        *guard = next;
    }
    Ok(guard.clone())
}

#[tauri::command]
pub(crate) fn get_active_project_id(
    state: crate::ProfileState<Mutex<AppUiSettings>>,
) -> Option<String> {
    state.lock().unwrap().active_project_id.clone()
}

#[tauri::command]
pub(crate) fn set_active_project_id(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AppUiSettings>>,
    active_project_id: Option<String>,
) -> Result<(), String> {
    update_app_ui_settings(&app, state.inner(), |settings| {
        settings.active_project_id = active_project_id;
    })?;
    Ok(())
}

#[tauri::command]
pub(crate) fn get_app_theme(state: crate::ProfileState<Mutex<AppUiSettings>>) -> Option<String> {
    state
        .lock()
        .unwrap()
        .theme
        .clone()
        .filter(|theme| theme == "light" || theme == "dark" || theme == "system")
}

#[tauri::command]
pub(crate) fn set_app_theme(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AppUiSettings>>,
    theme: String,
) -> Result<(), String> {
    if theme != "light" && theme != "dark" && theme != "system" {
        return Err(format!("invalid app theme: {theme}"));
    }
    update_app_ui_settings(&app, state.inner(), |settings| {
        settings.theme = Some(theme);
    })?;
    Ok(())
}

#[tauri::command]
pub(crate) fn get_app_color_theme(
    state: crate::ProfileState<Mutex<AppUiSettings>>,
) -> Result<crate::paths::AppColorTheme, String> {
    Ok(state.lock().map_err(|err| err.to_string())?.color_theme)
}

#[tauri::command]
pub(crate) fn set_app_color_theme(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AppUiSettings>>,
    value: crate::paths::AppColorTheme,
) -> Result<crate::paths::AppColorTheme, String> {
    let saved = update_app_ui_settings(&app, state.inner(), |settings| {
        settings.color_theme = value;
    })?;
    Ok(saved.color_theme)
}

#[tauri::command]
pub(crate) fn get_app_font_scale(
    state: crate::ProfileState<Mutex<AppUiSettings>>,
) -> Result<AppFontScale, String> {
    Ok(state.lock().map_err(|err| err.to_string())?.font_scale)
}

#[tauri::command]
pub(crate) fn set_app_font_scale(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AppUiSettings>>,
    value: AppFontScale,
) -> Result<AppFontScale, String> {
    save_app_font_scale(
        &app_ui_settings_path(&app),
        state.inner(),
        app.label(),
        value,
        |target, event, scale| app.emit_to(target, event, scale),
    )
}

fn save_app_font_scale(
    path: &Path,
    state: &Mutex<AppUiSettings>,
    account_label: &str,
    value: AppFontScale,
    emit: impl FnOnce(EventTarget, &str, AppFontScale) -> tauri::Result<()>,
) -> Result<AppFontScale, String> {
    let saved = update_app_ui_settings_at(path, state, |s| s.font_scale = value)?;
    let target = EventTarget::webview_window(debug_window_label(account_label));
    if let Err(error) = emit(target, "app-font-scale-changed", saved.font_scale) {
        eprintln!("[settings] 通知调试画布更新字号失败：{error}");
    }
    Ok(saved.font_scale)
}

#[tauri::command]
pub(crate) fn get_battle_start_panel(
    state: crate::ProfileState<Mutex<AppUiSettings>>,
) -> crate::paths::BattleStartPanel {
    state.lock().unwrap().battle_start_panel
}

#[tauri::command]
pub(crate) fn set_battle_start_panel(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AppUiSettings>>,
    value: crate::paths::BattleStartPanel,
) -> Result<crate::paths::BattleStartPanel, String> {
    update_app_ui_settings(&app, state.inner(), |settings| {
        settings.battle_start_panel = value;
    })?;
    Ok(value)
}

#[tauri::command]
pub(crate) fn get_servant_picker_settings(
    state: crate::ProfileState<Mutex<AppUiSettings>>,
) -> Result<ServantPickerSettings, String> {
    Ok(state.lock().map_err(|err| err.to_string())?.servant_picker)
}

#[tauri::command]
pub(crate) fn get_skill_editor_layout(
    state: crate::ProfileState<Mutex<AppUiSettings>>,
) -> Result<crate::paths::SkillEditorLayout, String> {
    Ok(state
        .lock()
        .map_err(|err| err.to_string())?
        .skill_editor_layout)
}

#[tauri::command]
pub(crate) fn set_skill_editor_layout(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AppUiSettings>>,
    value: crate::paths::SkillEditorLayout,
) -> Result<crate::paths::SkillEditorLayout, String> {
    let saved = update_app_ui_settings(&app, state.inner(), |settings| {
        settings.skill_editor_layout = value;
    })?;
    Ok(saved.skill_editor_layout)
}

#[tauri::command]
pub(crate) fn update_servant_picker_settings(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AppUiSettings>>,
    action: ServantPickerAction,
) -> Result<ServantPickerSettings, String> {
    let saved = update_app_ui_settings(&app, state.inner(), |settings| {
        settings.servant_picker.apply(action);
    })?;
    Ok(saved.servant_picker)
}

#[tauri::command]
pub(crate) fn get_mystic_code_gender(
    state: crate::ProfileState<Mutex<AppUiSettings>>,
) -> crate::paths::MysticCodeGender {
    state.lock().unwrap().mystic_code_gender
}

#[tauri::command]
pub(crate) fn set_mystic_code_gender(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AppUiSettings>>,
    value: crate::paths::MysticCodeGender,
) -> Result<crate::paths::MysticCodeGender, String> {
    update_app_ui_settings(&app, state.inner(), |settings| {
        settings.mystic_code_gender = value;
    })?;
    Ok(value)
}

#[tauri::command]
pub(crate) fn get_home_master_figure_id(state: crate::ProfileState<Mutex<AppUiSettings>>) -> u32 {
    state
        .lock()
        .unwrap()
        .home_master_figure_id
        .unwrap_or(DEFAULT_HOME_MASTER_FIGURE_ID)
}

#[tauri::command]
pub(crate) fn set_home_master_figure_id(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AppUiSettings>>,
    id: u32,
) -> Result<u32, String> {
    let root =
        resolve_mystic_code_assets_dir(&app).ok_or_else(|| "未找到御主立绘资源目录".to_string())?;
    if !home_master_figure_exists(&root, id) {
        return Err(format!("未找到御主立绘 {id}"));
    }
    update_app_ui_settings(&app, state.inner(), |settings| {
        settings.home_master_figure_id = Some(id);
    })?;
    Ok(id)
}

#[cfg(test)]
mod font_scale_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_stored_font_scale_recovers_from_missing_or_invalid_values() {
        let mut legacy = json!({"theme": "dark", "colorTheme": "gold", "activeProjectId": "team"});
        let settings: AppUiSettings = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(json!(settings.font_scale), 100);
        assert_eq!(json!(AppUiSettings::default().font_scale), 100);

        for invalid in [
            json!(0),
            json!(120),
            json!(-1),
            json!(110.5),
            json!(256),
            json!("125"),
            json!(null),
            json!(true),
            json!([125]),
            json!({"value": 125}),
        ] {
            // The Tauri command takes AppFontScale directly and rejects these
            // arguments before reaching the save or notification steps.
            assert!(serde_json::from_value::<AppFontScale>(invalid.clone()).is_err());
            legacy["fontScale"] = invalid;
            let settings: AppUiSettings = serde_json::from_value(legacy.clone()).unwrap();
            assert_eq!(json!(settings.font_scale), 100);
            assert_eq!(settings.theme.as_deref(), Some("dark"));
            assert_eq!(settings.color_theme, AppColorTheme::Gold);
            assert_eq!(settings.active_project_id.as_deref(), Some("team"));
        }
    }

    #[test]
    fn saves_numeric_percent_before_notifying_only_the_profiles_debug_canvas() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app_ui_settings.json");
        fs::write(&path, r#"{"theme":"dark","activeProjectId":"team"}"#).unwrap();
        let state = Mutex::new(read_app_ui_settings_from_path(&path).unwrap());
        let profile = format!("profile-{}", uuid::Uuid::new_v4().simple());
        for percent in [110, 125, 150, 100] {
            let value: AppFontScale = serde_json::from_value(json!(percent)).unwrap();
            let mut notified = false;
            let saved =
                save_app_font_scale(&path, &state, &profile, value, |target, event, scale| {
                    assert_eq!(
                        target,
                        EventTarget::webview_window(format!("debug-canvas-{profile}"))
                    );
                    assert_eq!(event, "app-font-scale-changed");
                    assert_eq!(json!(scale), percent);
                    assert_eq!(state.lock().unwrap().font_scale, scale);
                    let file: serde_json::Value =
                        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                    assert_eq!(file["fontScale"], percent);
                    assert_eq!(file["theme"], "dark");
                    assert_eq!(file["activeProjectId"], "team");
                    notified = true;
                    Ok(())
                })
                .unwrap();
            assert!(notified);
            assert_eq!(json!(saved), percent);
            assert_eq!(
                read_app_ui_settings_from_path(&path).unwrap().font_scale,
                saved
            );
        }
    }

    #[test]
    fn a_failed_write_skips_notification_and_a_failed_notification_keeps_the_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app_ui_settings.json");
        let state = Mutex::new(AppUiSettings::default());
        let value = AppFontScale::try_from(125).unwrap();
        let saved = save_app_font_scale(&path, &state, "main", value, |target, _, _| {
            assert_eq!(target, EventTarget::webview_window("debug-canvas"));
            Err(std::io::Error::other("window closed").into())
        })
        .unwrap();
        assert_eq!(saved, value);

        let failed = save_app_font_scale(
            &path.join("invalid"),
            &state,
            "main",
            AppFontScale::default(),
            |_, _, _| panic!("should not notify"),
        );
        assert!(failed.is_err());
        assert_eq!(state.lock().unwrap().font_scale, value);
        assert_eq!(
            read_app_ui_settings_from_path(&path).unwrap().font_scale,
            value
        );
    }
}

#[cfg(test)]
mod servant_picker_tests {
    use super::*;

    #[test]
    fn legacy_preferences_default_to_list_and_medium_without_changing_other_settings() {
        let settings: AppUiSettings =
            serde_json::from_str(r#"{"theme":"dark","activeProjectId":"existing-project"}"#)
                .unwrap();
        assert_eq!(settings.servant_picker.layout, ServantPickerLayout::List);
        assert_eq!(
            settings.servant_picker.grid_size,
            ServantPickerGridSize::Medium
        );
        assert_eq!(settings.theme.as_deref(), Some("dark"));
        assert_eq!(
            settings.active_project_id.as_deref(),
            Some("existing-project")
        );
        let partial: AppUiSettings =
            serde_json::from_str(r#"{"servantPicker":{"layout":"grid"}}"#).unwrap();
        assert_eq!(partial.servant_picker.layout, ServantPickerLayout::Grid);
        assert_eq!(
            partial.servant_picker.grid_size,
            ServantPickerGridSize::Medium
        );
    }

    #[test]
    fn picker_actions_round_trip_on_disk_and_preserve_size_when_switching_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("app_ui_settings.json");
        let mut settings = AppUiSettings {
            theme: Some("dark".into()),
            ..Default::default()
        };
        for (action, layout, size) in [
            (ServantPickerAction::ToggleLayout, "grid", "medium"),
            (ServantPickerAction::CycleGridSize, "grid", "large"),
            (ServantPickerAction::ToggleLayout, "list", "large"),
            (ServantPickerAction::CycleGridSize, "list", "small"),
            (ServantPickerAction::CycleGridSize, "list", "medium"),
        ] {
            settings.servant_picker.apply(action);
            write_app_ui_settings_to_path(&path, &settings).unwrap();
            settings = read_app_ui_settings_from_path(&path).unwrap();
            let json = serde_json::to_value(&settings).unwrap();
            assert_eq!(
                json["servantPicker"],
                serde_json::json!({ "layout": layout, "gridSize": size })
            );
            assert_eq!(settings.theme.as_deref(), Some("dark"));
        }
        assert!(serde_json::from_str::<ServantPickerSettings>(r#"{"layout":"other"}"#).is_err());
        assert!(serde_json::from_str::<ServantPickerSettings>(r#"{"gridSize":"other"}"#).is_err());
        assert!(serde_json::from_str::<ServantPickerAction>(r#""other""#).is_err());
    }
}

#[cfg(test)]
mod home_master_figure_tests {
    use super::*;

    #[test]
    fn figure_selection_requires_both_gender_images() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("470");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("master-figure-female.png"), []).unwrap();
        assert!(!home_master_figure_exists(temp.path(), 470));
        std::fs::write(dir.join("master-figure-male.png"), []).unwrap();
        assert!(home_master_figure_exists(temp.path(), 470));
    }
}

#[cfg(test)]
mod skill_editor_layout_tests {
    use super::*;
    use crate::paths::SkillEditorLayout;

    #[test]
    fn layout_is_backward_compatible_and_round_trips_without_changing_preferences() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("ui.json");
        let mut settings: AppUiSettings =
            serde_json::from_str(r#"{"theme":"dark","activeProjectId":"team"}"#).unwrap();
        assert_eq!(settings.skill_editor_layout, SkillEditorLayout::Guided);
        for layout in [SkillEditorLayout::Simple, SkillEditorLayout::Guided] {
            settings.skill_editor_layout = layout;
            write_app_ui_settings_to_path(&path, &settings).unwrap();
            settings = read_app_ui_settings_from_path(&path).unwrap();
            assert_eq!(settings.skill_editor_layout, layout);
            assert_eq!(settings.theme.as_deref(), Some("dark"));
            assert_eq!(settings.active_project_id.as_deref(), Some("team"));
        }
        let json = serde_json::to_value(SkillEditorLayout::Simple).unwrap();
        assert_eq!(json, "simple");
        assert!(serde_json::from_str::<SkillEditorLayout>(r#""invalid""#).is_err());
    }
}
