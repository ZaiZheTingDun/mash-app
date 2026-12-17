//! Export one frame from the selected backend before opening the save dialog.
use super::{acquire, ProfileApp, ProfileWork};
use std::path::PathBuf;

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
    let png = {
        let _work = app.state::<ProfileWork>().reserve_io()?;
        let lease = acquire(&app)?;
        let device = lease
            .selected
            .backend
            .driver()
            .connect_for_export(&app, &lease.selected)?;
        device.screenshot_png(&app)?
    };
    let target = app
        .file_dialog()
        .add_filter("PNG", &["png"])
        .set_title("保存原始截图")
        .set_file_name("mash-screenshot.png")
        .blocking_save_file();
    target
        .map(|file| save_png(file.into_path().map_err(|err| err.to_string())?, &png))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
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
