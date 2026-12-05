use super::*;

const SCREEN: &str = "BattleResultFriendRequest";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    Ready,
    AwaitingResult,
    ClosingLimitDialog,
    Skipping,
}

#[derive(Debug, Default)]
pub(crate) struct FriendRequestProgress {
    phase: Phase,
    phase_started_at: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
enum Observation {
    Page { request_available: bool },
    LimitDialog { close: Option<Point> },
    Uncertain,
}

#[derive(Debug, PartialEq)]
enum NextAction {
    Request,
    Close(f64, f64),
    Skip,
    Wait,
    TimedOut,
}

impl FriendRequestProgress {
    pub(crate) fn observe_screen(&mut self, screen: Screen) {
        // A transition animation must not permit another request to the same player.
        if !matches!(screen, Screen::BattleResultFriendRequest | Screen::Unknown) {
            *self = Self::default();
        }
    }

    fn enter(&mut self, phase: Phase, now: Instant) {
        self.phase = phase;
        self.phase_started_at = Some(now);
    }

    fn next_action(&mut self, observation: Observation, now: Instant) -> NextAction {
        self.phase_started_at.get_or_insert(now);
        let action = match observation {
            Observation::Uncertain => NextAction::Wait,
            Observation::LimitDialog { close } => {
                if self.phase != Phase::ClosingLimitDialog {
                    self.enter(Phase::ClosingLimitDialog, now);
                }
                close.map_or(NextAction::Wait, |point| {
                    NextAction::Close(point.x, point.y)
                })
            }
            Observation::Page { request_available } => match self.phase {
                Phase::Ready if request_available => {
                    self.enter(Phase::AwaitingResult, now);
                    NextAction::Request
                }
                Phase::Ready | Phase::ClosingLimitDialog => {
                    self.enter(Phase::Skipping, now);
                    NextAction::Skip
                }
                Phase::AwaitingResult => NextAction::Wait,
                Phase::Skipping => NextAction::Skip,
            },
        };
        if now.duration_since(self.phase_started_at.unwrap()) >= BATTLE_RESULT_TAP_TIMEOUT {
            NextAction::TimedOut
        } else {
            action
        }
    }
}

impl Runner {
    pub(crate) fn handle_battle_result_friend_request(&mut self) -> AutomationResult<()> {
        if self.is_cancelled() {
            return Ok(());
        }
        let observation = match self.observe_friend_request().recoverable()? {
            Ok(observation) => observation,
            Err(error) => {
                self.emit_debug(
                    SCREEN,
                    &format!("好友申请状态识别暂不可用，等待重试: {error}"),
                );
                Observation::Uncertain
            }
        };
        if self.is_cancelled() {
            return Ok(());
        }
        let previous_phase = self.friend_request.phase;
        let action = self.friend_request.next_action(observation, Instant::now());
        let point = match action {
            NextAction::Request => {
                self.emit(SCREEN, "自动申请好友");
                Some(BATTLE_RESULT_FRIEND_REQUEST)
            }
            NextAction::Close(x, y) => {
                if previous_phase != Phase::ClosingLimitDialog {
                    self.emit_warn(SCREEN, "好友数已达上限，关闭提示并跳过本次申请");
                }
                Some(Point::new(x, y))
            }
            NextAction::Skip => {
                if previous_phase != Phase::Skipping {
                    self.emit(SCREEN, "跳过好友申请");
                }
                Some(BATTLE_RESULT_FRIEND_SKIP)
            }
            NextAction::Wait => None,
            NextAction::TimedOut => {
                self.fail_action(
                    SCREEN,
                    "等待好友申请页面切换",
                    format!(
                        "等待超过 {} 秒；请在游戏内关闭提示并点击「结束」，然后重新启动自动化",
                        BATTLE_RESULT_TAP_TIMEOUT.as_secs(),
                    ),
                );
                return Ok(());
            }
        };
        if let Some(point) = point {
            if self.tap_at(SCREEN, point) {
                thread::sleep(ACTION_DELAY);
            }
        } else {
            thread::sleep(BATTLE_RESULT_TAP_INTERVAL);
        }
        Ok(())
    }

    fn observe_friend_request(&mut self) -> AutomationResult<Observation> {
        // All probes use one frame, so a disappearing dialog cannot mix with its base page.
        let frame = tempfile::tempdir().context("创建好友申请识别截图目录")?;
        let path = frame.path().join("friend-request.png");
        std::fs::write(&path, self.sidecar().get_frame_png(0.0)?)
            .context("写入好友申请识别截图")?;
        if self.sidecar().detect(Some(&path))? != Screen::BattleResultFriendRequest {
            return Ok(Observation::Uncertain);
        }
        if self.server == Server::Cn {
            let limit =
                self.sidecar()
                    .find_element_by_name(Some(&path), SCREEN, "friend_limit_reached")?;
            if limit.found || self.friend_request.phase == Phase::ClosingLimitDialog {
                let close = self.sidecar().find_element_by_name(
                    Some(&path),
                    SCREEN,
                    "friend_limit_close",
                )?;
                if limit.found || close.found {
                    return Ok(Observation::LimitDialog {
                        close: close.found.then(|| Point::new(close.x, close.y)),
                    });
                }
            }
        }
        let request_available = self.friend_request.phase == Phase::Ready
            && self.config.auto_friend_request
            && self
                .sidecar()
                .find_element(
                    Some(&path),
                    BATTLE_RESULT_FRIEND_REQUEST_TEMPLATE,
                    BATTLE_RESULT_FRIEND_REQUEST_REGION,
                    0.85,
                )?
                .is_some();
        Ok(Observation::Page { request_available })
    }
}

#[cfg(test)]
mod tests;
