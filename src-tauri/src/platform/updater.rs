use tauri_plugin_updater::{Updater, UpdaterExt};

pub(crate) fn application_updater(
    webview: &tauri::Webview,
) -> tauri_plugin_updater::Result<Updater> {
    let builder = webview.updater_builder();
    // The Windows updater runs this hook before launching the installer. Keep
    // windows and update resources available if launch fails; a successful
    // launch is followed by process exit in the updater itself.
    #[cfg(windows)]
    let builder = builder.on_before_exit(|| {});
    builder.build()
}

pub(crate) fn restart_after_update(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    match macos::schedule_relaunch(app) {
        Ok(()) => return,
        Err(error) => eprintln!("[updater] 无法安排退出后重启，改用 Tauri 重启：{error}"),
    }
    app.request_restart();
}

#[cfg(target_os = "macos")]
mod macos {
    use std::io;
    use std::os::unix::process::CommandExt;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use tauri::Manager;

    struct RelaunchOnExit {
        _writer: io::PipeWriter,
    }

    pub(super) fn schedule_relaunch(app: &tauri::AppHandle) -> io::Result<()> {
        let env = app.env();
        // Tauri caches the original path before the updater swaps the .app.
        let binary = tauri::process::current_binary(&env)?;
        let bundle =
            bundle_path(&binary).ok_or_else(|| io::Error::other("当前程序不在 macOS 应用包中"))?;
        let (reader, writer) = io::pipe()?;
        // Keep the write end open for the lifetime of the app. Repeated shutdown
        // notifications must not schedule another relaunch.
        if !app.manage(RelaunchOnExit { _writer: writer }) {
            return Ok(());
        }
        relaunch_command(reader, Path::new("/usr/bin/open"), bundle, &binary)
            .args(env.args_os.iter().skip(1))
            .spawn()?;
        app.exit(0);
        Ok(())
    }

    fn bundle_path(binary: &Path) -> Option<&Path> {
        let dir = binary.parent()?;
        let bundle = dir.parent()?.parent()?;
        (dir.ends_with("Contents/MacOS") && bundle.extension()? == "app").then_some(bundle)
    }

    // Tauri 2.12.7 uses `open -n` before exiting, which can create a second
    // Dock tile. Wait for EOF, then let Launch Services reuse the pinned tile.
    // Pass all paths and arguments as data, including the direct-launch fallback.
    fn relaunch_command(
        reader: io::PipeReader,
        open: &Path,
        bundle: &Path,
        binary: &Path,
    ) -> Command {
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg(
                r#"
                read -r _
                open=$1 bundle=$2 binary=$3
                shift 3
                "$open" -g "$bundle" --args "$@" || exec "$binary" "$@"
            "#,
            )
            .arg("mash-relaunch")
            .arg(open)
            .arg(bundle)
            .arg(binary)
            .stdin(reader)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        command
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_relaunches_a_packaged_application() {
            assert_eq!(
                bundle_path(Path::new("/Applications/Mash Beta.app/Contents/MacOS/mash")),
                Some(Path::new("/Applications/Mash Beta.app"))
            );
            assert_eq!(bundle_path(Path::new("/src/target/debug/mash")), None);
            assert_eq!(bundle_path(Path::new("/tmp/Mash.app/bin/mash")), None);
        }

        #[test]
        fn waits_for_exit_then_opens_the_same_bundle_without_forcing_a_new_instance() {
            let bundle = Path::new("/Applications/Mash Beta's $(echo test).app");
            let (reader, writer) = io::pipe().unwrap();
            let mut helper = relaunch_command(
                reader,
                Path::new("/bin/echo"),
                bundle,
                Path::new("/usr/bin/false"),
            )
            .args(["--mash-profile", "103b8713-393e-4382-83d4-aab260136775"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(100));
            assert!(helper.try_wait().unwrap().is_none());
            drop(writer);
            let output = helper.wait_with_output().unwrap();
            assert!(output.status.success());
            assert_eq!(
                String::from_utf8(output.stdout).unwrap(),
                "-g /Applications/Mash Beta's $(echo test).app --args --mash-profile 103b8713-393e-4382-83d4-aab260136775\n"
            );
        }

        #[test]
        fn falls_back_to_the_executable_with_original_arguments_if_open_fails() {
            let (reader, writer) = io::pipe().unwrap();
            drop(writer);
            let output = relaunch_command(
                reader,
                Path::new("/usr/bin/false"),
                Path::new("/Applications/Mash.app"),
                Path::new("/bin/echo"),
            )
            .arg("$(echo literal)")
            .stdout(Stdio::piped())
            .output()
            .unwrap();
            assert!(output.status.success());
            assert_eq!(output.stdout, b"$(echo literal)\n");
        }
    }
}
