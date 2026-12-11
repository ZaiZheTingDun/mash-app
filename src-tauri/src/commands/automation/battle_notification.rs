use crate::runner::{
    BattleRunHandle, InterludeWorkflowConfig, RankUpQuestWorkflowConfig, RunnerState,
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

// One guard belongs to one worker, including its startup and early-return paths.
pub(super) struct BattleFinish<
    R: Fn(&RunnerState),
    N: Fn(String) -> tauri_plugin_notification::Result<()>,
> {
    pub(super) run: Arc<BattleRunHandle>,
    pub(super) stopped_after_round: bool,
    pub(super) record: R,
    pub(super) notify: N,
}

impl<R: Fn(&RunnerState), N: Fn(String) -> tauri_plugin_notification::Result<()>> Drop
    for BattleFinish<R, N>
{
    fn drop(&mut self) {
        let state = self.run.state.lock().unwrap().clone();
        let progress = self.run.progress.lock().unwrap().clone();
        let body = if self.run.cancel.load(Ordering::Relaxed) {
            None
        } else {
            match &state {
                RunnerState::Finished if self.stopped_after_round => {
                    let completed = progress.completed_runs;
                    let count = match progress.max_runs {
                        Some(max) => format!("{completed}/{max}"),
                        None => completed.to_string(),
                    };
                    Some(format!("已按要求停止，已完成 {count} 轮"))
                }
                RunnerState::Finished => Some("战斗已完成".into()),
                RunnerState::Error { message } => {
                    let reason = message.trim().lines().next().unwrap_or_default();
                    let mut chars = reason.chars();
                    let mut short: String = chars.by_ref().take(100).collect();
                    if chars.next().is_some() {
                        short.push('…');
                    }
                    Some(if short.is_empty() {
                        "战斗失败".into()
                    } else {
                        format!("战斗失败：{short}")
                    })
                }
                _ => None,
            }
        };
        (self.record)(&state);
        if let Some(body) = body {
            if let Err(error) = (self.notify)(body) {
                eprintln!("[battle-notification] {error}");
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::RoundSettlement;
    use std::cell::RefCell;

    fn run(state: RunnerState, max: Option<u32>) -> Arc<BattleRunHandle> {
        Arc::new(BattleRunHandle::new(uuid::Uuid::new_v4(), state, max))
    }

    #[test]
    fn task_names_belong_to_the_starting_project() {
        let first = task_name("冬木", None, None);
        let rank = task_name("迦勒底", Some(&RankUpQuestWorkflowConfig::all()), None);
        let interlude = task_name("苹果", None, Some(InterludeWorkflowConfig::All));
        assert_eq!(
            [first.as_str(), &rank, &interlude],
            ["冬木", "强化任务 · 迦勒底", "幕间物语 · 苹果"]
        );
    }

    #[test]
    fn deferred_stop_notifies_once_after_settlement_with_actual_progress() {
        let messages = RefCell::new(Vec::new());
        for max in [Some(20), None] {
            let previous = messages.borrow().len();
            let run = run(RunnerState::Running, max);
            let mut finish = BattleFinish {
                run: run.clone(),
                stopped_after_round: false,
                record: |_: &RunnerState| {},
                notify: |body| {
                    messages.borrow_mut().push(body);
                    Ok(())
                },
            };
            for count in 1..=2 {
                run.progress.lock().unwrap().completed_runs = count;
                assert_eq!(
                    RoundSettlement::resolve(count, max, true, false),
                    RoundSettlement::Repeat
                );
            }
            run.stop_after_current.store(true, Ordering::Relaxed);
            assert_eq!(messages.borrow().len(), previous);
            run.progress.lock().unwrap().completed_runs = 3;
            *run.state.lock().unwrap() = RunnerState::Finished;
            let settlement = RoundSettlement::resolve(
                3,
                max,
                true,
                run.stop_after_current.load(Ordering::Relaxed),
            );
            assert_eq!(settlement, RoundSettlement::StopAfterRound);
            finish.stopped_after_round = settlement == RoundSettlement::StopAfterRound;
            drop(finish);
            assert_eq!(messages.borrow().len(), previous + 1);
        }
        assert_eq!(
            *messages.borrow(),
            ["已按要求停止，已完成 3/20 轮", "已按要求停止，已完成 3 轮"]
        );
    }

    #[test]
    fn final_status_survives_delivery_errors_and_cancellation_is_silent() {
        let sent = RefCell::new(Vec::new());
        for (state, immediate_stop, expected) in [
            (RunnerState::Finished, false, Some("战斗已完成")),
            (
                RunnerState::Error {
                    message: "设备断开\n设备详情".into(),
                },
                false,
                Some("战斗失败：设备断开"),
            ),
            (
                RunnerState::Error {
                    message: String::new(),
                },
                false,
                Some("战斗失败"),
            ),
            (RunnerState::Finished, true, None),
            (RunnerState::Idle, true, None),
            (RunnerState::Paused, false, None),
        ] {
            let run = run(state.clone(), None);
            run.stop_after_current.store(true, Ordering::Relaxed);
            run.cancel.store(immediate_stop, Ordering::Relaxed);
            let recorded = RefCell::new(None);
            let before = sent.borrow().len();
            drop(BattleFinish {
                run,
                stopped_after_round: false,
                record: |result: &RunnerState| *recorded.borrow_mut() = Some(result.clone()),
                notify: |body| {
                    assert_eq!(recorded.borrow().as_ref(), Some(&state));
                    sent.borrow_mut().push(body);
                    Err(std::io::Error::other("notifications disabled").into())
                },
            });
            assert_eq!(recorded.into_inner(), Some(state));
            let sent = sent.borrow();
            assert_eq!(sent.len() - before, usize::from(expected.is_some()));
            assert_eq!(sent.get(before).map(String::as_str), expected);
        }
    }
}
