use super::Profiles;
use tauri::{Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub(super) const LABEL: &str = "startup-recovery";

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StartupProfileRecovery {
    failed_profile_id: uuid::Uuid,
    error: String,
}

pub(crate) fn show(app: &tauri::AppHandle, error: String) -> Result<(), String> {
    let open_error = |detail: String| format!("{error}；打开账号恢复窗口失败：{detail}");
    let failed_profile_id = app
        .state::<Profiles>()
        .default_profile()
        .map_err(open_error)?
        .id;
    app.manage(StartupProfileRecovery {
        failed_profile_id,
        error: error.clone(),
    });
    WebviewWindowBuilder::new(
        app,
        LABEL,
        WebviewUrl::App("index.html#startup-recovery".into()),
    )
    .title("Mash · 账号恢复")
    .inner_size(480.0, 420.0)
    .min_inner_size(360.0, 280.0)
    .build()
    .map(|_| ())
    .map_err(|detail| open_error(detail.to_string()))
}

#[tauri::command]
pub(crate) fn get_startup_profile_recovery(
    window: WebviewWindow,
    recovery: tauri::State<'_, StartupProfileRecovery>,
) -> Result<StartupProfileRecovery, String> {
    if window.label() != LABEL {
        return Err("当前窗口无法读取账号恢复信息".into());
    }
    Ok(recovery.inner().clone())
}
