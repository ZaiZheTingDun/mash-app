//! ADB handles discovery and display binding. scrcpy supplies video and optional control.
use super::ConnectionPurpose;
use crate::adb::Adb;
use crate::commands::runtime::resolve_scrcpy_jar;
use crate::operation_log::{self, DebugSource};
use crate::screen::SidecarClient;
use crate::touch::{self, TouchBackend};
use std::path::PathBuf;

pub(super) fn connect(
    app: &crate::ProfileApp,
    serial: Option<String>,
    purpose: ConnectionPurpose,
) -> Result<Adb, String> {
    let mut adb = Adb::new(app, serial);
    match purpose {
        ConnectionPurpose::Automation => adb.connect_for_automation()?,
        ConnectionPurpose::Preview => adb.connect_for_automation_preview()?,
        ConnectionPurpose::Capture => adb.connect_for_game()?,
    }
    Ok(adb)
}

pub(super) fn scrcpy_jar(app: &crate::ProfileApp) -> Result<PathBuf, String> {
    let jar = resolve_scrcpy_jar(app).ok_or_else(|| "找不到 scrcpy-server.jar 资源".to_string())?;
    if !jar.exists() {
        return Err(format!("scrcpy-server.jar 不存在: {}", jar.display()));
    }
    Ok(jar)
}

pub(super) fn prepare_input(
    app: &crate::ProfileApp,
    scope: &str,
    adb: &Adb,
    sidecar: &SidecarClient,
    frame_size: (u32, u32),
) -> ((u32, u32), Box<dyn TouchBackend>) {
    let input_size = input_size_for_taps(adb.screen_size(), frame_size);
    emit_stream_mapping_debug(app, scope, input_size, frame_size);
    let backend = touch::build(adb, sidecar, app, input_size);
    (input_size, backend)
}

pub(crate) fn stream_failure(error: String) -> (String, Option<String>) {
    match scrcpy_stream_start_user_message(&error) {
        Some(message) => (
            message.into(),
            Some(format!("scrcpy 视频流启动失败详情: {error}")),
        ),
        None => (format!("启动 scrcpy 视频流失败: {error}"), None),
    }
}

pub(crate) fn landscape_size((width, height): (u32, u32)) -> (u32, u32) {
    (width.max(height), width.min(height))
}

fn input_size_for_taps(adb_size: Option<(u32, u32)>, stream_size: (u32, u32)) -> (u32, u32) {
    let Some((adb_w, adb_h)) = adb_size else {
        return stream_size;
    };
    let (stream_w, stream_h) = stream_size;
    let adb_landscape = adb_w >= adb_h;
    let stream_landscape = stream_w >= stream_h;
    if adb_landscape == stream_landscape {
        (adb_w, adb_h)
    } else {
        (adb_h, adb_w)
    }
}

fn stream_mapping_debug_message(
    scope: &str,
    input_size: (u32, u32),
    stream_size: (u32, u32),
) -> Option<String> {
    (input_size != stream_size).then(|| {
        format!(
            "[{scope}] using adb input size {}x{} with stream frame {}x{}",
            input_size.0, input_size.1, stream_size.0, stream_size.1
        )
    })
}

fn emit_stream_mapping_debug(
    app: &crate::ProfileApp,
    scope: &str,
    input_size: (u32, u32),
    stream_size: (u32, u32),
) {
    let Some(message) = stream_mapping_debug_message(scope, input_size, stream_size) else {
        return;
    };
    eprintln!("{message}");
    operation_log::emit_debug(app, DebugSource::App, message);
}

pub(crate) const ADB_RESET_USER_MESSAGE: &str =
    "ADB 设备离线，请点击状态栏的游戏连接按钮，并选择「重置 ADB」后重试。";

fn scrcpy_stream_start_user_message(error: &str) -> Option<&'static str> {
    if error.contains("device offline") || error.contains("failed to get feature set") {
        Some(ADB_RESET_USER_MESSAGE)
    } else {
        None
    }
}

impl super::ConnectedDevice for Adb {
    fn frame_source(&self, app: &crate::ProfileApp) -> Result<super::FrameSource<'_>, String> {
        Ok(super::FrameSource::Scrcpy {
            adb: self,
            jar: scrcpy_jar(app)?,
        })
    }
    fn reserve(
        &self,
        operation: &crate::device_operation::OperationCancellation,
    ) -> Result<(), String> {
        operation.bind_device(self.serial().ok_or("ADB 尚未连接")?)
    }
    fn screenshot_png(&self, _: &crate::ProfileApp) -> Result<Vec<u8>, String> {
        Adb::screenshot_png(self)
    }
    fn tap_session(&self, _: &crate::ProfileApp) -> Result<super::TapSession, String> {
        let (w, h) = self
            .screen_size()
            .filter(|&(w, h)| w > 0 && h > 0)
            .ok_or("无法读取设备触控尺寸，请检查设备连接后重新开始")?;
        let size = landscape_size((w, h));
        Ok(super::TapSession {
            size,
            touch: touch::build_adb_input(self, size),
            _stream: None,
        })
    }
    fn matches_stream(&self, client: &SidecarClient) -> bool {
        client.can_reuse_stream(self.serial(), self.display_id())
    }
    fn input(
        &self,
        app: &crate::ProfileApp,
        scope: &str,
        client: &SidecarClient,
        size: (u32, u32),
    ) -> Result<super::Input, String> {
        Ok(prepare_input(app, scope, self, client, size))
    }
    fn screenshot_to_file(&self, _: &crate::ProfileApp) -> Result<PathBuf, String> {
        Adb::screenshot_to_file(self)
    }
    fn connected_serial(&self) -> Option<&str> {
        self.serial()
    }
    fn diagnostic_device_info(&self) -> serde_json::Value {
        Adb::diagnostic_device_info(self)
    }
    fn diagnostic_display_info(&self) -> serde_json::Value {
        Adb::diagnostic_display_info(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_size_for_taps_uses_stream_when_adb_size_missing() {
        assert_eq!(input_size_for_taps(None, (1920, 1080)), (1920, 1080));
    }

    #[test]
    fn input_size_for_taps_prefers_adb_size_with_matching_orientation() {
        assert_eq!(
            input_size_for_taps(Some((2560, 1440)), (1920, 1080)),
            (2560, 1440)
        );
    }

    #[test]
    fn input_size_for_taps_swaps_adb_size_to_match_stream_orientation() {
        assert_eq!(
            input_size_for_taps(Some((1080, 1920)), (1920, 1080)),
            (1920, 1080)
        );
    }

    #[test]
    fn stream_mapping_debug_message_reports_mismatched_dimensions() {
        assert_eq!(
            stream_mapping_debug_message("runner", (2560, 1440), (1920, 1080)),
            Some("[runner] using adb input size 2560x1440 with stream frame 1920x1080".to_string())
        );
        assert_eq!(
            stream_mapping_debug_message("runner", (1920, 1080), (1920, 1080)),
            None
        );
    }

    #[test]
    fn scrcpy_stream_start_user_message_recommends_adb_reset_for_offline_device() {
        let error = concat!(
            "start_stream failed: failed to start stream: adb -s 127.0.0.1:5555 push ",
            "/tmp/scrcpy-server.jar /data/local/tmp/scrcpy-server.jar failed (1): ",
            "adb: error: failed to get feature set: device offline"
        );

        assert_eq!(
            scrcpy_stream_start_user_message(error),
            Some(ADB_RESET_USER_MESSAGE)
        );
        assert_eq!(scrcpy_stream_start_user_message("decoder stopped"), None);
    }

    #[test]
    fn stream_errors_separate_recovery_advice_from_details() {
        assert_eq!(
            stream_failure("device offline".into()),
            (
                ADB_RESET_USER_MESSAGE.into(),
                Some("scrcpy 视频流启动失败详情: device offline".into())
            )
        );
        assert_eq!(
            stream_failure("decoder stopped".into()),
            ("启动 scrcpy 视频流失败: decoder stopped".into(), None)
        );
    }
}
