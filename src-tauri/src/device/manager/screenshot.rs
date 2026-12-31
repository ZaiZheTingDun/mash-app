//! Export one frame from the selected backend before opening the save dialog.
use super::{acquire, ProfileApp, ProfileWork};
use crate::Server;
use chrono::{Local, NaiveDateTime};
use std::{path::PathBuf, sync::Mutex};

fn screenshot_filename(server: Server, captured_at: NaiveDateTime) -> String {
    format!(
        "{}-{}.png",
        server.dir_token(),
        captured_at.format("%Y%m%d%H%M%S")
    )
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

fn save_png(path: PathBuf, png: &[u8]) -> Result<String, String> {
    let target = with_png_extension(path);
    std::fs::write(&target, png).map_err(|err| format!("保存截图失败：{err}"))?;
    Ok(target.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) async fn save_device_screenshot(app: ProfileApp) -> Result<Option<String>, String> {
    let (png, filename) = {
        let _work = app.state::<ProfileWork>().reserve_io()?;
        let lease = acquire(&app)?;
        let device = lease
            .selected
            .backend
            .driver()
            .connect_for_export(&app, &lease.selected)?;
        let server = *app
            .state::<Mutex<Server>>()
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let captured_at = Local::now().naive_local();
        let png = device.screenshot_png(&app)?;
        (png, screenshot_filename(server, captured_at))
    };
    let target = app
        .file_dialog()
        .add_filter("PNG", &["png"])
        .set_title("保存原始截图")
        .set_file_name(filename)
        .blocking_save_file();
    target
        .map(|file| save_png(file.into_path().map_err(|err| err.to_string())?, &png))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeDelta};

    #[test]
    fn screenshot_filename_uses_server_and_local_capture_time() {
        let captured_at = NaiveDate::from_ymd_opt(2026, 12, 31)
            .unwrap()
            .and_hms_opt(23, 3, 5)
            .unwrap();
        for (server, expected) in [
            (Server::Cn, "cn-20261231230305.png"),
            (Server::Jp, "jp-20261231230305.png"),
            (Server::Tw, "tw-20261231230305.png"),
        ] {
            assert_eq!(screenshot_filename(server, captured_at), expected);
        }
    }

    #[test]
    fn screenshot_filename_pads_components_and_changes_only_on_whole_seconds() {
        let captured_at = NaiveDate::from_ymd_opt(2026, 1, 2)
            .unwrap()
            .and_hms_opt(3, 4, 5)
            .unwrap();
        let name = screenshot_filename(Server::Cn, captured_at);
        assert_eq!(name, "cn-20260102030405.png");
        assert_eq!(
            screenshot_filename(Server::Cn, captured_at + TimeDelta::milliseconds(999)),
            name
        );
        assert_eq!(
            screenshot_filename(Server::Cn, captured_at + TimeDelta::seconds(1)),
            "cn-20260102030406.png"
        );
    }

    #[test]
    fn export_writes_original_bytes_to_the_returned_path() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = b"\x89PNG\r\n\x1a\n\x00\xff";
        let saved = save_png(dir.path().join("capture"), bytes).unwrap();
        assert_eq!(PathBuf::from(&saved), dir.path().join("capture.png"));
        assert_eq!(std::fs::read(saved).unwrap(), bytes);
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
