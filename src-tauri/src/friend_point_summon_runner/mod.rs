//! Friend-point summon workflow, retries and device input.

mod home_reference;
mod inventory;
mod lifecycle;
mod observation;

pub(crate) use home_reference::HomeReference;
pub(crate) use inventory::SummonOptions;
pub(crate) use lifecycle::{lifecycle_transition, HomeReferenceSlot, LifecycleEvent, EVENT_NAME};
pub use lifecycle::{
    FriendPointSummonAutomationEvent, FriendPointSummonRunnerHandle, FriendPointSummonRunnerState,
};
use observation::{current_screen_name, ObservedScreen, CONTINUE_100_ELEMENT, SUMMON_100_ELEMENT};

use crate::automation_control::AutomationControl;
use crate::automation_error::{AutomationError, AutomationResult, AutomationResultExt};
use crate::screen::{Point, SidecarClient};
use crate::touch::TouchBackend;
use crate::Server;
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_millis(400);
const TAP_RETRY_INTERVAL: Duration = Duration::from_millis(1_200);
const SKIP_TAP_INTERVAL: Duration = Duration::from_millis(1_000);
const ANIMATION_TIMEOUT: Duration = Duration::from_secs(1_000);
const START_MAX_CHECKS: u8 = 10;
const REQUIRED_STABLE_MATCHES: u8 = 2;
const CONFIRMATION_MAX_CHECKS: u8 = 25;
const MAX_ACTION_TAPS: u8 = 3;
const RESULT_SETTLE_CHECKS: u8 = 20;

const CONFIRM_BUTTON: Point = Point::new(0.661, 0.786);
const SKIP_ANIMATION_BUTTON: Point = Point::new(0.685, 0.095);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfirmationOrigin {
    Initial,
    Repeat,
}

#[derive(Debug, PartialEq, Eq)]
enum ResultAction {
    Wait,
    SkipAnimation,
    Continue,
    Finish,
}

#[derive(Debug)]
struct ResultProgress {
    origin: ConfirmationOrigin,
    departure_matches: u8,
    result_matches: u8,
    shell_matches: u8,
}

impl ResultProgress {
    fn new(origin: ConfirmationOrigin) -> Self {
        Self {
            origin,
            departure_matches: 0,
            result_matches: 0,
            shell_matches: 0,
        }
    }

    fn observe(&mut self, screen: ObservedScreen) -> ResultAction {
        if screen == ObservedScreen::Confirmation {
            // A decision retry starts the same batch over, including its departure check.
            *self = Self::new(self.origin);
            return ResultAction::Wait;
        }
        if screen == ObservedScreen::ResultContinue100 {
            self.shell_matches = 0;
            self.result_matches = self.result_matches.saturating_add(1);
            // A repeat dialog closes onto the previous results while the game
            // loads. Two sightings of that button do not prove a new batch.
            let required = if self.origin == ConfirmationOrigin::Repeat
                && self.departure_matches < REQUIRED_STABLE_MATCHES
            {
                self.departure_matches = 0;
                // If polling missed the entire animation, allow the same long
                // settling window as a result without a continue button.
                RESULT_SETTLE_CHECKS
            } else {
                REQUIRED_STABLE_MATCHES
            };
            return if self.result_matches >= required {
                ResultAction::Continue
            } else {
                ResultAction::Wait
            };
        }

        self.result_matches = 0;
        self.departure_matches = self.departure_matches.saturating_add(1);
        if screen == ObservedScreen::SummonShell {
            self.shell_matches = self.shell_matches.saturating_add(1);
            if self.shell_matches >= RESULT_SETTLE_CHECKS {
                return ResultAction::Finish;
            }
            return ResultAction::Wait;
        }
        self.shell_matches = 0;
        ResultAction::SkipAnimation
    }
}

#[derive(Debug)]
enum WorkflowState {
    VerifyStart { checks: u8, stable_matches: u8 },
    AwaitConfirmation(ConfirmationState),
    AwaitResult(ResultState),
    Finished(String),
}

#[derive(Debug)]
struct ConfirmationState {
    origin: ConfirmationOrigin,
    checks: u8,
    stable_matches: u8,
    action_taps: u8,
    last_tap: Duration,
}

impl ConfirmationState {
    fn new(origin: ConfirmationOrigin, now: Duration) -> Self {
        Self {
            origin,
            checks: 0,
            stable_matches: 0,
            action_taps: 1,
            last_tap: now,
        }
    }
}

#[derive(Debug)]
struct ResultState {
    started_at: Duration,
    last_skip_tap: Option<Duration>,
    last_decision_tap: Duration,
    decision_taps: u8,
    progress: ResultProgress,
    batch_counted: bool,
}

impl ResultState {
    fn new(origin: ConfirmationOrigin, now: Duration) -> Self {
        Self {
            started_at: now,
            last_skip_tap: None,
            last_decision_tap: now,
            decision_taps: 1,
            progress: ResultProgress::new(origin),
            batch_counted: false,
        }
    }
}

pub struct FriendPointSummonRunner<'a> {
    options: SummonOptions,
    cleaned: Vec<inventory::Capacity>,
    next_capacity_check: Duration,
    sidecar: &'a mut SidecarClient,
    touch: &'a mut dyn TouchBackend,
    control: AutomationControl,
    // Any nested wait (including capacity OCR) can invalidate a pending dynamic input.
    pause_epoch: u64,
    screen_w: u32,
    screen_h: u32,
    completed_batches: u32,
    home_reference: HomeReferenceSlot,
    progress: &'a (dyn Fn(&str, &str, u32) + Sync),
}

impl<'a> FriendPointSummonRunner<'a> {
    pub(crate) fn new(
        touch: &'a mut dyn TouchBackend,
        sidecar: &'a mut SidecarClient,
        control: AutomationControl,
        screen_size: (u32, u32),
        home_reference: HomeReferenceSlot,
        options: SummonOptions,
        progress: &'a (dyn Fn(&str, &str, u32) + Sync),
    ) -> Self {
        Self {
            options,
            cleaned: Vec::new(),
            next_capacity_check: Duration::ZERO,
            sidecar,
            touch,
            control,
            pause_epoch: 0,
            screen_w: screen_size.0,
            screen_h: screen_size.1,
            completed_batches: 0,
            home_reference,
            progress,
        }
    }

    pub(crate) fn completed_batches(&self) -> u32 {
        self.completed_batches
    }

    fn emit(&self, screen: &str, message: &str) {
        (self.progress)(screen, message, self.completed_batches);
    }

    fn complete_batch(&mut self) {
        self.cleaned.clear();
        self.completed_batches = self.completed_batches.saturating_add(1);
        self.emit(
            "FriendPointSummonResult",
            &format!(
                "完成第 {} 批友情点召唤，本次共召唤 {} 次",
                self.completed_batches,
                self.completed_batches.saturating_mul(100)
            ),
        );
    }

    fn finish(&self, reason: &str) -> WorkflowState {
        WorkflowState::Finished(format!(
            "{reason}；本次完成 {} 批，共 {} 次召唤",
            self.completed_batches,
            self.completed_batches.saturating_mul(100),
        ))
    }

    fn now(&self) -> Duration {
        self.control.clock().elapsed()
    }

    fn wait(&mut self, duration: Duration) -> AutomationResult<()> {
        if self.control.wait_observed(duration, |_| None)? {
            self.pause_epoch += 1;
        }
        Ok(())
    }

    fn checkpoint(&mut self) -> AutomationResult<()> {
        self.wait(Duration::ZERO)
    }

    pub(crate) fn run(&mut self) -> AutomationResult<(&'static str, String)> {
        self.checkpoint()?;
        if self.options.cleanup_only {
            self.cleanup(None)?;
            return Ok(("Inventory", "单独清理结束，未进行召唤".into()));
        }

        self.emit("", "友情点抽取自动化已启动");
        let mut workflow = WorkflowState::VerifyStart {
            checks: 0,
            stable_matches: 0,
        };
        loop {
            workflow = match workflow {
                WorkflowState::VerifyStart {
                    checks,
                    stable_matches,
                } => self.handle_verify_start(checks, stable_matches)?,
                WorkflowState::AwaitConfirmation(state) => self.handle_await_confirmation(state)?,
                WorkflowState::AwaitResult(state) => self.handle_await_result(state)?,
                WorkflowState::Finished(message) => {
                    return Ok(("FriendPointSummonResult", message))
                }
            };
            if !matches!(workflow, WorkflowState::Finished(_)) {
                self.wait(POLL_INTERVAL)?;
            }
        }
    }

    fn handle_verify_start(
        &mut self,
        checks: u8,
        stable_matches: u8,
    ) -> AutomationResult<WorkflowState> {
        let observation = self
            .observe_start(true)
            .recoverable()?
            .map_err(|error| AutomationError::at("", error.context("友情点页面识别失败")))?;
        let checks = checks.saturating_add(1);
        let stable_matches = if observation == ObservedScreen::Main {
            stable_matches.saturating_add(1)
        } else {
            0
        };

        if stable_matches >= REQUIRED_STABLE_MATCHES {
            let Some(point) = self
                .summon_button_point(SUMMON_100_ELEMENT, None)
                .recoverable()?
                .ok()
                .flatten()
            else {
                if self.read_inventory().recoverable()?.is_ok_and(|v| v.free) {
                    return Ok(self.finish("当前为免费十连，请手动完成后再启动百连"));
                }
                if checks >= START_MAX_CHECKS {
                    return Err(AutomationError::at(
                        "FriendPointSummonMain",
                        "未识别到「召唤 ×100」，请确认已进入可百连的友情池",
                    ));
                }
                return Ok(WorkflowState::VerifyStart {
                    checks,
                    stable_matches,
                });
            };
            self.emit(
                "FriendPointSummonMain",
                "已记录本次目标主页，接下来通过确认框验证友情点召唤",
            );
            self.tap_at("FriendPointSummonMain", point, None)?;
            let state = ConfirmationState::new(ConfirmationOrigin::Initial, self.now());
            self.emit("FriendPointSummonMain", "点击“召唤 × 100”");
            return Ok(WorkflowState::AwaitConfirmation(state));
        }

        if checks >= START_MAX_CHECKS {
            return Err(AutomationError::at(
                current_screen_name(observation),
                "启动失败：无法稳定记录目标主页，请停留在国服友情点抽取主页后重试",
            ));
        }

        self.emit(
            current_screen_name(observation),
            &format!("正在记录目标主页特征… ({checks}/{START_MAX_CHECKS})"),
        );
        Ok(WorkflowState::VerifyStart {
            checks,
            stable_matches,
        })
    }

    fn handle_await_confirmation(
        &mut self,
        mut state: ConfirmationState,
    ) -> AutomationResult<WorkflowState> {
        let observation = match state.origin {
            ConfirmationOrigin::Initial => self.observe_start(false),
            ConfirmationOrigin::Repeat => self.observe(),
        }
        .recoverable()?
        .map_err(|error| AutomationError::at("", error.context("友情点确认框识别失败")))?;
        let observed_at = self.pause_epoch;
        if state.checks >= 1 && observation != ObservedScreen::Confirmation {
            if let Some(next) = self.handle_capacity()? {
                return Ok(next);
            }
        }
        state.checks = state.checks.saturating_add(1);
        state.stable_matches = if observation == ObservedScreen::Confirmation {
            state.stable_matches.saturating_add(1)
        } else {
            0
        };

        if state.stable_matches >= REQUIRED_STABLE_MATCHES {
            self.emit(
                "FriendPointSummonConfirmation",
                "已确认弹窗为友情点100次召唤",
            );
            self.tap_at("FriendPointSummonConfirmation", CONFIRM_BUTTON, None)?;
            let result = ResultState::new(state.origin, self.now());
            self.emit("FriendPointSummonConfirmation", "点击“决定”");
            return Ok(WorkflowState::AwaitResult(result));
        }

        let expected_visible = match state.origin {
            ConfirmationOrigin::Initial => observation == ObservedScreen::Main,
            ConfirmationOrigin::Repeat => observation == ObservedScreen::ResultContinue100,
        };
        if expected_visible
            && state.action_taps < MAX_ACTION_TAPS
            && self.now().saturating_sub(state.last_tap) >= TAP_RETRY_INTERVAL
        {
            let element = match state.origin {
                ConfirmationOrigin::Initial => SUMMON_100_ELEMENT,
                ConfirmationOrigin::Repeat => CONTINUE_100_ELEMENT,
            };
            if let Some(point) = self
                .summon_button_point(element, Some(observed_at))
                .recoverable()?
                .ok()
                .flatten()
            {
                if self.tap_at(current_screen_name(observation), point, Some(observed_at))? {
                    state.action_taps += 1;
                    state.last_tap = self.now();
                    self.emit(
                        current_screen_name(observation),
                        &format!(
                            "确认框尚未出现，重试点击 ({}/{MAX_ACTION_TAPS})",
                            state.action_taps
                        ),
                    );
                    return Ok(WorkflowState::AwaitConfirmation(state));
                }
            } else if state.checks >= CONFIRMATION_MAX_CHECKS && self.pause_epoch == observed_at {
                return Ok(self.finish("未再识别到百连按钮，已停止"));
            }
        }

        if state.checks >= CONFIRMATION_MAX_CHECKS {
            if state.origin == ConfirmationOrigin::Repeat {
                return Ok(self.finish("无法再次打开100次友情点召唤确认框，已安全停止"));
            }
            return Err(AutomationError::at(
                current_screen_name(observation),
                "等待友情点100次召唤确认框超时",
            ));
        }
        Ok(WorkflowState::AwaitConfirmation(state))
    }

    fn handle_await_result(&mut self, mut state: ResultState) -> AutomationResult<WorkflowState> {
        let observation = loop {
            if self.now().saturating_sub(state.started_at) >= ANIMATION_TIMEOUT {
                return Err(AutomationError::at(
                    "FriendPointSummonAnimation",
                    "等待友情点召唤结果页超时（1000秒）",
                ));
            }
            if let Some(screen) = self
                .observe_live_once()
                .recoverable()?
                .map_err(|error| AutomationError::at("", error.context("召唤结果页识别失败")))?
            {
                break screen;
            }
        };
        let observed_at = self.pause_epoch;
        if !matches!(
            observation,
            ObservedScreen::Confirmation | ObservedScreen::ResultContinue100
        ) && self.now().saturating_sub(state.started_at) >= Duration::from_millis(800)
        {
            if let Some(next) = self.handle_capacity()? {
                return Ok(next);
            }
        }
        let action = state.progress.observe(observation);
        if observation == ObservedScreen::Confirmation {
            if state.decision_taps >= MAX_ACTION_TAPS {
                return Err(AutomationError::at(
                    "FriendPointSummonConfirmation",
                    "多次点击“决定”后确认框仍未关闭",
                ));
            }
            if self.now().saturating_sub(state.last_decision_tap) >= TAP_RETRY_INTERVAL
                && self.tap_at(
                    "FriendPointSummonConfirmation",
                    CONFIRM_BUTTON,
                    Some(observed_at),
                )?
            {
                state.decision_taps += 1;
                state.last_decision_tap = self.now();
                self.emit(
                    "FriendPointSummonConfirmation",
                    &format!(
                        "确认框仍在，重试点击“决定” ({}/{MAX_ACTION_TAPS})",
                        state.decision_taps
                    ),
                );
            }
        }

        if matches!(action, ResultAction::Continue | ResultAction::Finish) {
            if !state.batch_counted {
                self.complete_batch();
                state.batch_counted = true;
            }
            if action == ResultAction::Finish {
                return Ok(self.finish("结果页已不再提供“继续进行100次召唤”，抽取完成"));
            }
            if self.options.reached(self.completed_batches) {
                return Ok(self.finish("已达到设定批次"));
            }
            let point = self
                .summon_button_point(CONTINUE_100_ELEMENT, Some(observed_at))
                .recoverable()?
                .map_err(|error| AutomationError::at("", error.context("继续召唤按钮识别失败")))?;
            if let Some(point) = point {
                if self.tap_at("FriendPointSummonResult", point, Some(observed_at))? {
                    let next = ConfirmationState::new(ConfirmationOrigin::Repeat, self.now());
                    self.emit("FriendPointSummonResult", "点击“继续进行100次召唤”");
                    return Ok(WorkflowState::AwaitConfirmation(next));
                }
            }
        }

        if action == ResultAction::SkipAnimation
            && state
                .last_skip_tap
                .is_none_or(|last| self.now().saturating_sub(last) >= SKIP_TAP_INTERVAL)
            && self.tap_at(
                "FriendPointSummonAnimation",
                SKIP_ANIMATION_BUTTON,
                Some(observed_at),
            )?
        {
            state.last_skip_tap = Some(self.now());
            self.emit("FriendPointSummonAnimation", "点击顶部跳过召唤动画…");
        }

        Ok(WorkflowState::AwaitResult(state))
    }

    // Dynamic decisions expire on any acknowledged pause since observation.
    // The final control check also authorizes the tap, without another wait.
    fn tap_at(
        &mut self,
        screen: &'static str,
        point: Point,
        observed_at: Option<u64>,
    ) -> AutomationResult<bool> {
        self.checkpoint()?;
        if observed_at.is_some_and(|epoch| epoch != self.pause_epoch) {
            return Ok(false);
        }
        let point = if screen == "FriendPointSummonConfirmation"
            && self.screen_w as f64 / self.screen_h as f64 > 1.8
        {
            self.centered((point.x - 0.5) * 1920., point.y * 1080.)
        } else {
            point
        };
        let (px, py) = point.to_physical(self.screen_w, self.screen_h);
        self.touch
            .tap(px, py)
            .map_err(|error| AutomationError::at(screen, format!("点击失败: {error}")))?;
        Ok(true)
    }
}

pub(crate) fn server_supported(server: Server) -> bool {
    matches!(server, Server::Cn)
}

#[cfg(test)]
mod tests;
