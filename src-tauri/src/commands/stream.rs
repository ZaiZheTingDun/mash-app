//! Stream acceptance and cleanup shared by automation and debug startup.
use crate::operation_log::{self, DebugSource};
use crate::{device::DeviceSession, recognition_diagnostics, screen::SidecarClient};

/// Reject unsupported streams after attempting to preserve startup evidence.
/// Diagnostic and cleanup errors must not replace the resolution error.
pub(super) fn validate_stream_resolution(
    app: &crate::ProfileApp,
    client: &mut SidecarClient,
    device: &DeviceSession,
    size: (u32, u32),
) -> Result<(), String> {
    check_resolution(
        size,
        client,
        |client, reason| {
            recognition_diagnostics::logs::record(app, "stream", reason);
            recognition_diagnostics::save_stream_resolution_failure(
                app, client, device, size, reason,
            )
        },
        |client| client.stop_stream().map_err(|error| error.to_string()),
        |message| operation_log::emit_debug(app, DebugSource::App, message),
    )
}

pub(super) fn check_resolution<T>(
    size: (u32, u32),
    session: &mut T,
    save: impl FnOnce(&mut T, &str) -> Result<(), String>,
    stop: impl FnOnce(&mut T) -> Result<(), String>,
    debug: impl Fn(String),
) -> Result<(), String> {
    if crate::is_supported_stream_resolution(size.0, size.1) {
        return Ok(());
    }

    let reason = crate::stream_resolution_error(size.0, size.1);
    // Capture while the stream is still live. Neither failure replaces the cause.
    if let Err(error) = save(session, &reason) {
        debug(format!("视频流分辨率诊断保存失败: {error}"));
    }
    if let Err(error) = stop(session) {
        debug(format!("停止不支持的视频流失败: {error}"));
    }
    Err(reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_preserves_resolution_error_and_retries_without_cleanup_on_success() {
        let mut events = Vec::new();
        let check = |size, events: &mut Vec<&'static str>| {
            check_resolution(
                size,
                events,
                |events, _| {
                    events.push("save");
                    Err("missing frame".into())
                },
                |events| {
                    events.push("stop");
                    Err("stream already stopped".into())
                },
                |_| {},
            )
        };
        for size in [(960, 540), (1366, 768), (1600, 898), (1600, 905)] {
            events.clear();
            assert_eq!(
                check(size, &mut events),
                Err(crate::stream_resolution_error(size.0, size.1))
            );
            assert_eq!(events, ["save", "stop"]);
            events.clear();
            for supported in [
                (1280, 720),
                (1600, 896),
                (1600, 900),
                (1600, 904),
                (1920, 1080),
                (1920, 1200),
                (2400, 1080),
            ] {
                assert_eq!(check(supported, &mut events), Ok(()));
                assert_eq!(check((supported.1, supported.0), &mut events), Ok(()));
            }
            assert!(events.is_empty());
        }
    }
}
