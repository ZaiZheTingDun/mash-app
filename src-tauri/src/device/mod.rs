//! Device selection is snapshotted before a worker starts. Display bindings,
//! frame dimensions and control handles belong only to the connected session.

pub(crate) mod android;
pub(crate) mod availability;
pub(crate) mod capture;
pub(crate) mod manager;
pub(crate) mod mumu;

use crate::adb::Adb;
use crate::commands::settings::AdbDeviceSettings;
use crate::screen::{CvError, SidecarClient};
use crate::touch::TouchBackend;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "backend",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum DeviceTarget {
    Adb {
        // None preserves the existing automatic selection policy.
        serial: Option<String>,
    },
    Mumu {
        install_path: PathBuf,
        vm_index: u32,
        // Session preference, not part of the serialized device identity.
        #[serde(skip)]
        window_fallback: bool,
    },
}

pub(crate) enum ConnectionPurpose {
    Automation,
    Capture,
    Preview,
}

impl DeviceTarget {
    pub(crate) fn current(app: &crate::ProfileApp) -> Result<Self, String> {
        manager::acquire(app)?.target(app)
    }

    pub(crate) fn from_settings(settings: &AdbDeviceSettings) -> Self {
        Self::Adb {
            serial: settings.selected_adb_serial.clone(),
        }
    }

    pub(crate) fn connection_message(&self) -> &'static str {
        match self {
            Self::Adb { .. } => "正在连接 ADB…",
            Self::Mumu { .. } => "正在连接 MuMu…",
        }
    }

    /// The native worker revalidates the game display every second and
    /// before each gesture. Reuse it without enumerating apps for every JPEG.
    pub(crate) fn can_reuse_debug(&self, client: &SidecarClient) -> bool {
        match self {
            Self::Mumu {
                install_path,
                vm_index,
                window_fallback,
            } => client
                .active_native_game()
                .is_some_and(|binding| binding.bound_to(install_path, *vm_index, *window_fallback)),
            Self::Adb { .. } => false, // Re-resolve the Android display and touch preference.
        }
    }

    pub(crate) fn connect(
        self,
        app: &crate::ProfileApp,
        purpose: ConnectionPurpose,
    ) -> Result<DeviceSession, String> {
        match self {
            Self::Adb { serial } => android::connect(app, serial, purpose).map(DeviceSession::new),
            Self::Mumu {
                install_path,
                vm_index,
                window_fallback,
            } => mumu::Binding::open(install_path, vm_index, purpose, window_fallback)
                .map(DeviceSession::new),
        }
    }
}

/// A driver owns its transport and supplies all operations on one target.
/// No runner or diagnostic command can retrieve the underlying Android client.
pub(crate) trait ConnectedDevice: Send + Sync {
    /// Only a connection that can confirm interruptions opts into automatic pause.
    fn automation_availability(&self) -> availability::Availability<'_> {
        availability::Availability::AlwaysAvailable
    }

    fn frame_source(&self, app: &crate::ProfileApp) -> Result<FrameSource<'_>, String>;
    fn reserve(
        &self,
        operation: &crate::device_operation::OperationCancellation,
    ) -> Result<(), String>;
    fn screenshot_png(&self, app: &crate::ProfileApp) -> Result<Vec<u8>, String>;
    fn tap_session(&self, app: &crate::ProfileApp) -> Result<TapSession, String>;
    fn matches_stream(&self, client: &SidecarClient) -> bool;
    fn input(
        &self,
        app: &crate::ProfileApp,
        scope: &str,
        client: &SidecarClient,
        size: (u32, u32),
    ) -> Result<Input, String>;
    fn screenshot_to_file(&self, app: &crate::ProfileApp) -> Result<PathBuf, String>;
    fn connected_serial(&self) -> Option<&str> {
        None
    }
    fn diagnostic_device_info(&self) -> serde_json::Value;
    fn diagnostic_display_info(&self) -> serde_json::Value;
}

pub(crate) struct TapSession {
    pub touch: Box<dyn TouchBackend>,
    pub size: (u32, u32),
    pub _stream: Option<SidecarClient>,
}
type Input = ((u32, u32), Box<dyn TouchBackend>);
pub(crate) struct DeviceSession(Box<dyn ConnectedDevice>);

impl std::ops::Deref for DeviceSession {
    type Target = dyn ConnectedDevice;
    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

pub(crate) struct AutomationSession {
    pub device: DeviceSession,
    pub sidecar: SidecarClient,
    pub touch: Box<dyn TouchBackend>,
    pub input_size: (u32, u32),
    pub frame_size: (u32, u32),
}

impl DeviceSession {
    fn new(device: impl ConnectedDevice + 'static) -> Self {
        Self(Box::new(device))
    }

    pub(crate) fn into_automation(
        self,
        app: &crate::ProfileApp,
        scope: &str,
        sidecar: SidecarClient,
        frame_size: (u32, u32),
    ) -> Result<AutomationSession, String> {
        let (input_size, touch) = self.input(app, scope, &sidecar, frame_size)?;
        Ok(AutomationSession {
            device: self,
            sidecar,
            touch,
            input_size,
            frame_size,
        })
    }
}

/// Resolve backend resources before borrowing the cached sidecar.
pub(crate) enum FrameSource<'a> {
    Mumu(&'a mumu::Binding),
    Scrcpy { adb: &'a Adb, jar: PathBuf },
}

impl FrameSource<'_> {
    pub(crate) fn start(
        &self,
        app: &crate::ProfileApp,
        client: &mut SidecarClient,
        is_cancelled: Option<&dyn Fn() -> bool>,
    ) -> Result<(u32, u32), CvError> {
        match self {
            Self::Mumu(binding) => client.start_mumu(binding),
            Self::Scrcpy { adb, jar } => client.start_stream(app, adb, jar, is_cancelled),
        }
    }

    pub(crate) fn startup_failure(&self, error: CvError) -> (String, Option<String>) {
        match self {
            Self::Mumu(_) => (
                format!("MuMu 原生视频流启动失败，请重新连接: {error}"),
                None,
            ),
            Self::Scrcpy { .. } => android::stream_failure(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn existing_settings_keep_automatic_and_explicit_android_selection() {
        let mut settings = AdbDeviceSettings::default();
        assert_eq!(
            DeviceTarget::from_settings(&settings),
            DeviceTarget::Adb { serial: None }
        );
        settings.selected_adb_serial = Some("emulator-5554".into());
        let target = DeviceTarget::from_settings(&settings);
        settings.selected_adb_serial = None;
        assert_eq!(
            serde_json::to_value(target).unwrap(),
            json!({
                "backend": "adb", "serial": "emulator-5554"
            })
        );
    }

    #[test]
    fn native_target_round_trips_only_the_stable_instance_identity() {
        let value = json!({"backend":"mumu", "installPath":"MuMu", "vmIndex":0});
        let target: DeviceTarget = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(target).unwrap(), value);
        assert!(
            serde_json::from_value::<DeviceTarget>(json!({"backend":"mumu","serial":"x"})).is_err()
        );
    }
}
