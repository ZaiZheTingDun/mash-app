//! Friend-point summon workflow, retries and device input.

mod home_reference;
mod inventory;
mod lifecycle;
mod observation;

pub(crate) use home_reference::HomeReference;
pub(crate) use inventory::SummonOptions;
pub(crate) use lifecycle::{lifecycle_transition, LifecycleEvent, EVENT_NAME};
pub use lifecycle::{
    FriendPointSummonAutomationEvent, FriendPointSummonRunnerHandle, FriendPointSummonRunnerState,
};
use observation::{current_screen_name, ObservedScreen, CONTINUE_100_ELEMENT, SUMMON_100_ELEMENT};

use crate::adb::Adb;
use crate::automation_error::{AutomationResult, AutomationResultExt};
use crate::screen::{Point, SidecarClient};
use crate::touch::{self, TouchBackend};
use crate::Server;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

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
    VerifyStart {
        checks: u8,
        stable_matches: u8,
    },
    AwaitConfirmation {
        origin: ConfirmationOrigin,
        checks: u8,
        stable_matches: u8,
        action_taps: u8,
        shell_matches: u8,
        last_tap: Instant,
    },
    AwaitResult {
        started_at: Instant,
        last_skip_tap: Instant,
        last_decision_tap: Instant,
        decision_taps: u8,
        progress: ResultProgress,
        batch_counted: bool,
    },
}

pub struct FriendPointSummonRunner {
    adb: Adb,
    options: SummonOptions,
    cleaned: Vec<inventory::Capacity>,
    next_capacity_check: Instant,
    sidecar: Option<SidecarClient>,
    sidecar_cache: Option<Arc<Mutex<Option<SidecarClient>>>>,
    touch: Box<dyn TouchBackend>,
    app_handle: crate::ProfileApp,
    state: Arc<Mutex<FriendPointSummonRunnerState>>,
    cancel: Arc<AtomicBool>,
    screen_w: u32,
    screen_h: u32,
    completed_batches: u32,
    home_reference: Arc<Mutex<Option<HomeReference>>>,
}

impl FriendPointSummonRunner {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        adb: Adb,
        sidecar: SidecarClient,
        app_handle: crate::ProfileApp,
        state: Arc<Mutex<FriendPointSummonRunnerState>>,
        cancel: Arc<AtomicBool>,
        screen_size: (u32, u32),
        sidecar_cache: Option<Arc<Mutex<Option<SidecarClient>>>>,
        home_reference: Arc<Mutex<Option<HomeReference>>>,
        options: SummonOptions,
    ) -> Self {
        let touch = touch::build(&adb, &sidecar, &app_handle, screen_size);
        Self {
            adb,
            options,
            cleaned: Vec::new(),
            next_capacity_check: Instant::now(),
            sidecar: Some(sidecar),
            sidecar_cache,
            touch,
            app_handle,
            state,
            cancel,
            screen_w: screen_size.0,
            screen_h: screen_size.1,
            completed_batches: 0,
            home_reference,
        }
    }

    pub fn run(mut self) {
        if let Err(message) = self.run_loop() {
            if self.cancel.load(Ordering::Relaxed) {
                self.transition(LifecycleEvent::StopRequested);
                self.emit("", "任务已停止");
            } else {
                self.fail("CV", message.to_string());
            }
        }
    }

    fn run_loop(&mut self) -> AutomationResult<()> {
        self.transition(LifecycleEvent::WorkerStarted);
        if self.options.cleanup_only {
            self.cleanup(None)?;
            self.transition(LifecycleEvent::Finished);
            self.emit("Inventory", "单独清理结束，未进行召唤");
            return Ok(());
        }
        self.emit("", "友情点抽取自动化已启动");

        let mut workflow = WorkflowState::VerifyStart {
            checks: 0,
            stable_matches: 0,
        };

        loop {
            if self.cancel.load(Ordering::Relaxed) {
                self.transition(LifecycleEvent::StopRequested);
                self.emit("", "友情点抽取自动化已停止");
                return Ok(());
            }

            workflow = match workflow {
                WorkflowState::VerifyStart {
                    checks,
                    stable_matches,
                } => match self.handle_verify_start(checks, stable_matches)? {
                    Some(next) => next,
                    None => return Ok(()),
                },
                WorkflowState::AwaitConfirmation {
                    origin,
                    checks,
                    stable_matches,
                    action_taps,
                    shell_matches,
                    last_tap,
                } => match self.handle_await_confirmation(
                    origin,
                    checks,
                    stable_matches,
                    action_taps,
                    shell_matches,
                    last_tap,
                )? {
                    Some(next) => next,
                    None => return Ok(()),
                },
                WorkflowState::AwaitResult {
                    started_at,
                    last_skip_tap,
                    last_decision_tap,
                    decision_taps,
                    progress,
                    batch_counted,
                } => match self.handle_await_result(
                    started_at,
                    last_skip_tap,
                    last_decision_tap,
                    decision_taps,
                    progress,
                    batch_counted,
                )? {
                    Some(next) => next,
                    None => return Ok(()),
                },
            };

            thread::sleep(POLL_INTERVAL);
        }
    }

    fn handle_verify_start(
        &mut self,
        checks: u8,
        stable_matches: u8,
    ) -> AutomationResult<Option<WorkflowState>> {
        let observation = match self.observe_start(true).recoverable()? {
            Ok(observation) => observation,
            Err(error) => {
                self.fail("", format!("友情点页面识别失败: {error}"));
                return Ok(None);
            }
        };
        let next_checks = checks.saturating_add(1);
        let next_stable = if observation == ObservedScreen::Main {
            stable_matches.saturating_add(1)
        } else {
            0
        };

        if next_stable >= REQUIRED_STABLE_MATCHES {
            let Some(point) = self
                .summon_button_point(SUMMON_100_ELEMENT)
                .recoverable()?
                .ok()
                .flatten()
            else {
                if self
                    .sidecar()
                    .read_friend_inventory()
                    .recoverable()?
                    .is_ok_and(|v| v.free)
                {
                    self.finish("当前为免费十连，请手动完成后再启动百连");
                    return Ok(None);
                }
                if next_checks >= START_MAX_CHECKS {
                    self.fail(
                        "FriendPointSummonMain",
                        "未识别到「召唤 ×100」，请确认已进入可百连的友情池".into(),
                    );
                    return Ok(None);
                }
                return Ok(Some(WorkflowState::VerifyStart {
                    checks: next_checks,
                    stable_matches: next_stable,
                }));
            };
            self.emit(
                "FriendPointSummonMain",
                "已记录本次目标主页，接下来通过确认框验证友情点召唤",
            );
            if !self.tap_at("FriendPointSummonMain", point) {
                return Ok(None);
            }
            self.emit("FriendPointSummonMain", "点击“召唤 × 100”");
            return Ok(Some(WorkflowState::AwaitConfirmation {
                origin: ConfirmationOrigin::Initial,
                checks: 0,
                stable_matches: 0,
                action_taps: 1,
                shell_matches: 0,
                last_tap: Instant::now(),
            }));
        }

        if next_checks >= START_MAX_CHECKS {
            self.fail(
                current_screen_name(observation),
                "启动失败：无法稳定记录目标主页，请停留在国服友情点抽取主页后重试".into(),
            );
            return Ok(None);
        }

        self.emit(
            current_screen_name(observation),
            &format!("正在记录目标主页特征… ({next_checks}/{START_MAX_CHECKS})"),
        );
        Ok(Some(WorkflowState::VerifyStart {
            checks: next_checks,
            stable_matches: next_stable,
        }))
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_await_confirmation(
        &mut self,
        origin: ConfirmationOrigin,
        checks: u8,
        stable_matches: u8,
        action_taps: u8,
        shell_matches: u8,
        last_tap: Instant,
    ) -> AutomationResult<Option<WorkflowState>> {
        let observed = match origin {
            ConfirmationOrigin::Initial => self.observe_start(false).recoverable()?,
            ConfirmationOrigin::Repeat => self.observe().recoverable()?,
        };
        let observation = match observed {
            Ok(observation) => observation,
            Err(error) => {
                self.fail("", format!("友情点确认框识别失败: {error}"));
                return Ok(None);
            }
        };
        if checks >= 1 && observation != ObservedScreen::Confirmation {
            if let Some(next) = self.handle_capacity()? {
                return Ok(Some(next));
            }
        }
        let next_checks = checks.saturating_add(1);
        let next_stable = if observation == ObservedScreen::Confirmation {
            stable_matches.saturating_add(1)
        } else {
            0
        };
        let next_shell_matches = if observation == ObservedScreen::SummonShell {
            shell_matches.saturating_add(1)
        } else {
            0
        };

        if next_stable >= REQUIRED_STABLE_MATCHES {
            self.emit(
                "FriendPointSummonConfirmation",
                "已确认弹窗为友情点100次召唤",
            );
            if !self.tap_at("FriendPointSummonConfirmation", CONFIRM_BUTTON) {
                return Ok(None);
            }
            self.emit("FriendPointSummonConfirmation", "点击“决定”");
            let now = Instant::now();
            return Ok(Some(WorkflowState::AwaitResult {
                started_at: now,
                last_skip_tap: now.checked_sub(SKIP_TAP_INTERVAL).unwrap_or(now),
                last_decision_tap: now,
                decision_taps: 1,
                progress: ResultProgress::new(origin),
                batch_counted: false,
            }));
        }

        let expected_visible = match origin {
            ConfirmationOrigin::Initial => observation == ObservedScreen::Main,
            ConfirmationOrigin::Repeat => observation == ObservedScreen::ResultContinue100,
        };
        if expected_visible
            && action_taps < MAX_ACTION_TAPS
            && last_tap.elapsed() >= TAP_RETRY_INTERVAL
        {
            let element = match origin {
                ConfirmationOrigin::Initial => SUMMON_100_ELEMENT,
                ConfirmationOrigin::Repeat => CONTINUE_100_ELEMENT,
            };
            let Some(point) = self
                .summon_button_point(element)
                .recoverable()?
                .ok()
                .flatten()
            else {
                if next_checks >= CONFIRMATION_MAX_CHECKS {
                    self.finish("未再识别到百连按钮，已停止");
                    return Ok(None);
                }
                return Ok(Some(WorkflowState::AwaitConfirmation {
                    origin,
                    checks: next_checks,
                    stable_matches: next_stable,
                    action_taps,
                    shell_matches: next_shell_matches,
                    last_tap,
                }));
            };
            if !self.tap_at(current_screen_name(observation), point) {
                return Ok(None);
            }
            self.emit(
                current_screen_name(observation),
                &format!(
                    "确认框尚未出现，重试点击 ({}/{MAX_ACTION_TAPS})",
                    action_taps + 1
                ),
            );
            return Ok(Some(WorkflowState::AwaitConfirmation {
                origin,
                checks: next_checks,
                stable_matches: next_stable,
                action_taps: action_taps + 1,
                shell_matches: next_shell_matches,
                last_tap: Instant::now(),
            }));
        }

        if next_checks >= CONFIRMATION_MAX_CHECKS {
            if origin == ConfirmationOrigin::Repeat {
                self.finish("无法再次打开100次友情点召唤确认框，已安全停止");
                return Ok(None);
            }
            self.fail(
                current_screen_name(observation),
                "等待友情点100次召唤确认框超时".into(),
            );
            return Ok(None);
        }

        Ok(Some(WorkflowState::AwaitConfirmation {
            origin,
            checks: next_checks,
            stable_matches: next_stable,
            action_taps,
            shell_matches: next_shell_matches,
            last_tap,
        }))
    }

    fn handle_await_result(
        &mut self,
        started_at: Instant,
        last_skip_tap: Instant,
        last_decision_tap: Instant,
        decision_taps: u8,
        mut progress: ResultProgress,
        batch_counted: bool,
    ) -> AutomationResult<Option<WorkflowState>> {
        if started_at.elapsed() >= ANIMATION_TIMEOUT {
            self.fail(
                "FriendPointSummonAnimation",
                "等待友情点召唤结果页超时（1000秒）".into(),
            );
            return Ok(None);
        }

        let observation = match self.observe().recoverable()? {
            Ok(observation) => observation,
            Err(error) => {
                self.fail("", format!("召唤结果页识别失败: {error}"));
                return Ok(None);
            }
        };
        if !matches!(
            observation,
            ObservedScreen::Confirmation | ObservedScreen::ResultContinue100
        ) && started_at.elapsed() >= Duration::from_millis(800)
        {
            if let Some(next) = self.handle_capacity()? {
                return Ok(Some(next));
            }
        }
        let action = progress.observe(observation);

        if observation == ObservedScreen::Confirmation {
            if decision_taps < MAX_ACTION_TAPS && last_decision_tap.elapsed() >= TAP_RETRY_INTERVAL
            {
                if !self.tap_at("FriendPointSummonConfirmation", CONFIRM_BUTTON) {
                    return Ok(None);
                }
                self.emit(
                    "FriendPointSummonConfirmation",
                    &format!(
                        "确认框仍在，重试点击“决定” ({}/{MAX_ACTION_TAPS})",
                        decision_taps + 1
                    ),
                );
                return Ok(Some(WorkflowState::AwaitResult {
                    started_at,
                    last_skip_tap,
                    last_decision_tap: Instant::now(),
                    decision_taps: decision_taps + 1,
                    progress,
                    batch_counted,
                }));
            }
            if decision_taps >= MAX_ACTION_TAPS {
                self.fail(
                    "FriendPointSummonConfirmation",
                    "多次点击“决定”后确认框仍未关闭".into(),
                );
                return Ok(None);
            }
        }

        if action == ResultAction::Continue {
            let batch_counted = if batch_counted {
                true
            } else {
                self.complete_batch();
                true
            };
            if self.options.reached(self.completed_batches) {
                self.finish("已达到设定批次");
                return Ok(None);
            }
            let point = match self
                .summon_button_point(CONTINUE_100_ELEMENT)
                .recoverable()?
            {
                Ok(Some(point)) => point,
                Ok(None) => {
                    return Ok(Some(WorkflowState::AwaitResult {
                        started_at,
                        last_skip_tap,
                        last_decision_tap,
                        decision_taps,
                        progress,
                        batch_counted,
                    }));
                }
                Err(error) => {
                    self.fail("", format!("继续召唤按钮识别失败: {error}"));
                    return Ok(None);
                }
            };
            if !self.tap_at("FriendPointSummonResult", point) {
                return Ok(None);
            }
            self.emit("FriendPointSummonResult", "点击“继续进行100次召唤”");
            return Ok(Some(WorkflowState::AwaitConfirmation {
                origin: ConfirmationOrigin::Repeat,
                checks: 0,
                stable_matches: 0,
                action_taps: 1,
                shell_matches: 0,
                last_tap: Instant::now(),
            }));
        }

        if action == ResultAction::Finish {
            if !batch_counted {
                self.complete_batch();
            }
            self.finish("结果页已不再提供“继续进行100次召唤”，抽取完成");
            return Ok(None);
        }

        if action == ResultAction::SkipAnimation && last_skip_tap.elapsed() >= SKIP_TAP_INTERVAL {
            if !self.tap_at("FriendPointSummonAnimation", SKIP_ANIMATION_BUTTON) {
                return Ok(None);
            }
            self.emit("FriendPointSummonAnimation", "点击顶部跳过召唤动画…");
            return Ok(Some(WorkflowState::AwaitResult {
                started_at,
                last_skip_tap: Instant::now(),
                last_decision_tap,
                decision_taps,
                progress,
                batch_counted,
            }));
        }

        Ok(Some(WorkflowState::AwaitResult {
            started_at,
            last_skip_tap,
            last_decision_tap,
            decision_taps,
            progress,
            batch_counted,
        }))
    }

    fn tap_at(&mut self, screen: &str, point: Point) -> bool {
        let point = if screen == "FriendPointSummonConfirmation"
            && self.screen_w as f64 / self.screen_h as f64 > 1.8
        {
            self.centered((point.x - 0.5) * 1920., point.y * 1080.)
        } else {
            point
        };
        if self.cancel.load(Ordering::Relaxed) {
            self.transition(LifecycleEvent::StopRequested);
            self.emit("", "任务已停止");
            return false;
        }
        let (px, py) = point.to_physical(self.screen_w, self.screen_h);
        match self.touch.tap(px, py) {
            Ok(()) => true,
            Err(error) => {
                self.fail(screen, format!("点击失败: {error}"));
                false
            }
        }
    }
}

impl Drop for FriendPointSummonRunner {
    fn drop(&mut self) {
        if let Some(sidecar) = self.sidecar.take() {
            sidecar.return_to_cache(self.sidecar_cache.as_deref());
        }
    }
}

pub(crate) fn server_supported(server: Server) -> bool {
    matches!(server, Server::Cn)
}

#[cfg(test)]
mod tests;
