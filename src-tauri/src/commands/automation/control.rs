//! Unified control for the invoking profile. Only the addressed mode is locked.
//! Legacy status/events remain responsible for progress, reports and outcomes.

use super::{LotteryDrawHandle, LotteryDrawStatus};
use crate::automation_protocol::{
    ActiveControl, CommandError, ControlSnapshotDto, ErrorCode, Lifecycle, RegisteredControl,
};
use crate::craft_essence_enhancement_runner::{
    CraftEssenceEnhancementRunnerHandle, CraftEssenceEnhancementRunnerState,
};
use crate::device_operation::AutomationKind;
use crate::enhancement_runner::{EnhancementRunnerHandle, EnhancementRunnerState};
use crate::friend_point_summon_runner::{
    FriendPointSummonRunnerHandle, FriendPointSummonRunnerState,
};
use crate::profiles::runtime::ProfileRuntime;
use crate::runner::RunnerHandle;
use crate::ProfileApp;
use std::sync::Mutex;
use tokio::sync::mpsc;

#[cfg(test)]
mod tests;

#[tauri::command]
pub(crate) fn get_automation_control(app: ProfileApp) -> ControlSnapshotDto {
    app.runtime().automation_snapshot()
}

#[tauri::command]
pub(crate) fn set_automation_run_paused(
    app: ProfileApp,
    kind: AutomationKind,
    run_id: String,
    paused: bool,
) -> Result<ControlSnapshotDto, CommandError> {
    app.runtime()
        .set_run_paused(kind, &run_id, paused)
        .map_err(Into::into)
}

impl ProfileRuntime {
    pub(crate) fn automation_snapshot(&self) -> ControlSnapshotDto {
        loop {
            let last = self.controls.snapshot();
            let Some(target) = &last.active else {
                return last;
            };
            // A run can exit or be replaced while we acquire its mode lock.
            // Reads follow the new generation. Writes below never retarget.
            if let Ok(snapshot) = self.sample_run(target, None) {
                return snapshot;
            }
        }
    }

    fn set_run_paused(
        &self,
        kind: AutomationKind,
        run_id: &str,
        paused: bool,
    ) -> Result<ControlSnapshotDto, ErrorCode> {
        let target = self
            .controls
            .snapshot()
            .active
            .ok_or(ErrorCode::NoActiveRun)?;
        if target.kind != kind || target.run_id != run_id {
            return Err(ErrorCode::RunMismatch);
        }
        self.sample_run(&target, Some(paused))
    }

    fn sample_run(
        &self,
        target: &ActiveControl,
        paused: Option<bool>,
    ) -> Result<ControlSnapshotDto, ErrorCode> {
        let retired = || {
            if self.controls.snapshot().active.is_some() {
                ErrorCode::RunMismatch
            } else {
                ErrorCode::NoActiveRun
            }
        };
        let sample = |binding: Option<&RegisteredControl>, starting: bool| {
            let binding = binding.ok_or_else(retired)?;
            // These modes remove the binding under the handle lock before
            // publishing a terminal result. Cancellation is part of the sample.
            let stage = if starting {
                Lifecycle::Starting
            } else {
                Lifecycle::Running
            };
            self.controls
                .sample(target, binding.id(), stage, binding, paused)
        };
        match target.kind {
            AutomationKind::Battle => {
                let handle = self.value::<Mutex<RunnerHandle>>().lock().unwrap();
                let run = handle.current.as_ref().ok_or_else(retired)?;
                let state = run.state.lock().unwrap();
                self.controls.sample(
                    target,
                    run.run_id,
                    state.control_lifecycle(),
                    &run.control,
                    paused,
                )
            }
            AutomationKind::LotteryDraw => {
                let handle = self.value::<Mutex<LotteryDrawHandle>>().lock().unwrap();
                sample(
                    handle.control.as_ref(),
                    handle.status == LotteryDrawStatus::Starting,
                )
            }
            AutomationKind::ServantEnhancement => {
                let handle = self
                    .value::<Mutex<EnhancementRunnerHandle>>()
                    .lock()
                    .unwrap();
                sample(
                    handle.control.as_ref(),
                    handle.status() == EnhancementRunnerState::Starting,
                )
            }
            AutomationKind::CraftEssenceEnhancement => {
                let handle = self
                    .value::<Mutex<CraftEssenceEnhancementRunnerHandle>>()
                    .lock()
                    .unwrap();
                sample(
                    handle.control.as_ref(),
                    handle.status() == CraftEssenceEnhancementRunnerState::Starting,
                )
            }
            AutomationKind::FriendPointSummon => {
                let handle = self
                    .value::<Mutex<FriendPointSummonRunnerHandle>>()
                    .lock()
                    .unwrap();
                sample(
                    handle.control.as_ref(),
                    handle.status() == FriendPointSummonRunnerState::Starting,
                )
            }
        }
    }
}

/// A query may have already generated a version that has not been sent yet.
/// Drain the wakeup before sampling so a concurrent change queues another pass.
pub(crate) async fn forward_changes<T>(
    mut receiver: mpsc::Receiver<()>,
    resolve: impl Fn() -> Option<T>,
    sample: impl Fn(&T) -> ControlSnapshotDto,
    emit: impl Fn(&T, ControlSnapshotDto),
) {
    let mut last_sent = 0;
    while receiver.recv().await.is_some() {
        let Some(profile) = resolve() else { break };
        let latest = sample(&profile);
        if latest.revision > last_sent {
            last_sent = latest.revision;
            emit(&profile, latest);
        }
    }
}
