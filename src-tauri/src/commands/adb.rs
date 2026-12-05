//! ADB-facing IPC commands.
//!
//! This module owns direct ADB status checks, selected-device recovery,
//! and raw screenshot export. It stays separate from the lower-level adb module,
//! which contains the reusable device connection and input primitives.

use crate::adb;
use crate::commands::debug::DebugSidecar;
use crate::commands::emulator;
use crate::commands::settings::{save_adb_device_settings, AdbDeviceSettings};
use crate::device_operation::{DeviceOperation, DeviceOperationCoordinator, DeviceOperationLease};
use crate::paths::profile_data_dir;
use crate::platform;
use crate::profiles::shared_resources::ProfileWork;
use std::collections::HashSet;
use std::fs;
use std::net::Ipv6Addr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::Manager;

pub(crate) mod resolution;

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdbStatus {
    pub(crate) connected: bool,
    pub(crate) device_name: Option<String>,
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdbResetResult {
    serial: String,
    ok: bool,
    message: String,
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdbDevicePreview {
    pub(crate) serial: String,
    pub(crate) description: String,
    pub(crate) preview_path: String,
    pub(crate) selected: bool,
    pub(crate) selected_mumu: bool,
}

fn with_png_extension(path: PathBuf) -> PathBuf {
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        path
    } else {
        path.with_extension("png")
    }
}

#[tauri::command]
pub(crate) async fn save_adb_screenshot(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AdbDeviceSettings>>,
) -> Result<Option<String>, String> {
    let screenshot_path = {
        let _work = app.state::<ProfileWork>().reserve_io()?;
        let snapshot = state.lock().unwrap().clone();
        let mut adb_dev = adb::Adb::new(&app, snapshot.selected_adb_serial);
        adb_dev.connect_for_game()?;
        persist_auto_selected_serial(
            &app,
            &state,
            adb_dev.serial(),
            None,
            snapshot.selection_revision,
        )?;
        adb_dev.screenshot_to_file()?
    };

    let target = app
        .file_dialog()
        .add_filter("PNG", &["png"])
        .set_title("保存原始截图")
        .set_file_name("mash-screenshot.png")
        .blocking_save_file();

    let Some(target) = target else {
        let _ = fs::remove_file(&screenshot_path);
        return Ok(None);
    };
    let target = with_png_extension(target.into_path().map_err(|e| e.to_string())?);
    if let Err(err) = fs::copy(&screenshot_path, &target) {
        let _ = fs::remove_file(&screenshot_path);
        return Err(format!("failed to save screenshot: {err}"));
    }
    let _ = fs::remove_file(&screenshot_path);

    Ok(Some(target.to_string_lossy().into_owned()))
}

#[tauri::command]
pub(crate) async fn check_adb(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AdbDeviceSettings>>,
    debug_state: crate::ProfileState<DebugSidecar>,
) -> Result<Option<AdbStatus>, String> {
    let Ok(work) = app.state::<ProfileWork>().reserve_io() else {
        // A paused poll cannot say whether the device is still connected.
        return Ok(None);
    };
    // Keep ownership during the subprocess even if the IPC future is dropped,
    // and during the subsequent selection write if the caller is still alive.
    let work = Arc::new(work);
    let worker_work = work.clone();
    let adb_path = adb::resolve_adb_path(&app);
    let snapshot = state.lock().unwrap().clone();
    let mut deadline = None;
    let status = poll_adb_status(snapshot.selected_adb_serial, move |args| {
        let _work = &worker_work;
        // The entire devices/connect/devices sequence shares one five-second budget.
        let deadline = *deadline.get_or_insert_with(|| Instant::now() + Duration::from_secs(5));
        let remaining = deadline.checked_duration_since(Instant::now())?;
        let output =
            crate::platform::output_with_timeout(adb::adb_command(&adb_path).args(args), remaining)
                .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    })
    .await?;
    if let Some(serial) = status.device_name.as_deref() {
        let _ = persist_auto_selected_serial(
            &app,
            &state,
            Some(serial),
            Some(&debug_state),
            snapshot.selection_revision,
        );
    }

    Ok(Some(status))
}

// All ADB subprocess waits run on the blocking pool, including a reconnect
// when the preferred TCP device is missing. Online preferred devices need one query.
async fn poll_adb_status(
    selected_serial: Option<String>,
    mut run_adb: impl FnMut(&[&str]) -> Option<String> + Send + 'static,
) -> Result<AdbStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let select = |stdout: &str| {
            let devices = adb::Adb::ready_devices_from_output(stdout);
            adb::Adb::select_ready_serial(&devices, selected_serial.as_deref())
                .ok()
                .flatten()
        };
        let device_name = run_adb(&["devices", "-l"]).and_then(|stdout| {
            let online = select(&stdout);
            let preferred_tcp_missing = selected_serial.as_deref().is_some_and(|serial| {
                adb::Adb::is_tcp_serial(serial) && online.as_deref() != Some(serial)
            });
            if online.is_some() && !preferred_tcp_missing {
                return online;
            }
            let target = selected_serial.as_deref().unwrap_or(adb::BLUESTACKS_SERIAL);
            if !adb::Adb::is_tcp_serial(target) {
                return None;
            }
            run_adb(&["connect", target]);
            run_adb(&["devices", "-l"]).and_then(|stdout| select(&stdout))
        });
        AdbStatus {
            connected: device_name.is_some(),
            device_name,
        }
    })
    .await
    .map_err(|e| format!("ADB 状态检查任务失败: {e}"))
}

#[tauri::command]
pub(crate) fn get_selected_adb_device(
    state: crate::ProfileState<Mutex<AdbDeviceSettings>>,
) -> Option<String> {
    state.lock().unwrap().selected_adb_serial.clone()
}

#[tauri::command]
pub(crate) fn select_adb_device(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AdbDeviceSettings>>,
    debug_state: crate::ProfileState<DebugSidecar>,
    serial: String,
) -> Result<AdbStatus, String> {
    let serial = serial.trim().to_string();
    if serial.is_empty() {
        return Err("设备 serial 不能为空".into());
    }
    let _work = app.state::<ProfileWork>().reserve_io()?;
    let adb_path = adb::resolve_adb_path(&app);
    adb::Adb::connect_serial(&adb_path, &serial);
    let output = adb::adb_command(&adb_path)
        .args(["devices", "-l"])
        .output()
        .map_err(|e| format!("failed to run adb: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let devices = adb::Adb::ready_devices_from_output(&stdout);
    if !devices.iter().any(|device| device.serial == serial) {
        return Err(format!("ADB 设备不在线: {serial}"));
    }
    let changed = update_selected_serial(&state, &serial, None, |next| {
        save_adb_device_settings(&app, next)
    })?;
    if changed {
        let _ = app.emit("packet-capture-context-changed", ());
        stop_debug_stream(&debug_state);
        crate::commands::emulator::clear_other_override(&app);
    }
    Ok(AdbStatus {
        connected: true,
        device_name: Some(serial),
    })
}

fn manual_adb_endpoint(host: &str, port: &str) -> Result<String, String> {
    let port = port
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|&port| port != 0)
        .ok_or("请输入 1-65535 之间的端口号")?;
    let host = host.trim();
    let address = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host);
    let invalid_host = "请输入设备的 IP 地址或主机名，端口号请单独填写";
    if address.is_empty()
        || address.contains(['[', ']', '/', '\\', '@', '?', '#'])
        || address.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(invalid_host.into());
    }
    if address.contains(':') {
        let ip = address.split_once('%').map_or(address, |(ip, _)| ip);
        ip.parse::<Ipv6Addr>().map_err(|_| invalid_host)?;
        return Ok(format!("[{address}]:{port}"));
    }
    if host != address {
        return Err(invalid_host.into());
    }
    Ok(format!("{host}:{port}"))
}

fn check_adb_connect_response(
    serial: &str,
    exit_success: bool,
    stdout: &str,
    stderr: &str,
) -> Result<(), String> {
    let response = stdout.trim();
    // ADB can print a connection error to stdout and still exit successfully.
    if exit_success
        && ["connected to ", "already connected to "]
            .iter()
            .any(|prefix| response.starts_with(prefix))
    {
        return Ok(());
    }

    let (message, diagnostics) = if exit_success {
        (
            format!("无法确认 ADB 已连接 {serial}，可重新扫描设备或重试"),
            [response, stderr.trim()],
        )
    } else {
        (
            format!("adb connect {serial} 失败"),
            [stderr.trim(), response],
        )
    };
    match diagnostics.into_iter().find(|detail| !detail.is_empty()) {
        Some(detail) => Err(format!("{message}: {detail}")),
        None => Err(message),
    }
}

#[tauri::command]
pub(crate) async fn connect_adb_device(
    app: crate::ProfileApp,
    host: String,
    port: String,
) -> Result<String, String> {
    let serial = manual_adb_endpoint(&host, &port)?;
    let work = app.state::<ProfileWork>().reserve_io()?;
    let adb_path = adb::resolve_adb_path(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let _work = work;
        let output = platform::output_with_timeout(
            adb::adb_command(&adb_path).args(["connect", serial.as_str()]),
            Duration::from_secs(10),
        )
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::TimedOut => {
                format!("等待 ADB 连接 {serial} 超时，可重新扫描设备或重试")
            }
            _ => format!("无法运行 adb connect: {error}"),
        })?;
        check_adb_connect_response(
            &serial,
            output.status.success(),
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        )?;
        Ok(serial)
    })
    .await
    .map_err(|e| format!("ADB 连接任务失败: {e}"))?
}

fn scan_online_adb_devices(
    selected_serial: Option<&str>,
    run_adb: impl FnOnce(&[&str]) -> Result<String, String>,
) -> Result<(Vec<adb::AdbDevice>, Option<String>), String> {
    let devices = adb::Adb::ready_devices_from_output(&run_adb(&["devices", "-l"])?);
    let selected = adb::Adb::select_ready_serial(&devices, selected_serial)
        .ok()
        .flatten();
    Ok((devices, selected))
}

#[tauri::command]
pub(crate) async fn refresh_adb_devices_with_previews(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AdbDeviceSettings>>,
    debug_state: crate::ProfileState<DebugSidecar>,
) -> Result<Vec<AdbDevicePreview>, String> {
    let work = app.state::<ProfileWork>().reserve_io()?;
    let app_for_task = app.clone();
    let snapshot = state.lock().unwrap().clone();
    let selected_serial = snapshot.selected_adb_serial;
    let selected_mumu_root = emulator::selected_mumu_installation(&app);
    let previews = tauri::async_runtime::spawn_blocking(move || {
        let adb_path = adb::resolve_adb_path(&app_for_task);
        let (devices, selected) = scan_online_adb_devices(selected_serial.as_deref(), |args| {
            let output = adb::adb_command(&adb_path)
                .args(args)
                .output()
                .map_err(|error| format!("无法扫描 ADB 设备：{error}"))?;
            if !output.status.success() {
                return Err(format!(
                    "无法扫描 ADB 设备：{}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
            }
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        })?;
        clear_device_previews(&app_for_task);
        let matching_mumu_serials: HashSet<String> = selected_mumu_root
            .as_deref()
            .map(|root| {
                let serials: Vec<_> = devices.iter().map(|device| device.serial.clone()).collect();
                platform::matching_mumu_adb_serials(&adb_path, root, &serials)
            })
            .unwrap_or_else(|| Ok(Vec::new()))
            .unwrap_or_else(|error| {
                eprintln!("[adb] MuMu device label unavailable: {error}");
                Vec::new()
            })
            .into_iter()
            .collect();
        let mut previews = Vec::new();
        for device in devices {
            let Some(preview_path) =
                capture_device_preview(&app_for_task, &adb_path, &device.serial)
            else {
                continue;
            };
            previews.push(AdbDevicePreview {
                selected: selected.as_deref() == Some(device.serial.as_str()),
                selected_mumu: matching_mumu_serials.contains(&device.serial),
                serial: device.serial,
                description: device.description,
                preview_path: preview_path.to_string_lossy().into_owned(),
            });
        }
        Ok::<_, String>((previews, selected, work))
    })
    .await
    .map_err(|e| format!("ADB 设备扫描任务失败: {e}"))??;

    let (mut previews, selected, _work) = previews;
    persist_auto_selected_serial(
        &app,
        &state,
        selected.as_deref(),
        Some(&debug_state),
        snapshot.selection_revision,
    )?;
    let selected = state.lock().unwrap().selected_adb_serial.clone();
    for preview in &mut previews {
        preview.selected = selected.as_deref() == Some(preview.serial.as_str());
    }
    Ok(previews)
}

fn reserve_selected_adb_reset(
    state: &Mutex<AdbDeviceSettings>,
    coordinator: &DeviceOperationCoordinator,
) -> Result<(String, DeviceOperationLease), String> {
    let serial = state
        .lock()
        .unwrap()
        .selected_adb_serial
        .clone()
        .ok_or("请先在状态栏选择或连接 ADB 设备")?;
    let lease = coordinator.reserve(DeviceOperation::ResetAdbConnection)?;
    lease.bind_device(&serial)?;
    Ok((serial, lease))
}

#[tauri::command]
pub(crate) async fn reset_adb_connection(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AdbDeviceSettings>>,
    coordinator: crate::ProfileState<DeviceOperationCoordinator>,
) -> Result<AdbResetResult, String> {
    let work = app.state::<ProfileWork>().reserve_io()?;
    let (serial, lease) = reserve_selected_adb_reset(&state, &coordinator)?;
    let adb_path = adb::resolve_adb_path(&app);

    tauri::async_runtime::spawn_blocking(move || {
        let _work = work;
        let _lease = lease;
        let report = |message: String| {
            eprintln!("[adb-reset] {message}");
            let _ = app.emit("adb-reset-status", message);
        };
        report(format!("正在重置 ADB 连接：{serial}"));
        let result = recover_adb_device(&serial, |args, timeout| {
            let command = format!("adb {}", args.join(" "));
            let output =
                platform::output_with_timeout(adb::adb_command(&adb_path).args(args), timeout)
                    .map_err(|error| {
                        if error.kind() == std::io::ErrorKind::TimedOut {
                            format!("{command} 超时")
                        } else {
                            format!("{command} 无法执行：{error}")
                        }
                    })
                    .and_then(|output| {
                        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                        let stderr = String::from_utf8_lossy(&output.stderr);
                        if args.first() == Some(&"connect") {
                            check_adb_connect_response(
                                &serial,
                                output.status.success(),
                                &stdout,
                                &stderr,
                            )?;
                        } else if !output.status.success() {
                            let detail = [&*stderr, &stdout]
                                .into_iter()
                                .map(str::trim)
                                .find(|detail| !detail.is_empty());
                            return Err(match detail {
                                Some(detail) => format!("{command} 失败：{detail}"),
                                None => format!("{command} 失败（{}）", output.status),
                            });
                        }
                        Ok(stdout)
                    });
            match &output {
                Ok(stdout) if stdout.is_empty() => report(format!("成功：{command}")),
                Ok(stdout) => report(format!("成功：{command} · {stdout}")),
                Err(error) => report(error.clone()),
            }
            output
        });

        let ok = result.is_ok();
        let message = match result {
            Ok(()) => format!("ADB 连接已恢复：{serial}"),
            Err(error) => format!("ADB 连接未恢复：{serial}。{error}"),
        };
        Ok(AdbResetResult {
            serial,
            ok,
            message,
        })
    })
    .await
    .map_err(|error| format!("ADB 重置任务失败：{error}"))?
}

fn recover_adb_device(
    serial: &str,
    mut run_adb: impl FnMut(&[&str], Duration) -> Result<String, String>,
) -> Result<(), String> {
    let reconnect = if adb::Adb::is_tcp_serial(serial) {
        // An offline endpoint might have nothing left to disconnect.
        let _ = run_adb(&["disconnect", serial], Duration::from_secs(3));
        run_adb(&["connect", serial], Duration::from_secs(5))
    } else {
        run_adb(&["-s", serial, "reconnect"], Duration::from_secs(5))
    };

    let verification = run_adb(&["-s", serial, "wait-for-device"], Duration::from_secs(5))
        .and_then(|_| {
            let actual_serial = run_adb(&["-s", serial, "get-serialno"], Duration::from_secs(2))?;
            if actual_serial != serial {
                return Err(format!("ADB 返回的设备序列号与目标不符：{actual_serial}"));
            }
            let reply = run_adb(
                &["-s", serial, "shell", "echo", "ok"],
                Duration::from_secs(3),
            )?;
            if reply == "ok" {
                Ok(())
            } else {
                Err(format!("设备探测返回异常：{reply}"))
            }
        });
    let Err(verification_error) = verification else {
        return Ok(());
    };

    let device_status = run_adb(&["devices", "-l"], Duration::from_secs(2))
        .ok()
        .and_then(|stdout| {
            adb::Adb::parse_devices(&stdout)
                .into_iter()
                .find(|device| device.serial == serial)
                .map(|device| device.status)
        });
    let hint = match device_status.as_deref() {
        Some("unauthorized") => "请在设备上允许 ADB 调试后重试",
        Some("offline") => "设备仍处于离线状态，请检查连接后重试",
        _ => "请检查设备连接后重试，或重新选择设备",
    };
    let error = reconnect.err().unwrap_or(verification_error);
    Err(format!("{error}。{hint}"))
}

fn persist_auto_selected_serial(
    app: &crate::ProfileApp,
    state: &crate::ProfileState<Mutex<AdbDeviceSettings>>,
    serial: Option<&str>,
    debug_state: Option<&DebugSidecar>,
    expected_revision: u64,
) -> Result<(), String> {
    let Some(serial) = serial else {
        return Ok(());
    };
    let changed = update_selected_serial(state, serial, Some(expected_revision), |next| {
        save_adb_device_settings(app, next)
    })?;
    if changed {
        let _ = app.emit("packet-capture-context-changed", ());
        crate::commands::emulator::clear_other_override(app);
        if let Some(debug_state) = debug_state {
            stop_debug_stream(debug_state);
        }
    }
    Ok(())
}

fn update_selected_serial(
    state: &Mutex<AdbDeviceSettings>,
    serial: &str,
    expected_revision: Option<u64>,
    persist: impl FnOnce(&AdbDeviceSettings) -> Result<(), String>,
) -> Result<bool, String> {
    let mut settings = state.lock().unwrap();
    if settings.selection_closing {
        return match expected_revision {
            Some(_) => Ok(false),
            None => Err("当前账号窗口正在关闭".into()),
        };
    }
    if expected_revision.is_some_and(|revision| settings.selection_revision != revision) {
        return Ok(false);
    }
    let changed = settings.selected_adb_serial.as_deref() != Some(serial);
    if !changed && expected_revision.is_some() {
        return Ok(false);
    }
    let mut next = settings.clone();
    next.selected_adb_serial = Some(serial.into());
    next.selection_revision = next.selection_revision.wrapping_add(1);
    // Both manual and automatic changes hold the same lock through persistence.
    // A failed write leaves the previous selection and revision intact.
    if changed {
        persist(&next)?;
    }
    *settings = next;
    Ok(changed)
}

fn stop_debug_stream(debug_state: &DebugSidecar) {
    let mut guard = debug_state.0.lock().unwrap();
    if let Some(client) = guard.as_mut() {
        if client.stream_size().is_some() {
            if let Err(err) = client.stop_stream() {
                eprintln!("[adb] stop debug stream after device selection failed: {err}");
            }
        }
    }
}

fn capture_device_preview(
    app: &crate::ProfileApp,
    adb_path: &Path,
    serial: &str,
) -> Option<PathBuf> {
    let mut device = adb::Adb::from_ready_serial(app, adb_path.to_path_buf(), serial.to_string());
    // Device discovery must also work before FGO is launched. Preview the
    // primary screen if game lookup fails on a multi-display device.
    if let Err(error) = device.bind_game_display_preview() {
        eprintln!("[adb] game preview unavailable, showing device screen: {error}");
    }
    let png = device.screenshot_png().ok()?;
    let app_data = profile_data_dir(app);
    let _ = app.asset_protocol_scope().allow_directory(&app_data, true);
    let dir = app_data.join("adb-device-previews");
    fs::create_dir_all(&dir).ok()?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let filename = format!("{}-{stamp}.png", sanitize_serial_filename(serial));
    let path = dir.join(filename);
    fs::write(&path, &png).ok()?;
    Some(path)
}

fn clear_device_previews(app: &crate::ProfileApp) {
    let dir = profile_data_dir(app).join("adb-device-previews");
    if let Err(err) = fs::remove_dir_all(&dir) {
        if err.kind() != std::io::ErrorKind::NotFound {
            eprintln!("[adb] clear device previews failed: {err}");
        }
    }
}

fn sanitize_serial_filename(serial: &str) -> String {
    serial
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_connections_accept_local_and_remote_adb_endpoints() {
        for (host, port, serial) in [
            ("127.0.0.1", "5555", "127.0.0.1:5555"),
            (" 192.168.1.42 ", " 37123 ", "192.168.1.42:37123"),
            ("android.local", "5555", "android.local:5555"),
            ("2001:db8::42", "5555", "[2001:db8::42]:5555"),
            ("[fe80::1%en0]", "65535", "[fe80::1%en0]:65535"),
        ] {
            assert_eq!(manual_adb_endpoint(host, port).unwrap(), serial);
            assert!(adb::Adb::is_tcp_serial(serial));
        }
    }

    #[test]
    fn manual_connections_require_a_host_and_valid_port() {
        for host in [
            " ",
            "bad host",
            "http://android.local",
            "android.local:5555",
            "[::1",
        ] {
            assert!(manual_adb_endpoint(host, "5555").is_err(), "{host}");
        }
        for port in ["", "0", "65536", "5555abc"] {
            assert!(manual_adb_endpoint("192.168.1.42", port).is_err(), "{port}");
        }
    }

    #[test]
    fn manual_connection_requires_an_adb_success_response() {
        let serial = "localhost:5555";
        for response in [
            "connected to localhost:5555\r\n",
            "already connected to localhost:5555\n",
        ] {
            assert!(check_adb_connect_response(serial, true, response, "").is_ok());
        }
        assert_eq!(
            check_adb_connect_response(serial, true, "Connection refused\n", "daemon started"),
            Err(
                "无法确认 ADB 已连接 localhost:5555，可重新扫描设备或重试: Connection refused"
                    .into()
            )
        );
        assert_eq!(
            check_adb_connect_response(serial, false, "", "error: server unavailable\n"),
            Err("adb connect localhost:5555 失败: error: server unavailable".into())
        );
        assert!(check_adb_connect_response(serial, true, "", "").is_err());
    }

    #[test]
    fn reset_reservation_uses_only_the_current_accounts_saved_device() {
        let root = tempfile::tempdir().unwrap();
        let profiles =
            crate::profiles::Profiles::load(root.path(), "主号", crate::Server::Cn).unwrap();
        let current = DeviceOperationCoordinator::for_profile(
            root.path(),
            profiles.default_profile().unwrap().id,
        );
        let other = DeviceOperationCoordinator::for_profile(
            root.path(),
            profiles
                .create("小号".into(), crate::Server::Cn)
                .unwrap()
                .id,
        );
        let settings = Mutex::new(AdbDeviceSettings::default());
        let error = reserve_selected_adb_reset(&settings, &current).unwrap_err();
        assert!(error.contains("选择或连接 ADB 设备"));

        let task = other.reserve(DeviceOperation::ResetResolution).unwrap();
        task.bind_device("android.local:5565").unwrap();
        update_selected_serial(&settings, "android.local:5565", None, |_| Ok(())).unwrap();
        let error = reserve_selected_adb_reset(&settings, &current).unwrap_err();
        assert!(error.contains("小号"));

        update_selected_serial(&settings, "emulator-5554", None, |_| Ok(())).unwrap();
        let (serial, reset) = reserve_selected_adb_reset(&settings, &current).unwrap();
        assert_eq!(serial, "emulator-5554");
        assert_eq!(
            reset.cancellation().device().as_deref(),
            Some(serial.as_str())
        );
        assert_eq!(
            task.cancellation().device().as_deref(),
            Some("android.local:5565")
        );
    }

    #[test]
    fn recovery_targets_the_saved_transport_and_verifies_it() {
        for (serial, is_tcp) in [
            ("android.local:5565", true),
            ("[2001:db8::42]:5557", true),
            ("adb-example._adb-tls-connect._tcp", true),
            ("R58M123456", false),
            ("emulator-5554", false),
        ] {
            let mut expected = Vec::new();
            if is_tcp {
                expected.extend([vec!["disconnect", serial], vec!["connect", serial]]);
            } else {
                expected.push(vec!["-s", serial, "reconnect"]);
            }
            expected.extend([
                vec!["-s", serial, "wait-for-device"],
                vec!["-s", serial, "get-serialno"],
                vec!["-s", serial, "shell", "echo", "ok"],
            ]);

            let mut commands = expected.into_iter();
            recover_adb_device(serial, |args, timeout| {
                assert_eq!(Some(args), commands.next().as_deref());
                assert!(timeout > Duration::ZERO);
                if args[0] == "disconnect" {
                    return Err("目标本来就未连接".into());
                }
                Ok(match args {
                    ["-s", _, "get-serialno"] => serial,
                    ["-s", _, "shell", "echo", "ok"] => "ok",
                    _ => "",
                }
                .into())
            })
            .unwrap();
            assert!(commands.next().is_none());
        }
    }

    #[test]
    fn recovery_timeout_reports_selected_device_failure_and_can_be_retried() {
        let serial = "android.local:5565";
        let error = recover_adb_device(serial, |args, _| match args {
            ["disconnect" | "connect", target] if *target == serial => Ok(String::new()),
            ["-s", target, "wait-for-device"] if *target == serial => Err("等待设备超时".into()),
            ["devices", "-l"] => Ok("List of devices attached\n127.0.0.1:5555 device\nandroid.local:5565 unauthorized\n".into()),
            _ => panic!("unexpected ADB command: {args:?}"),
        })
        .unwrap_err();
        assert!(error.contains("等待设备超时"));
        assert!(error.contains("允许 ADB 调试"));

        recover_adb_device(serial, |args, _| match args {
            ["disconnect" | "connect", target] if *target == serial => Ok(String::new()),
            ["-s", target, "wait-for-device"] if *target == serial => Ok(String::new()),
            ["-s", target, "get-serialno"] if *target == serial => Ok(serial.into()),
            ["-s", target, "shell", "echo", "ok"] if *target == serial => Ok("ok".into()),
            _ => panic!("unexpected ADB command: {args:?}"),
        })
        .unwrap();
    }

    #[test]
    fn recovery_rejects_a_transport_reporting_a_different_serial() {
        let error = recover_adb_device("android.local:5565", |args, _| match args {
            ["disconnect" | "connect", "android.local:5565"]
            | ["-s", "android.local:5565", "wait-for-device"] => Ok(String::new()),
            ["-s", "android.local:5565", "get-serialno"] => Ok("127.0.0.1:5555".into()),
            ["devices", "-l"] => Ok("List of devices attached\n127.0.0.1:5555 device\n".into()),
            _ => panic!("unexpected ADB command: {args:?}"),
        })
        .unwrap_err();
        assert!(error.contains("设备序列号与目标不符"));
    }

    #[test]
    fn recovery_requires_a_working_probe_after_wait_for_device() {
        let error = recover_adb_device("emulator-5554", |args, _| match args {
            ["-s", "emulator-5554", "reconnect" | "wait-for-device"] => Ok(String::new()),
            ["-s", "emulator-5554", "get-serialno"] => Ok("emulator-5554".into()),
            ["-s", "emulator-5554", "shell", "echo", "ok"] => Err("设备连接已断开".into()),
            ["devices", "-l"] => Err("辅助状态查询失败".into()),
            _ => panic!("unexpected ADB command: {args:?}"),
        })
        .unwrap_err();
        assert!(error.contains("设备连接已断开"));
    }

    #[test]
    fn scan_lists_local_devices_without_reconnecting_or_replacing_offline_remote_selection() {
        let state = Mutex::new(AdbDeviceSettings {
            selected_adb_serial: Some("android.local:5565".into()),
            ..Default::default()
        });
        let saved = state.lock().unwrap().clone();
        let (devices, selected) = scan_online_adb_devices(saved.selected_adb_serial.as_deref(), |args| {
            assert_eq!(args, ["devices", "-l"]);
            Ok("List of devices attached\nandroid.local:5565\toffline\n127.0.0.1:5555\tdevice\nemulator-5554\tdevice\n".into())
        }).unwrap();
        assert_eq!(
            devices
                .iter()
                .map(|device| device.serial.as_str())
                .collect::<Vec<_>>(),
            ["127.0.0.1:5555", "emulator-5554"],
        );
        assert_eq!(selected, None);
        assert_eq!(
            state.lock().unwrap().selected_adb_serial,
            saved.selected_adb_serial
        );
    }

    #[test]
    fn device_preview_serializes_selected_mumu_marker_in_camel_case() {
        let preview = AdbDevicePreview {
            serial: "emulator-5554".into(),
            description: String::new(),
            preview_path: String::new(),
            selected: false,
            selected_mumu: true,
        };
        let value = serde_json::to_value(preview).unwrap();
        assert_eq!(value["selectedMumu"], true);
        assert!(value.get("selected_mumu").is_none());
    }

    #[test]
    fn old_poll_cannot_overwrite_a_new_device_selection() {
        let state = Mutex::new(AdbDeviceSettings::default());
        update_selected_serial(&state, "A", None, |_| Ok(())).unwrap();
        let snapshot = state.lock().unwrap().selection_revision;
        update_selected_serial(&state, "B", None, |_| Ok(())).unwrap();
        update_selected_serial(&state, "A", None, |_| Ok(())).unwrap();
        assert!(!update_selected_serial(&state, "C", Some(snapshot), |_| {
            panic!("stale selection must not be persisted")
        })
        .unwrap());
        assert_eq!(
            state.lock().unwrap().selected_adb_serial.as_deref(),
            Some("A")
        );

        // Explicitly selecting the same device also invalidates older queries.
        let snapshot = state.lock().unwrap().selection_revision;
        update_selected_serial(&state, "A", None, |_| Ok(())).unwrap();
        assert!(!update_selected_serial(&state, "C", Some(snapshot), |_| Ok(())).unwrap());
        let current = state.lock().unwrap().selection_revision;
        assert!(update_selected_serial(&state, "C", Some(current), |_| Ok(())).unwrap());
    }

    #[test]
    fn failed_selection_save_preserves_memory_and_revision() {
        let state = Mutex::new(AdbDeviceSettings::default());
        update_selected_serial(&state, "A", None, |_| Ok(())).unwrap();
        let revision = state.lock().unwrap().selection_revision;
        for expected in [None, Some(revision)] {
            assert!(
                update_selected_serial(&state, "B", expected, |_| Err("disk full".into())).is_err()
            );
            let settings = state.lock().unwrap();
            assert_eq!(settings.selected_adb_serial.as_deref(), Some("A"));
            assert_eq!(settings.selection_revision, revision);
        }
    }

    #[test]
    fn closing_fences_late_device_queries_across_reopen_or_cancelled_close() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("adb_settings.json");
        let persist =
            |next: &AdbDeviceSettings| crate::storage::write_json_atomic(&path, next, "ADB 设置");
        let old_window = Mutex::new(AdbDeviceSettings::default());
        let snapshot = old_window.lock().unwrap().selection_revision;
        old_window.lock().unwrap().set_selection_closing(true);
        old_window.lock().unwrap().set_selection_closing(false);
        assert!(
            !update_selected_serial(&old_window, "stale-device", Some(snapshot), persist).unwrap()
        );
        let snapshot = old_window.lock().unwrap().selection_revision;
        assert!(
            update_selected_serial(&old_window, "retry-device", Some(snapshot), persist).unwrap()
        );
        let snapshot = old_window.lock().unwrap().selection_revision;
        old_window.lock().unwrap().set_selection_closing(true);

        let reopen = || crate::commands::settings::load_adb_device_settings(root.path()).unwrap();
        let reopened = Mutex::new(reopen());
        update_selected_serial(&reopened, "new-device", None, persist).unwrap();
        assert_eq!(
            update_selected_serial(&old_window, "stale-device", Some(snapshot), persist),
            Ok(false)
        );
        assert_eq!(reopen().selected_adb_serial.as_deref(), Some("new-device"));
    }

    #[test]
    fn selection_save_and_memory_update_exclude_concurrent_poll() {
        use std::sync::{mpsc, Arc, TryLockError};
        use std::time::Duration;
        let state = Arc::new(Mutex::new(AdbDeviceSettings::default()));
        let disk = Arc::new(Mutex::new(String::new()));
        let snapshot = state.lock().unwrap().selection_revision;
        let (saved_tx, saved_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let manual_state = state.clone();
        let manual_disk = disk.clone();
        let manual = std::thread::spawn(move || {
            update_selected_serial(&manual_state, "B", None, |next| {
                *manual_disk.lock().unwrap() = next.selected_adb_serial.clone().unwrap();
                saved_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                Ok(())
            })
            .unwrap();
        });
        saved_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(state.try_lock(), Err(TryLockError::WouldBlock)));
        let poll_state = state.clone();
        let poll_disk = disk.clone();
        let poll = std::thread::spawn(move || {
            update_selected_serial(&poll_state, "C", Some(snapshot), |next| {
                *poll_disk.lock().unwrap() = next.selected_adb_serial.clone().unwrap();
                Ok(())
            })
            .unwrap()
        });
        release_tx.send(()).unwrap();
        manual.join().unwrap();
        assert!(!poll.join().unwrap());
        assert_eq!(
            state.lock().unwrap().selected_adb_serial.as_deref(),
            Some("B")
        );
        assert_eq!(*disk.lock().unwrap(), "B");
    }

    #[test]
    fn polling_online_devices_only_queries_the_device_list() {
        for serial in ["127.0.0.1:5555", "emulator-5554", "R58M123456"] {
            let caller = std::thread::current().id();
            let status =
                tauri::async_runtime::block_on(poll_adb_status(Some(serial.into()), move |args| {
                    assert_ne!(std::thread::current().id(), caller);
                    assert_eq!(args, ["devices", "-l"]);
                    Some(format!("List of devices attached\n{serial}\tdevice\n"))
                }))
                .unwrap();
            assert!(status.connected);
            assert_eq!(status.device_name.as_deref(), Some(serial));
        }
    }

    #[test]
    fn polling_disconnected_usb_and_emulator_serials_never_attempts_tcp_connect() {
        for serial in ["emulator-5554", "R58M123456"] {
            let status =
                tauri::async_runtime::block_on(poll_adb_status(Some(serial.into()), |args| {
                    assert_eq!(args, ["devices", "-l"]);
                    Some("List of devices attached\n127.0.0.1:5555\tdevice\n".into())
                }))
                .unwrap();
            assert!(!status.connected);
        }
    }

    #[test]
    fn polling_reconnects_missing_tcp_devices_and_then_queries_their_status() {
        for (selected, first_devices) in [
            (None, "List of devices attached\n"),
            (
                Some("adb-device._adb-tls-connect._tcp".to_string()),
                "List of devices attached\n",
            ),
            (
                Some("192.168.1.42:37123".to_string()),
                "List of devices attached\n",
            ),
            // A missing saved TCP endpoint is tried before selecting another
            // device, preserving the user's connection preference.
            (
                Some("127.0.0.1:5565".to_string()),
                "List of devices attached\nR58M123456\tdevice\n",
            ),
        ] {
            let target = selected.clone().unwrap_or(adb::BLUESTACKS_SERIAL.into());
            let expected_target = target.clone();
            let calls = std::sync::Arc::new(Mutex::new(Vec::new()));
            let calls_for_task = calls.clone();
            let status = tauri::async_runtime::block_on(poll_adb_status(selected, move |args| {
                let mut calls = calls_for_task.lock().unwrap();
                calls.push(args.join(" "));
                Some(match calls.len() {
                    1 => first_devices.into(),
                    2 => "connected".into(),
                    3 => format!("List of devices attached\n{target}\tdevice\n"),
                    _ => panic!("unexpected ADB call"),
                })
            }))
            .unwrap();
            assert!(status.connected);
            assert_eq!(
                status.device_name.as_deref(),
                Some(expected_target.as_str())
            );
            assert_eq!(
                *calls.lock().unwrap(),
                vec![
                    "devices -l".to_string(),
                    format!("connect {expected_target}"),
                    "devices -l".to_string(),
                ]
            );
        }
    }

    #[test]
    fn failed_queries_and_offline_devices_report_disconnected() {
        let status = tauri::async_runtime::block_on(poll_adb_status(None, |_| None)).unwrap();
        assert!(!status.connected);
        let status =
            tauri::async_runtime::block_on(poll_adb_status(Some("127.0.0.1:5555".into()), |_| {
                Some("List of devices attached\n127.0.0.1:5555\toffline\n".into())
            }))
            .unwrap();
        assert!(!status.connected);
        assert!(status.device_name.is_none());
    }

    #[test]
    fn slow_adb_query_yields_to_the_caller_until_the_worker_finishes() {
        use std::future::Future;
        use std::sync::{mpsc, Arc};
        use std::task::{Context, Poll, Wake, Waker};
        use std::time::Duration;

        struct NoopWake;
        impl Wake for NoopWake {
            fn wake(self: Arc<Self>) {}
        }
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let mut pending = Box::pin(poll_adb_status(Some("emulator-5554".into()), move |_| {
            started_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            Some("List of devices attached\nemulator-5554\tdevice\n".into())
        }));
        let waker = Waker::from(Arc::new(NoopWake));
        assert!(matches!(
            pending.as_mut().poll(&mut Context::from_waker(&waker)),
            Poll::Pending
        ));
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        release_tx.send(()).unwrap();
        assert!(tauri::async_runtime::block_on(pending).unwrap().connected);
    }

    #[test]
    fn screenshot_save_path_keeps_or_adds_png_extension() {
        assert_eq!(
            with_png_extension(PathBuf::from("/tmp/capture.png")),
            PathBuf::from("/tmp/capture.png")
        );
        assert_eq!(
            with_png_extension(PathBuf::from("/tmp/capture.PNG")),
            PathBuf::from("/tmp/capture.PNG")
        );
        assert_eq!(
            with_png_extension(PathBuf::from("/tmp/capture")),
            PathBuf::from("/tmp/capture.png")
        );
        assert_eq!(
            with_png_extension(PathBuf::from("/tmp/capture.jpg")),
            PathBuf::from("/tmp/capture.png")
        );
    }
}
