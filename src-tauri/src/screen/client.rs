//! Sidecar process lifecycle, request transport, streaming, and cleanup.

use super::error::{template_response_error, CvError, CvResult};
use super::input::StreamControl;
use super::protocol::{request, SidecarCommand};
use super::transport::SidecarTransport;
use crate::commands::settings::{
    TouchControlMode, TouchControlSettings, TouchControlSettingsState,
};
use crate::operation_log::{self, DebugSource};
use crate::platform::{macos_product_version, MacOsVersion};
use crate::server::{STREAM_BIT_RATE, STREAM_MAX_FPS, STREAM_MAX_SIZE};
use base64::Engine;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri_plugin_shell::process::CommandEvent;
use tauri_plugin_shell::ShellExt;

pub struct SidecarClient {
    #[cfg(test)]
    script: Option<tests::SidecarScript>,
    transport: Arc<Mutex<SidecarTransport>>,
    touch_settings: Arc<Mutex<TouchControlSettings>>,
    stream: Option<StreamSession>,
    healthy: bool,
    pub(super) detection_screens: Option<Vec<String>>,
    pub(super) diagnostic_supported: bool,
    pub(super) diagnostic_enabled: bool,
    pub(crate) recognition_context: serde_json::Value,
    pub(crate) recognition_device: serde_json::Value,
}

/// Installed together after startup succeeds and cleared together on stop.
/// Video-only sessions remain valid when scrcpy input is unavailable.
struct StreamSession {
    binding: StreamBinding,
    size: (u32, u32),
    control: Option<StreamControl>,
}

// Only Android sessions carry an ADB serial and a scrcpy input preference.
enum StreamBinding {
    Android {
        device: Option<(String, u32)>,
        control_mode: TouchControlMode,
    },
    Mumu(crate::device::mumu::Binding),
}

impl StreamSession {
    fn native(&self) -> Option<&crate::device::mumu::Binding> {
        match &self.binding {
            StreamBinding::Mumu(binding) => Some(binding),
            StreamBinding::Android { .. } => None,
        }
    }
}

fn log_stream_start_without_sidecar_diagnostics(
    app: &crate::ProfileApp,
    adb: &crate::adb::Adb,
    request: &serde_json::Value,
    error: &str,
) {
    let device = adb.serial().map(|_| adb.diagnostic_device_info());
    let details = serde_json::json!({
        "error": error,
        "mashVersion": app.package_info().version.to_string(),
        "serial": adb.serial(),
        "emulator": adb.emulator_name(),
        "android": device,
        "displayId": adb.display_id(),
        "control": request["control"],
        "maxSize": request["maxSize"],
        "bitRate": request["bitRate"],
        "maxFps": request["maxFps"],
    });
    operation_log::emit_debug(
        app,
        DebugSource::App,
        format!("[scrcpy-startup] sidecarUnavailable {details}"),
    );
}

#[derive(Debug, Clone)]
pub struct TemplateLoadSpec {
    pub dir: PathBuf,
    pub key_prefix: Option<String>,
}

// Apple Silicon CV runtime 0.2.0 ships NumPy, ONNX Runtime and PyAV built for macOS 14.
const MIN_CV_MACOS_MAJOR: u32 = 14;

// Keep file checks, host compatibility and the handshake in the same startup
// path even when tests substitute the platform and process boundary.
pub(crate) trait SidecarHost {
    fn sidecar_exe(&self) -> Option<PathBuf>;
    fn sidecar_code_dir(&self) -> Option<PathBuf>;
    fn sidecar_models_dir(&self) -> Option<PathBuf>;
    fn servants_json_path(&self) -> Option<PathBuf>;
    fn macos_version(&self) -> Option<MacOsVersion>;
    fn start_process(
        &self,
        exe: &Path,
        code_dir: &Path,
        models_dir: &Path,
        servants_json: &Path,
    ) -> Result<SidecarClient, String>;
}

impl SidecarHost for crate::ProfileApp {
    fn sidecar_exe(&self) -> Option<PathBuf> {
        crate::resolve_sidecar_exe(self)
    }

    fn sidecar_code_dir(&self) -> Option<PathBuf> {
        crate::resolve_sidecar_code_dir(self)
    }

    fn sidecar_models_dir(&self) -> Option<PathBuf> {
        crate::resolve_sidecar_models_dir(self)
    }

    fn servants_json_path(&self) -> Option<PathBuf> {
        crate::resolve_servants_json_path(self)
    }

    fn macos_version(&self) -> Option<MacOsVersion> {
        macos_product_version()
    }

    fn start_process(
        &self,
        exe: &Path,
        code_dir: &Path,
        models_dir: &Path,
        servants_json: &Path,
    ) -> Result<SidecarClient, String> {
        let cmd = self
            .shell()
            .command(exe)
            .env("MASH_CV_CODE_DIR", code_dir.to_string_lossy().to_string())
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env(
                "MASH_CV_MODELS_DIR",
                models_dir.to_string_lossy().to_string(),
            )
            .env(
                "MASH_CV_SERVANTS_JSON_PATH",
                servants_json.to_string_lossy().to_string(),
            )
            .env("PYTHONPATH", code_dir.to_string_lossy().to_string())
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1");
        let (mut rx, child) = cmd
            .spawn()
            .map_err(|e| format!("failed to spawn sidecar: {e}"))?;

        // Bridge the async tokio receiver into a sync std::mpsc channel so the
        // blocking runner thread can call recv() without an async runtime.
        let (line_tx, line_rx) = mpsc::channel::<String>();
        let log_app = self.clone();

        tauri::async_runtime::spawn(async move {
            while let Some(event) = rx.recv().await {
                match event {
                    CommandEvent::Stdout(bytes) => {
                        let line = String::from_utf8_lossy(&bytes).trim().to_string();
                        if !line.is_empty() {
                            if line_tx.send(line).is_err() {
                                break;
                            }
                        }
                    }
                    CommandEvent::Stderr(bytes) => {
                        let msg = String::from_utf8_lossy(&bytes);
                        for line in msg.lines().map(str::trim).filter(|line| !line.is_empty()) {
                            if let Some(warning) = line.strip_prefix("[mumu-window-warning] ") {
                                operation_log::emit(
                                    &log_app,
                                    crate::runner::LogLevel::Warn,
                                    warning,
                                );
                                continue;
                            }
                            let message = format!("[mash-cv stderr] {line}");
                            eprintln!("{message}");
                            operation_log::emit_debug(&log_app, DebugSource::Sidecar, message);
                        }
                    }
                    CommandEvent::Error(e) => {
                        let message = format!("[mash-cv error] {e}");
                        eprintln!("{message}");
                        operation_log::emit_debug(&log_app, DebugSource::Sidecar, message);
                    }
                    CommandEvent::Terminated(status) => {
                        operation_log::emit_debug(
                            &log_app,
                            DebugSource::Sidecar,
                            format!(
                                "[mash-cv] process exited: code={:?}, signal={:?}",
                                status.code, status.signal
                            ),
                        );
                        break;
                    }
                    _ => {}
                }
            }
        });

        Ok(SidecarClient {
            #[cfg(test)]
            script: None,
            transport: Arc::new(Mutex::new(SidecarTransport {
                child: Some(child),
                line_rx,
                next_id: 1,
            })),
            touch_settings: self.state::<TouchControlSettingsState>().0.clone(),
            stream: None,
            healthy: true,
            detection_screens: None,
            diagnostic_supported: false,
            diagnostic_enabled: false,
            recognition_context: serde_json::json!({}),
            recognition_device: serde_json::json!({}),
        })
    }
}

impl SidecarClient {
    /// Spawn the mash-cv sidecar and optionally load templates + config.
    ///
    /// ``server`` is forwarded to the sidecar via a `set_server` REPL call
    /// after templates / config are loaded so the sidecar can pin the
    /// matching OCR model on first use. Defaulting on the sidecar side
    /// means an older sidecar binary that doesn't recognize `set_server`
    /// degrades to JP-only behaviour rather than failing the spawn.
    pub(crate) fn spawn(
        host: &impl SidecarHost,
        template_dirs: &[TemplateLoadSpec],
        config_paths: &[PathBuf],
        server: crate::Server,
    ) -> Result<Self, String> {
        let exe = host
            .sidecar_exe()
            .ok_or_else(|| "无法解析 mash-cv runtime，请先安装 CV 运行时".to_string())?;
        if !exe.exists() {
            return Err(format!(
                "未找到 mash-cv runtime 可执行文件 ({}). 请先下载并安装当前版本需要的 CV 运行时。",
                exe.display()
            ));
        }
        let code_dir = host
            .sidecar_code_dir()
            .ok_or_else(|| "未找到应用内置的 CV 代码，请重新安装应用".to_string())?;
        if !code_dir.join("mash_cv").is_dir() {
            return Err(format!(
                "未找到 mash-cv code 包 ({}). 请重新安装应用。",
                code_dir.display()
            ));
        }
        let models_dir = host
            .sidecar_models_dir()
            .ok_or_else(|| "无法解析 mash-cv OCR 模型目录，请先安装 CV runtime 包".to_string())?;
        if !models_dir.is_dir() {
            return Err(format!(
                "未找到 mash-cv OCR 模型目录 ({}). 请先下载并安装当前版本需要的 CV runtime 包。",
                models_dir.display()
            ));
        }
        let servants_json = host
            .servants_json_path()
            .ok_or_else(|| "从者汇总资源缺失或无效，请重新下载资源包".to_string())?;
        if !servants_json.is_file() {
            return Err(format!(
                "未找到从者元数据文件 ({})",
                servants_json.display()
            ));
        }

        if let Some(version) = host
            .macos_version()
            .filter(|v| v.major < MIN_CV_MACOS_MAJOR)
        {
            return Err(format!(
                "当前系统为 macOS {}，CV 运行时需要 macOS {MIN_CV_MACOS_MAJOR} 或更高版本。请升级系统后重试。",
                version.product
            ));
        }
        let mut client = host.start_process(&exe, &code_dir, &models_dir, &servants_json)?;

        // Wait for the sidecar to finish its cold-boot before sending any real
        // commands. The PyInstaller onefile bundle (OpenCV + PyAV) can take
        // 20-40s on macOS the first time it's extracted. A dedicated `ping`
        // response tells us Python's REPL is running and keeps subsequent
        // request/response pairs in lockstep.
        let ping = request(SidecarCommand::Ping, serde_json::json!({}))?;
        match client.send_recv_with_timeout(&ping, Duration::from_secs(90)) {
            Ok(resp) => {
                client.diagnostic_supported =
                    resp["recognitionDiagnosticsVersion"].as_u64() == Some(1);
                eprintln!("[mash-cv] ping -> {resp}");
            }
            Err(e) => {
                let detail = format!("sidecar did not become ready: {e}");
                eprintln!("[mash-cv startup] {detail}");
                return Err(detail);
            }
        }

        for (idx, dir) in template_dirs.iter().enumerate() {
            if dir.dir.is_dir() {
                let req = request(
                    SidecarCommand::LoadTemplates,
                    serde_json::json!({
                        "dir": dir.dir.to_string_lossy(),
                        "append": idx > 0,
                        "keyPrefix": dir.key_prefix.as_deref().unwrap_or(""),
                    }),
                )?;
                let context = format!("load_templates({})", dir.dir.display());
                let resp = client
                    .send_recv(&req)
                    .map_err(|e| format!("{context}: {e}"))?;
                Self::require_success(&resp, &context)?;
                eprintln!("[mash-cv] load_templates -> {resp}");
            } else {
                return Err(format!(
                    "templates directory missing: {}",
                    dir.dir.display()
                ));
            }
        }

        for (idx, path) in config_paths.iter().enumerate() {
            if path.exists() {
                let req = request(
                    SidecarCommand::LoadConfig,
                    serde_json::json!({
                        "path": path.to_string_lossy(),
                        "merge": idx > 0,
                    }),
                )?;
                let context = format!("load_config({})", path.display());
                let resp = client
                    .send_recv(&req)
                    .map_err(|e| format!("{context}: {e}"))?;
                Self::require_success(&resp, &context)?;
                eprintln!("[mash-cv] load_config -> {resp}");
            } else {
                return Err(format!("config path missing: {}", path.display()));
            }
        }

        // Tell the sidecar which server's OCR model to use. Sent after
        // templates + config so a fresh `_ocr_engine` rebuild sees the
        // right model on the first `find_supports` call. Failures are
        // logged but non-fatal: an older sidecar binary that doesn't
        // know `set_server` simply stays on its compile-time default.
        let req = request(
            SidecarCommand::SetServer,
            serde_json::json!({
                "server": server.to_string(),
            }),
        )?;
        match client.send_recv(&req) {
            Ok(resp) => eprintln!("[mash-cv] set_server -> {resp}"),
            Err(e) => eprintln!("[mash-cv] set_server failed (sidecar may be stale): {e}"),
        }

        client.recognition_context =
            crate::recognition_diagnostics::launch_context(&exe, &code_dir, config_paths, server);
        Ok(client)
    }

    pub(super) fn require_success(
        response: &serde_json::Value,
        context: &str,
    ) -> Result<(), String> {
        if let Some(error) = response.get("error").and_then(|value| value.as_str()) {
            return Err(format!("{context}: {error}"));
        }
        if response["ok"].as_bool() != Some(true) {
            return Err(format!("{context}: sidecar did not report success"));
        }
        Ok(())
    }

    pub(crate) fn is_healthy(&self) -> bool {
        self.healthy
    }

    /// Cache only a healthy client, after releasing per-run resources. A
    /// failed client is dropped here so no runner needs its own failure guard.
    pub(crate) fn return_to_cache(mut self, cache: Option<&Mutex<Option<Self>>>) {
        if !self.is_healthy() {
            return;
        }
        if let Err(error) = self.prepare_for_cache() {
            eprintln!("[mash-cv] prepare sidecar for cache failed: {error}");
            return;
        }
        if let Some(cache) = cache {
            let mut cached = cache.lock().unwrap();
            if cached.is_none() {
                *cached = Some(self);
            }
        }
    }

    pub fn use_battle_detection(&mut self) {
        self.detection_screens = Some(
            super::types::BATTLE_DETECTION_SCREENS
                .iter()
                .map(|name| name.to_string())
                .collect(),
        );
    }

    pub fn use_interlude_detection(&mut self) {
        self.use_battle_detection();
        if let Some(screens) = &mut self.detection_screens {
            screens.extend(
                [
                    "InterludeList",
                    "InterludeMap",
                    "InterludeStory",
                    "InterludeCompletion",
                ]
                .map(str::to_owned),
            );
        }
    }

    fn check_response(&mut self, response: &serde_json::Value) -> CvResult<()> {
        if let Some(error) = template_response_error(response) {
            self.healthy = false;
            return Err(error);
        }
        Ok(())
    }

    pub(super) const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

    /// Send a JSON command and wait for the JSON response line.
    pub(super) fn send_recv(
        &mut self,
        request: &serde_json::Value,
    ) -> Result<serde_json::Value, CvError> {
        self.send_recv_with_timeout(request, Self::DEFAULT_REQUEST_TIMEOUT)
    }

    /// Like `send_recv` but with a caller-specified timeout. Used by commands
    /// that can legitimately take longer than 10s (sidecar cold boot, scrcpy
    /// handshake).
    ///
    /// Tags the outgoing request with a monotonic ``id`` and discards any
    /// response whose ``id`` doesn't match -- those are stale leftovers from
    /// a previously timed-out call still in flight from the sidecar.
    pub(super) fn send_recv_with_timeout(
        &mut self,
        request: &serde_json::Value,
        timeout: Duration,
    ) -> Result<serde_json::Value, CvError> {
        #[cfg(test)]
        if let Some(script) = &mut self.script {
            let response = script.reply(request)?;
            self.check_response(&response)?;
            return Ok(response);
        }
        let response = self
            .transport
            .lock()
            .map_err(|_| "sidecar transport lock poisoned")?
            .send_recv(request, timeout)?;
        self.check_response(&response)?;
        Ok(response)
    }

    /// Helper to inject `imagePath` into the request when the caller provided one.
    /// Passing `None` makes the sidecar read the latest frame from the scrcpy stream.
    pub(super) fn add_image_path(req: &mut serde_json::Value, image_path: Option<&Path>) {
        if let Some(p) = image_path {
            if let Some(obj) = req.as_object_mut() {
                obj.insert(
                    "imagePath".into(),
                    serde_json::Value::String(p.to_string_lossy().into_owned()),
                );
            }
        }
    }

    /// Start the scrcpy server on the device and begin streaming.
    /// Returns the first decoded frame's (width, height). The codec handshake,
    /// subsequent frames and the device input surface can have different sizes.
    pub fn start_stream(
        &mut self,
        app: &crate::ProfileApp,
        adb: &crate::adb::Adb,
        jar_path: &Path,
        is_cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<(u32, u32), CvError> {
        self.stream = None;
        let mode = self
            .touch_settings
            .lock()
            .map_err(|_| "touch settings lock poisoned")?
            .mode;
        let mut req = request(
            SidecarCommand::StartStream,
            serde_json::json!({
                "adbPath": adb.path().to_string_lossy(),
                "jarPath": jar_path.to_string_lossy(),
                "maxSize": STREAM_MAX_SIZE,
                "bitRate": STREAM_BIT_RATE,
                "maxFps": STREAM_MAX_FPS,
                "displayId": adb.display_id(),
                "emulatorName": adb.emulator_name(),
                "mashVersion": app.package_info().version.to_string(),
                "control": crate::touch::scrcpy_enabled(mode),
                "confirmRetry": is_cancelled.is_some(),
            }),
        )?;
        if let Some(s) = adb.serial() {
            if let Some(obj) = req.as_object_mut() {
                obj.insert("serial".into(), serde_json::Value::String(s.to_string()));
            }
        }
        // The sidecar bounds each of its two attempts and runs short diagnostics
        // after cleanup. Leave time for both before expiring the IPC request.
        let resp = self
            .transport
            .lock()
            .map_err(|_| "sidecar transport lock poisoned")?
            .send_recv_with_retry_gate(&req, Duration::from_secs(110), is_cancelled);
        let resp = match resp {
            Ok(resp) => resp,
            Err(error) => {
                self.healthy = false;
                if !is_cancelled.is_some_and(|check| check()) {
                    log_stream_start_without_sidecar_diagnostics(
                        app,
                        adb,
                        &req,
                        &error.to_string(),
                    );
                }
                return Err(error);
            }
        };
        self.check_response(&resp)?;
        if !resp["ok"].as_bool().unwrap_or(false) {
            let err = resp["error"].as_str().unwrap_or("unknown error");
            if resp["diagnosticsLogged"].as_bool() != Some(true)
                && !is_cancelled.is_some_and(|check| check())
            {
                log_stream_start_without_sidecar_diagnostics(app, adb, &req, err);
            }
            return Err(err.to_owned().into());
        }
        if let Err(error) = validate_stream_display(&resp, adb.display_id()) {
            let _ = self.stop_stream();
            return Err(error.into());
        }
        let w = resp["width"].as_u64().unwrap_or(0) as u32;
        let h = resp["height"].as_u64().unwrap_or(0) as u32;
        if w == 0 || h == 0 {
            return Err("start_stream returned invalid dimensions".into());
        }
        let control = if crate::touch::scrcpy_enabled(mode) {
            StreamControl::from_stream_response(self.transport.clone(), &resp)
                .filter(|channel| channel.source == "scrcpy")
        } else {
            None
        };
        self.stream = Some(StreamSession {
            size: (w, h),
            binding: StreamBinding::Android {
                device: adb
                    .serial()
                    .map(|serial| (serial.to_string(), adb.display_id())),
                control_mode: mode,
            },
            control,
        });
        self.recognition_context["stream"] = serde_json::json!({"width": w, "height": h,
            "maxSize": STREAM_MAX_SIZE, "bitRate": STREAM_BIT_RATE,
            "maxFps": STREAM_MAX_FPS, "displayId": adb.display_id()});
        Ok((w, h))
    }

    pub(crate) fn start_mumu(
        &mut self,
        binding: &crate::device::mumu::Binding,
    ) -> Result<(u32, u32), CvError> {
        let mut params = binding.params();
        params["control"] = serde_json::json!(binding.package_name.is_some());
        let req = request(SidecarCommand::StartMumuStream, params)?;
        self.stream = None;
        let resp = self
            .send_recv_with_timeout(&req, Duration::from_secs(25))
            .inspect_err(|_| self.healthy = false)?;
        if resp["ok"] != true {
            self.healthy = false;
            return Err(format!("MuMu: {}", resp["error"]).into());
        }
        let size = (
            resp["width"].as_u64().unwrap_or(0) as u32,
            resp["height"].as_u64().unwrap_or(0) as u32,
        );
        let control = StreamControl::from_stream_response(self.transport.clone(), &resp)
            .filter(|channel| channel.source == "mumu" && channel.size == size);
        let display = resp["displayId"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok());
        if size.0 == 0
            || size.1 == 0
            || display.is_none()
            || (binding.package_name.is_some() && control.is_none())
        {
            self.healthy = false;
            let _ = self.stop_stream();
            return Err("MuMu SDK 未返回有效的画面或触控会话".into());
        }
        if let Some(id) = display {
            let _ = binding.display_id.set(id);
        }
        self.stream = Some(StreamSession {
            size,
            binding: StreamBinding::Mumu(binding.clone()),
            control,
        });
        self.recognition_context["stream"] = serde_json::json!({"backend":"mumu","width":size.0,"height":size.1,"displayId":display,"vmIndex":binding.vm_index});
        Ok(size)
    }

    pub(crate) fn native_control(
        &self,
        binding: &crate::device::mumu::Binding,
    ) -> Option<StreamControl> {
        let stream = self.stream.as_ref()?;
        (stream.native() == Some(binding))
            .then(|| stream.control.clone())
            .flatten()
    }

    pub(crate) fn active_native_game(&self) -> Option<&crate::device::mumu::Binding> {
        let session = self.stream.as_ref()?;
        let binding = session.native()?;
        (self.is_healthy()
            && binding.package_name.is_some()
            && crate::is_supported_stream_resolution(session.size.0, session.size.1))
        .then_some(binding)
    }

    pub(crate) fn matches_native(&self, binding: &crate::device::mumu::Binding) -> bool {
        self.stream
            .as_ref()
            .and_then(StreamSession::native)
            .is_some_and(|active| active.same_target(binding))
    }

    pub(crate) fn mumu_snapshot(
        &mut self,
        binding: &crate::device::mumu::Binding,
        list_preview: bool,
    ) -> Result<String, String> {
        let mut params = binding.params();
        params["listPreview"] = serde_json::json!(list_preview);
        let req = request(SidecarCommand::MumuSnapshot, params)?;
        let resp = self
            .send_recv_with_timeout(&req, Duration::from_secs(15))
            .inspect_err(|_| self.healthy = false)
            .map_err(|e| e.to_string())?;
        if resp["ok"] != true {
            return Err(format!("MuMu 截图失败: {}", resp["error"]));
        }
        resp["pngB64"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or("MuMu 未返回截图".into())
    }

    pub(crate) fn can_reuse_stream(&self, device_serial: Option<&str>, display_id: u32) -> bool {
        self.matching_stream(device_serial, display_id)
            .is_some_and(|session| {
                crate::is_supported_stream_resolution(session.size.0, session.size.1)
            })
    }

    fn matching_stream(
        &self,
        device_serial: Option<&str>,
        display_id: u32,
    ) -> Option<&StreamSession> {
        let stream = self.stream.as_ref()?;
        let StreamBinding::Android {
            device: Some((serial, display)),
            control_mode,
        } = &stream.binding
        else {
            return None;
        };
        let mode = self.touch_settings.lock().ok()?.mode;
        (Some(serial.as_str()) == device_serial && *display == display_id && *control_mode == mode)
            .then_some(stream)
    }

    /// Input uses the same serialized IPC channel and is bound to this stream session.
    pub(crate) fn scrcpy_control(&self, adb: &crate::adb::Adb) -> Option<StreamControl> {
        self.matching_stream(adb.serial(), adb.display_id())?
            .control
            .clone()
    }

    /// Select which battle-HUD digit reader the sidecar should use.
    pub fn set_digit_recognition_mode(&mut self, mode: &str) -> Result<(), CvError> {
        let req = request(
            SidecarCommand::SetDigitRecognitionMode,
            serde_json::json!({ "mode": mode }),
        )?;
        let resp = self.send_recv(&req)?;
        if !resp["ok"].as_bool().unwrap_or(false) {
            let err = resp["error"].as_str().unwrap_or("unknown error");
            return Err(format!("set_digit_recognition_mode failed: {err}").into());
        }
        Ok(())
    }

    /// Select the complete-number CNN-CTC reader for battle HUD values.
    pub fn set_sequence_recognition_mode(&mut self, mode: &str) -> Result<(), CvError> {
        let req = request(
            SidecarCommand::SetSequenceRecognitionMode,
            serde_json::json!({ "mode": mode }),
        )?;
        let resp = self.send_recv(&req)?;
        if !resp["ok"].as_bool().unwrap_or(false) {
            let err = resp["error"].as_str().unwrap_or("unknown error");
            return Err(format!("set_sequence_recognition_mode failed: {err}").into());
        }
        Ok(())
    }

    /// Stop the scrcpy server / decoder thread. Safe to call if not started.
    pub fn stop_stream(&mut self) -> Result<(), CvError> {
        let req = request(SidecarCommand::StopStream, serde_json::json!({}))?;
        let native = self
            .stream
            .as_ref()
            .and_then(StreamSession::native)
            .is_some();
        let reply = self.send_recv(&req);
        // A failed native disconnect may leave a DLL worker alive. The next
        // connection must use a fresh process, even if running was cleared.
        if native && !matches!(&reply,Ok(response) if response["ok"]==true) {
            self.healthy = false;
        }
        let resp = reply?;
        if resp["running"].as_bool() == Some(false) {
            self.stream = None;
        }
        if !resp["ok"].as_bool().unwrap_or(false) {
            let err = resp["error"].as_str().unwrap_or("unknown error");
            return Err(format!("stop_stream failed: {err}").into());
        }
        self.stream = None;
        Ok(())
    }

    /// Release the disposable RapidOCR/ONNX worker without stopping the
    /// lightweight mash-cv process. Safe to call before OCR was initialized.
    pub fn release_ocr(&mut self) -> Result<(), CvError> {
        let req = request(SidecarCommand::ReleaseOcr, serde_json::json!({}))?;
        let resp = self.send_recv(&req)?;
        if !resp["ok"].as_bool().unwrap_or(false) {
            let err = resp["error"].as_str().unwrap_or("unknown error");
            return Err(format!("release_ocr failed: {err}").into());
        }
        Ok(())
    }

    /// Stop device streaming and release the memory-heavy OCR worker before
    /// this client is placed back into the shared sidecar cache.
    pub fn prepare_for_cache(&mut self) -> Result<(), CvError> {
        self.detection_screens = None;
        self.diagnostic_enabled = false;
        let stream_error = self.stop_stream().err();
        let ocr_error = self.release_ocr().err();
        match (stream_error, ocr_error) {
            (None, None) => Ok(()),
            (Some(stream), None) => Err(stream),
            (None, Some(ocr)) => Err(ocr),
            (Some(stream), Some(ocr)) => Err(format!("{stream}; {ocr}").into()),
        }
    }

    /// Return the (width, height) of the live stream, if one was started.
    pub fn stream_size(&self) -> Option<(u32, u32)> {
        self.stream.as_ref().map(|stream| stream.size)
    }

    /// Return the latest decoded frame as a JPEG byte buffer. ``wait_seconds``
    /// is the maximum time the sidecar will block waiting for a fresh frame
    /// (0 = return immediately if none is cached).
    pub fn get_frame_jpeg(&mut self, wait_seconds: f64) -> Result<Vec<u8>, CvError> {
        let (b64, _, _) = self.get_frame_jpeg_base64(wait_seconds)?;
        Ok(base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| format!("invalid base64 in jpegB64: {e}"))?)
    }

    /// Return the latest decoded frame as a lossless PNG byte buffer.
    pub fn get_frame_png(&mut self, wait_seconds: f64) -> Result<Vec<u8>, CvError> {
        let req = request(
            SidecarCommand::GetFrame,
            serde_json::json!({
                "format": "png",
                "waitSeconds": wait_seconds,
            }),
        )?;
        let resp = self.send_recv(&req)?;
        if !resp["ok"].as_bool().unwrap_or(false) {
            let err = resp["error"].as_str().unwrap_or("unknown error");
            return Err(format!("get_frame failed: {err}").into());
        }
        let b64 = resp["pngB64"]
            .as_str()
            .ok_or_else(|| "get_frame missing pngB64".to_string())?;
        Ok(base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| format!("invalid base64 in pngB64: {e}"))?)
    }

    /// Return the latest decoded frame as base64 JPEG plus frame dimensions.
    pub fn get_frame_jpeg_base64(
        &mut self,
        wait_seconds: f64,
    ) -> Result<(String, u32, u32), CvError> {
        let req = request(
            SidecarCommand::GetFrame,
            serde_json::json!({
                "waitSeconds": wait_seconds,
            }),
        )?;
        let resp = self.send_recv(&req)?;
        if !resp["ok"].as_bool().unwrap_or(false) {
            let err = resp["error"].as_str().unwrap_or("unknown error");
            return Err(format!("get_frame failed: {err}").into());
        }
        let b64 = resp["jpegB64"]
            .as_str()
            .ok_or_else(|| "get_frame missing jpegB64".to_string())?;
        let width = resp["width"].as_u64().unwrap_or(0) as u32;
        let height = resp["height"].as_u64().unwrap_or(0) as u32;
        Ok((b64.to_string(), width, height))
    }

    /// Tell the sidecar to exit.
    pub fn shutdown(&mut self) {
        // Best-effort: ask the device-side scrcpy server to exit cleanly
        // before we kill the host process. Without this, abruptly killing the
        // sidecar mid-stream relies on scrcpy's `cleanup=true` to GC the
        // server -- which works most of the time but occasionally leaves a
        // zombie `app_process` on the device.
        if self.stream.is_some() {
            if let Err(e) = self.stop_stream() {
                eprintln!("[mash-cv] stop_stream during shutdown failed: {e}");
            }
        }
        if let Some(mut child) = self
            .transport
            .lock()
            .ok()
            .and_then(|mut transport| transport.child.take())
        {
            let req = request(SidecarCommand::Quit, serde_json::json!({}))
                .expect("empty sidecar quit request must serialize");
            let mut line = req.to_string();
            line.push('\n');
            let _ = child.write(line.as_bytes());
            std::thread::sleep(Duration::from_millis(150));
            let _ = child.kill();
        }
    }
}

fn validate_stream_display(response: &serde_json::Value, display_id: u32) -> Result<(), String> {
    // Old CV code only captures display 0. Never let it silently pair a
    // desktop frame with touches bound to a secondary game display.
    let captured = response
        .get("displayId")
        .and_then(serde_json::Value::as_u64);
    if captured == Some(u64::from(display_id)) || (display_id == 0 && captured.is_none()) {
        Ok(())
    } else {
        Err(format!(
            "视频流未确认目标显示屏 {display_id}，请更新 CV 代码后重试"
        ))
    }
}

impl Drop for SidecarClient {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod startup_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation_error::{AutomationError, AutomationResult, AutomationResultExt};

    pub(super) struct SidecarScript {
        replies: std::collections::VecDeque<serde_json::Value>,
        requests: Vec<serde_json::Value>,
        before_reply: Option<(usize, Box<dyn FnOnce() + Send + Sync>)>,
    }

    impl SidecarScript {
        pub(super) fn reply(
            &mut self,
            request: &serde_json::Value,
        ) -> Result<serde_json::Value, CvError> {
            self.requests.push(request.clone());
            if self
                .before_reply
                .as_ref()
                .is_some_and(|(index, _)| *index == self.requests.len())
            {
                let (_, callback) = self.before_reply.take().unwrap();
                callback();
            }
            self.replies
                .pop_front()
                .ok_or_else(|| format!("unexpected sidecar request: {request}").into())
        }
    }

    impl SidecarClient {
        pub(crate) fn scripted(replies: impl IntoIterator<Item = serde_json::Value>) -> Self {
            let mut client = client_without_process();
            client.script = Some(SidecarScript {
                replies: replies.into_iter().collect(),
                requests: Vec::new(),
                before_reply: None,
            });
            client
        }

        pub(crate) fn before_next_reply(
            &mut self,
            callback: impl FnOnce() + Send + Sync + 'static,
        ) {
            self.before_nth_reply(1, callback);
        }

        // Count from the next request, so a test can target the last probe
        // before an input without stopping to synchronize intermediate replies.
        pub(crate) fn before_nth_reply(
            &mut self,
            n: usize,
            callback: impl FnOnce() + Send + Sync + 'static,
        ) {
            assert!(n > 0);
            let script = self.script.as_mut().unwrap();
            script.before_reply = Some((script.requests.len() + n, Box::new(callback)));
        }

        pub(crate) fn scripted_requests(&self) -> &[serde_json::Value] {
            &self.script.as_ref().unwrap().requests
        }

        pub(crate) fn set_scripted_stream(
            &mut self,
            serial: &str,
            display_id: u32,
            size: (u32, u32),
            control_mode: TouchControlMode,
        ) {
            self.stream = Some(StreamSession {
                size,
                binding: StreamBinding::Android {
                    device: Some((serial.into(), display_id)),
                    control_mode,
                },
                control: None,
            });
        }
    }

    #[test]
    fn scripted_callback_counts_from_installation_and_runs_once() {
        let mut client = SidecarClient::scripted(vec![serde_json::json!({}); 4]);
        let request = serde_json::json!({"cmd": "get_frame"});
        client.send_recv(&request).unwrap();
        let (tx, rx) = mpsc::channel();
        client.before_nth_reply(2, move || tx.send(()).unwrap());
        for expected in [false, true, false] {
            client.send_recv(&request).unwrap();
            assert_eq!(rx.try_recv().is_ok(), expected);
        }
    }

    #[test]
    fn only_a_cleaned_up_sidecar_is_returned_to_the_cache() {
        use serde_json::json;

        for (stop_ok, release_ok) in [(true, true), (true, false), (false, true)] {
            let cache = Mutex::new(None);
            let mut client = SidecarClient::scripted([
                json!({"ok": stop_ok, "running": false}),
                json!({"ok": release_ok}),
                json!({"ok": true}),
            ]);
            client.set_scripted_stream("device", 2, (1600, 896), TouchControlMode::Scrcpy);
            client.use_battle_detection();
            client.diagnostic_enabled = true;
            client.return_to_cache(Some(&cache));
            let cached = cache.lock().unwrap().take();
            if stop_ok && release_ok {
                let mut recovered = cached.expect("the next run can take the same client");
                assert_eq!(recovered.stream_size(), None);
                assert!(recovered.detection_screens.is_none());
                assert!(!recovered.diagnostic_enabled);
                assert_eq!(
                    recovered.scripted_requests(),
                    &[json!({"cmd":"stop_stream"}), json!({"cmd":"release_ocr"})]
                );
                recovered.set_digit_recognition_mode("shadow").unwrap();
                assert_eq!(
                    recovered.scripted_requests()[2],
                    json!({"cmd":"set_digit_recognition_mode","mode":"shadow"})
                );
            } else {
                assert!(cached.is_none());
            }
        }
    }

    fn client_without_process() -> SidecarClient {
        let (_, line_rx) = mpsc::channel();
        SidecarClient {
            script: None,
            transport: Arc::new(Mutex::new(SidecarTransport {
                child: None,
                line_rx,
                next_id: 1,
            })),
            touch_settings: TouchControlSettingsState::default().0,
            stream: None,
            healthy: true,
            detection_screens: None,
            diagnostic_supported: false,
            diagnostic_enabled: false,
            recognition_context: serde_json::json!({}),
            recognition_device: serde_json::json!({}),
        }
    }

    #[test]
    fn secondary_display_requires_acknowledgement_from_cv_code() {
        assert!(validate_stream_display(&serde_json::json!({"displayId": 2}), 2).is_ok());
        assert!(validate_stream_display(&serde_json::json!({"displayId": 0}), 2).is_err());
        assert!(validate_stream_display(&serde_json::json!({}), 2).is_err());
        assert!(validate_stream_display(&serde_json::json!({}), 0).is_ok());
    }

    #[test]
    fn unstarted_client_has_no_stream_size_or_reusable_session() {
        let client = client_without_process();
        assert_eq!(client.stream_size(), None);
        assert!(client.matching_stream(Some("device"), 0).is_none());
        assert!(!client.can_reuse_stream(None, 0));
    }

    #[test]
    fn cached_video_only_stream_is_only_reused_for_same_device_and_display() {
        let mut client = client_without_process();
        client.stream = Some(StreamSession {
            size: (1920, 1080),
            binding: StreamBinding::Android {
                device: Some(("emulator-5554".into(), 2)),
                control_mode: TouchControlMode::Scrcpy,
            },
            control: None,
        });
        assert_eq!(client.stream_size(), Some((1920, 1080)));
        assert!(client
            .matching_stream(Some("emulator-5554"), 2)
            .unwrap()
            .control
            .is_none());
        assert!(client.can_reuse_stream(Some("emulator-5554"), 2));
        assert!(!client.can_reuse_stream(Some("emulator-5554"), 0));
        assert!(!client.can_reuse_stream(Some("emulator-5556"), 2));
        assert!(!client.can_reuse_stream(None, 2));
        let StreamBinding::Android { device, .. } = &mut client.stream.as_mut().unwrap().binding
        else {
            unreachable!()
        };
        *device = None;
        assert!(!client.can_reuse_stream(Some("emulator-5554"), 2));
        assert!(!client.can_reuse_stream(None, 2));
    }

    #[test]
    fn separate_profile_clients_reuse_only_their_own_supported_stream() {
        let mut first = client_without_process();
        let mut second = client_without_process();
        for (client, serial, size) in [
            (&mut first, "first", (1280, 720)),
            (&mut second, "second", (1920, 1080)),
        ] {
            client.stream = Some(StreamSession {
                size,
                binding: StreamBinding::Android {
                    device: Some((serial.into(), 0)),
                    control_mode: TouchControlMode::Scrcpy,
                },
                control: None,
            });
            client.recognition_context["stream"] =
                serde_json::json!({"width":size.0, "height":size.1});
            assert!(client.can_reuse_stream(Some(serial), 0));
        }
        assert!(!first.can_reuse_stream(Some("second"), 0));
        assert!(!second.can_reuse_stream(Some("first"), 0));
        for (size, accepted) in [
            ((960, 540), false),
            ((1600, 905), false),
            ((1366, 768), false),
            ((1600, 898), false),
            ((1280, 720), true),
            ((1600, 896), true),
            ((1600, 900), true),
            ((1600, 904), true),
            ((1920, 1080), true),
            ((1920, 1200), true),
            ((2400, 1080), true),
        ] {
            first.stream.as_mut().unwrap().size = size;
            assert_eq!(first.can_reuse_stream(Some("first"), 0), accepted);
            first.stream.as_mut().unwrap().size = (size.1, size.0);
            assert_eq!(first.can_reuse_stream(Some("first"), 0), accepted);
            assert_eq!(second.stream_size(), Some((1920, 1080)));
            assert_eq!(second.recognition_context["stream"]["height"], 1080);
        }
    }

    #[test]
    fn failed_stop_retains_the_whole_session_until_shutdown_can_retry() {
        let mut client = client_without_process();
        let response = serde_json::json!({
            "width": 1920, "height": 1080,
            "control": {"version": 1, "streamId": "session"}
        });
        client.stream = Some(StreamSession {
            size: (1920, 1080),
            binding: StreamBinding::Android {
                device: Some(("device".into(), 2)),
                control_mode: TouchControlMode::Scrcpy,
            },
            control: StreamControl::from_stream_response(client.transport.clone(), &response),
        });

        // Without a child process, stop cannot be acknowledged by the sidecar.
        assert!(client.stop_stream().is_err());

        assert_eq!(client.stream_size(), Some((1920, 1080)));
        assert!(client.can_reuse_stream(Some("device"), 2));
        assert!(client
            .matching_stream(Some("device"), 2)
            .unwrap()
            .control
            .is_some());
    }

    #[test]
    fn changing_control_mode_requires_a_new_stream_even_for_the_same_device() {
        let mut client = client_without_process();
        client.stream = Some(StreamSession {
            size: (1920, 1080),
            binding: StreamBinding::Android {
                device: Some(("device".into(), 0)),
                control_mode: TouchControlMode::Scrcpy,
            },
            control: None,
        });
        assert!(client.can_reuse_stream(Some("device"), 0));
        client.touch_settings.lock().unwrap().mode = TouchControlMode::Adb;
        assert!(!client.can_reuse_stream(Some("device"), 0));
        client.set_scripted_stream("device", 0, (1920, 1080), TouchControlMode::Adb);
        assert!(client.can_reuse_stream(Some("device"), 0));
    }

    #[test]
    fn template_failure_exits_before_fallback_or_action_and_discards_client() {
        let mut client = client_without_process();
        let response = serde_json::json!({
            "errorCode": "template_load_failed",
            "templateKey": "battle/attack",
            "templatePath": "/tmp/attack.png",
            "error": "template load failed: battle/attack (/tmp/attack.png)"
        });
        let mut acted = false;
        let result: AutomationResult<()> = (|| {
            // A normal recognition error may reach the existing fallback;
            // a template failure must escape it and the enclosing step.
            let _ = client.check_response(&response).recoverable()?.ok();
            acted = true;
            Ok(())
        })();
        assert!(
            matches!(result, Err(AutomationError::Cv(CvError::TemplateLoad { ref key, ref path, .. }))
            if key.as_deref() == Some("battle/attack") && path.as_deref() == Some("/tmp/attack.png"))
        );
        assert!(!acted);
        assert!(!client.is_healthy());
        let cache = Mutex::new(None);
        client.return_to_cache(Some(&cache));
        assert!(cache.lock().unwrap().is_none());
    }

    #[test]
    fn ordinary_recognition_response_keeps_client_healthy() {
        let mut client = client_without_process();
        for response in [
            serde_json::json!({"found": false, "score": 0.1}),
            serde_json::json!({"error": "frame unavailable"}),
        ] {
            assert!(client.check_response(&response).is_ok());
            assert!(client.is_healthy());
        }
    }
}
