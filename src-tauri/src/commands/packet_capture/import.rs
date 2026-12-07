use crate::packet_capture::{
    CaptureImportPreview, CaptureImportResult, CaptureImports, HistoryStore,
};
use crate::profiles::{shared_resources::ProfileWork, windows::current_profile};
use crate::{ProfileApp, Server};
use serde::Deserialize;
use std::sync::Arc;
use tauri_plugin_clipboard_manager::ClipboardExt;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CaptureImportSource {
    Clipboard,
    File,
}

#[tauri::command]
pub(crate) async fn begin_packet_capture_import(app: ProfileApp) -> Result<Uuid, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = app.state::<ProfileWork>().reserve_io()?;
        Ok(app.state::<CaptureImports>().begin())
    })
    .await
    .map_err(|_| "准备导入失败，请重试".to_string())?
}

#[tauri::command]
pub(crate) async fn preview_packet_capture_import(
    source: CaptureImportSource,
    preview_id: Uuid,
    app: ProfileApp,
) -> Result<Option<CaptureImportPreview>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let imports = app.state::<CaptureImports>();
        let result = read_preview(source, &app, &imports, preview_id);
        if !matches!(result, Ok(Some(_))) {
            imports.cancel(preview_id);
        }
        result
    })
    .await
    .map_err(|_| "读取抓包导入来源失败，请重试".to_string())?
}

fn read_preview(
    source: CaptureImportSource,
    app: &ProfileApp,
    imports: &CaptureImports,
    id: Uuid,
) -> Result<Option<CaptureImportPreview>, String> {
    imports.ensure_pending(id)?;
    let path = match source {
        CaptureImportSource::Clipboard => None,
        CaptureImportSource::File => {
            let Some(file) = app
                .file_dialog()
                .set_title("导入抓包响应")
                .blocking_pick_file()
            else {
                return Ok(None);
            };
            Some(file.into_path().map_err(|_| "请选择本地响应文件")?)
        }
    };
    imports.ensure_pending(id)?;
    let _lease = app.state::<ProfileWork>().reserve_io()?;
    let profile = current_profile(app.clone())?;
    let bytes = match path {
        Some(path) => imports.read_file(id, &path)?,
        None => app
            .clipboard()
            .read_text()
            .map_err(|_| "无法读取剪贴板文本，请复制响应体后重试")?
            .into_bytes(),
    };
    imports.preview(id, profile.name, bytes).map(Some)
}

#[tauri::command]
pub(crate) async fn cancel_packet_capture_import(
    app: ProfileApp,
    preview_id: Uuid,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<CaptureImports>().cancel(preview_id))
        .await
        .map_err(|_| "取消导入预览失败".to_string())
}

#[tauri::command]
pub(crate) async fn confirm_packet_capture_import(
    app: ProfileApp,
    preview_id: Uuid,
    server: Option<Server>,
) -> Result<CaptureImportResult, String> {
    let lease = app.state::<ProfileWork>().reserve_io()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        app.state::<CaptureImports>()
            .confirm(preview_id, server, &app.state::<Arc<HistoryStore>>())
    })
    .await
    .map_err(|_| "保存导入记录失败，请重试".to_string())?
}
