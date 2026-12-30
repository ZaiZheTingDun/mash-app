//! Profile-local projection of a running automation. Business progress, results
//! and resource ownership stay with the mode that started it.

mod publisher;
#[cfg(test)]
mod tests;

pub(crate) use publisher::{ControlPublisher, RegisteredControl, Registration};

use crate::automation_control::{
    AutomationControl, ControlError, ControlPhase, ControlSnapshot, DeviceState,
};
use crate::device_operation::AutomationKind;
use serde::Serialize;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ControlSnapshotDto {
    pub(crate) revision: u64,
    pub(crate) active: Option<ActiveControl>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveControl {
    pub(crate) kind: AutomationKind,
    pub(crate) run_id: String,
    pub(crate) phase: Phase,
    pub(crate) manual_pause: bool,
    #[serde(with = "WireDevice")]
    pub(crate) device: DeviceState,
}

#[derive(Serialize)]
#[serde(remote = "DeviceState", rename_all = "camelCase")]
enum WireDevice {
    Available,
    Unavailable,
    AwaitingResume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Phase {
    Starting,
    Running,
    Pausing,
    Paused,
    AwaitingDecision,
    Stopping,
    Finishing,
}

/// Only business facts that affect control. Never persisted or advanced here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lifecycle {
    Starting,
    Running,
    AwaitingDecision,
    Finished,
}

impl Lifecycle {
    fn phase(self, control: ControlPhase) -> Phase {
        match (self, control) {
            (_, ControlPhase::Stopping) => Phase::Stopping,
            (Self::Finished, _) => Phase::Finishing,
            (Self::AwaitingDecision, _) => Phase::AwaitingDecision,
            (_, ControlPhase::Paused) => Phase::Paused,
            (_, ControlPhase::Pausing) => Phase::Pausing,
            (Self::Starting, ControlPhase::Ready) => Phase::Starting,
            (Self::Running, ControlPhase::Ready) => Phase::Running,
        }
    }

    /// The caller holds the mode's lifecycle lock through validation and request.
    pub(crate) fn set_paused(
        self,
        control: &AutomationControl,
        paused: bool,
    ) -> Result<(), ErrorCode> {
        if control.is_cancelled() {
            return Err(ErrorCode::Stopping);
        }
        match self {
            Self::Finished => return Err(ErrorCode::Finishing),
            Self::AwaitingDecision => return Err(ErrorCode::DecisionRequired),
            Self::Starting | Self::Running => {}
        }
        let result = if paused {
            control.request_pause()
        } else {
            control.request_resume()
        };
        result.map_err(|error| match error {
            ControlError::Cancelled => ErrorCode::Stopping,
            ControlError::DeviceUnavailable => ErrorCode::DeviceUnavailable,
        })
    }
}

impl ActiveControl {
    fn update(&mut self, lifecycle: Lifecycle, control: ControlSnapshot) {
        self.phase = lifecycle.phase(control.phase);
        self.manual_pause = control.manual_pause;
        self.device = control.device;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ErrorCode {
    NoActiveRun,
    RunMismatch,
    DecisionRequired,
    DeviceUnavailable,
    Stopping,
    Finishing,
}

#[derive(Debug, Serialize)]
pub(crate) struct CommandError {
    code: ErrorCode,
    message: &'static str,
}

impl From<ErrorCode> for CommandError {
    fn from(code: ErrorCode) -> Self {
        let message = match code {
            ErrorCode::NoActiveRun => "当前没有正在执行的自动化任务",
            ErrorCode::RunMismatch => "当前任务已更换，请刷新运行状态",
            ErrorCode::DecisionRequired => "请先处理编队检查弹窗或「运行状态」中的固定助战提示",
            ErrorCode::DeviceUnavailable => "设备不可用，暂时无法继续",
            ErrorCode::Stopping => "任务正在停止",
            ErrorCode::Finishing => "任务正在收尾",
        };
        Self { code, message }
    }
}
