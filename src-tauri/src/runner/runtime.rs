//! Shared runner runtime helpers.
//!
//! These methods provide sidecar access, status emission, cancellation checks,
//! and touch/wait primitives used by the domain modules. Keeping them together
//! makes the domain modules depend on one small runtime surface instead of each
//! owning its own ADB or sidecar plumbing.

use super::*;

impl BattleRunHandle {
    pub(crate) fn request_stop(&self) {
        // Serialize with worker_started. MCP already holds this lock while taking its snapshot.
        let _state = self.state.lock().unwrap();
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub(crate) fn set_paused(&self, paused: bool) -> Result<(), String> {
        let state = self.state.lock().unwrap();
        if !self.pause.load(Ordering::Relaxed) {
            // Formation checks and pinned supports also show as Paused. They
            // have their own way to continue.
            if *state == RunnerState::Paused {
                return Err("请先处理编队检查弹窗或「运行状态」中的固定助战提示".into());
            }
            if paused
                && (self.cancel.load(Ordering::Relaxed)
                    || !matches!(*state, RunnerState::Starting | RunnerState::Running))
            {
                return Err("当前没有可以暂停的任务".into());
            }
        }
        self.pause.store(paused, Ordering::Relaxed);
        Ok(())
    }

    pub(crate) fn worker_started(&self) -> bool {
        let started = self.transition_lifecycle(RunnerLifecycleEvent::WorkerStarted);
        started.accepted && started.next == RunnerState::Running
    }

    pub(crate) fn transition_lifecycle(
        &self,
        event: RunnerLifecycleEvent,
    ) -> RunnerLifecycleTransition {
        let mut state = self.state.lock().unwrap();
        let event = match event {
            RunnerLifecycleEvent::WorkerStarted
                if *state == RunnerState::Starting && self.cancel.load(Ordering::Relaxed) =>
            {
                RunnerLifecycleEvent::StopRequested
            }
            other => other,
        };
        let transition = runner_lifecycle_transition(state.clone(), event);
        if transition.accepted {
            // A check that wins the race with a manual request owns the pause.
            // Clear the request under the same lock used by set_paused.
            if transition.event == RunnerLifecycleEvent::VerificationBlocked {
                self.pause.store(false, Ordering::Relaxed);
            }
            *state = transition.next.clone();
        }
        transition
    }

    pub(crate) fn finish_with_reason(&self, reason: BattleStopReason) {
        if self
            .transition_lifecycle(RunnerLifecycleEvent::Finished)
            .accepted
        {
            let _ = self.stop_reason.set(reason);
        }
    }

    pub(crate) fn finish_after_settlement(&self, stop_requested: bool) {
        if stop_requested {
            self.finish_with_reason(BattleStopReason::AfterRound);
        } else {
            self.transition_lifecycle(RunnerLifecycleEvent::Finished);
        }
    }
}

impl Runner {
    pub(crate) fn transition_lifecycle(
        &self,
        event: RunnerLifecycleEvent,
    ) -> RunnerLifecycleTransition {
        self.run.transition_lifecycle(event)
    }

    pub(crate) fn emit(&self, screen: &str, message: &str) {
        self.emit_with_level(screen, message, LogLevel::Info);
    }

    pub(crate) fn emit_warn(&self, screen: &str, message: &str) {
        self.emit_with_level(screen, message, LogLevel::Warn);
    }

    /// Like [`emit`] but at `LogLevel::Debug`. Use for technical
    /// diagnostics that the user doesn't normally want to see — they
    /// stay hidden behind the operation-log "显示调试" toggle in the
    /// status bar. Keep these messages compact (a single line) since
    /// the panel doesn't wrap long entries gracefully.
    pub(crate) fn emit_debug(&self, screen: &str, message: &str) {
        self.emit_with_level(screen, message, LogLevel::Debug);
    }

    /// Local-only diagnostics for details that are useful during
    /// development but too noisy for packaged builds.
    pub(crate) fn emit_local_debug(&self, screen: &str, message: &str) {
        #[cfg(debug_assertions)]
        self.emit_with_level(screen, message, LogLevel::LocalDebug);

        #[cfg(not(debug_assertions))]
        let _ = (screen, message);
    }

    pub(crate) fn emit_with_level(&self, screen: &str, message: &str, level: LogLevel) {
        self.emit_with_level_and_meta(screen, message, level, None, None);
    }

    pub(crate) fn emit_attack(&self, message: &str, attack: AttackLogMeta) {
        self.emit_with_level_and_meta("Attack", message, LogLevel::Info, Some(attack), None);
    }

    pub(crate) fn emit_action(&self, message: &str, action: ActionLogMeta) {
        self.emit_with_level_and_meta("Battle", message, LogLevel::Info, None, Some(action));
    }

    pub(crate) fn emit_with_level_and_meta(
        &self,
        screen: &str,
        message: &str,
        level: LogLevel,
        attack: Option<AttackLogMeta>,
        action: Option<ActionLogMeta>,
    ) {
        let (state_str, status) = {
            let s = self.run.state.lock().unwrap();
            (format!("{:?}", *s), s.status())
        };
        crate::recognition_diagnostics::logs::record(&self.app_handle, screen, message);
        let _ = self.app_handle.emit(
            "automation-status",
            AutomationEvent {
                state: state_str,
                status,
                current_screen: screen.into(),
                message: message.into(),
                level,
                attack,
                action,
            },
        );
    }

    pub(crate) fn emit_run_progress(&self) {
        let progress = self.run.progress_snapshot();
        self.statistics.checkpoint(&progress);
        let _ = self.app_handle.emit("battle-run-progress", progress);
    }

    pub(crate) fn record_ap_recovery_usage(&mut self, item: ApRecoveryItem) {
        self.run.record_recovery(item);
        self.emit_run_progress();
    }

    pub(crate) fn checkpoint_run_statistics_if_due(&mut self) {
        self.statistics.checkpoint_if_due(&self.run);
    }

    pub(crate) fn sidecar(&mut self) -> &mut SidecarClient {
        self.sidecar.as_mut().expect("runner sidecar missing")
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.run.cancel.load(Ordering::Relaxed)
    }

    /// Hold here while the user has paused the run. Call only between complete
    /// actions: the screen is read again afterwards, and progress is kept.
    pub(crate) fn hold_while_paused(&mut self) {
        if !self.run.pause.load(Ordering::Relaxed)
            || self.is_cancelled()
            || !self
                .transition_lifecycle(RunnerLifecycleEvent::PauseEntered)
                .accepted
        {
            return;
        }
        self.emit("", "已暂停，进度已保留");
        clock::hold(|| {
            while self.run.pause.load(Ordering::Relaxed) && !self.is_cancelled() {
                self.checkpoint_run_statistics_if_due();
                thread::sleep(Duration::from_millis(100));
            }
        });
        if self.is_cancelled() {
            return;
        }
        self.transition_lifecycle(RunnerLifecycleEvent::PauseEnded);
        self.emit("", "继续运行");
    }

    pub(crate) fn should_stop_after_current(&self) -> bool {
        self.run.stop_after_current.load(Ordering::Relaxed)
    }

    pub(crate) fn fail_action(&self, screen: &str, action: &str, err: String) {
        let message = format!("{action}失败: {err}");
        self.transition_lifecycle(RunnerLifecycleEvent::Failed {
            message: message.clone(),
        });
        self.emit(screen, &message);
    }

    pub(crate) fn tap_at(&mut self, screen: &str, point: Point) -> bool {
        match self.try_tap_at(point) {
            Ok(()) => true,
            Err(err) => {
                self.fail_action(screen, "点击", err);
                false
            }
        }
    }

    pub(super) fn try_tap_at(&mut self, point: Point) -> Result<(), String> {
        let (px, py) = point.to_physical(self.screen_w, self.screen_h);
        self.touch.tap(px, py)
    }

    /// Hold a stationary touch at `point` for a controlled duration. The
    /// settle-style backend emits a real DOWN/MOVE/UP stream, which supports
    /// both long presses and short human-like presses that must not use
    /// Android's instantaneous `input tap`.
    pub(crate) fn press_at(&mut self, screen: &str, point: Point, duration_ms: u32) -> bool {
        let (px, py) = point.to_physical(self.screen_w, self.screen_h);
        let press = (px, py);
        match self.touch.swipe_with_settle(press, press, 0, duration_ms) {
            Ok(()) => true,
            Err(err) => {
                self.fail_action(screen, "按压", err);
                false
            }
        }
    }

    pub(crate) fn tap_attack_button(&mut self) -> AutomationResult<bool> {
        self.tap_attack_button_for_plan(None)
    }

    pub(super) fn tap_attack_button_for_plan(
        &mut self,
        retry: Option<&AttackRetryPlan>,
    ) -> AutomationResult<bool> {
        if !self.prepare_noble_phantasm_gauge_before_attack(retry)? {
            return Ok(false);
        }
        self.capture_before_attack_if_enabled()?;
        if !battle_step!(
            self,
            "battle.tap_attack",
            self.tap_at("Battle", ATTACK_BUTTON)
        ) {
            return Ok(false);
        }
        self.transition_battle_flow(BattleFlowEvent::AttackButtonTapped { at: Instant::now() });
        Ok(true)
    }

    pub(crate) fn swipe_at(
        &mut self,
        screen: &str,
        from: Point,
        to: Point,
        duration_ms: u32,
    ) -> bool {
        let from_px = from.to_physical(self.screen_w, self.screen_h);
        let to_px = to.to_physical(self.screen_w, self.screen_h);
        match self.touch.swipe(from_px, to_px, duration_ms) {
            Ok(()) => true,
            Err(err) => {
                self.fail_action(screen, "滑动", err);
                false
            }
        }
    }

    /// "Press, drag, hold, release" swipe via the active `TouchBackend`.
    /// Use this for any swipe whose precise stopping position matters
    /// — the settle window prevents Android's fling momentum from
    /// continuing the scroll past the lift-off coordinate.
    pub(crate) fn swipe_with_settle_at(
        &mut self,
        screen: &str,
        from: Point,
        to: Point,
        swipe_ms: u32,
        settle_ms: u32,
    ) -> bool {
        let from_px = from.to_physical(self.screen_w, self.screen_h);
        let to_px = to.to_physical(self.screen_w, self.screen_h);
        match self
            .touch
            .swipe_with_settle(from_px, to_px, swipe_ms, settle_ms)
        {
            Ok(()) => true,
            Err(err) => {
                self.fail_action(screen, "滑动", err);
                false
            }
        }
    }

    /// Tap `point` repeatedly, every `interval`, until either
    /// `sidecar.detect()` returns a screen different from `from_screen`,
    /// `timeout` elapses, or the user cancels the run.
    ///
    /// The bond and EXP result pages in particular have a ~3–5 s
    /// per-servant level-up / bond animation that absorbs the very first
    /// tap silently — the page stays mounted until the animation
    /// completes, so the legacy "one tap per main-loop poll" cadence
    /// (~one tap every 800 ms) wastes most of those taps and leaves the
    /// runner sitting on the result page much longer than necessary.
    /// Tapping inside the handler at a tighter cadence and bailing the
    /// instant the screen actually changes drops the average bond-screen
    /// dwell from ~6 s to under 2 s on common quests.
    ///
    /// Returns ``true`` when the screen changed away from `from_screen`,
    /// ``false`` on timeout, cancellation, or ADB tap failure (which is
    /// already reported via `fail_action` from `tap_at`).
    pub(crate) fn tap_until_screen_changes(
        &mut self,
        screen_label: &str,
        from_screen: Screen,
        point: Point,
        interval: Duration,
        timeout: Duration,
    ) -> AutomationResult<bool> {
        #[cfg(dev)]
        let _span = battle_span!(self, "battle.element_wait").entered();
        let start = Instant::now();
        let mut taps: u32 = 0;
        loop {
            if self.is_cancelled() {
                return Ok(false);
            }
            if !self.tap_at(screen_label, point) {
                return Ok(false);
            }
            taps += 1;
            thread::sleep(interval);
            // detect() failures are best-effort here — treat them as
            // "screen unchanged" so we keep tapping rather than bailing.
            // A persistent CV error will surface on the main loop's
            // next iteration via the same call path.
            let detected = self
                .sidecar()
                .detect(None)
                .recoverable()?
                .unwrap_or(from_screen);
            if detected != from_screen {
                return Ok(true);
            }
            if start.elapsed() >= timeout {
                self.emit(
                    screen_label,
                    &format!("等待画面切换超时 (已点击 {taps} 次)"),
                );
                return Ok(false);
            }
        }
    }

    /// Like [`Self::tap_until_screen_changes`], but preserves the sidecar's
    /// raw screen label. Result overlays such as `BattleResultBondLevelUp`
    /// intentionally map to the same public `Screen` variant as their base
    /// result page, so comparing only `Screen` would tap straight through the
    /// overlay and make the next main-loop pass handle it as the base page.
    pub(crate) fn tap_until_screen_label_changes(
        &mut self,
        screen_label: &str,
        from_label: &str,
        point: Point,
        interval: Duration,
        timeout: Duration,
    ) -> AutomationResult<bool> {
        let start = Instant::now();
        let mut taps: u32 = 0;
        loop {
            if self.is_cancelled() {
                return Ok(false);
            }
            if !self.tap_at(screen_label, point) {
                return Ok(false);
            }
            taps += 1;
            thread::sleep(interval);
            let detected = self
                .sidecar()
                .detect_label_full(None)
                .recoverable()?
                .map(|(label, _)| label)
                .unwrap_or_else(|_| from_label.to_string());
            if detected != from_label {
                return Ok(true);
            }
            if start.elapsed() >= timeout {
                self.emit(
                    screen_label,
                    &format!("等待画面切换超时 (已点击 {taps} 次)"),
                );
                return Ok(false);
            }
        }
    }

    pub(crate) fn wait_for_element_visible(
        &mut self,
        screen: &str,
        element: &str,
        timeout: Duration,
        status_text: &str,
        timeout_text: &str,
    ) -> AutomationResult<bool> {
        Ok(self.wait_for_element_state(
            screen,
            element,
            true,
            timeout,
            status_text,
            timeout_text,
        )?)
    }

    pub(crate) fn wait_for_element_hidden(
        &mut self,
        screen: &str,
        element: &str,
        timeout: Duration,
        status_text: &str,
        timeout_text: &str,
    ) -> AutomationResult<bool> {
        Ok(self.wait_for_element_state(
            screen,
            element,
            false,
            timeout,
            status_text,
            timeout_text,
        )?)
    }

    pub(crate) fn wait_for_element_state(
        &mut self,
        screen: &str,
        element: &str,
        expected_found: bool,
        timeout: Duration,
        status_text: &str,
        timeout_text: &str,
    ) -> AutomationResult<bool> {
        let start = Instant::now();
        let mut tick: u32 = 0;
        loop {
            if self.is_cancelled() {
                return Ok(false);
            }
            let found = match self
                .sidecar()
                .find_element_by_name(None, BATTLE_SCREEN, element)
                .recoverable()?
            {
                Ok(matched) => Some(matched.found),
                Err(err) => {
                    eprintln!(
                        "[runner] find_element_by_name({BATTLE_SCREEN}.{element}) failed: {err}"
                    );
                    None
                }
            };
            if found == Some(expected_found) {
                return Ok(true);
            }
            if start.elapsed() >= timeout {
                self.emit_warn(screen, timeout_text);
                return Ok(false);
            }
            tick += 1;
            if tick % 4 == 1 {
                self.emit_debug(screen, status_text);
            }
            battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_POLL_INTERVAL));
        }
    }

    /// Block until the Battle HUD is reliably interactive again after a
    /// skill or swap animation. We require both the attack button and the
    /// battle action menu to be visible so a transient match in the
    /// bottom-right corner does not release the runner while overlays are
    /// still unwinding.
    pub(crate) fn wait_for_attack_button(
        &mut self,
        screen: &str,
        timeout: Duration,
    ) -> AutomationResult<bool> {
        #[cfg(dev)]
        let _span = battle_span!(self, "battle.actionable_wait").entered();
        let start = Instant::now();
        let mut tick: u32 = 0;
        let mut last_visibility: Option<(bool, bool)> = None;
        loop {
            if self.is_cancelled() {
                return Ok(false);
            }
            let attack_visible = self
                .sidecar()
                .find_element_by_name(None, BATTLE_SCREEN, ATTACK_BUTTON_ELEMENT)
                .recoverable()?
                .map(|matched| matched.found)
                .unwrap_or(false);
            let menu_visible = self
                .sidecar()
                .find_element_by_name(None, BATTLE_SCREEN, BATTLE_ACTION_MENU_ELEMENT)
                .recoverable()?
                .map(|matched| matched.found)
                .unwrap_or(false);
            let visibility = (attack_visible, menu_visible);
            if last_visibility != Some(visibility) {
                self.emit_local_debug(
                    screen,
                    &format!(
                        "battle_ready_probe attack_visible={attack_visible} menu_visible={menu_visible}"
                    ),
                );
                last_visibility = Some(visibility);
            }
            if attack_visible && menu_visible {
                return Ok(true);
            }
            if start.elapsed() >= timeout {
                self.emit_local_debug(
                    screen,
                    &format!(
                        "battle_ready_probe timeout attack_visible={attack_visible} menu_visible={menu_visible}"
                    ),
                );
                self.emit_warn(screen, "等待攻击按钮超时");
                return Ok(false);
            }
            tick += 1;
            if tick % 4 == 1 {
                self.emit_debug(screen, "等待技能动画结束…");
            }
            battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_POLL_INTERVAL));
        }
    }
}
