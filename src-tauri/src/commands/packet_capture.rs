//! Independent Reqable preparation; no catalogs or CV runtime.
use crate::device_operation::{DeviceOperation, DeviceOperationCoordinator};
use crate::operation_log;
use crate::packet_capture::{
    self, CaptureAppList, CaptureClientContext, CaptureConfiguration, CaptureHistoryState,
    CaptureRecord, CaptureStarted, CaptureTargetStore, CertificateInstallation, HistoryStore,
    ResponseStatus, ResponseStore, StopIntent,
};
use crate::profiles::shared_resources::ProfileWork;
use crate::runner::LogLevel;
use std::sync::{Arc, Mutex};
use tauri_plugin_clipboard_manager::ClipboardExt;

pub(crate) mod import;
mod operation;
use operation::CaptureOperation;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PacketCaptureWorkspace {
    capture: ResponseStatus,
    history: CaptureHistoryState,
}

#[tauri::command]
pub(crate) async fn get_packet_capture_apps(
    app: crate::ProfileApp,
    server: crate::ProfileState<Mutex<crate::Server>>,
    coordinator: crate::ProfileState<DeviceOperationCoordinator>,
    responses: crate::ProfileState<ResponseStore>,
    targets: crate::ProfileState<CaptureTargetStore>,
) -> Result<CaptureAppList, String> {
    let connection = crate::device::manager::capture(&app)?;
    let lease = coordinator.reserve(DeviceOperation::ConfigurePacketCapture)?;
    responses.ensure_client_selection_allowed()?;
    let server = *server.lock().unwrap();
    let selected = connection.serial.clone();
    let targets = targets.inner().clone();
    let adb_path = connection.executable.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _session = connection;
        let _lease = lease;
        let result = targets.list(server, &adb_path, selected.as_deref());
        if let Some(warning) = targets.take_warning() {
            operation_log::emit(&app, LogLevel::Warn, warning);
        }
        result
    })
    .await
    .map_err(|_| "读取客户端列表失败".to_string())?
}

#[tauri::command]
pub(crate) async fn select_packet_capture_app(
    app: crate::ProfileApp,
    server: crate::Server,
    serial: String,
    package_name: String,
    server_state: crate::ProfileState<Mutex<crate::Server>>,
    coordinator: crate::ProfileState<DeviceOperationCoordinator>,
    responses: crate::ProfileState<ResponseStore>,
    targets: crate::ProfileState<CaptureTargetStore>,
) -> Result<CaptureAppList, String> {
    let connection = crate::device::manager::capture(&app)?;
    let lease = coordinator.reserve(DeviceOperation::ConfigurePacketCapture)?;
    responses.ensure_client_selection_allowed()?;
    if server != *server_state.lock().unwrap() {
        return Err("服务器已切换，请刷新客户端列表后重试".into());
    }
    let selected = connection.serial.clone();
    let targets = targets.inner().clone();
    let adb_path = connection.executable.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _session = connection;
        let _lease = lease;
        let result = targets.select(
            server,
            &adb_path,
            selected.as_deref(),
            &serial,
            &package_name,
        );
        if let Some(warning) = targets.take_warning() {
            operation_log::emit(&app, LogLevel::Warn, warning);
        }
        result
    })
    .await
    .map_err(|_| "选择客户端失败".to_string())?
}

#[tauri::command]
pub(crate) async fn setup_packet_capture(
    app: crate::ProfileApp,
    client_context: Option<CaptureClientContext>,
) -> Result<CaptureConfiguration, String> {
    let operation = CaptureOperation::reserve(&app, DeviceOperation::ConfigurePacketCapture)?;
    let log_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let target = operation.prepare(client_context.as_ref())?;
        let configured = packet_capture::setup(
            target.server,
            &target.package,
            &operation.adb_path,
            Some(&target.serial),
            &mut |level, message| {
                if operation.cancellation.is_cancelled() && level == LogLevel::Info {
                    return;
                }
                operation_log::emit(&log_app, level, message);
                if level == LogLevel::Info {
                    let _ = log_app.emit("packet-capture-setup-progress", message);
                }
            },
            &operation.cancellation,
        )?;
        operation
            .responses
            .set_warnings(configured.warnings.clone());
        Ok(configured)
    })
    .await
    .map_err(|error| {
        let message = format!("环境配置任务失败：{error}");
        operation_log::emit(&app, LogLevel::Warn, &message);
        message
    })?
}

#[tauri::command]
pub(crate) async fn get_packet_capture_workspace(
    app: crate::ProfileApp,
    responses: crate::ProfileState<ResponseStore>,
    history: crate::ProfileState<Arc<HistoryStore>>,
    work: crate::ProfileState<ProfileWork>,
) -> Result<PacketCaptureWorkspace, String> {
    let _connection = crate::device::manager::capture(&app)?;
    let lease = work.reserve_io()?;
    let responses = responses.inner().clone();
    let history = history.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        let capture = responses.snapshot();
        let history = history.sync(&capture)?;
        Ok(PacketCaptureWorkspace {
            capture: capture.status(),
            history,
        })
    })
    .await
    .map_err(|error| format!("读取抓包页面失败：{error}"))?
}

#[tauri::command]
pub(crate) async fn list_team_autofill_sources(
    server: crate::ProfileState<Mutex<crate::Server>>,
    history: crate::ProfileState<Arc<HistoryStore>>,
    work: crate::ProfileState<ProfileWork>,
) -> Result<Vec<packet_capture::AutofillSource>, String> {
    let lease = work.reserve_io()?;
    let server = *server.lock().unwrap();
    let history = history.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        history.autofill_sources(server)
    })
    .await
    .map_err(|error| format!("读取编队补全来源失败：{error}"))?
}

#[tauri::command]
pub(crate) async fn select_packet_capture_record(
    record_id: String,
    history: crate::ProfileState<Arc<HistoryStore>>,
    work: crate::ProfileState<ProfileWork>,
) -> Result<Arc<CaptureRecord>, String> {
    let lease = work.reserve_io()?;
    let history = history.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        history.record(&record_id)
    })
    .await
    .map_err(|error| format!("读取抓包记录失败：{error}"))?
}

#[tauri::command]
pub(crate) async fn delete_packet_capture_record(
    record_id: Option<String>,
    history: crate::ProfileState<Arc<HistoryStore>>,
    work: crate::ProfileState<ProfileWork>,
) -> Result<CaptureHistoryState, String> {
    let lease = work.reserve_io()?;
    let history = history.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        history.delete(record_id.as_deref())
    })
    .await
    .map_err(|error| format!("删除抓包记录失败：{error}"))?
}

#[tauri::command]
pub(crate) async fn copy_packet_capture_response(
    record_id: String,
    app: crate::ProfileApp,
    history: crate::ProfileState<Arc<HistoryStore>>,
) -> Result<(), String> {
    let lease = app.state::<ProfileWork>().reserve_io()?;
    let history = history.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let body = {
            let _lease = lease;
            history.body(&record_id)?
        };
        app.clipboard()
            .write_text(body)
            .map_err(|_| "复制失败，请重试".into())
    })
    .await
    .map_err(|error| format!("复制抓包响应失败：{error}"))?
}

#[tauri::command]
pub(crate) async fn export_packet_capture_response(
    record_id: String,
    app: crate::ProfileApp,
    history: crate::ProfileState<Arc<HistoryStore>>,
) -> Result<Option<String>, String> {
    let lease = app.state::<ProfileWork>().reserve_io()?;
    let history = history.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let record = {
            let _lease = lease;
            history.record(&record_id)?
        };
        let target = app
            .file_dialog()
            .set_title("导出抓包原始响应")
            .add_filter("文本文件", &["txt"])
            .set_file_name(record.export_file_name())
            .blocking_save_file();
        let Some(target) = target else {
            return Ok(None);
        };
        let target = target
            .into_path()
            .map_err(|error| format!("导出路径无效：{error}"))?;
        record.export_to(&target)?;
        Ok(Some(target.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|error| format!("导出抓包响应失败：{error}"))?
}

#[tauri::command]
pub(crate) async fn stop_packet_capture(app: crate::ProfileApp) -> Result<(), String> {
    stop_capture(app, StopIntent::Manual).await
}

pub(crate) async fn stop_capture(app: crate::ProfileApp, intent: StopIntent) -> Result<(), String> {
    let connection = crate::device::manager::capture(&app)?;
    let coordinator = app.state::<DeviceOperationCoordinator>().inner().clone();
    let responses = app.state::<ResponseStore>().inner().clone();
    let adb_path = connection.executable.clone();
    let log_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _session = connection;
        packet_capture::stop_task(
            &adb_path,
            &coordinator,
            &responses,
            intent,
            &mut |level, message| {
                operation_log::emit(&log_app, level, message);
            },
        )
    })
    .await
    .map_err(|error| {
        let message = format!("停止抓包任务失败：{error}");
        operation_log::emit(&app, LogLevel::Warn, &message);
        message
    })?
}

#[tauri::command]
pub(crate) async fn install_capture_certificate(
    app: crate::ProfileApp,
) -> Result<CertificateInstallation, String> {
    let operation = CaptureOperation::reserve(&app, DeviceOperation::InstallCaptureCertificate)?;
    tauri::async_runtime::spawn_blocking(move || {
        let target = operation.prepare(None)?;
        packet_capture::install(
            target.server,
            &target.package,
            &operation.adb_path,
            Some(&target.serial),
            &operation.cancellation,
        )
    })
    .await
    .map_err(|error| format!("证书安装任务失败：{error}"))?
}

#[tauri::command]
pub(crate) fn get_packet_capture_authorization(
    app: crate::ProfileApp,
    authorization: crate::ProfileState<packet_capture::AuthorizationStore>,
) -> Result<Option<packet_capture::AuthorizationPrompt>, String> {
    let _connection = crate::device::manager::capture(&app)?;
    Ok(authorization.prompt())
}

#[tauri::command]
pub(crate) fn submit_packet_capture_api_key(
    app: crate::ProfileApp,
    request_id: String,
    key: String,
    authorization: crate::ProfileState<packet_capture::AuthorizationStore>,
) -> Result<(), String> {
    let _connection = crate::device::manager::capture(&app)?;
    authorization.submit(&request_id, &key)
}

#[tauri::command]
pub(crate) async fn start_packet_capture(
    app: crate::ProfileApp,
    client_context: Option<CaptureClientContext>,
) -> Result<CaptureStarted, String> {
    let operation = CaptureOperation::reserve(&app, DeviceOperation::StartPacketCapture)?;
    let authorization = app
        .state::<packet_capture::AuthorizationStore>()
        .inner()
        .clone();
    let keys = packet_capture::ApiKeyStore::new(
        crate::paths::profile_data_dir(&app).join("packet-capture/api-keys.json"),
    );
    let jar_path = crate::resolve_scrcpy_jar(&app).unwrap_or_default();
    let log_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let target = operation.prepare(client_context.as_ref())?;
        let result = packet_capture::start_capture(
            target.server,
            &target.package,
            &operation.adb_path,
            Some(&target.serial),
            &operation.cancellation,
            &keys,
            &jar_path,
            &authorization,
            &mut |message| {
                if !operation.cancellation.is_cancelled() {
                    operation_log::emit(&log_app, LogLevel::Info, message);
                    let _ = log_app.emit("packet-capture-start-progress", message);
                }
            },
            &mut |message| {
                operation_log::emit_debug(&log_app, operation_log::DebugSource::App, message)
            },
        )?;
        operation.cancellation.check()?;
        if let Some(error) = result.game_launch_error() {
            operation_log::emit_debug(
                &log_app,
                operation_log::DebugSource::App,
                format!("自动启动游戏失败（{}）：{error}", target.package),
            );
        }
        let session = operation.lease.begin_capture_session()?;
        let generation = result.begin_response_watch(&operation.responses, Some(session));
        watch_profile_response(log_app.clone(), generation);
        operation_log::emit_debug(
            &log_app,
            operation_log::DebugSource::App,
            "抓包响应监听已就绪，等待新的登录响应",
        );
        Ok(result)
    })
    .await
    .map_err(|error| format!("抓包启动任务失败：{error}"))?
}

#[tauri::command]
pub(crate) async fn configure_packet_capture(
    app: crate::ProfileApp,
) -> Result<CaptureConfiguration, String> {
    let operation = CaptureOperation::reserve(&app, DeviceOperation::ConfigurePacketCapture)?;
    tauri::async_runtime::spawn_blocking(move || {
        let target = operation.prepare(None)?;
        let configured = packet_capture::configure(
            target.server,
            &target.package,
            &operation.adb_path,
            Some(&target.serial),
            &operation.cancellation,
        )?;
        operation
            .responses
            .set_warnings(configured.warnings.clone());
        Ok(configured)
    })
    .await
    .map_err(|error| format!("Reqable 配置任务失败：{error}"))?
}

fn watch_profile_response(app: crate::ProfileApp, generation: u64) {
    let Ok(connection) = crate::device::manager::capture(&app) else {
        return;
    };
    let responses = app.state::<ResponseStore>().inner().clone();
    let history = app.state::<Arc<HistoryStore>>().inner().clone();
    let adb_path = connection.executable.clone();
    tauri::async_runtime::spawn(async move {
        let _connection = connection;
        while let Some(watch_poll) = responses.begin_watch_poll(generation) {
            let responses = responses.clone();
            let history = history.clone();
            let adb_path = adb_path.clone();
            let app = app.clone();
            let poll = tauri::async_runtime::spawn_blocking(move || {
                let _watch_poll = watch_poll;
                let capture = responses.poll(generation, &adb_path, &mut |message| {
                    operation_log::emit_debug(&app, operation_log::DebugSource::App, message);
                });
                if let Err(error) = history.sync(&capture) {
                    operation_log::emit(&app, LogLevel::Warn, error);
                }
                responses.watch_delay(generation)
            })
            .await;
            match poll {
                Ok(Some(delay)) => tokio::time::sleep(delay).await,
                Ok(None) => break,
                Err(error) => {
                    eprintln!("[profile-capture] Response watcher failed: {error}");
                    break;
                }
            }
        }
    });
}
