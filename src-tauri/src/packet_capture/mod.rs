//! Device-only preparation for the independent packet capture tool.
use crate::device_operation::OperationCancellation;
use crate::runner::LogLevel;
use crate::{adb::Adb, platform, Server};
use std::path::Path;
use std::time::Duration;

mod account_inventory;
pub(crate) use account_inventory::AccountInventory;
mod capture;
mod certificate;
mod client;
mod clipboard;
mod configuration;
mod credentials;
mod history;
mod import;
mod inventory;
mod lifecycle;
mod onboarding;
mod picture_in_picture;
mod response;
mod setup_error;
mod stop;
mod target;
mod version;
pub(crate) use capture::{start_capture, CaptureStarted};
pub(crate) use configuration::{configure, CaptureConfiguration};
pub(crate) use credentials::{ApiKeyStore, AuthorizationPrompt, AuthorizationStore};
pub(crate) use history::{AutofillSource, CaptureHistoryState, CaptureRecord, HistoryStore};
pub(crate) use import::{CaptureImportPreview, CaptureImportResult, CaptureImports};
pub(crate) use lifecycle::{stop_task, StopIntent};
pub(crate) use response::{ResponseState, ResponseStatus, ResponseStore};
use setup_error::SetupError;
pub(crate) use target::{CaptureAppList, CaptureClientContext, CaptureTargetStore};
#[cfg(test)]
mod root_tests;
#[cfg(test)]
mod tests;

const CERT_PATHS: [&str; 3] = [
    "/data/user/0/com.reqable.android/files/certificate/reqable-ca.crt",
    "/data/user/0/com.reqable.android/files/certificate/reqable-root.crt",
    "/sdcard/Android/data/com.reqable.android/files/certificate/reqable-root.crt",
];
const INSTALL_SCRIPT: &str = include_str!("install_certificate.sh");
const APEX_INSTALL_SCRIPT: &str = include_str!("install_certificate_apex.sh");
type AdbCommand<'a> = dyn FnMut(&[&str]) -> Result<Vec<u8>, String> + 'a;
type SetupCommand<'a> = dyn FnMut(&[&str], Option<&[u8]>) -> Result<Vec<u8>, String> + 'a;

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CertificateInstallation {
    serial: String,
    already_installed: bool,
    fingerprint: String,
    message: String,
}

pub(crate) fn install(
    server: Server,
    package: &str,
    adb_path: &Path,
    selected: Option<&str>,
    cancellation: &OperationCancellation,
) -> Result<CertificateInstallation, String> {
    install_with_log_using(
        server,
        package,
        selected,
        &mut |args, input| run_adb_with_input(adb_path, args, input),
        &mut |_, _| {},
        cancellation,
    )
    .map_err(SetupError::into_message)
}

/// Keep the same device selected across both preparation steps.
pub(crate) fn setup(
    server: Server,
    package: &str,
    adb_path: &Path,
    selected: Option<&str>,
    log: &mut dyn FnMut(LogLevel, &str),
    cancellation: &OperationCancellation,
) -> Result<CaptureConfiguration, String> {
    setup_controlled_using(
        server,
        package,
        selected,
        &mut |args, input| run_adb_with_input(adb_path, args, input),
        log,
        cancellation,
    )
}

fn setup_controlled_using(
    server: Server,
    package: &str,
    selected: Option<&str>,
    run: &mut SetupCommand<'_>,
    log: &mut dyn FnMut(LogLevel, &str),
    cancellation: &OperationCancellation,
) -> Result<CaptureConfiguration, String> {
    cancellation.check()?;
    log(LogLevel::Info, "开始抓包环境配置");
    let result: Result<CaptureConfiguration, SetupError> = (|| {
        let installed = install_with_log_using(server, package, selected, run, log, cancellation)?;
        cancellation.check()?;
        log(
            LogLevel::Info,
            &format!("设备 {}：{}", installed.serial, installed.message),
        );
        log(
            LogLevel::Info,
            &format!("正在配置 Reqable，仅抓{} FGO…", target::label(server)),
        );
        let mut configured = configuration::configure_controlled_using(
            server,
            package,
            Some(&installed.serial),
            &mut |args| run(args, None),
            cancellation,
        )
        .map_err(|error| error.with_context("证书已安装，环境配置未完成"))?;
        for warning in &configured.warnings {
            log(LogLevel::Warn, warning);
        }
        if configured.warnings.is_empty() {
            log(LogLevel::Info, "已关闭并验证 Reqable 的系统画中画权限");
        }
        configured.message = "环境配置完成，请点击开始按钮（设备重启后可能需要重新配置）".into();
        Ok(configured)
    })();
    if cancellation.is_cancelled() {
        // Cancellation must not hide a failed rollback; preserve its backup path
        // in the operation log even though this request's result is superseded.
        if let Some(warning) = result.as_ref().err().and_then(SetupError::stop_warning) {
            log(LogLevel::Warn, &warning);
        }
        return Err("环境配置已停止".into());
    }
    let result = result.map_err(SetupError::into_message);
    match &result {
        Ok(configured) => log(LogLevel::Info, &configured.message),
        Err(error) => log(LogLevel::Warn, &format!("抓包环境配置失败：{error}")),
    }
    result
}

fn run_adb(adb_path: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    run_adb_with_input(adb_path, args, None)
}

fn run_adb_with_input(
    adb_path: &Path,
    args: &[&str],
    input: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    let mut command = crate::adb::adb_command(adb_path);
    command.args(args);
    let timeout = Duration::from_secs(20);
    let output = match input {
        Some(bytes) => platform::output_with_stdin_timeout(&mut command, bytes, timeout),
        None => platform::output_with_timeout(&mut command, timeout),
    }
    .map_err(|error| format!("ADB 命令执行失败：{error}"))?;
    if !output.status.success() {
        return Err(format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
        .trim()
        .chars()
        .take(1500)
        .collect());
    }
    Ok(output.stdout)
}

fn find_root(
    shell: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<&'static str, String> {
    ["", "su -c", "su 0 sh -c", "/system/xbin/bstk/su -c"]
        .into_iter()
        .find(|prefix| {
            shell(&root_shell(prefix, "id -u"))
                .is_ok_and(|output| String::from_utf8_lossy(&output).trim() == "0")
        })
        .ok_or_else(|| "无法取得 root 权限，请确认设备已 root 并允许 ADB 使用 root".into())
}

fn select_serial(output: &str, selected: Option<&str>) -> Result<String, String> {
    let devices = Adb::ready_devices_from_output(output);
    // A saved explicit selection must never silently install onto another device.
    if let Some(serial) = selected {
        if !devices.iter().any(|device| device.serial == serial) {
            return Err(format!("所选 ADB 设备不在线：{serial}"));
        }
    }
    Adb::select_ready_serial(&devices, selected)?
        .ok_or_else(|| "未找到在线 ADB 设备，请先连接设备".into())
}

fn prepare_root_using(
    serial: &str,
    run: &mut AdbCommand<'_>,
    log: &mut dyn FnMut(LogLevel, &str),
    cancellation: &OperationCancellation,
) -> Result<&'static str, String> {
    cancellation.check()?;
    log(LogLevel::Info, "正在检查设备 root 权限…");
    let existing = find_root(&mut |script| {
        cancellation.check()?;
        run(&["-s", serial, "shell", script])
    });
    cancellation.check()?;
    if let Ok(root) = existing {
        log(LogLevel::Info, "设备 root 权限已确认");
        return Ok(root);
    }

    log(LogLevel::Info, "未取得 root 权限，正在尝试 adb root…");
    // A daemon restart can lose its reply. Verify the actual UID after reconnect
    // even when this command fails, rather than trusting its text or exit status.
    let requested = run(&["-s", serial, "root"]);
    cancellation.check()?;
    log(LogLevel::Info, "正在等待原设备重新连接并验证 root 权限…");
    let reconnected = run(&["-s", serial, "wait-for-device"]);
    cancellation.check()?;
    reconnected.map_err(|error| format!("adb root 后等待设备 {serial} 重新连接失败：{error}"))?;
    let verified = find_root(&mut |script| {
        cancellation.check()?;
        run(&["-s", serial, "shell", script])
    });
    cancellation.check()?;
    match verified {
        Ok(root) => {
            log(LogLevel::Info, "设备 root 权限已确认");
            Ok(root)
        }
        Err(error) => {
            let detail = match requested {
                Ok(bytes) => String::from_utf8_lossy(&bytes).trim().to_owned(),
                Err(error) => error,
            };
            let detail: String = detail.chars().take(300).collect();
            Err(if detail.is_empty() {
                format!("adb root 后仍{error}")
            } else {
                format!("adb root 后仍{error}；ADB 返回：{detail}")
            })
        }
    }
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn root_shell(prefix: &str, script: &str) -> String {
    if prefix.is_empty() {
        format!("sh -c {}", shell_quote(script))
    } else {
        format!("{prefix} {}", shell_quote(script))
    }
}

fn run_certificate_script(
    run: &mut SetupCommand<'_>,
    serial: &str,
    root: &str,
    script: &str,
    cancellation: &OperationCancellation,
) -> Result<Vec<u8>, SetupError> {
    cancellation.check()?;
    // LDPlayer's su rejects long arguments. Only pass the shell launcher in
    // argv and send the script through stdin without a pseudo-terminal.
    let result = run(
        &["-s", serial, "shell", "-T", &root_shell(root, "sh -s")],
        Some(script.as_bytes()),
    );
    match result {
        // ADB rejects -T before starting a shell on devices without shell_v2.
        // Never retry an error that could have come from the installer.
        Err(error) if error == "error: device only supports allocating a pty" => {
            cancellation.check()?;
            run(&["-s", serial, "shell", &root_shell(root, script)], None)
        }
        other => other,
    }
    .map_err(SetupError::certificate_script)
}

/// Preserve file bytes even when an emulator's shell translates LF to CRLF.
/// Callers bound the source read before encoding it. Keep command failures via
/// pipefail instead of treating an unreadable file as empty successful output.
fn read_shell_bytes(
    root: &str,
    script: &str,
    shell: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let script = format!("set -o pipefail; (\n{script}\n) | base64");
    let mut encoded = shell(&root_shell(root, &script))?;
    encoded.retain(|byte| !byte.is_ascii_whitespace());
    STANDARD
        .decode(encoded)
        .map_err(|_| "设备文件编码无效，无法读取原始内容".into())
}

#[cfg(test)]
fn install_using(
    selected: Option<&str>,
    run: &mut SetupCommand<'_>,
) -> Result<CertificateInstallation, String> {
    install_with_log_using(
        Server::Cn,
        target::package(Server::Cn),
        selected,
        run,
        &mut |_, _| {},
        &OperationCancellation::default(),
    )
    .map_err(SetupError::into_message)
}

fn install_with_log_using(
    server: Server,
    package: &str,
    selected: Option<&str>,
    run: &mut SetupCommand<'_>,
    log: &mut dyn FnMut(LogLevel, &str),
    cancellation: &OperationCancellation,
) -> Result<CertificateInstallation, SetupError> {
    if !target::matches_server(server, package) {
        return Err("客户端包名与服务器不匹配".into());
    }
    cancellation.check()?;
    let devices = run(&["devices", "-l"], None)?;
    let serial = select_serial(&String::from_utf8_lossy(&devices), selected)?;
    cancellation.bind_device(&serial)?;
    let sdk: u32 = {
        let mut shell = |script: &str| {
            cancellation.check()?;
            run(&["-s", &serial, "shell", script], None)
        };
        let package = shell("pm path com.reqable.android")?;
        if !String::from_utf8_lossy(&package).contains("package:") {
            return Err(target::REQABLE_MISSING.into());
        }
        let sdk = shell("getprop ro.build.version.sdk")?;
        String::from_utf8_lossy(&sdk)
            .trim()
            .parse()
            .map_err(|_| "无法读取设备的 Android 版本")?
    };
    if sdk < 21 {
        return Err("当前证书安装需要 Android 5 或以上版本".into());
    }
    let root = prepare_root_using(&serial, &mut |args| run(args, None), log, cancellation)?;
    log(LogLevel::Info, "正在安装并验证系统证书…");
    let mut shell = |script: &str| {
        cancellation.check()?;
        run(&["-s", &serial, "shell", script], None)
    };
    shell("am start -W -n com.reqable.android/.MainActivity")
        .map_err(|error| format!("无法打开 Reqable：{error}"))?;
    let (source_path, bytes) =
        onboarding::certificate_after_confirmation(root, &mut shell, log, cancellation)?;
    let cert = certificate::parse(&bytes)?;
    let script = if sdk >= 34 {
        APEX_INSTALL_SCRIPT
    } else {
        INSTALL_SCRIPT
    }
    .replace("\r\n", "\n")
    .replace("__GAME_PACKAGE__", package)
    .replace("__GAME_LABEL__", target::label(server))
    .replace("__CERT_PATH__", source_path)
    .replace("__SOURCE_SHA256__", &cert.source_sha256)
    .replace("__SUBJECT_HASH__", &cert.subject_hash)
    .replace("__SESSION_ID__", &uuid::Uuid::new_v4().simple().to_string());
    let result = run_certificate_script(run, &serial, root, &script, cancellation)?;
    let result = String::from_utf8_lossy(&result);
    let already_installed = match result.trim() {
        "MASH_CA_ALREADY_INSTALLED" => true,
        "MASH_CA_INSTALLED" => false,
        _ => return Err("证书安装未返回验证结果，请重试".into()),
    };
    Ok(CertificateInstallation {
        serial,
        already_installed,
        fingerprint: cert.fingerprint,
        message: if already_installed {
            "系统证书已验证，无需重复安装"
        } else {
            "证书已安装，设备重启后需重新安装"
        }
        .into(),
    })
}
