//! MuMu SDK display lookup. The boot ID ties SDK instance selection to the
//! selected ADB transport, including aliases such as emulator-5554 / :5555.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// SDK handles are process-global in MuMu. Serialize short connect/query/close
/// sequences through application-managed state rather than sharing raw handles.
#[derive(Default)]
pub(crate) struct MuMuLookupState(pub(crate) Arc<Mutex<()>>);

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MuMuCaptureTarget {
    serial: String,
    root: PathBuf,
    sdk: PathBuf,
    instance: i32,
    display_id: u32,
    #[cfg(windows)]
    #[serde(skip)]
    boot_id: String,
}

impl MuMuCaptureTarget {
    pub(crate) fn matches(&self, adb_path: &Path, serial: &str, display_id: u32) -> bool {
        self.serial == serial && self.display_id == display_id && imp::same_instance(adb_path, self)
    }
}

#[derive(Default)]
pub(crate) struct MuMuDisplay {
    pub(crate) id: u32,
    pub(crate) is_mumu: bool,
    pub(crate) capture: Option<MuMuCaptureTarget>,
}

pub(crate) fn resolve_mumu_display(
    adb_path: &Path,
    serial: &str,
    selected_root: Option<&Path>,
    allow_renderer: bool,
    report_sdk_fallback: impl FnMut(&str),
) -> Result<MuMuDisplay, String> {
    imp::resolve(
        adb_path,
        serial,
        selected_root,
        allow_renderer,
        report_sdk_fallback,
    )
}

pub(crate) fn discover_mumu_installations() -> Result<Vec<std::path::PathBuf>, String> {
    imp::discover()
}

pub(crate) fn validate_mumu_installation(root: &Path) -> Result<(), String> {
    imp::validate(root)
}

pub(crate) fn is_mumu_device(adb_path: &Path, serial: &str) -> Result<bool, String> {
    imp::is_mumu_device(adb_path, serial)
}

pub(crate) fn supports_emulator_selection() -> bool {
    cfg!(windows)
}

pub(crate) fn matching_mumu_adb_serials(
    adb_path: &Path,
    root: &Path,
    serials: &[String],
) -> Result<Vec<String>, String> {
    imp::matching_adb_serials(adb_path, root, serials)
}

pub(crate) fn run_display_probe() {
    imp::run_display_probe();
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub(super) fn run_display_probe() {}
    pub(super) fn resolve(
        _: &Path,
        _: &str,
        _: Option<&Path>,
        _: bool,
        _: impl FnMut(&str),
    ) -> Result<MuMuDisplay, String> {
        Ok(MuMuDisplay::default())
    }
    pub(super) fn same_instance(_: &Path, _: &MuMuCaptureTarget) -> bool {
        false
    }
    pub(super) fn discover() -> Result<Vec<std::path::PathBuf>, String> {
        Ok(Vec::new())
    }
    pub(super) fn validate(_: &Path) -> Result<(), String> {
        Err("仅 Windows 支持 MuMu 安装路径".into())
    }
    pub(super) fn is_mumu_device(_: &Path, _: &str) -> Result<bool, String> {
        Ok(false)
    }
    pub(super) fn matching_adb_serials(
        _: &Path,
        _: &Path,
        _: &[String],
    ) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::platform::{external_command, output_with_timeout};
    use std::collections::{BTreeSet, HashSet};
    use std::ffi::CString;
    use std::os::windows::ffi::OsStrExt;
    use std::time::Duration;

    struct Instance {
        root: PathBuf,
        index: i32,
        boot_id: String,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryExW(
            path: *const u16,
            file: *mut std::ffi::c_void,
            flags: u32,
        ) -> *mut std::ffi::c_void;
        fn GetProcAddress(module: *mut std::ffi::c_void, name: *const u8) -> *mut std::ffi::c_void;
        fn FreeLibrary(module: *mut std::ffi::c_void) -> i32;
    }

    struct Library(*mut std::ffi::c_void);

    impl Library {
        unsafe fn load(path: &Path) -> Result<Self, String> {
            let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            // Resolve dependencies in the SDK directory and trusted host paths,
            // excluding the application's current working directory.
            let handle = LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), 0x1100);
            if handle.is_null() {
                Err(format!(
                    "加载 MuMu SDK 失败: {}",
                    std::io::Error::last_os_error()
                ))
            } else {
                Ok(Self(handle))
            }
        }

        unsafe fn symbol(&self, name: &[u8]) -> Result<*mut std::ffi::c_void, String> {
            let address = GetProcAddress(self.0, name.as_ptr());
            if address.is_null() {
                Err(format!(
                    "MuMu SDK 缺少接口 {}",
                    String::from_utf8_lossy(name)
                ))
            } else {
                Ok(address)
            }
        }
    }

    impl Drop for Library {
        fn drop(&mut self) {
            unsafe {
                FreeLibrary(self.0);
            }
        }
    }

    fn run(path: &Path, args: &[&str]) -> Result<String, String> {
        let mut command = external_command(path);
        command.args(args);
        let output = output_with_timeout(&mut command, Duration::from_secs(5))
            .map_err(|error| format!("MuMu 设备查询失败: {error}"))?;
        // Android's pidof exits with 1 and no output when the app is stopped.
        let stopped = args.get(3) == Some(&"pidof")
            && output.status.code() == Some(1)
            && output.stdout.is_empty()
            && output.stderr.is_empty();
        if !output.status.success() && !stopped {
            return Err(format!(
                "MuMu 设备查询失败: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn manager_path(root: &Path) -> Option<PathBuf> {
        ["nx_main/MuMuManager.exe", "shell/MuMuManager.exe"]
            .iter()
            .map(|part| root.join(part))
            .find(|path| path.is_file())
    }

    fn sdk_path(root: &Path) -> Option<PathBuf> {
        let direct = [
            "nx_device/15.0/shell/sdk/external_renderer_ipc.dll",
            "nx_device/15.0/shell/sdk/external_renderer_ipc/external_renderer_ipc.dll",
            "nx_device/12.0/shell/sdk/external_renderer_ipc.dll",
            "nx_device/12.0/shell/sdk/external_renderer_ipc/external_renderer_ipc.dll",
            "nx_main/sdk/external_renderer_ipc.dll",
            "shell/sdk/external_renderer_ipc.dll",
            "shell/sdk/external_renderer_ipc/external_renderer_ipc.dll",
        ]
        .iter()
        .map(|part| root.join(part))
        .find(|path| path.is_file());
        if direct.is_some() {
            return direct;
        }
        let versions = std::fs::read_dir(root.join("nx_device")).ok()?;
        for version in versions.flatten().filter(|entry| entry.path().is_dir()) {
            for part in [
                "shell/sdk/external_renderer_ipc.dll",
                "shell/sdk/external_renderer_ipc/external_renderer_ipc.dll",
            ] {
                let candidate = version.path().join(part);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    pub(super) fn validate(root: &Path) -> Result<(), String> {
        if !root.is_dir() {
            return Err("MuMu 安装目录不存在".into());
        }
        if manager_path(root).is_none() {
            return Err("所选目录中找不到 MuMuManager.exe，请选择 MuMu 安装根目录".into());
        }
        Ok(())
    }

    pub(super) fn discover() -> Result<Vec<PathBuf>, String> {
        // Process paths cover portable installations; uninstall records also
        // make an installation available when only the device process runs.
        let paths = run(Path::new("powershell.exe"), &["-NoProfile", "-NonInteractive", "-Command",
            "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); Get-Process MuMuNxMain,MuMuNxDevice,MuMuPlayer -ErrorAction SilentlyContinue | ForEach-Object { $_.Path }; exit 0"])?;
        let mut roots = BTreeSet::new();
        for path in paths.lines().map(str::trim).filter(|path| !path.is_empty()) {
            for root in Path::new(path).ancestors().skip(1).take(6) {
                if validate(root).is_ok() {
                    roots.insert(root.to_path_buf());
                }
            }
        }
        let registered = run(Path::new("powershell.exe"), &["-NoProfile", "-NonInteractive", "-Command",
            "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); $keys = @('HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*','HKLM:\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*','HKCU:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*'); Get-ItemProperty $keys -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -match 'MuMu' } | ForEach-Object { $_.InstallLocation }; exit 0"])?;
        for path in registered
            .lines()
            .map(str::trim)
            .filter(|path| !path.is_empty())
        {
            let root = PathBuf::from(path.trim_matches('"'));
            if validate(&root).is_ok() {
                roots.insert(root);
            }
        }
        let mut paths: Vec<_> = roots.into_iter().collect();
        paths.sort_by_key(|path| path.to_string_lossy().to_ascii_lowercase());
        paths.dedup_by(|left, right| {
            left.to_string_lossy()
                .eq_ignore_ascii_case(&right.to_string_lossy())
        });
        Ok(paths)
    }

    pub(super) fn is_mumu_device(adb_path: &Path, serial: &str) -> Result<bool, String> {
        let display = run(adb_path, &["-s", serial, "shell", "dumpsys", "display"])?;
        Ok(display.to_ascii_lowercase().contains("mumuscreen"))
    }

    pub(super) fn matching_adb_serials(
        adb_path: &Path,
        root: &Path,
        serials: &[String],
    ) -> Result<Vec<String>, String> {
        validate(root)?;
        let manager = manager_path(root).ok_or("找不到 MuMuManager.exe")?;
        let indexes = super::running_indexes(&run(&manager, &["info", "--vmindex", "all"])?)?;
        let mut boot_ids = HashSet::new();
        for index in indexes {
            let index = index.to_string();
            if let Ok(output) = run(
                &manager,
                &[
                    "adb",
                    "--vmindex",
                    &index,
                    "--cmd",
                    "shell cat /proc/sys/kernel/random/boot_id",
                ],
            ) {
                if let Some(boot_id) = super::boot_id(&output) {
                    boot_ids.insert(boot_id);
                }
            }
        }
        if boot_ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(serials
            .iter()
            .filter(|serial| {
                run(
                    adb_path,
                    &[
                        "-s",
                        serial.as_str(),
                        "shell",
                        "cat",
                        "/proc/sys/kernel/random/boot_id",
                    ],
                )
                .ok()
                .and_then(|output| super::boot_id(&output))
                .is_some_and(|boot_id| boot_ids.contains(&boot_id))
            })
            .cloned()
            .collect())
    }

    fn verified_sdk_path(root: &Path, sdk: &Path) -> Result<PathBuf, String> {
        let root = root.canonicalize().map_err(|error| error.to_string())?;
        let sdk = sdk.canonicalize().map_err(|error| error.to_string())?;
        if !sdk.starts_with(&root)
            || !sdk
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("external_renderer_ipc.dll"))
        {
            return Err("MuMu SDK 不在已确认的安装目录内".into());
        }
        verify_sdk_publisher(&sdk)?;
        Ok(sdk)
    }

    fn verify_sdk_publisher(sdk: &Path) -> Result<(), String> {
        const SCRIPT: &str =
            include_str!("../../../sidecar/cv-code/mash_cv/host/mumu_authenticode.txt");
        let system_root = std::env::var_os("SystemRoot").ok_or("无法确定 Windows 系统目录")?;
        let powershell =
            PathBuf::from(system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let mut command = external_command(&powershell);
        command
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .env("MASH_RENDERER_SIGNATURE_PATH", sdk);
        let output = output_with_timeout(&mut command, Duration::from_secs(5))
            .map_err(|error| format!("MuMu SDK 签名校验失败：{error}"))?;
        if output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "verified" {
            Ok(())
        } else {
            Err("无法验证 MuMu SDK 的发布者".into())
        }
    }

    pub(super) fn resolve(
        adb_path: &Path,
        serial: &str,
        selected_root: Option<&Path>,
        allow_renderer: bool,
        mut report_sdk_fallback: impl FnMut(&str),
    ) -> Result<MuMuDisplay, String> {
        let displays = run(adb_path, &["-s", serial, "shell", "dumpsys", "display"])?;
        let mut is_mumu = displays.to_ascii_lowercase().contains("mumuscreen");
        let mut matched = None;
        let mut checked_instance = false;
        let id = super::resolve_for_displays(&displays, || {
            checked_instance = true;
            let Some(instance) = match_instance(adb_path, serial, is_mumu, selected_root)? else {
                return Ok(None);
            };
            is_mumu = true;
            let packages = super::running_game_packages(|args| {
                let mut scoped = vec!["-s", serial, "shell"];
                scoped.extend_from_slice(args);
                run(adb_path, &scoped)
            })?;
            let (id, sdk) = super::resolve_running_game_display(
                &packages,
                &displays,
                || {
                    run(
                        adb_path,
                        &["-s", serial, "shell", "dumpsys", "activity", "activities"],
                    )
                },
                |package| probe_display(&instance, package),
                &mut report_sdk_fallback,
            )?;
            matched = sdk.map(|sdk| (instance, sdk));
            Ok(Some(id))
        })?
        .unwrap_or(0);

        // A single default display needs no SDK lookup to work with scrcpy.
        // Renderer discovery is optional in that case and must not block it.
        if allow_renderer && !checked_instance && (is_mumu || selected_root.is_some()) {
            match match_instance(adb_path, serial, is_mumu, selected_root) {
                Ok(instance) => {
                    is_mumu |= instance.is_some();
                    matched = instance.and_then(|instance| {
                        let sdk = sdk_path(&instance.root)?;
                        Some((instance, sdk))
                    });
                }
                Err(error) => eprintln!("[mumu] renderer unavailable for {serial}: {error}"),
            }
        }
        let capture = matched
            .filter(|_| allow_renderer)
            .map(|(instance, sdk)| MuMuCaptureTarget {
                serial: serial.into(),
                root: instance.root,
                sdk,
                instance: instance.index,
                display_id: id,
                boot_id: instance.boot_id,
            });
        Ok(MuMuDisplay {
            id,
            is_mumu,
            capture,
        })
    }

    fn match_instance(
        adb_path: &Path,
        serial: &str,
        is_mumu: bool,
        selected_root: Option<&Path>,
    ) -> Result<Option<Instance>, String> {
        let roots = match selected_root {
            Some(root) => {
                validate(root).map_err(|error| {
                    format!("所选 MuMu 安装路径不可用，请在“选择模拟器”中重新选择：{error}")
                })?;
                vec![root.to_path_buf()]
            }
            None => discover().map_err(|error| {
                format!("自动发现 MuMu 失败，请在右下角“选择模拟器”中指定安装路径：{error}")
            })?,
        };
        let installations: Vec<_> = roots
            .into_iter()
            .filter_map(|root| manager_path(&root).map(|manager| (root, manager)))
            .collect();
        if installations.is_empty() {
            return if is_mumu {
                Err("无法匹配所选 MuMu 设备。请在右下角核对“选择设备”，并在“选择模拟器”中指定 MuMu 安装路径".into())
            } else {
                Ok(None)
            };
        }
        let identity = run(
            adb_path,
            &[
                "-s",
                serial,
                "shell",
                "cat",
                "/proc/sys/kernel/random/boot_id",
            ],
        )?;
        let identity = super::boot_id(&identity).ok_or("无法确定所选 ADB 设备的启动标识")?;
        let mut matches = Vec::new();
        let mut query_errors = Vec::new();
        let mut running_count = 0usize;
        for (root, manager) in installations {
            let indexes = run(&manager, &["info", "--vmindex", "all"])
                .and_then(|info| super::running_indexes(&info));
            let indexes = match indexes {
                Ok(indexes) => indexes,
                Err(error) => {
                    query_errors.push(format!("{}: {error}", root.display()));
                    continue;
                }
            };
            running_count += indexes.len();
            for index in indexes {
                let index_string = index.to_string();
                let candidate = run(
                    &manager,
                    &[
                        "adb",
                        "--vmindex",
                        &index_string,
                        "--cmd",
                        "shell cat /proc/sys/kernel/random/boot_id",
                    ],
                );
                match candidate {
                    Ok(value) => {
                        if super::boot_id(&value).as_deref() == Some(&identity) {
                            matches.push(Instance {
                                root: root.clone(),
                                index,
                                boot_id: identity.clone(),
                            });
                        }
                    }
                    Err(error) => {
                        query_errors.push(format!("{} 实例 {index}: {error}", root.display()))
                    }
                }
            }
        }
        match matches.len() {
            0 if selected_root.is_some() => {
                if !query_errors.is_empty() {
                    return Err(format!(
                        "所选 MuMu 安装目录查询失败：{}",
                        query_errors.join("；")
                    ));
                }
                if running_count == 0 {
                    return Err("所选 MuMu 安装目录没有运行中的实例，请启动模拟器或在“选择模拟器”中切换路径".into());
                }
                return Err(
                    "所选 MuMu 安装目录中的实例与 ADB 设备不一致，请核对“选择设备”和“选择模拟器”"
                        .into(),
                );
            }
            0 if !query_errors.is_empty() && is_mumu => {
                return Err(format!(
                    "MuMu 实例查询失败，请在“选择模拟器”中核对安装路径：{}",
                    query_errors.join("；")
                ));
            }
            0 if is_mumu => Err("无法匹配所选 MuMu 设备。请在右下角核对“选择设备”，并在“选择模拟器”中指定 MuMu 安装路径".into()),
            0 => Ok(None),
            1 => Ok(matches.pop()),
            _ => Err("多个 MuMu 实例匹配同一 ADB 设备，请在“选择模拟器”中指定安装路径".into()),
        }
    }

    pub(super) fn same_instance(adb_path: &Path, target: &MuMuCaptureTarget) -> bool {
        let Some(manager) = manager_path(&target.root) else {
            return false;
        };
        let matches_boot = |value: Result<String, String>| {
            value.ok().and_then(|out| super::boot_id(&out)).as_ref() == Some(&target.boot_id)
        };
        matches_boot(run(
            adb_path,
            &[
                "-s",
                &target.serial,
                "shell",
                "cat",
                "/proc/sys/kernel/random/boot_id",
            ],
        )) && matches_boot(run(
            &manager,
            &[
                "adb",
                "--vmindex",
                &target.instance.to_string(),
                "--cmd",
                "shell cat /proc/sys/kernel/random/boot_id",
            ],
        ))
    }

    const DISPLAY_PROBE_ARG: &str = "--mash-mumu-display-probe";
    const DISPLAY_PROBE_RESULT: &str = "mash-mumu-display=";

    fn probe_display(instance: &Instance, package: &str) -> Result<(u32, PathBuf), String> {
        let sdk = sdk_path(&instance.root).ok_or("MuMu SDK 不存在，请更新 MuMu 模拟器")?;
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let mut command = external_command(&executable);
        command
            .arg(DISPLAY_PROBE_ARG)
            .arg(&instance.root)
            .arg(&sdk)
            .arg(instance.index.to_string())
            .arg(package);
        let output = output_with_timeout(&mut command, Duration::from_secs(8))
            .map_err(|error| format!("MuMu SDK 显示屏查询失败：{error}"))?;
        if !output.status.success() {
            return Err(format!(
                "MuMu SDK 显示屏查询失败：{}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let id = String::from_utf8_lossy(&output.stdout)
            .lines()
            .rev()
            .find_map(|line| line.trim().strip_prefix(DISPLAY_PROBE_RESULT)?.parse().ok())
            .ok_or("MuMu SDK 未返回有效显示屏")?;
        Ok((id, sdk))
    }

    pub(super) fn run_display_probe() {
        let mut args = std::env::args_os().skip(1);
        if args.next().as_deref() != Some(std::ffi::OsStr::new(DISPLAY_PROBE_ARG)) {
            return;
        }
        let result = (|| {
            let root = PathBuf::from(args.next().ok_or("缺少 MuMu 安装目录")?);
            let sdk = PathBuf::from(args.next().ok_or("缺少 MuMu SDK 路径")?);
            let index = args
                .next()
                .and_then(|value| value.to_str()?.parse::<i32>().ok())
                .filter(|index| *index >= 0)
                .ok_or("MuMu 实例编号无效")?;
            let package = args
                .next()
                .and_then(|value| value.into_string().ok())
                .ok_or("MuMu 游戏包名无效")?;
            let sdk = verified_sdk_path(&root, &sdk)?;
            sdk_display(&root, index, &sdk, &package)
        })();
        match result {
            Ok(id) => println!("{DISPLAY_PROBE_RESULT}{id}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        std::process::exit(0);
    }

    fn sdk_display(root: &Path, index: i32, sdk: &Path, package: &str) -> Result<u32, String> {
        let root: Vec<u16> = root.as_os_str().encode_wide().chain(Some(0)).collect();
        let package_c = CString::new(package).map_err(|error| error.to_string())?;
        // SDK ABI: MaaXYZ/EmulatorExtras/Mumu/external_renderer_ipc.
        // All symbols and the handle stay within the loaded library's lifetime.
        unsafe {
            let library = Library::load(sdk)?;
            let connect: unsafe extern "C" fn(*const u16, i32) -> i32 =
                std::mem::transmute(library.symbol(b"nemu_connect\0")?);
            let disconnect: unsafe extern "C" fn(i32) =
                std::mem::transmute(library.symbol(b"nemu_disconnect\0")?);
            let display: unsafe extern "C" fn(i32, *const std::ffi::c_char, i32) -> i32 =
                std::mem::transmute(library.symbol(b"nemu_get_display_id\0")?);
            let handle = connect(root.as_ptr(), index);
            if handle <= 0 {
                return Err("连接 MuMu SDK 失败".into());
            }
            let id = display(handle, package_c.as_ptr(), 0);
            disconnect(handle);
            u32::try_from(id)
                .map_err(|_| format!("MuMu 找不到 FGO 的显示屏（{package}），请确认游戏正在运行"))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        #[ignore = "read-only live probe; set MASH_LIVE_ADB_SERIAL"]
        fn live_package_display_lookup() {
            let serial = std::env::var("MASH_LIVE_ADB_SERIAL").expect("set selected ADB serial");
            let adb = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/adb/adb.exe");
            let displays = run(&adb, &["-s", &serial, "shell", "dumpsys", "display"]).unwrap();
            let instance = match_instance(&adb, &serial, true, None).unwrap().unwrap();
            let packages = super::super::running_game_packages(|args| {
                let mut scoped = vec!["-s", &serial, "shell"];
                scoped.extend_from_slice(args);
                run(&adb, &scoped)
            })
            .unwrap();
            let package = packages.confirmed().expect("focus the intended client");
            let sdk = sdk_path(&instance.root).unwrap();
            let sdk = verified_sdk_path(&instance.root, &sdk).unwrap();
            let id = sdk_display(&instance.root, instance.index, &sdk, package).unwrap();
            assert!(super::super::logical_display_ids(&displays).contains(&id));
        }
    }
}

// Use only the current, resumed activity of the exact target package.
// A historical task or an ambiguous match cannot establish a safe touch target.
#[cfg(any(windows, test))]
fn resumed_game_targets(
    activities: &str,
    is_candidate: impl Fn(&str) -> bool,
) -> std::collections::BTreeSet<(u32, &str)> {
    let mut current = None;
    let mut matches = std::collections::BTreeSet::new();
    for raw in activities.lines() {
        let line = raw.trim();
        if let Some(header) = line.strip_prefix("Display #") {
            current = header
                .strip_suffix(" (activities from top to bottom):")
                .and_then(|id| id.parse::<u32>().ok());
            continue;
        }
        if !line.is_empty() && line == raw {
            current = None;
        }
        // Android's `Resumed:` display summary can contain a pausing or
        // merely focusable task. Use the task's actual resumed record.
        let Some(activity) = line
            .strip_prefix("topResumedActivity=")
            .or_else(|| line.strip_prefix("mResumedActivity:"))
            .or_else(|| line.strip_prefix("mResumedActivity="))
        else {
            continue;
        };
        let Some(id) = current else { continue };
        if !activity.trim_start().starts_with("ActivityRecord{") {
            continue;
        }
        if let Some((package, _)) = activity
            .split_whitespace()
            .find_map(|token| token.split_once('/'))
        {
            if is_candidate(package) {
                matches.insert((id, package));
            }
        }
    }
    matches
}

#[cfg(any(windows, test))]
fn logical_display_ids(output: &str) -> std::collections::BTreeSet<u32> {
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("Display ")
                .and_then(|rest| rest.strip_suffix(':'))
                .or_else(|| line.strip_prefix("mDisplayId="))
                .and_then(|id| id.parse().ok())
        })
        .collect()
}

/// Only logical display IDs belong here; physical/SurfaceFlinger IDs cannot
/// establish whether the default Android display is the only available one.
#[cfg(any(windows, test))]
fn resolve_for_displays(
    output: &str,
    lookup: impl FnOnce() -> Result<Option<u32>, String>,
) -> Result<Option<u32>, String> {
    let ids = logical_display_ids(output);
    if ids.is_empty() {
        return Err("无法识别设备的逻辑显示屏，请检查 ADB 连接后重试".into());
    }
    if ids.len() == 1 && ids.contains(&0) {
        return Ok(Some(0));
    }
    lookup()
}

#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
enum RunningGamePackages {
    Confirmed {
        package: String,
        display_id: Option<u32>,
        other_packages: Vec<String>,
    },
    Ambiguous(Vec<String>),
}

#[cfg(any(windows, test))]
impl RunningGamePackages {
    fn confirmed(&self) -> Option<&str> {
        match self {
            Self::Confirmed { package, .. } => Some(package),
            Self::Ambiguous(_) => None,
        }
    }

    fn is_running(&self, package: &str) -> bool {
        match self {
            Self::Confirmed {
                package: target,
                other_packages,
                ..
            } => target == package || other_packages.iter().any(|candidate| candidate == package),
            Self::Ambiguous(running) => running.iter().any(|candidate| candidate == package),
        }
    }
}

#[cfg(any(windows, test))]
fn resolve_running_game_display<T>(
    packages: &RunningGamePackages,
    displays: &str,
    query_activities: impl Fn() -> Result<String, String>,
    query_sdk: impl FnOnce(&str) -> Result<(u32, T), String>,
    mut report_sdk_fallback: impl FnMut(&str),
) -> Result<(u32, Option<T>), String> {
    let logical_ids = logical_display_ids(displays);
    let window_display = match packages {
        RunningGamePackages::Confirmed { display_id, .. } => *display_id,
        RunningGamePackages::Ambiguous(_) => None,
    };
    let focused_display = window_display.filter(|id| logical_ids.contains(id));
    // Skip the activities probe when the current window already provides
    // both the selected package and a known logical display.
    let activities = match focused_display {
        Some(_) => Ok(String::new()),
        None => query_activities(),
    };
    let resumed = activities
        .as_deref()
        .ok()
        .map(|dump| resumed_game_targets(dump, |package| packages.is_running(package)))
        .unwrap_or_default();
    let unconfirmed = || {
        activities.as_ref().err().cloned().unwrap_or_else(|| {
            "无法通过 ADB 确认唯一的游戏客户端和显示屏。请将目标客户端切到前台后重试".to_owned()
        })
    };

    let (package, adb_display) = match packages.confirmed() {
        Some(package) => {
            let mut displays = resumed
                .iter()
                .filter_map(|(id, owner)| (*owner == package).then_some(*id));
            let first = displays.next();
            if displays.next().is_some() {
                return Err(unconfirmed());
            }
            let display = focused_display.or(first.filter(|id| logical_ids.contains(id)));
            (package, display.ok_or_else(unconfirmed))
        }
        None => {
            let (id, package) = resumed
                .first()
                .copied()
                .filter(|(id, _)| resumed.len() == 1 && logical_ids.contains(id))
                .ok_or_else(unconfirmed)?;
            (package, Ok(id))
        }
    };
    let sdk = query_sdk(package).and_then(|(id, sdk)| {
        if !logical_ids.contains(&id) {
            return Err(format!("MuMu SDK 返回了未知显示屏 {id}"));
        }
        // Prefer a coherent activity snapshot over a stale window display.
        // A stale or unknown window ID alone is still evidence against the
        // SDK choosing a different display.
        let adb_expected = adb_display.as_ref().ok().copied().or(window_display);
        if adb_expected.is_some_and(|expected| expected != id) {
            return Err(format!("MuMu SDK 显示屏 {id} 与 ADB 确认的显示屏不一致"));
        }
        if resumed
            .iter()
            .any(|(display, owner)| *owner == package && *display != id)
        {
            return Err(format!(
                "ADB 显示目标游戏客户端正在另一显示屏运行，而非显示屏 {id}"
            ));
        }
        if resumed
            .iter()
            .any(|(display, owner)| *display == id && *owner != package)
            && !resumed.contains(&(id, package))
        {
            return Err(format!("ADB 显示另一个游戏客户端正在显示屏 {id} 运行"));
        }
        Ok((id, Some(sdk)))
    });
    match sdk {
        Ok(resolved) => Ok(resolved),
        Err(error) => {
            report_sdk_fallback(&error);
            adb_display
                .map(|id| (id, None))
                .map_err(|adb_error| format!("{error}。{adb_error}"))
        }
    }
}

#[cfg(any(windows, test))]
fn running_game_packages(
    mut query: impl FnMut(&[&str]) -> Result<String, String>,
) -> Result<RunningGamePackages, String> {
    let packages = query(&["pm", "list", "packages"])?;
    let candidates: std::collections::BTreeSet<_> = packages
        .lines()
        .filter_map(|line| line.trim().strip_prefix("package:"))
        .filter(|package| {
            let lower = package.to_ascii_lowercase();
            ["fgo", "fatego", "fategrandorder"]
                .iter()
                .any(|keyword| lower.contains(keyword))
        })
        .collect();
    let mut running = Vec::new();
    for package in candidates {
        let pids = query(&["pidof", package])?;
        if !pids.trim().is_empty() {
            running.push(package);
        }
    }
    match running.as_slice() {
        [] => Err("请先启动 FGO".into()),
        [package] => Ok(RunningGamePackages::Confirmed {
            package: (*package).into(),
            display_id: None,
            other_packages: Vec::new(),
        }),
        _ => {
            let reason = match query(&["dumpsys", "window"]) {
                Ok(windows) => {
                    if let Some((package, display_id)) = focused_game(&windows) {
                        if running.contains(&package) {
                            return Ok(RunningGamePackages::Confirmed {
                                package: package.into(),
                                display_id,
                                other_packages: running
                                    .iter()
                                    .filter(|candidate| **candidate != package)
                                    .map(|candidate| (*candidate).to_owned())
                                    .collect(),
                            });
                        }
                    }
                    "无法确定前台目标游戏".to_string()
                }
                Err(error) => format!("查询前台窗口失败：{error}"),
            };
            eprintln!(
                "[mumu] warning: {reason}，检测到多个运行中的 FGO {running:?}，通过 ADB 确认目标"
            );
            Ok(RunningGamePackages::Ambiguous(
                running.into_iter().map(str::to_owned).collect(),
            ))
        }
    }
}

/// Android can retain a focused window on each keep-alive display. Only the
/// top-focused display represents the user's foreground when these differ.
#[cfg(any(windows, test))]
fn focused_game(output: &str) -> Option<(&str, Option<u32>)> {
    // ANR history contains another display dump before the current state.
    // Keep the final display section and its following windows section only.
    const HEADER: &str = "WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)";
    let lines: Vec<_> = output.lines().collect();
    let start = lines.iter().rposition(|line| line.trim_end() == HEADER)?;
    let current = &lines[start + 1..];
    let display_id = |value: &str| {
        value
            .split(|ch: char| !ch.is_ascii_digit())
            .next()
            .and_then(|id| id.parse::<u32>().ok())
    };
    let top = current.iter().find_map(|line| {
        line.trim()
            .strip_prefix("mTopFocusedDisplayId=")
            .and_then(display_id)
    });
    let mut current_display = None;
    let mut global_focus_section = false;
    let mut focused = std::collections::BTreeSet::new();
    for line in current.iter().map(|line| line.trim()) {
        if line.starts_with("WINDOW MANAGER ") {
            current_display = None;
            global_focus_section = line == "WINDOW MANAGER WINDOWS (dumpsys window windows)";
        }
        if let Some(id) = line
            .strip_prefix("Display: mDisplayId=")
            .or_else(|| line.strip_prefix("Display #"))
            .and_then(display_id)
        {
            current_display = Some(id);
        }
        let belongs_to_top = top.is_some() && current_display == top;
        let is_global = global_focus_section && current_display.is_none();
        if !belongs_to_top && !is_global {
            continue;
        }
        if let Some(package) = line.strip_prefix("mCurrentFocus=").and_then(|focus| {
            focus
                .split_whitespace()
                .find_map(|part| part.split_once('/').map(|(package, _)| package))
        }) {
            focused.insert((package, current_display.or(top)));
        }
    }
    let (package, id) = *focused.first()?;
    if focused.iter().any(|(other, _)| *other != package) {
        return None;
    }
    // The package can be known even when we cannot associate it with one display.
    let display_id = (focused.len() == 1).then_some(id).flatten();
    Some((package, display_id))
}

#[cfg(any(windows, test))]
fn boot_id(output: &str) -> Option<String> {
    output
        .lines()
        .map(str::trim)
        .find(|line| {
            line.len() == 36
                && line.bytes().enumerate().all(|(index, byte)| {
                    if [8, 13, 18, 23].contains(&index) {
                        byte == b'-'
                    } else {
                        byte.is_ascii_hexdigit()
                    }
                })
        })
        .map(str::to_ascii_lowercase)
}

#[cfg(any(windows, test))]
fn running_indexes(info: &str) -> Result<Vec<i32>, String> {
    let info: serde_json::Value =
        serde_json::from_str(info).map_err(|error| format!("无法解析 MuMu 实例信息: {error}"))?;
    let instances = info.as_object().ok_or("MuMu 实例信息不是对象")?;
    Ok(instances
        .iter()
        .filter(|(_, value)| value["is_android_started"].as_bool() == Some(true))
        .filter_map(|(key, value)| {
            value["index"]
                .as_i64()
                .and_then(|index| i32::try_from(index).ok())
                .or_else(|| value["index"].as_str().unwrap_or(key).parse::<i32>().ok())
        })
        .filter(|index| *index >= 0)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resumed_game_display(
        activities: &str,
        displays: &str,
        is_candidate: impl Fn(&str) -> bool,
    ) -> Option<u32> {
        let resumed = resumed_game_targets(activities, is_candidate);
        let (id, _) = *resumed.first()?;
        (resumed.len() == 1 && logical_display_ids(displays).contains(&id)).then_some(id)
    }

    #[test]
    fn adb_display_fallback_requires_one_resumed_package_on_a_known_display() {
        let displays = "Display 0:\nDisplay 2:";
        let activities = concat!(
            "Display #0 (activities from top to bottom):\n",
            "  mResumedActivity: ActivityRecord{1 u0 com.launcher/.Home t1}\n",
            "Display #2 (activities from top to bottom):\n",
            "  mResumedActivity: ActivityRecord{2 u0 com.bilibili.fatego/.Game t2}",
        );
        assert_eq!(
            resumed_game_display(activities, displays, |package| package
                == "com.bilibili.fatego"),
            Some(2)
        );
        assert_eq!(
            resumed_game_display(activities, "Display 0:", |package| package
                == "com.bilibili.fatego"),
            None
        );
        assert_eq!(
            resumed_game_display(activities, displays, |package| package == "com.bilibili"),
            None
        );
        let duplicate = activities.replace("com.launcher/.Home", "com.bilibili.fatego/.Game");
        assert_eq!(
            resumed_game_display(&duplicate, displays, |package| package
                == "com.bilibili.fatego"),
            None
        );
        let historic = activities.replace(
            "mResumedActivity: ActivityRecord{2",
            "Hist #0: ActivityRecord{2",
        );
        assert_eq!(
            resumed_game_display(&historic, displays, |package| package
                == "com.bilibili.fatego"),
            None
        );
    }

    #[test]
    fn focused_summary_does_not_count_a_pausing_game_as_resumed() {
        let displays = "Display 0:\nDisplay 2:\nDisplay 5:";
        let pausing = concat!(
            "Display #5 (activities from top to bottom):\n",
            "    topPausingActivity=ActivityRecord{2 u0 com.aniplex.fategrandorder/.Game t2}\n",
            "  Resumed activities in task display areas (from top to bottom):\n",
            "    Resumed: ActivityRecord{2 u0 com.aniplex.fategrandorder/.Game t2}\n",
        );
        let is_candidate = |package: &str| {
            ["com.bilibili.fatego", "com.aniplex.fategrandorder"].contains(&package)
        };
        assert_eq!(resumed_game_display(pausing, displays, is_candidate), None);

        let activities = format!(
            "{pausing}Display #2 (activities from top to bottom):\n    topResumedActivity=ActivityRecord{{1 u0 com.bilibili.fatego/.Game t1}}\n"
        );
        assert_eq!(
            resumed_game_display(&activities, displays, is_candidate),
            Some(2)
        );
    }

    #[test]
    fn default_display_skips_all_package_and_sdk_queries() {
        for dump in [
            "Logical Displays: size=1\n  Display 0:\n    mDisplayId=0",
            "LogicalDisplay:\n    mDisplayId=0",
        ] {
            assert_eq!(
                resolve_for_displays(dump, || panic!("must not inspect apps or SDK")),
                Ok(Some(0))
            );
        }
    }

    #[test]
    fn extra_logical_displays_require_lookup_and_preserve_errors() {
        let dump = "Display 0:\n mDisplayId=0\nDisplay 2:\n mDisplayId=2";
        assert_eq!(resolve_for_displays(dump, || Ok(Some(2))), Ok(Some(2)));
        assert_eq!(resolve_for_displays(dump, || Ok(None)), Ok(None));
        assert_eq!(
            resolve_for_displays(dump, || Err("SDK failure".into())),
            Err("SDK failure".into())
        );
        assert!(resolve_for_displays("Display 2:", || Err("lookup".into())).is_err());
        for dump in [
            "",
            "device offline",
            "Physical Display 0:",
            "DisplayDeviceInfo{displayId 0}",
        ] {
            assert!(resolve_for_displays(dump, || panic!("unknown topology")).is_err());
        }
    }

    /// Simulate ADB responses; unexpected queries fail the test, especially
    /// foreground lookups when just one game is running in the background.
    fn discover(
        packages: &[&str],
        running: &[&str],
        windows: Option<&str>,
    ) -> Result<Option<String>, String> {
        running_game_packages(|args| match args {
            ["pm", "list", "packages"] => Ok(packages
                .iter()
                .map(|package| format!("package:{package}\r\n"))
                .collect()),
            ["pidof", package] => Ok(if running.contains(package) {
                "123 456\n"
            } else {
                ""
            }
            .into()),
            ["dumpsys", "window"] => Ok(windows.expect("unexpected foreground lookup").into()),
            _ => panic!("unexpected ADB query: {args:?}"),
        })
        .map(|packages| packages.confirmed().map(str::to_owned))
    }

    #[test]
    fn official_and_channel_packages_are_discovered_without_server_selection() {
        for package in [
            "com.bilibili.fatego",
            "com.aniplex.fategrandorder",
            "com.bilibili.fgo.mi",
            "com.bilibili.fgo.mz",
            "com.tencent.tmgp.fgo",
            "com.bilibili.fgo.uc",
            "com.bilibili.fgo.huawei",
            "com.bilibili.fgo.vivo",
            "com.bilibili.fgo.nearme.gamecenter",
            "other.channel.FGO.custom",
        ] {
            // Return the exact installed package, including its case/suffix.
            assert_eq!(
                discover(&["com.android.launcher", package], &[package], None),
                Ok(Some(package.into()))
            );
        }
    }

    #[test]
    fn installed_but_stopped_games_and_unrelated_apps_are_not_selected() {
        assert_eq!(
            discover(&["com.bilibili.fgo.mi"], &[], None),
            Err("请先启动 FGO".into())
        );
        assert!(discover(&["com.android.launcher"], &["com.android.launcher"], None).is_err());
        assert!(discover(&[], &[], None).is_err());
        assert_eq!(
            discover(
                &["com.bilibili.fgo.mi", "com.aniplex.fategrandorder"],
                &["com.bilibili.fgo.mi"],
                None
            ),
            Ok(Some("com.bilibili.fgo.mi".into()))
        );
    }

    #[test]
    fn multiple_running_games_prefer_the_focused_candidate() {
        let packages = ["com.aniplex.fategrandorder", "com.bilibili.fgo.mi"];
        assert_eq!(
            discover(
                &packages,
                &packages,
                Some(
                    "WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)\n\
                 mFocusedApp=ActivityRecord{ignored com.aniplex.fategrandorder/.Main}\n\
                 WINDOW MANAGER WINDOWS (dumpsys window windows)\n\
                 mCurrentFocus=Window{a1 u0 com.bilibili.fgo.mi/.MainActivity}"
                )
            ),
            Ok(Some(packages[1].into()))
        );
        assert_eq!(
            discover(
                &packages,
                &packages,
                Some(
                    "WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)\n\
                 Display: mDisplayId=0\n\
                   mCurrentFocus=Window{a1 u0 com.aniplex.fategrandorder/.Main}\n\
                 Display: mDisplayId=2 (organized)\n\
                   mCurrentFocus=Window{b2 u0 com.bilibili.fgo.mi/.Main}\n\
                 WINDOW MANAGER WINDOWS (dumpsys window windows)\n\
                 mTopFocusedDisplayId=2"
                )
            ),
            Ok(Some(packages[1].into()))
        );
    }

    #[test]
    fn anr_history_does_not_override_current_foreground() {
        let packages = ["com.aniplex.fategrandorder", "com.bilibili.fgo.mi"];
        let windows = "WINDOW MANAGER LAST ANR (dumpsys window lastanr)\n\
            WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)\n\
              Display: mDisplayId=1\n\
                mCurrentFocus=Window{a1 u0 com.aniplex.fategrandorder/.Main}\n\
              Display: mDisplayId=2\n\
                mCurrentFocus=Window{b2 u0 com.bilibili.fgo.mi/.Main}\n\
              mTopFocusedDisplayId=1\n\
            WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)\n\
              Display: mDisplayId=1\n\
                mCurrentFocus=Window{a1 u0 com.aniplex.fategrandorder/.Main}\n\
              Display: mDisplayId=2\n\
                mCurrentFocus=Window{b2 u0 com.bilibili.fgo.mi/.Main}\n\
            WINDOW MANAGER WINDOWS (dumpsys window windows)\n\
              mTopFocusedDisplayId=2";
        assert_eq!(focused_game(windows), Some((packages[1], Some(2))));
        assert_eq!(
            discover(&packages, &packages, Some(windows)),
            Ok(Some(packages[1].into()))
        );
    }

    #[test]
    fn uncertain_foreground_leaves_the_target_ambiguous() {
        let packages = ["com.bilibili.fgo.mi", "com.aniplex.fategrandorder"];
        for focus in [
            "mCurrentFocus=Window{a1 u0 com.android.launcher/.Main}",
            "mCurrentFocus=null",
            "",
            "mCurrentFocus=Window{a1 u0 com.bilibili.fgo.mi/.Main}\n\
             mCurrentFocus=Window{b2 u0 com.aniplex.fategrandorder/.Main}",
        ] {
            let windows =
                format!("WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)\n{focus}");
            assert_eq!(discover(&packages, &packages, Some(&windows)), Ok(None));
        }
        // Without the current-section header, do not trust any focus fields.
        let incomplete = "mCurrentFocus=Window{a1 u0 com.bilibili.fgo.mi/.Main}";
        assert_eq!(focused_game(incomplete), None);
        for windows in ["", incomplete] {
            assert_eq!(discover(&packages, &packages, Some(windows)), Ok(None));
        }
    }

    #[test]
    fn adb_query_failures_are_not_reported_as_stopped_games() {
        for failing in ["pm", "pidof"] {
            let result = running_game_packages(|args| {
                if args[0] == failing {
                    return Err("device offline".into());
                }
                match args[0] {
                    "pm" => Ok("package:com.bilibili.fgo.mi\npackage:com.bilibili.fgo.uc".into()),
                    "pidof" => Ok("123".into()),
                    _ => panic!("unexpected query"),
                }
            });
            assert_eq!(result, Err("device offline".into()));
        }
    }

    #[test]
    fn foreground_query_failure_keeps_all_running_candidates() {
        let packages = concat!(
            "package:com.bilibili.fgo.uc\n",
            "package:com.bilibili.fgo.mi\n",
            "package:com.aniplex.fategrandorder"
        );
        let result = running_game_packages(|args| match args {
            ["pm", "list", "packages"] => Ok(packages.into()),
            ["pidof", "com.aniplex.fategrandorder"] => Ok(String::new()),
            ["pidof", _] => Ok("123".into()),
            ["dumpsys", "window"] => Err("window service unavailable".into()),
            _ => panic!("unexpected ADB query: {args:?}"),
        });
        let selection = result.unwrap();
        assert_eq!(
            selection,
            RunningGamePackages::Ambiguous(vec![
                "com.bilibili.fgo.mi".into(),
                "com.bilibili.fgo.uc".into(),
            ])
        );
    }

    #[test]
    fn adb_fallback_rejects_two_resumed_clients_without_known_focus() {
        let cn = "com.bilibili.fatego";
        let jp = "com.aniplex.fategrandorder";
        let displays = "Display 2:\nDisplay 5:";
        let activities = concat!(
            "Display #2 (activities from top to bottom):\n",
            "  topResumedActivity=ActivityRecord{1 u0 com.bilibili.fatego/.Game t1}\n",
            "Display #5 (activities from top to bottom):\n",
            "  topResumedActivity=ActivityRecord{2 u0 com.aniplex.fategrandorder/.Game t2}\n",
        );
        let select = |windows: &str| {
            running_game_packages(|args| match args {
                ["pm", "list", "packages"] => Ok(format!("package:{cn}\npackage:{jp}")),
                ["pidof", _] => Ok("123".into()),
                ["dumpsys", "window"] => Ok(windows.into()),
                _ => panic!("unexpected ADB query: {args:?}"),
            })
            .unwrap()
        };
        let ambiguous = select("");
        assert_eq!(ambiguous.confirmed(), None);
        assert_eq!(
            resumed_game_display(activities, displays, |pkg| ambiguous.is_running(pkg)),
            None
        );
        let same_display = activities.replace("Display #5 (activities from top to bottom):\n", "");
        assert_eq!(
            resumed_game_display(&same_display, displays, |pkg| ambiguous.is_running(pkg)),
            None
        );

        let only_cn = activities.replace(
            "topResumedActivity=ActivityRecord{2",
            "Hist #0: ActivityRecord{2",
        );
        assert_eq!(
            resumed_game_display(&only_cn, displays, |pkg| ambiguous.is_running(pkg)),
            Some(2)
        );

        let focus = format!("WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)\nWINDOW MANAGER WINDOWS (dumpsys window windows)\nmCurrentFocus=Window{{a1 u0 {cn}/.Game}}");
        let confirmed = select(&focus);
        assert_eq!(
            resumed_game_display(activities, displays, |pkg| confirmed.confirmed()
                == Some(pkg)),
            Some(2)
        );
    }

    #[test]
    fn ambiguous_clients_require_adb_confirmation_before_using_the_sdk() {
        let packages = RunningGamePackages::Ambiguous(vec![
            "com.aniplex.fategrandorder".into(),
            "com.bilibili.fatego".into(),
        ]);
        let displays = "Display 2:\nDisplay 5:";
        let cn = "Display #2 (activities from top to bottom):\n  topResumedActivity=ActivityRecord{1 u0 com.bilibili.fatego/.Game t1}";
        let both = format!("{cn}\nDisplay #5 (activities from top to bottom):\n  topResumedActivity=ActivityRecord{{2 u0 com.aniplex.fategrandorder/.Game t2}}");
        let outcome = resolve_running_game_display::<()>(
            &packages,
            displays,
            || Ok(both.clone()),
            |_| panic!("SDK must not receive a guessed package"),
            |_| {},
        );
        assert!(outcome.unwrap_err().contains("唯一"));

        let mut fallback = None;
        let outcome = resolve_running_game_display(
            &packages,
            displays,
            || Ok(cn.into()),
            |package| {
                assert_eq!(package, "com.bilibili.fatego");
                Ok((5, ()))
            },
            |reason| fallback = Some(reason.to_owned()),
        );
        assert_eq!(outcome, Ok((2, None)));
        assert!(fallback.unwrap().contains("不一致"));
    }

    #[test]
    fn local_focus_does_not_pick_a_client_without_the_top_display() {
        let windows = concat!(
            "WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)\n",
            "Display: mDisplayId=0\n",
            "  mCurrentFocus=null\n",
            "Display: mDisplayId=2\n",
            "  mCurrentFocus=Window{b2 u0 com.aniplex.fategrandorder/.Main}\n",
        );
        assert_eq!(focused_game(windows), None);
        let partial = windows.replace("Display: mDisplayId=0\n  mCurrentFocus=null\n", "");
        assert_eq!(focused_game(&partial), None);

        let with_global_focus = format!(
            "{windows}WINDOW MANAGER WINDOWS (dumpsys window windows)\nmCurrentFocus=Window{{a1 u0 com.bilibili.fatego/.Main}}"
        );
        assert_eq!(
            focused_game(&with_global_focus),
            Some(("com.bilibili.fatego", None))
        );
    }

    #[test]
    fn sdk_cannot_override_the_focused_games_display() {
        let packages = running_game_packages(|args| match args {
            ["pm", "list", "packages"] => {
                Ok("package:com.bilibili.fatego\npackage:com.aniplex.fategrandorder".into())
            }
            ["pidof", _] => Ok("123".into()),
            ["dumpsys", "window"] => Ok(concat!(
                "WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)\n",
                "Display: mDisplayId=0\n",
                "  mCurrentFocus=Window{a1 u0 com.bilibili.fatego/.Main}\n",
                "Display: mDisplayId=2\n",
                "  mCurrentFocus=Window{b2 u0 com.aniplex.fategrandorder/.Main}\n",
                "mTopFocusedDisplayId=2",
            )
            .into()),
            _ => panic!("unexpected query"),
        })
        .unwrap();
        let mut fallback = None;
        let outcome = resolve_running_game_display(
            &packages,
            "Display 0:\nDisplay 2:",
            || panic!("ADB window already confirms the display"),
            |package| {
                assert_eq!(package, "com.aniplex.fategrandorder");
                Ok((0, ()))
            },
            |reason| fallback = Some(reason.to_owned()),
        );
        assert_eq!(outcome, Ok((2, None)));
        assert!(fallback.unwrap().contains("不一致"));
    }

    #[test]
    fn sdk_cannot_bind_another_resumed_game_when_global_focus_has_no_display() {
        let packages = RunningGamePackages::Confirmed {
            package: "com.bilibili.fatego".into(),
            display_id: None,
            other_packages: vec!["com.aniplex.fategrandorder".into()],
        };
        let outcome = resolve_running_game_display(
            &packages,
            "Display 0:\nDisplay 2:",
            || {
                Ok("Display #0 (activities from top to bottom):\n  topResumedActivity=ActivityRecord{2 u0 com.aniplex.fategrandorder/.Main t2}".into())
            },
            |_| Ok((0, ())),
            |_| {},
        );
        assert!(outcome.unwrap_err().contains("另一个游戏客户端"));

        let stale_displays = resolve_running_game_display(
            &packages,
            "Display 0:\nDisplay 2:",
            || {
                Ok("Display #5 (activities from top to bottom):\n  topResumedActivity=ActivityRecord{2 u0 com.bilibili.fatego/.Main t2}".into())
            },
            |_| Ok((0, ())),
            |_| {},
        );
        assert!(stale_displays
            .unwrap_err()
            .contains("目标游戏客户端正在另一显示屏"));

        assert_eq!(
            resolve_running_game_display(
                &packages,
                "Display 0:\nDisplay 2:",
                || Err("unavailable".into()),
                |_| Ok((0, ())),
                |_| {},
            ),
            Ok((0, Some(())))
        );
    }

    #[test]
    fn stale_window_display_requires_coherent_activity_evidence() {
        let packages = RunningGamePackages::Confirmed {
            package: "com.bilibili.fatego".into(),
            display_id: Some(5),
            other_packages: Vec::new(),
        };
        let displays = "Display 0:\nDisplay 2:";
        let outcome = resolve_running_game_display(
            &packages,
            displays,
            || Err("activities unavailable".into()),
            |_| Ok((0, ())),
            |_| {},
        );
        assert!(outcome.unwrap_err().contains("不一致"));

        let outcome = resolve_running_game_display(
            &packages,
            displays,
            || {
                Ok("Display #2 (activities from top to bottom):\n  topResumedActivity=ActivityRecord{1 u0 com.bilibili.fatego/.Main t1}".into())
            },
            |_| Ok((2, ())),
            |_| {},
        );
        assert_eq!(outcome, Ok((2, Some(()))));
    }

    #[test]
    fn sdk_timeout_falls_back_to_the_confirmed_adb_display() {
        let packages = RunningGamePackages::Confirmed {
            package: "com.bilibili.fatego".into(),
            display_id: None,
            other_packages: Vec::new(),
        };
        let mut fallback = None;
        let outcome = resolve_running_game_display::<()>(
            &packages,
            "Display 0:\nDisplay 2:",
            || {
                Ok("Display #2 (activities from top to bottom):\n  mResumedActivity: ActivityRecord{1 u0 com.bilibili.fatego/.Game t1}".into())
            },
            |_| Err("probe timed out".into()),
            |reason| fallback = Some(reason.to_owned()),
        );
        assert_eq!(outcome, Ok((2, None)));
        assert_eq!(fallback.as_deref(), Some("probe timed out"));
    }

    #[test]
    fn boot_identity_ignores_cli_noise_and_cannot_match_empty_or_android_id() {
        assert_eq!(
            boot_id("connected\r\n79882AE6-EAE2-475A-856F-2E45913666B9\r\n"),
            Some("79882ae6-eae2-475a-856f-2e45913666b9".into())
        );
        for invalid in [
            "",
            "device offline",
            "79882ae6eae2475a",
            "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx",
        ] {
            assert!(boot_id(invalid).is_none());
        }
    }

    #[test]
    fn instance_enumeration_excludes_stopped_and_invalid_instances() {
        let indexes = running_indexes(
            r#"{
            "0":{"index":"0","is_android_started":true},
            "2":{"index":"2","is_android_started":false},
            "4":{"is_android_started":true},
            "9":{"index":8,"is_android_started":true},
            "bad":{"index":"-1","is_android_started":true}
        }"#,
        )
        .unwrap();
        assert_eq!(indexes, [0, 4, 8]);
        assert!(running_indexes("not JSON").is_err());
    }
}
