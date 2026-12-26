//! A fixed-target search can be retried or stopped, never skipped. This
//! report is independent of the user's per-run team-verification decision.
use super::*;
use crate::pinned_support::PinnedSupport;

const EVENT: &str = "pinned-support-pause-updated";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SearchIssue {
    Exhausted,
    Unreadable,
    Cooldown,
    Confirmation,
}

impl SearchIssue {
    fn message(self) -> String {
        match self {
            Self::Exhausted => format!("刷新 {SUPPORT_MAX_REFRESHES} 次后仍未找到可确认的固定助战"),
            Self::Unreadable => "无法确认助战列表画面或滚动位置，请检查游戏画面".into(),
            Self::Cooldown => "等待助战刷新按钮可用超时，请检查游戏画面".into(),
            Self::Confirmation => "无法确认助战刷新结果，请检查游戏中的刷新弹窗".into(),
        }
    }
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PinnedSupportPause {
    run_id: String,
    check_id: u64,
    project_id: String,
    master_name: String,
    servant_name: String,
    reason: String,
    refresh_count: u32,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PinnedSupportDecision {
    Retry,
    Stop,
}

pub(crate) struct PinnedSupportPauseControl {
    run_id: uuid::Uuid,
    check_id: u64,
    report: Option<PinnedSupportPause>,
    retry_requested: bool,
}

impl PinnedSupportPauseControl {
    pub(crate) fn new(run_id: uuid::Uuid) -> Self {
        Self {
            run_id,
            check_id: 0,
            report: None,
            retry_requested: false,
        }
    }
}

impl BattleRunHandle {
    pub(crate) fn pinned_support_pause(&self) -> Option<PinnedSupportPause> {
        self.pinned_pause.lock().unwrap().report.clone()
    }

    fn pause_for_support(
        &self,
        project_id: &str,
        target: &PinnedSupport,
        reason: SearchIssue,
        refresh_count: u32,
    ) -> Option<PinnedSupportPause> {
        let mut control = self.pinned_pause.lock().unwrap();
        if self.cancel.load(Ordering::Relaxed)
            || !self
                .transition_lifecycle(RunnerLifecycleEvent::VerificationBlocked)
                .accepted
        {
            return None;
        }
        control.check_id += 1;
        control.retry_requested = false;
        let report = PinnedSupportPause {
            run_id: control.run_id.to_string(),
            check_id: control.check_id,
            project_id: project_id.to_owned(),
            master_name: target.master_name.clone(),
            servant_name: target.servant_name.clone(),
            reason: reason.message(),
            refresh_count,
        };
        control.report = Some(report.clone());
        Some(report)
    }

    pub(crate) fn resolve_pinned_support_pause(
        &self,
        run_id: &str,
        check_id: u64,
        decision: PinnedSupportDecision,
    ) -> Result<(), String> {
        let mut control = self.pinned_pause.lock().unwrap();
        if self.cancel.load(Ordering::Relaxed)
            || *self.state.lock().unwrap() != RunnerState::Paused
            || control.retry_requested
            || !control
                .report
                .as_ref()
                .is_some_and(|r| r.run_id == run_id && r.check_id == check_id)
        {
            return Err("固定助战查找已更新或处理，请等待当前结果".into());
        }
        match decision {
            PinnedSupportDecision::Retry => control.retry_requested = true,
            PinnedSupportDecision::Stop => self.request_stop(),
        }
        Ok(())
    }

    fn finish_support_pause_if_ready(&self) -> bool {
        let mut control = self.pinned_pause.lock().unwrap();
        if !self.cancel.load(Ordering::Relaxed) {
            if !control.retry_requested {
                return false;
            }
            self.transition_lifecycle(RunnerLifecycleEvent::VerificationResolved);
        }
        control.report = None;
        control.retry_requested = false;
        true
    }
}

impl Runner {
    pub(super) fn wait_for_pinned_support(
        &mut self,
        target: &PinnedSupport,
        issue: SearchIssue,
        refresh_count: u32,
    ) {
        let Some(report) =
            self.run
                .pause_for_support(&self.config.project_id, target, issue, refresh_count)
        else {
            return;
        };
        self.emit_warn("SupportSelect", &format!("{}，已暂停", report.reason));
        let _ = self.app_handle.emit(EVENT, Some(report));
        while !self.run.finish_support_pause_if_ready() {
            self.checkpoint_run_statistics_if_due();
            thread::sleep(Duration::from_millis(100));
        }
        let _ = self
            .app_handle
            .emit(EVENT, Option::<PinnedSupportPause>::None);
        if !self.is_cancelled() {
            self.emit("SupportSelect", "重新查找固定助战");
        }
        // Return to the regular detector. The player may already be on the
        // team screen, where a saved row position must never be replayed.
    }
}

#[cfg(test)]
mod tests;
