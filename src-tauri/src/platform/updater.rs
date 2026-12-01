use tauri_plugin_updater::{Updater, UpdaterExt};

pub(crate) fn application_updater(webview: &tauri::Webview) -> tauri_plugin_updater::Result<Updater> {
    let builder = webview.updater_builder();
    // The Windows updater runs this hook before launching the installer. Keep
    // windows and update resources available if launch fails; a successful
    // launch is followed by process exit in the updater itself.
    #[cfg(windows)]
    let builder = builder.on_before_exit(|| {});
    builder.build()
}
