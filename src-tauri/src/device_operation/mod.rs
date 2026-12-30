//! Profile ownership shared by device automation and maintenance.
//! Each operation holds a lease from acceptance until its worker exits.

use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use uuid::Uuid;

mod cancellation;
mod shared;
pub(crate) use cancellation::OperationCancellation;
use shared::SharedDevices;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AutomationKind {
    Battle,
    ServantEnhancement,
    CraftEssenceEnhancement,
    FriendPointSummon,
    LotteryDraw,
}

impl AutomationKind {
    fn label(self) -> &'static str {
        match self {
            Self::Battle => "战斗自动化",
            Self::ServantEnhancement => "从者强化自动化",
            Self::CraftEssenceEnhancement => "概念礼装强化自动化",
            Self::FriendPointSummon => "友情点抽取自动化",
            Self::LotteryDraw => "奖池抽取",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeviceOperation {
    Automation(AutomationKind),
    CaptureSupport,
    ResetResolution,
    ResetAdbConnection,
    InstallCaptureCertificate,
    ConfigurePacketCapture,
    StartPacketCapture,
    StopPacketCapture,
    UpdateApplication,
}

impl DeviceOperation {
    fn is_capture_setup(self) -> bool {
        matches!(
            self,
            Self::ConfigurePacketCapture
                | Self::StartPacketCapture
                | Self::InstallCaptureCertificate
        )
    }

    fn busy_message(self) -> String {
        match self {
            Self::Automation(kind) => format!("{}正在运行中，请先停止", kind.label()),
            Self::CaptureSupport => "正在读取助战画面，请稍后重试".into(),
            Self::ResetResolution => "设备分辨率正在重置，请稍后重试".into(),
            Self::ResetAdbConnection => "ADB 连接正在重置，请稍后重试".into(),
            Self::InstallCaptureCertificate => "抓包证书正在安装，请稍后重试".into(),
            Self::ConfigurePacketCapture => "Reqable 正在配置，请稍后重试".into(),
            Self::StartPacketCapture => "抓包正在启动，请稍后重试".into(),
            Self::StopPacketCapture => "抓包正在停止，请稍后重试".into(),
            Self::UpdateApplication => "Mash 正在下载或安装更新，请稍后重试".into(),
        }
    }
}

#[derive(Debug)]
struct ActiveOperation {
    operation: DeviceOperation,
    cancellation: OperationCancellation,
}

#[derive(Debug, Default)]
struct Ownership {
    active: Option<ActiveOperation>,
    interrupted_capture: Option<(DeviceOperation, OperationCancellation)>,
    stopping: bool,
    closing: bool,
    capturing: bool,
}

#[derive(Debug, Default)]
struct SharedOwnership {
    state: Mutex<Ownership>,
    changed: Condvar,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct DeviceOperationCoordinator {
    shared: Arc<SharedOwnership>,
    devices: Option<SharedDevices>,
}

impl DeviceOperationCoordinator {
    pub(crate) fn for_profile(app_data: &Path, profile: Uuid) -> Self {
        Self {
            devices: Some(SharedDevices::new(app_data, profile)),
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub(crate) fn reserve_adb_restart(&self) -> Result<AdbRestartLease, String> {
        let local = self.reserve(DeviceOperation::ResetAdbConnection)?;
        let adb_server = self
            .devices
            .as_ref()
            .map(SharedDevices::reserve_adb_restart)
            .transpose()?;
        Ok(AdbRestartLease {
            _adb_server: adb_server,
            _local: local,
        })
    }

    pub(crate) fn reserve(
        &self,
        operation: DeviceOperation,
    ) -> Result<DeviceOperationLease, String> {
        let mut state = self.shared.state.lock().unwrap();
        if state.closing {
            return Err("当前账号窗口正在关闭".into());
        }
        if state.stopping {
            return Err(DeviceOperation::StopPacketCapture.busy_message());
        }
        if let Some(current) = &state.active {
            return Err(current.operation.busy_message());
        }
        if state.capturing {
            return Err("当前账号正在抓包，请先停止抓包".into());
        }
        Ok(self.lease(&mut state, operation))
    }

    fn lease(&self, state: &mut Ownership, operation: DeviceOperation) -> DeviceOperationLease {
        let cancellation = OperationCancellation::with_devices(self.devices.clone());
        state.active = Some(ActiveOperation {
            operation,
            cancellation: cancellation.clone(),
        });
        DeviceOperationLease {
            coordinator: self.clone(),
            cancellation,
        }
    }

    /// Signal a capture worker, wait for its cleanup, then take exclusive ownership
    /// without allowing another device operation to slip into the handoff.
    pub(crate) fn reserve_capture_stop(
        &self,
    ) -> Result<
        (
            DeviceOperationLease,
            Option<(DeviceOperation, OperationCancellation)>,
        ),
        String,
    > {
        let mut state = self.shared.state.lock().unwrap();
        if state.stopping {
            return Err(DeviceOperation::StopPacketCapture.busy_message());
        }
        let active_capture = match &state.active {
            Some(active) if active.operation.is_capture_setup() => {
                Some((active.operation, active.cancellation.clone()))
            }
            Some(active) => return Err(active.operation.busy_message()),
            None => None,
        };
        let interrupted = state.interrupted_capture.take().or(active_capture);
        state.stopping = true;
        if let Some((_, cancellation)) = &interrupted {
            cancellation.cancel();
        }
        state = self
            .shared
            .changed
            .wait_while(state, |state| state.active.is_some())
            .unwrap();
        state.stopping = false;
        let lease = self.lease(&mut state, DeviceOperation::StopPacketCapture);
        Ok((lease, interrupted))
    }

    pub(crate) fn require_idle(&self) -> Result<(), String> {
        let state = self.shared.state.lock().unwrap();
        if state.closing {
            return Err("当前账号窗口正在关闭".into());
        }
        if state.stopping {
            return Err(DeviceOperation::StopPacketCapture.busy_message());
        }
        match &state.active {
            Some(active) => Err(active.operation.busy_message()),
            None if state.capturing => Err("当前账号正在抓包，请先停止抓包".into()),
            None => Ok(()),
        }
    }

    pub(crate) fn begin_close(&self) -> bool {
        let mut state = self.shared.state.lock().unwrap();
        if state.closing {
            return false;
        }
        state.closing = true;
        if let Some(active) = &state.active {
            let operation = active.operation;
            let cancellation = active.cancellation.clone();
            if operation.is_capture_setup() && !state.stopping {
                // Keep the worker's device lease until the stop command takes over.
                state.interrupted_capture = Some((operation, cancellation.clone()));
            }
            cancellation.cancel();
        }
        true
    }

    pub(crate) fn is_drained(&self) -> bool {
        let state = self.shared.state.lock().unwrap();
        state.active.is_none()
            && state.interrupted_capture.is_none()
            && !state.stopping
            && !state.capturing
    }

    pub(crate) fn is_closing(&self) -> bool {
        self.shared.state.lock().unwrap().closing
    }

    pub(crate) fn capture_needs_stop(&self) -> bool {
        let state = self.shared.state.lock().unwrap();
        !state.stopping
            && !state
                .active
                .as_ref()
                .is_some_and(|active| active.operation == DeviceOperation::StopPacketCapture)
            && (state.capturing || state.interrupted_capture.is_some())
    }

    pub(crate) fn abort_close(&self) {
        self.shared.state.lock().unwrap().closing = false;
    }

    #[cfg(test)]
    fn active(&self) -> Option<DeviceOperation> {
        self.shared
            .state
            .lock()
            .unwrap()
            .active
            .as_ref()
            .map(|active| active.operation)
    }
}

#[derive(Debug)]
pub(crate) struct DeviceOperationLease {
    coordinator: DeviceOperationCoordinator,
    cancellation: OperationCancellation,
}

#[cfg(test)]
pub(crate) struct AdbRestartLease {
    _adb_server: Option<std::fs::File>,
    _local: DeviceOperationLease,
}

impl DeviceOperationLease {
    pub(crate) fn cancellation(&self) -> OperationCancellation {
        self.cancellation.clone()
    }

    pub(crate) fn bind_device(&self, serial: &str) -> Result<(), String> {
        self.cancellation.bind_device(serial)
    }

    pub(crate) fn begin_capture_session(&self) -> Result<CaptureSessionLease, String> {
        let mut state = self.coordinator.shared.state.lock().unwrap();
        self.cancellation.check()?;
        state.capturing = true;
        Ok(CaptureSessionLease {
            _shared: Arc::new(CaptureSession {
                coordinator: self.coordinator.clone(),
                _device: self.cancellation.clone(),
            }),
        })
    }
}

#[derive(Clone)]
pub(crate) struct CaptureSessionLease {
    _shared: Arc<CaptureSession>,
}

struct CaptureSession {
    coordinator: DeviceOperationCoordinator,
    _device: OperationCancellation,
}

impl Drop for CaptureSession {
    fn drop(&mut self) {
        self.coordinator.shared.state.lock().unwrap().capturing = false;
    }
}

impl Drop for DeviceOperationLease {
    fn drop(&mut self) {
        let mut state = self.coordinator.shared.state.lock().unwrap();
        if state
            .active
            .as_ref()
            .is_some_and(|active| active.cancellation.same_operation(&self.cancellation))
        {
            state.active = None;
            self.coordinator.shared.changed.notify_all();
        }
    }
}

#[cfg(test)]
mod cancellation_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_profiles_can_run_on_different_devices_and_busy_errors_name_the_owner() {
        let root = tempfile::tempdir().unwrap();
        let profiles =
            crate::profiles::Profiles::load(root.path(), "国服主号", crate::Server::Cn).unwrap();
        let first = DeviceOperationCoordinator::for_profile(
            root.path(),
            profiles.default_profile().unwrap().id,
        );
        let second = DeviceOperationCoordinator::for_profile(
            root.path(),
            profiles
                .create("国服小号".into(), crate::Server::Cn)
                .unwrap()
                .id,
        );
        let start = first.reserve(DeviceOperation::StartPacketCapture).unwrap();
        start.bind_device("device-a").unwrap();
        let session = start.begin_capture_session().unwrap();
        drop(start);

        let task = second
            .reserve(DeviceOperation::Automation(AutomationKind::Battle))
            .unwrap();
        assert!(task
            .bind_device("device-a")
            .unwrap_err()
            .contains("国服主号"));
        task.bind_device("device-b").unwrap();
        assert!(task
            .bind_device("device-a")
            .unwrap_err()
            .contains("设备发生变化"));
        drop(task);
        assert!(second.reserve_adb_restart().is_err());

        drop(session);
        let reset = second.reserve_adb_restart().unwrap();
        let retry = first.reserve(DeviceOperation::ResetResolution).unwrap();
        assert!(retry
            .bind_device("device-a")
            .unwrap_err()
            .contains("ADB 连接正在重置"));
        drop(reset);
        retry.bind_device("device-a").unwrap();
    }

    #[test]
    fn closing_one_profile_drains_its_tasks_without_stopping_another_profile() {
        let first = DeviceOperationCoordinator::default();
        let second = DeviceOperationCoordinator::default();
        let operation = DeviceOperation::Automation(AutomationKind::Battle);
        let first_run = first.reserve(operation).unwrap();
        let second_run = second.reserve(operation).unwrap();

        assert!(first.begin_close());
        assert!(!first.begin_close());
        assert!(first_run.cancellation().is_cancelled());
        assert!(!second_run.cancellation().is_cancelled());
        assert!(first.reserve(operation).is_err());
        assert!(!first.is_drained());
        drop(first_run);
        assert!(first.is_drained());
        assert!(!second.is_drained());
    }

    #[test]
    fn reservation_is_exclusive_and_released_on_drop() {
        let coordinator = DeviceOperationCoordinator::default();
        let lease = coordinator
            .reserve(DeviceOperation::Automation(AutomationKind::Battle))
            .unwrap();

        assert_eq!(
            coordinator.active(),
            Some(DeviceOperation::Automation(AutomationKind::Battle))
        );
        assert_eq!(
            coordinator
                .reserve(DeviceOperation::Automation(
                    AutomationKind::ServantEnhancement
                ))
                .unwrap_err(),
            "战斗自动化正在运行中，请先停止"
        );

        drop(lease);
        assert!(coordinator
            .reserve(DeviceOperation::Automation(
                AutomationKind::ServantEnhancement
            ))
            .is_ok());
    }

    #[test]
    fn capture_certificate_installation_excludes_other_device_operations() {
        let coordinator = DeviceOperationCoordinator::default();
        let lease = coordinator
            .reserve(DeviceOperation::InstallCaptureCertificate)
            .unwrap();
        assert!(coordinator
            .reserve(DeviceOperation::ResetResolution)
            .is_err());
        assert!(coordinator
            .reserve(DeviceOperation::InstallCaptureCertificate)
            .is_err());
        assert!(coordinator
            .reserve(DeviceOperation::Automation(AutomationKind::Battle))
            .is_err());
        drop(lease);
        assert!(coordinator.require_idle().is_ok());
    }

    #[test]
    fn packet_capture_configuration_excludes_automation_and_certificate_installation() {
        let coordinator = DeviceOperationCoordinator::default();
        let lease = coordinator
            .reserve(DeviceOperation::ConfigurePacketCapture)
            .unwrap();
        for operation in [
            DeviceOperation::InstallCaptureCertificate,
            DeviceOperation::ConfigurePacketCapture,
            DeviceOperation::StartPacketCapture,
            DeviceOperation::ResetResolution,
            DeviceOperation::Automation(AutomationKind::Battle),
        ] {
            assert_eq!(
                coordinator.reserve(operation).unwrap_err(),
                "Reqable 正在配置，请稍后重试"
            );
        }
        drop(lease);
        assert!(coordinator.require_idle().is_ok());
    }

    #[test]
    fn starting_capture_excludes_maintenance_and_automation_until_the_worker_finishes() {
        let coordinator = DeviceOperationCoordinator::default();
        let lease = coordinator
            .reserve(DeviceOperation::StartPacketCapture)
            .unwrap();
        for operation in [
            DeviceOperation::InstallCaptureCertificate,
            DeviceOperation::ConfigurePacketCapture,
            DeviceOperation::Automation(AutomationKind::Battle),
        ] {
            assert_eq!(
                coordinator.reserve(operation).unwrap_err(),
                "抓包正在启动，请稍后重试"
            );
        }
        drop(lease);
        assert!(coordinator.require_idle().is_ok());
    }

    #[test]
    fn resolution_reset_and_automation_cannot_run_together() {
        let coordinator = DeviceOperationCoordinator::default();
        let other_caller = coordinator.clone();
        let reset = coordinator
            .reserve(DeviceOperation::ResetResolution)
            .unwrap();
        assert_eq!(
            other_caller.require_idle().unwrap_err(),
            "设备分辨率正在重置，请稍后重试"
        );
        for kind in [
            AutomationKind::Battle,
            AutomationKind::ServantEnhancement,
            AutomationKind::CraftEssenceEnhancement,
            AutomationKind::FriendPointSummon,
        ] {
            assert_eq!(
                other_caller
                    .reserve(DeviceOperation::Automation(kind))
                    .unwrap_err(),
                "设备分辨率正在重置，请稍后重试"
            );
        }
        assert!(coordinator
            .reserve(DeviceOperation::ResetResolution)
            .is_err());
        drop(reset);
        assert!(other_caller.require_idle().is_ok());
        let battle = other_caller
            .reserve(DeviceOperation::Automation(AutomationKind::Battle))
            .unwrap();
        assert!(coordinator
            .reserve(DeviceOperation::ResetResolution)
            .is_err());
        drop(battle);
        assert!(coordinator
            .reserve(DeviceOperation::ResetResolution)
            .is_ok());
    }
}
