use crate::battle_statistics::BattleRunRecorder;
use crate::runner::{
    BattleRunHandle, BattleRunProgressEvent, BattleStopReason, InterludeWorkflowConfig,
    RankUpQuestWorkflowConfig, RunnerState,
};
use std::sync::{atomic::Ordering, Arc};
use tauri_plugin_notification::NotificationExt;

pub(super) fn task_name(
    project: &str,
    rank_up: Option<&RankUpQuestWorkflowConfig>,
    interlude: Option<InterludeWorkflowConfig>,
) -> String {
    if interlude.is_some() {
        format!("幕间物语 · {project}")
    } else if rank_up.is_some() {
        format!("强化任务 · {project}")
    } else {
        project.to_owned()
    }
}

fn finished_body(reason: Option<BattleStopReason>, progress: &BattleRunProgressEvent) -> String {
    let completed = progress.completed_runs;
    let count = match progress.max_runs {
        Some(max) => format!("{completed}/{max}"),
        None => completed.to_string(),
    };
    match reason {
        Some(BattleStopReason::AfterRound) => format!("已按要求停止，已完成 {count} 轮"),
        Some(BattleStopReason::ApUnavailable) => {
            format!("行动力不足，战斗已结束，已完成 {count} 轮")
        }
        Some(BattleStopReason::ServantInventoryFull) => {
            format!("从者数已超上限，战斗已自动停止，已完成 {count} 轮。请至少留出 1 个从者空位。")
        }
        // These conditions fire before the final results screen counts the current round.
        Some(BattleStopReason::BondLevel) => "羁绊等级提升，战斗已自动停止".into(),
        Some(BattleStopReason::CraftEssenceDrop) => "五星礼装掉落达到目标，战斗已自动停止".into(),
        Some(BattleStopReason::BondLimit(message)) => {
            format!("{message}，已完成 {count} 轮")
        }
        None if progress.max_runs.is_some_and(|max| completed < max) => {
            format!("战斗已结束，已完成 {count} 轮")
        }
        None => "战斗已完成".into(),
    }
}

fn failure_body(message: &str) -> String {
    let reason = message.trim().lines().next().unwrap_or_default();
    if reason.is_empty() {
        return "战斗失败".into();
    }
    let mut chars = reason.chars();
    let mut short: String = chars.by_ref().take(100).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    format!("战斗失败：{short}")
}

// One guard belongs to one worker, including its startup and early-return paths.
pub(super) struct BattleFinish<N: Fn(String) -> tauri_plugin_notification::Result<()>> {
    pub(super) run: Arc<BattleRunHandle>,
    pub(super) recorder: Option<BattleRunRecorder>,
    pub(super) notify: N,
}

impl<N: Fn(String) -> tauri_plugin_notification::Result<()>> Drop for BattleFinish<N> {
    fn drop(&mut self) {
        let state = self.run.state.lock().unwrap().clone();
        let cancelled = self.run.cancel.load(Ordering::Relaxed);
        if let Some(recorder) = &self.recorder {
            recorder.finish(&state);
        }
        if cancelled {
            return;
        }
        let body = match state {
            RunnerState::Finished => finished_body(
                self.run.stop_reason.get().cloned(),
                &self.run.progress.lock().unwrap(),
            ),
            RunnerState::Error { message } => failure_body(&message),
            _ => return,
        };
        if let Err(error) = (self.notify)(body) {
            eprintln!("[battle-notification] {error}");
        }
    }
}

pub(super) fn show(
    app: &tauri::AppHandle,
    task_name: &str,
    body: String,
) -> tauri_plugin_notification::Result<()> {
    app.notification()
        .builder()
        .title(task_name)
        .body(body)
        .show()
}

// The search owns the one-shot reminder. Sending it must never finish the
// run or interfere with the separate completion notification in BattleFinish.
pub(crate) fn notify_missing_pinned_support(
    app: &tauri::AppHandle,
    master: &str,
    servant: &str,
) -> String {
    missing_pinned_support(master, servant, |title, body| show(app, title, body))
}

fn missing_pinned_support(
    master: &str,
    servant: &str,
    notify: impl FnOnce(&str, String) -> tauri_plugin_notification::Result<()>,
) -> String {
    fn label(name: &str) -> &str {
        if name.trim().is_empty() {
            "未识别"
        } else {
            name.trim()
        }
    }

    let message = format!(
        "未找到固定助战（{} · {}），等待刷新列表后继续查找",
        label(master),
        label(servant)
    );
    if let Err(error) = notify("固定助战", message.clone()) {
        eprintln!("[battle-notification] {error}");
    }
    message
}

#[cfg(test)]
mod tests;
