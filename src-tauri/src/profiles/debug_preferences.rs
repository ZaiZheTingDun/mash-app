use super::{Profile, Profiles};
use crate::paths::profile_data_dir;
use crate::storage::{read_json_or_default, write_json_atomic};
use serde_json::{Map, Value};
use tauri::Manager;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DebugPagePreferences {
    saved: Option<Map<String, Value>>,
    use_legacy_preferences: bool,
}

#[tauri::command]
pub(crate) fn load_debug_page_preferences(
    app: tauri::AppHandle,
) -> Result<DebugPagePreferences, String> {
    let saved = read_json_or_default(
        &profile_data_dir(&app).join("debug-page.json"),
        "CV 调试页面设置",
    )?;
    let use_legacy_preferences =
        app.state::<Profiles>().default_profile()?.id == app.state::<Profile>().id;
    Ok(DebugPagePreferences {
        saved,
        use_legacy_preferences,
    })
}

#[tauri::command]
pub(crate) fn save_debug_page_preferences(
    app: tauri::AppHandle,
    preferences: Map<String, Value>,
) -> Result<(), String> {
    write_json_atomic(
        &profile_data_dir(&app).join("debug-page.json"),
        &preferences,
        "CV 调试页面设置",
    )
}
