//! Profile process ownership shared by device automation and maintenance.
//! Each operation holds a lease from acceptance until its worker exits.

use std::sync::{Arc, Condvar, Mutex};

mod cancellation;
pub(crate) use cancellation::OperationCancellation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AutomationKind {
    Battle,
    ServantEnhancement,
    CraftEssenceEnhancement,
    FriendPointSummon,
}

impl AutomationKind {
    fn label(self) -> &'static str {
        match self {
            Self::Battle => "战斗自动化",
            Self::ServantEnhancement => "从者强化自动化",
            Self::CraftEssenceEnhancement => "概念礼装强化自动化",
            Self::FriendPointSummon => "友情点抽取自动化",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeviceOperation {
    Automation(AutomationKind),
    ResetResolution,
    InstallCaptureCertificate,
    ConfigurePacketCapture,
    StartPacketCapture,
    StopPacketCapture,
}

impl DeviceOperation {
    fn busy_message(self) -> String {
        match self {
            Self::Automation(kind) => format!("{}正在运行中，请先停止", kind.label()),
            Self::ResetResolution => "设备分辨率正在重置，请稍后重试".into(),
            Self::InstallCaptureCertificate => "抓包证书正在安装，请稍后重试".into(),
            Self::ConfigurePacketCapture => "Reqable 正在配置，请稍后重试".into(),
            Self::StartPacketCapture => "抓包正在启动，请稍后重试".into(),
            Self::StopPacketCapture => "抓包正在停止，请稍后重试".into(),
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
}

impl DeviceOperationCoordinator {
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
        let cancellation = OperationCancellation::default();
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
        let interrupted = match &state.active {
            Some(active)
                if matches!(
                    active.operation,
                    DeviceOperation::ConfigurePacketCapture
                        | DeviceOperation::StartPacketCapture
                        | DeviceOperation::InstallCaptureCertificate
                ) =>
            {
                Some((active.operation, active.cancellation.clone()))
            }
            Some(active) => return Err(active.operation.busy_message()),
            None => None,
        };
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
            active.cancellation.cancel();
        }
        true
    }

    pub(crate) fn is_drained(&self) -> bool {
        let state = self.shared.state.lock().unwrap();
        state.active.is_none() && !state.stopping && !state.capturing
    }

    pub(crate) fn capture_needs_stop(&self) -> bool {
        let state = self.shared.state.lock().unwrap();
        !state.stopping
            && (state.capturing
                || state.active.as_ref().is_some_and(|active| {
                    matches!(
                        active.operation,
                        DeviceOperation::StartPacketCapture
                            | DeviceOperation::ConfigurePacketCapture
                            | DeviceOperation::InstallCaptureCertificate
                    ) && active.cancellation.device().is_some()
                }))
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

impl DeviceOperationLease {
    pub(crate) fn cancellation(&self) -> OperationCancellation {
        self.cancellation.clone()
    }

    pub(crate) fn begin_capture_session(&self) -> Result<CaptureSessionLease, String> {
        let mut state = self.coordinator.shared.state.lock().unwrap();
        self.cancellation.check()?;
        state.capturing = true;
        Ok(CaptureSessionLease {
            _shared: Arc::new(CaptureSession {
                coordinator: self.coordinator.clone(),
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
