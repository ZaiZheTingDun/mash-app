use crate::platform::adb_executable_name;
use std::path::PathBuf;
use tauri::Manager;

mod display;
pub(crate) use display::{DisplaySize, PixelSize};

pub(crate) const BLUESTACKS_SERIAL: &str = "127.0.0.1:5555";

pub(crate) use crate::platform::external_command as adb_command;

#[derive(Clone)]
pub struct Adb {
    adb_path: PathBuf,
    device: Option<String>,
    selected_serial: Option<String>,
    display_id: u32,
    is_mumu: bool,
    mumu_lookup: std::sync::Arc<std::sync::Mutex<()>>,
    emulator_selection:
        std::sync::Arc<std::sync::Mutex<crate::commands::emulator::EmulatorSettings>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DisplayBinding {
    Ordinary,
    Preview,
    Automation,
    AutomationPreview,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdbDevice {
    pub(crate) serial: String,
    pub(crate) status: String,
    pub(crate) description: String,
}

fn bundled_adb_candidates(resource_dir: PathBuf) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    #[cfg(debug_assertions)]
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("adb")
            .join(adb_executable_name()),
    );
    candidates.push(resource_dir.join("adb").join(adb_executable_name()));
    candidates.push(
        resource_dir
            .join("resources")
            .join("adb")
            .join(adb_executable_name()),
    );
    candidates
}

pub(crate) fn resolve_adb_path(app: &tauri::AppHandle) -> PathBuf {
    app.path()
        .resource_dir()
        .ok()
        .and_then(|dir| {
            bundled_adb_candidates(dir)
                .into_iter()
                .find(|path| path.is_file())
        })
        .unwrap_or_else(|| PathBuf::from(adb_executable_name()))
}

impl Adb {
    /// Keep the enumerated transport even if it disconnects during preview.
    pub(crate) fn from_ready_serial(
        app: &crate::ProfileApp,
        adb_path: PathBuf,
        serial: String,
    ) -> Self {
        Self {
            adb_path,
            device: Some(serial),
            selected_serial: None,
            display_id: 0,
            is_mumu: false,
            mumu_lookup: app.state::<crate::platform::MuMuLookupState>().0.clone(),
            emulator_selection: app
                .state::<crate::commands::emulator::EmulatorSelectionState>()
                .0
                .clone(),
        }
    }

    pub fn new(app: &crate::ProfileApp, selected_serial: Option<String>) -> Self {
        Self {
            adb_path: resolve_adb_path(app),
            device: None,
            selected_serial,
            display_id: 0,
            is_mumu: false,
            mumu_lookup: app.state::<crate::platform::MuMuLookupState>().0.clone(),
            emulator_selection: app
                .state::<crate::commands::emulator::EmulatorSelectionState>()
                .0
                .clone(),
        }
    }

    /// Serial of the connected device (populated after `connect`).
    pub fn serial(&self) -> Option<&str> {
        self.device.as_deref()
    }

    pub fn path(&self) -> &std::path::Path {
        &self.adb_path
    }

    /// Bound by game package so capture and input ignore foreground tab changes.
    pub fn display_id(&self) -> u32 {
        self.display_id
    }

    pub(crate) fn emulator_name(&self) -> Option<&'static str> {
        self.is_mumu.then_some("MuMu")
    }

    pub(crate) fn connect_for_game(&mut self) -> Result<(), String> {
        self.connect()?;
        self.bind_game_display()
    }

    pub(crate) fn connect_for_automation(&mut self) -> Result<(), String> {
        self.connect()?;
        self.bind_game_display_with_policy(DisplayBinding::Automation)
    }

    pub(crate) fn connect_for_automation_preview(&mut self) -> Result<(), String> {
        self.connect()?;
        self.bind_game_display_with_policy(DisplayBinding::AutomationPreview)
    }

    pub(crate) fn bind_game_display(&mut self) -> Result<(), String> {
        self.bind_game_display_with_policy(DisplayBinding::Ordinary)
    }

    /// Device previews may fall back to display 0 without consuming a
    /// one-time user override intended for a task startup.
    pub(crate) fn bind_game_display_preview(&mut self) -> Result<(), String> {
        self.bind_game_display_with_policy(DisplayBinding::Preview)
    }

    fn bind_game_display_with_policy(&mut self, binding: DisplayBinding) -> Result<(), String> {
        self.display_id = 0;
        self.is_mumu = false;
        let _lookup = self.mumu_lookup.lock().map_err(|_| "MuMu SDK 查询锁异常")?;
        let serial = self.serial().ok_or("ADB 尚未连接")?;
        let selection = self.emulator_selection.lock().unwrap().clone();
        match selection.mode {
            crate::commands::emulator::EmulatorMode::Other => {
                if crate::platform::is_mumu_device(self.path(), serial)? {
                    let mut settings = self.emulator_selection.lock().unwrap();
                    let allowed = matches!(
                        binding,
                        DisplayBinding::Automation | DisplayBinding::AutomationPreview
                    ) && settings.skip_other_once_for.as_deref() == Some(serial);
                    if allowed {
                        if binding == DisplayBinding::Automation {
                            settings.skip_other_once_for = None;
                        }
                    } else {
                        return Err("所选 ADB 设备具有 MuMu 显示屏。请在右下角“选择模拟器”中选择安装路径，或确认本次按其他模拟器使用".into());
                    }
                    self.is_mumu = true;
                }
            }
            mode => {
                let root = if mode == crate::commands::emulator::EmulatorMode::Mumu {
                    Some(
                        selection
                            .selected_path
                            .as_deref()
                            .ok_or("请选择 MuMu 安装路径")?,
                    )
                } else {
                    None
                };
                if let Some(display_id) =
                    crate::platform::resolve_mumu_display(self.path(), serial, root)?
                {
                    // The single-display shortcut returns display 0 for any device.
                    self.is_mumu = display_id != 0;
                    self.display_id = display_id;
                }
            }
        }
        Ok(())
    }

    /// Small, bounded property reads used only after a diagnostic failure.
    pub(crate) fn diagnostic_device_info(&self) -> serde_json::Value {
        let property = |name: &str| -> Option<String> {
            let mut command = adb_command(&self.adb_path);
            command
                .args(self.base_args())
                .args(["shell", "getprop", name]);
            let output = crate::platform::output_with_timeout(
                &mut command,
                std::time::Duration::from_secs(2),
            )
            .ok()?;
            output
                .status
                .success()
                .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
        };
        serde_json::json!({"model": property("ro.product.model"),
                          "androidVersion": property("ro.build.version.release")})
    }

    fn base_args(&self) -> Vec<String> {
        match &self.device {
            Some(d) => vec!["-s".into(), d.clone()],
            None => vec![],
        }
    }

    /// Preserve physical and override values for the captured Android display.
    /// Keep raw output so a density setting cannot be confused with pixel size.
    pub(crate) fn diagnostic_display_info(&self) -> serde_json::Value {
        let read = |setting: &str| -> serde_json::Value {
            let mut command = adb_command(&self.adb_path);
            command
                .args(self.base_args())
                .args(["shell", "wm", setting]);
            if self.display_id != 0 {
                command.args(["-d", &self.display_id.to_string()]);
            }
            match crate::platform::output_with_timeout(
                &mut command,
                std::time::Duration::from_secs(2),
            ) {
                Ok(output) if output.status.success() => serde_json::json!({
                    "output": String::from_utf8_lossy(&output.stdout).trim(),
                }),
                Ok(output) => serde_json::json!({
                    "error": String::from_utf8_lossy(&output.stderr).trim(),
                }),
                Err(error) => serde_json::json!({"error": error.to_string()}),
            }
        };
        serde_json::json!({"displayId": self.display_id, "wmSize": read("size"), "wmDensity": read("density")})
    }

    pub(crate) fn parse_devices(output: &str) -> Vec<AdbDevice> {
        output
            .lines()
            .skip(1)
            .filter_map(|line| {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    return None;
                }
                let mut parts = trimmed.split_whitespace();
                let serial = parts.next()?.trim().to_string();
                let status = parts.next()?.trim().to_string();
                let description = parts.collect::<Vec<_>>().join(" ");
                Some(AdbDevice {
                    serial,
                    status,
                    description,
                })
            })
            .collect()
    }

    pub(crate) fn ready_devices_from_output(output: &str) -> Vec<AdbDevice> {
        Self::parse_devices(output)
            .into_iter()
            .filter(|device| device.status == "device")
            .collect()
    }

    pub(crate) fn select_ready_serial(
        devices: &[AdbDevice],
        selected_serial: Option<&str>,
    ) -> Result<Option<String>, String> {
        if let Some(serial) = selected_serial {
            if devices.iter().any(|device| device.serial == serial) {
                return Ok(Some(serial.to_string()));
            }
            return Err(format!("所选 ADB 设备不在线：{serial}"));
        }
        if devices
            .iter()
            .any(|device| device.serial == BLUESTACKS_SERIAL)
        {
            return Ok(Some(BLUESTACKS_SERIAL.to_string()));
        }
        if devices.len() == 1 {
            return Ok(Some(devices[0].serial.clone()));
        }
        if devices.is_empty() {
            Ok(None)
        } else {
            Err("检测到多个 ADB 设备，请先选择要使用的设备".into())
        }
    }

    pub(crate) fn connect_bluestacks(adb_path: &std::path::Path) {
        adb_command(adb_path)
            .args(["connect", BLUESTACKS_SERIAL])
            .output()
            .ok();
    }

    pub(crate) fn connect_serial(adb_path: &std::path::Path, serial: &str) {
        let serial = serial.trim();
        if !Self::is_tcp_serial(serial) {
            return;
        }
        adb_command(adb_path)
            .args(["connect", serial])
            .output()
            .ok();
    }

    pub(crate) fn is_tcp_serial(serial: &str) -> bool {
        if serial.chars().any(char::is_whitespace) {
            return false;
        }
        // Wireless ADB also reports TCP transports as mDNS service names.
        // https://android.googlesource.com/platform/packages/modules/adb/+/HEAD/docs/dev/adb_wifi.md
        if ["._adb-tls-connect._tcp", "._adb._tcp"]
            .iter()
            .any(|suffix| {
                serial
                    .strip_suffix(suffix)
                    .is_some_and(|instance| !instance.is_empty())
            })
        {
            return true;
        }
        serial.rsplit_once(':').is_some_and(|(host, port)| {
            !host.is_empty() && port.parse::<u16>().is_ok_and(|port| port != 0)
        })
    }

    pub(crate) fn connect_preferred_serial(
        adb_path: &std::path::Path,
        selected_serial: Option<&str>,
    ) {
        if let Some(serial) = selected_serial {
            Self::connect_serial(adb_path, serial);
        } else {
            Self::connect_bluestacks(adb_path);
        }
    }

    fn parse_size_token(text: &str) -> Option<(u32, u32)> {
        let token = text.split_whitespace().find(|part| part.contains('x'))?;
        let (w, h) = token.split_once('x')?;
        let width = w.parse::<u32>().ok()?;
        let height = h.parse::<u32>().ok()?;
        (width > 0 && height > 0).then_some((width, height))
    }

    fn parse_screen_size(output: &str) -> Option<(u32, u32)> {
        // Android input uses the logical override, not the physical panel size.
        output
            .lines()
            .find_map(|line| {
                line.trim()
                    .strip_prefix("Override size:")
                    .and_then(Self::parse_size_token)
            })
            .or_else(|| {
                output.lines().find_map(|line| {
                    let size = line.split_once(':').map_or(line, |(_, size)| size);
                    Self::parse_size_token(size)
                })
            })
    }

    /// Detect and connect to a device. Must be called before other operations.
    pub fn connect(&mut self) -> Result<(), String> {
        self.is_mumu = false;
        Self::connect_preferred_serial(&self.adb_path, self.selected_serial.as_deref());

        let output = adb_command(&self.adb_path)
            .arg("devices")
            .arg("-l")
            .output()
            .map_err(|e| format!("failed to run adb: {e}"))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let devices = Self::ready_devices_from_output(&stdout);
        self.device = Self::select_ready_serial(&devices, self.selected_serial.as_deref())?;

        if self.device.is_some() {
            self.display_id = 0;
            Ok(())
        } else {
            Err("no device found".into())
        }
    }

    /// Kept as a fallback for environments where scrcpy reports odd dimensions.
    #[allow(dead_code)]
    pub fn screen_size(&self) -> Option<(u32, u32)> {
        let mut args = self.base_args();
        args.extend(["shell".into(), "wm".into(), "size".into()]);
        if self.display_id != 0 {
            args.extend(["-d".into(), self.display_id.to_string()]);
        }
        let output = adb_command(&self.adb_path).args(&args).output().ok()?;
        if !output.status.success() {
            return None;
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        Self::parse_screen_size(&stdout)
    }

    /// Capture a screenshot and write the PNG to a temp file.
    /// Returns the path. Caller is responsible for deleting the file.
    ///
    /// Raw screenshot export; live CV uses scrcpy instead.
    pub fn screenshot_to_file(&self) -> Result<PathBuf, String> {
        let png = self.screenshot_png()?;
        let tmp = tempfile::Builder::new()
            .suffix(".png")
            .tempfile()
            .map_err(|e| format!("failed to create temp file: {e}"))?;

        let path = tmp.path().to_path_buf();

        // Persist the file so it outlives this scope (caller deletes it)
        tmp.persist(&path)
            .map_err(|e| format!("failed to persist temp file: {e}"))?;

        std::fs::write(&path, &png).map_err(|e| format!("failed to write screenshot: {e}"))?;

        Ok(path)
    }

    pub fn tap(&self, x: u32, y: u32) -> Result<(), String> {
        let mut args = self.input_args();
        args.extend(["tap".into(), x.to_string(), y.to_string()]);

        let output = adb_command(&self.adb_path)
            .args(&args)
            .output()
            .map_err(|e| format!("adb tap failed: {e}"))?;
        if !output.status.success() {
            return Err(format!("adb tap exited with: {}", output.status));
        }

        Ok(())
    }

    pub fn swipe(&self, from: (u32, u32), to: (u32, u32), duration_ms: u32) -> Result<(), String> {
        let mut args = self.input_args();
        args.extend([
            "swipe".into(),
            from.0.to_string(),
            from.1.to_string(),
            to.0.to_string(),
            to.1.to_string(),
            duration_ms.to_string(),
        ]);

        let output = adb_command(&self.adb_path)
            .args(&args)
            .output()
            .map_err(|e| format!("adb swipe failed: {e}"))?;
        if !output.status.success() {
            return Err(format!("adb swipe exited with: {}", output.status));
        }

        Ok(())
    }

    /// "Press, drag, hold, release" — the human-finger gesture that
    /// `input swipe` can't model.
    ///
    /// `input swipe` interpolates linearly between `from` and `to` and
    /// lifts off at the average swipe velocity, which Android's
    /// `VelocityTracker` interprets as a *fling* once it crosses the
    /// per-device threshold (≈100–300 px/s on most modern devices).
    /// The fling continues scrolling the target view after the finger
    /// lifts, which is why high-velocity ADB swipes routinely overshoot
    /// their intended destination on long lists.
    ///
    /// This method drives the motion event stream directly via
    /// `input motionevent DOWN/MOVE/UP`, with a `settle_ms` hold at the
    /// final position before the UP event. Because no MOVE happens
    /// during the settle window, the velocity tracker computes ≈0 px/s
    /// at lift-off and the system never enters fling mode — so the
    /// caller can rely on the list stopping exactly where the finger
    /// landed.
    ///
    /// Requires Android API 28+ (`input motionevent` was added in P).
    /// All chained `input` invocations run in a single `adb shell`
    /// session so per-command spawn overhead doesn't dominate; the
    /// realized swipe duration on a device will be roughly
    /// `swipe_ms + settle_ms + N * per_input_overhead`, where
    /// `per_input_overhead` is typically 30–80 ms.
    pub fn swipe_with_settle(
        &self,
        from: (u32, u32),
        to: (u32, u32),
        swipe_ms: u32,
        settle_ms: u32,
    ) -> Result<(), String> {
        let script =
            build_settle_swipe_script_for_display(from, to, swipe_ms, settle_ms, self.display_id);
        self.run_touch_script(script, "swipe_with_settle")
    }

    pub fn drag_path(&self, path: &crate::touch::DragPath) -> Result<(), String> {
        self.run_touch_script(drag_script(path, self.display_id), "drag_path")
    }

    fn run_touch_script(&self, script: String, gesture: &str) -> Result<(), String> {
        let mut args = self.base_args();
        args.extend(["shell".into(), script]);

        let output = adb_command(&self.adb_path)
            .args(&args)
            .output()
            .map_err(|e| format!("adb {gesture} failed: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "adb {gesture} exited with: {} ({stderr})",
                output.status
            ));
        }

        Ok(())
    }
}

fn drag_script(path: &crate::touch::DragPath, display_id: u32) -> String {
    let input = display::input_command(display_id);
    let (mut x, mut y) = path.start;
    let mut script = format!("{input} motionevent DOWN {x} {y} || exit 1");
    // Even when a MOVE fails, release the contact and report the failure.
    script.push_str("; failed=0");
    for step in &path.moves {
        (x, y) = step.point;
        let delay = f64::from(step.after_ms) / 1000.;
        script.push_str(&format!(
            "; sleep {delay:.3} && {input} motionevent MOVE {x} {y} || failed=1"
        ));
    }
    let tail = f64::from(path.release_after_ms) / 1000.;
    script.push_str(&format!(
        "; sleep {tail:.3}; {input} motionevent UP {x} {y} || exit 1; exit $failed"
    ));
    script
}

/// Target wall-clock interval between adjacent MOVE events during the
/// active swipe phase, in milliseconds. The on-screen list view re-
/// renders on each MOVE event it receives, so this interval is what
/// caps the perceived frame rate of the scroll animation — a 67-ms
/// interval (the previous fixed 6-step shape over a 400-ms swipe)
/// drops the active phase to ~15 Hz, which reads as visibly choppy on
/// 60–120 Hz displays. 20 ms ≈ 50 Hz lifts the animation past the
/// perceptual smoothness threshold on the displays this app targets,
/// while staying loose enough that the per-step `input motionevent`
/// spawn overhead (≈5 ms on real devices, up to ~150 ms on slow
/// emulators) doesn't routinely dominate the realized swipe time.
const SETTLE_SWIPE_TARGET_STEP_MS: u32 = 20;

/// Minimum number of MOVE events, regardless of swipe duration. A
/// few-event swipe is what `input swipe` already does and it lets
/// Android extrapolate a fling, which is exactly the behaviour
/// `swipe_with_settle` exists to avoid.
const SETTLE_SWIPE_MIN_STEPS: u32 = 4;

/// Upper bound on MOVE event count so a pathologically long swipe (or
/// a slow emulator where each `input motionevent` invocation already
/// adds 100+ ms of overhead) can't blow the realized swipe time past
/// the planned `swipe_ms` by an order of magnitude. 30 events over a
/// 600-ms swipe is ≈50 Hz; anything denser is below the noise floor
/// of `input motionevent` jitter anyway.
const SETTLE_SWIPE_MAX_STEPS: u32 = 30;

/// Pick how many MOVE events to emit for a swipe of `swipe_ms` ms so
/// the on-device event cadence approaches
/// `SETTLE_SWIPE_TARGET_STEP_MS` between adjacent events. Exposed for
/// unit tests so they can derive the expected script shape from the
/// same formula instead of duplicating it.
fn settle_swipe_move_steps(swipe_ms: u32) -> u32 {
    let target = swipe_ms.saturating_div(SETTLE_SWIPE_TARGET_STEP_MS).max(1);
    target.clamp(SETTLE_SWIPE_MIN_STEPS, SETTLE_SWIPE_MAX_STEPS)
}

/// Build the chained `adb shell` script that emits the
/// DOWN → MOVE×N → MOVE(settle) → UP sequence for `swipe_with_settle`.
///
/// Extracted as a pure function so unit tests can assert the exact
/// command shape without needing a real ADB device. Step count scales
/// with `swipe_ms` via `settle_swipe_move_steps` so a short swipe gets
/// the minimum smoothing budget and a long swipe spreads MOVE events
/// across the full duration at ~50 Hz instead of clumping them.
#[cfg(test)]
fn build_settle_swipe_script(
    from: (u32, u32),
    to: (u32, u32),
    swipe_ms: u32,
    settle_ms: u32,
) -> String {
    build_settle_swipe_script_for_display(from, to, swipe_ms, settle_ms, 0)
}

fn build_settle_swipe_script_for_display(
    from: (u32, u32),
    to: (u32, u32),
    swipe_ms: u32,
    settle_ms: u32,
    display_id: u32,
) -> String {
    let steps = settle_swipe_move_steps(swipe_ms);
    let step_sleep_s = (swipe_ms as f64 / steps as f64) / 1000.0;
    let settle_s = settle_ms as f64 / 1000.0;

    let input = display::input_command(display_id);
    let mut script = format!("{input} motionevent DOWN {} {}", from.0, from.1);
    for i in 1..=steps {
        // Linear interpolation from `from` to `to`. Round to nearest
        // integer pixel; saturate at zero for safety.
        let t = i as f64 / steps as f64;
        let x = ((from.0 as f64) + ((to.0 as f64) - (from.0 as f64)) * t).round();
        let y = ((from.1 as f64) + ((to.1 as f64) - (from.1 as f64)) * t).round();
        let x = x.max(0.0) as u32;
        let y = y.max(0.0) as u32;
        script.push_str(&format!(
            "; sleep {step_sleep_s:.3}; {input} motionevent MOVE {x} {y}"
        ));
    }
    // Hold at `to` for `settle_ms` so the velocity tracker's sliding
    // window contains a stretch of "no motion" right before UP. The
    // trailing redundant MOVE at `to` makes the zero-velocity sample
    // explicit, which is more robust across Android versions than
    // relying on the implicit "no events" interpretation.
    script.push_str(&format!(
        "; sleep {settle_s:.3}; {input} motionevent MOVE {} {}; {input} motionevent UP {} {}",
        to.0, to.1, to.0, to.1
    ));
    script
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automation_availability_does_not_query_adb() {
        use crate::device::{availability::Availability, ConnectedDevice};

        let adb = Adb {
            adb_path: PathBuf::new(),
            device: Some("emulator-5554".into()),
            selected_serial: None,
            display_id: 0,
            is_mumu: false,
            mumu_lookup: Default::default(),
            emulator_selection: Default::default(),
        };
        assert!(matches!(
            adb.automation_availability(),
            Availability::AlwaysAvailable
        ));
    }

    #[test]
    fn screen_size_prefers_valid_override_regardless_of_output_order() {
        for output in [
            "Physical size: 1080x2400\nOverride size: 1080x1920\n",
            "Override size: 1080x1920\nPhysical size: 1080x2400\n",
            " Physical size: 1080x2400\r\n Override size: 1080x1920\r\n",
        ] {
            assert_eq!(Adb::parse_screen_size(output), Some((1080, 1920)));
        }
    }

    #[test]
    fn screen_size_falls_back_when_override_is_missing_or_invalid() {
        for output in [
            "Physical size: 1080x2400\n",
            "Physical size: 1080x2400\nOverride size: invalid\n",
            "Physical size: 1080x2400\nOverride size: 0x1920\n",
            "Physical size: 1080x2400\nOverride size: 1080x0\n",
            "1080x2400\n",
        ] {
            assert_eq!(Adb::parse_screen_size(output), Some((1080, 2400)));
        }
        for output in ["", "error: device offline", "Physical size: invalid", "0x0"] {
            assert_eq!(Adb::parse_screen_size(output), None);
        }
    }

    #[test]
    fn screen_size_preserves_native_16_9_and_honors_its_override() {
        for (output, expected) in [
            ("Physical size: 1080x1920\n", (1080, 1920)),
            ("Physical size: 1920x1080\n", (1920, 1080)),
            (
                "Physical size: 1080x1920\nOverride size: 1080x1920\n",
                (1080, 1920),
            ),
            (
                "Physical size: 1080x1920\nOverride size: 720x1280\n",
                (720, 1280),
            ),
        ] {
            assert_eq!(Adb::parse_screen_size(output), Some(expected));
        }
    }

    #[cfg(unix)]
    #[test]
    fn display_diagnostics_preserve_physical_and_override_values_for_selected_display() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let adb_path = dir.path().join("adb");
        for display_id in [0, 2] {
            let display_arg = if display_id == 0 { "" } else { " -d 2" };
            std::fs::write(&adb_path, format!(
                "#!/bin/sh\ncase \"$*\" in\n\
                 '-s emulator-5554 shell wm size{display_arg}') printf 'Physical size: 1080x1920\\nOverride size: 720x1280\\n';;\n\
                 '-s emulator-5554 shell wm density{display_arg}') printf 'Physical density: 320\\nOverride density: 240\\n';;\n\
                 *) echo 'unexpected device or display' >&2; exit 1;;\nesac\n"
            )).unwrap();
            std::fs::set_permissions(&adb_path, std::fs::Permissions::from_mode(0o755)).unwrap();
            let adb = Adb {
                adb_path: adb_path.clone(),
                device: Some("emulator-5554".into()),
                selected_serial: None,
                display_id,
                is_mumu: false,
                mumu_lookup: Default::default(),
                emulator_selection: Default::default(),
            };
            let info = adb.diagnostic_display_info();
            assert_eq!(info["displayId"], display_id);
            assert_eq!(
                info["wmSize"]["output"],
                "Physical size: 1080x1920\nOverride size: 720x1280"
            );
            assert_eq!(
                info["wmDensity"]["output"],
                "Physical density: 320\nOverride density: 240"
            );
            assert_eq!(
                adb.screen_size(),
                Some((720, 1280)),
                "input coordinates must use the selected display's override size"
            );
            std::fs::remove_file(&adb_path).unwrap();
            let unavailable = adb.diagnostic_display_info();
            assert!(unavailable["wmSize"]["error"].is_string());
            assert!(unavailable["wmDensity"]["error"].is_string());
        }
    }

    #[test]
    fn bundled_adb_candidates_cover_dev_and_bundle_resource_layouts() {
        let base = PathBuf::from("/app/resources");
        #[cfg(debug_assertions)]
        assert_eq!(
            bundled_adb_candidates(base.clone())[0],
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("resources/adb")
                .join(adb_executable_name())
        );
        let offset = if cfg!(debug_assertions) { 1 } else { 0 };
        assert_eq!(
            bundled_adb_candidates(base.clone())[offset],
            base.join("adb").join(adb_executable_name())
        );
        assert_eq!(
            bundled_adb_candidates(base.clone())[offset + 1],
            base.join("resources/adb").join(adb_executable_name())
        );
    }

    #[test]
    fn ready_devices_from_output_filters_unusable_rows() {
        let devices = Adb::ready_devices_from_output(
            "List of devices attached\n\
             emulator-5554\tdevice product:sdk model:Pixel\n\
             offline-1\toffline product:sdk\n\
             unauthorized-1\tunauthorized product:sdk\n\
             127.0.0.1:5555\tdevice product:bluestacks\n",
        );
        assert_eq!(
            devices
                .iter()
                .map(|device| device.serial.as_str())
                .collect::<Vec<_>>(),
            vec!["emulator-5554", "127.0.0.1:5555"]
        );
        assert_eq!(devices[0].description, "product:sdk model:Pixel");
    }

    #[test]
    fn select_ready_serial_prefers_saved_online_device() {
        let devices = Adb::ready_devices_from_output(
            "List of devices attached\n\
             emulator-5554\tdevice\n\
             127.0.0.1:5555\tdevice\n",
        );
        assert_eq!(
            Adb::select_ready_serial(&devices, Some("127.0.0.1:5555")).unwrap(),
            Some("127.0.0.1:5555".into())
        );
    }

    #[test]
    fn select_ready_serial_auto_selects_only_device() {
        let devices =
            Adb::ready_devices_from_output("List of devices attached\nemulator-5554\tdevice\n");
        assert_eq!(
            Adb::select_ready_serial(&devices, None).unwrap(),
            Some("emulator-5554".into())
        );
    }

    #[test]
    fn select_ready_serial_prefers_bluestacks_when_no_saved_device() {
        let devices = Adb::ready_devices_from_output(
            "List of devices attached\n\
             emulator-5554\tdevice\n\
             127.0.0.1:5555\tdevice\n",
        );
        assert!(Adb::select_ready_serial(&devices, Some("missing")).is_err());
        assert_eq!(
            Adb::select_ready_serial(&devices, None).unwrap(),
            Some("127.0.0.1:5555".into())
        );
    }

    #[test]
    fn select_ready_serial_rejects_ambiguous_non_bluestacks_devices() {
        let devices = Adb::ready_devices_from_output(
            "List of devices attached\n\
             emulator-5554\tdevice\n\
             emulator-5556\tdevice\n",
        );
        assert!(Adb::select_ready_serial(&devices, Some("missing")).is_err());
        assert!(Adb::select_ready_serial(&devices, None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn connect_preferred_serial_attempts_saved_serial_first() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join("adb.log");
        let adb_path = dir.path().join("adb");
        std::fs::write(
            &adb_path,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n",
                log_path.display()
            ),
        )
        .unwrap();
        let mut permissions = std::fs::metadata(&adb_path).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&adb_path, permissions).unwrap();

        Adb::connect_preferred_serial(&adb_path, Some("127.0.0.1:5565"));
        Adb::connect_preferred_serial(&adb_path, None);

        assert_eq!(
            std::fs::read_to_string(log_path).unwrap(),
            "connect 127.0.0.1:5565\nconnect 127.0.0.1:5555\n"
        );
    }

    #[test]
    fn tcp_serials_accept_endpoints_and_wireless_adb_services() {
        for serial in [
            "127.0.0.1:5555",
            "localhost:5565",
            "[::1]:5555",
            "192.168.1.2:37123",
            "adb-device._adb-tls-connect._tcp",
            "adb-device._adb._tcp",
        ] {
            assert!(Adb::is_tcp_serial(serial), "{serial}");
        }
        for serial in [
            "",
            "emulator-5554",
            "R58M123456",
            "adb-device._adb-tls-pairing._tcp",
            "._adb-tls-connect._tcp",
            "host:0",
            "host:65536",
            "host:abc",
            ":5555",
            "bad host:5555",
        ] {
            assert!(!Adb::is_tcp_serial(serial), "{serial}");
        }
    }

    #[test]
    fn continuous_drag_keeps_one_finger_on_the_selected_display() {
        let mut path = crate::touch::DragPath::new((200, 360), 50);
        path.push((200, 360), 1500);
        path.push((200, 1050), 280);
        path.push((1400, 950), 8500);
        let script = drag_script(&path, 3);
        assert_eq!(script.matches("motionevent DOWN").count(), 1);
        assert_eq!(script.matches("motionevent UP").count(), 1);
        assert_eq!(script.matches("input -d 3 motionevent").count(), 5);
        assert!(script.contains("sleep 1.500"));
        assert!(script.contains("sleep 8.500"));
        assert!(script.contains("UP 1400 950"));
    }

    #[test]
    fn settle_swipe_script_starts_with_down_at_from() {
        let script = build_settle_swipe_script((540, 1500), (540, 432), 600, 400);
        assert!(
            script.starts_with("input motionevent DOWN 540 1500"),
            "expected DOWN event at the start, got: {script}"
        );
    }

    #[test]
    fn settle_swipe_script_ends_with_move_then_up_at_destination() {
        // The MOVE-then-UP pattern at `to` is what guarantees the
        // velocity tracker sees a zero-velocity sample right before
        // lift-off; without it, the OS may extrapolate from an older
        // MOVE event and still fling.
        let script = build_settle_swipe_script((540, 1500), (540, 432), 600, 400);
        let expected_tail = "input motionevent MOVE 540 432; input motionevent UP 540 432";
        assert!(
            script.ends_with(expected_tail),
            "expected '{expected_tail}' at end, got: {script}"
        );
    }

    #[test]
    fn settle_swipe_script_includes_settle_sleep_before_lift() {
        // The settle sleep must appear after the last interpolated
        // MOVE and before the final MOVE+UP pair. 400 ms = 0.400 s.
        let script = build_settle_swipe_script((540, 1500), (540, 432), 600, 400);
        assert!(
            script.contains("sleep 0.400; input motionevent MOVE 540 432; input motionevent UP"),
            "expected '0.400' settle sleep before final lift, got: {script}"
        );
    }

    #[test]
    fn settle_swipe_script_models_stationary_long_press() {
        let script = build_settle_swipe_script((948, 192), (948, 192), 0, 900);
        assert!(script.starts_with("input motionevent DOWN 948 192"));
        assert!(script.contains("sleep 0.900; input motionevent MOVE 948 192"));
        assert!(script.ends_with("input motionevent UP 948 192"));
    }

    #[test]
    fn settle_swipe_script_interpolates_intermediate_moves() {
        // 600-ms swipe → 30 evenly-spaced MOVE steps from y=1500 to
        // y=500 → step size of (1500 - 500) / 30 ≈ 33.33 px.
        // Sample a handful of the interpolated y values along the
        // way; the exact rounded pixel positions are derived from
        // the same step count the production code picks, so any
        // future tuning of `settle_swipe_move_steps` only needs to
        // keep the linear-interp contract intact.
        let swipe_ms = 600u32;
        let steps = settle_swipe_move_steps(swipe_ms);
        let script = build_settle_swipe_script((540, 1500), (540, 500), swipe_ms, 400);
        // First, midpoint, and last MOVE positions — these pin the
        // start/middle/end of the interpolation without depending on
        // the exact step count.
        for &i in &[1, steps / 2, steps] {
            let t = i as f64 / steps as f64;
            let expected_y = (1500.0 + (500.0 - 1500.0) * t).round() as u32;
            assert!(
                script.contains(&format!("MOVE 540 {expected_y}")),
                "expected interpolated MOVE at y={expected_y} (step {i}/{steps}), got: {script}"
            );
        }
    }

    #[test]
    fn settle_swipe_script_uses_per_step_sleep_proportional_to_swipe_ms() {
        // `swipe_ms / steps` ≈ target step interval. 600 ms across
        // 30 steps = 20 ms = 0.020 s per step (matches the target
        // cadence — see `SETTLE_SWIPE_TARGET_STEP_MS`).
        let swipe_ms = 600u32;
        let steps = settle_swipe_move_steps(swipe_ms);
        let per_step_ms = swipe_ms as f64 / steps as f64;
        let script = build_settle_swipe_script((540, 1500), (540, 500), swipe_ms, 400);
        let needle = format!(
            "sleep {per_step_ms_s:.3}",
            per_step_ms_s = per_step_ms / 1000.0
        );
        let count = script.matches(&needle).count();
        assert_eq!(
            count, steps as usize,
            "expected {steps} '{needle}' segments (one per interpolated MOVE), got: {script}"
        );
    }

    #[test]
    fn settle_swipe_script_handles_diagonal_swipe() {
        // Diagonal motion must interpolate both axes — sample the
        // first, midpoint, and final positions for a 600 px × 600 px
        // diagonal from (100,200) to (700,800).
        let swipe_ms = 600u32;
        let steps = settle_swipe_move_steps(swipe_ms);
        let script = build_settle_swipe_script((100, 200), (700, 800), swipe_ms, 300);
        for &i in &[1, steps / 2, steps] {
            let t = i as f64 / steps as f64;
            let expected_x = (100.0 + 600.0 * t).round() as u32;
            let expected_y = (200.0 + 600.0 * t).round() as u32;
            assert!(
                script.contains(&format!("MOVE {expected_x} {expected_y}")),
                "expected MOVE at ({expected_x},{expected_y}) for step {i}/{steps}, got: {script}"
            );
        }
    }

    #[test]
    fn settle_swipe_move_steps_targets_50hz_within_bounds() {
        // Short swipes get the minimum step floor so even a 100-ms
        // swipe is broken into a handful of MOVE events instead of
        // landing in a single jump (which is what `input swipe` does
        // and is exactly what triggers Android's fling extrapolation).
        assert_eq!(
            settle_swipe_move_steps(0),
            SETTLE_SWIPE_MIN_STEPS,
            "zero-length swipe must still emit the minimum steps"
        );
        assert_eq!(
            settle_swipe_move_steps(50),
            SETTLE_SWIPE_MIN_STEPS,
            "swipe under {} ms must clamp to the {}-step floor",
            SETTLE_SWIPE_MIN_STEPS * SETTLE_SWIPE_TARGET_STEP_MS,
            SETTLE_SWIPE_MIN_STEPS
        );
        // Typical scroll swipes (400–600 ms) target ~50 Hz, so step
        // count scales linearly with `swipe_ms` in this range.
        assert_eq!(settle_swipe_move_steps(400), 20);
        assert_eq!(settle_swipe_move_steps(600), 30);
        // Long swipes are capped so we don't pile on hundreds of
        // events when a planned 2-second swipe meets a slow emulator
        // whose per-`input` overhead already paces events at ~10 Hz.
        assert_eq!(settle_swipe_move_steps(2000), SETTLE_SWIPE_MAX_STEPS);
        assert_eq!(settle_swipe_move_steps(u32::MAX), SETTLE_SWIPE_MAX_STEPS);
    }
}
