use crate::paths::{app_data_dir, profile_data_dir};
use crate::storage::{read_json_or_default, write_json_atomic};
use serde_json::{Map, Value};

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DebugPagePreferences {
    saved: Option<Map<String, Value>>,
    use_legacy_preferences: bool,
}

#[tauri::command]
pub(crate) fn load_debug_page_preferences(
    app: crate::ProfileApp,
) -> Result<DebugPagePreferences, String> {
    let saved = read_json_or_default(
        &profile_data_dir(&app).join("debug-page.json"),
        "CV 调试页面设置",
    )?;
    let use_legacy_preferences = profile_data_dir(&app) == app_data_dir(app.global());
    Ok(DebugPagePreferences {
        saved,
        use_legacy_preferences,
    })
}

#[tauri::command]
pub(crate) fn save_debug_page_preferences(
    app: crate::ProfileApp,
    preferences: Map<String, Value>,
) -> Result<(), String> {
    write_json_atomic(
        &profile_data_dir(&app).join("debug-page.json"),
        &preferences,
        "CV 调试页面设置",
    )
}
