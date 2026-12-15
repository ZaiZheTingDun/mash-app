//! Main battle automation loop and high-level screen routing.
//!
//! This module keeps the polling loop and Battle screen transition logic together.
//! Domain-specific actions are delegated to support, prebattle, battle result, AP,
//! party, and attack modules so screen routing remains the only responsibility here.

use super::*;

pub(super) fn unknown_screen_wait_message(
    server: Server,
    unknown_count: u32,
    timeout: u32,
) -> String {
    let server_label = server.label();
    format!("等待识别画面[{server_label}]... ({unknown_count}/{timeout})")
}

pub(super) fn support_search_screen_exited(previous: Screen, current: Screen) -> bool {
    previous == Screen::SupportSelect
        && current != Screen::SupportSelect
        && current != Screen::Unknown
}

pub(super) fn support_select_entry_wait(previous: Screen, current: Screen) -> Option<Duration> {
    (current == Screen::SupportSelect && previous != Screen::SupportSelect)
        .then_some(Duration::from_secs(2))
}

/// Recognizing the Battle label says nothing about whether the controls
/// are back. Keep this deadline across repeated Battle and Unknown frames.
#[derive(Default)]
struct BattleWait {
    started: Option<Instant>,
    warned: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum BattleReadiness {
    Ready,
    Wait,
    Warn,
    TimedOut,
}

impl BattleWait {
    fn change_screen(&mut self, screen: Screen) {
        if !matches!(screen, Screen::Battle | Screen::Unknown) {
            *self = Self::default();
        }
    }

    fn observe(
        &mut self,
        actionable: bool,
        submitted: bool,
        now: Instant,
        timeout_count: u32,
    ) -> BattleReadiness {
        if actionable {
            *self = Self::default();
            return BattleReadiness::Ready;
        }
        let elapsed = now.saturating_duration_since(*self.started.get_or_insert(now));
        // A chain can contain three long NP animations. Don't apply the
        // timeout for a single skill to the whole chain on slow devices.
        let minimum = if submitted {
            SKILL_WAIT_TIMEOUT * 3
        } else {
            SKILL_WAIT_TIMEOUT
        };
        let budget = minimum.max(POLL_INTERVAL.saturating_mul(timeout_count));
        if elapsed >= budget * 2 {
            BattleReadiness::TimedOut
        } else if elapsed >= budget && !self.warned {
            self.warned = true;
            BattleReadiness::Warn
        } else {
            BattleReadiness::Wait
        }
    }
}

/// A button may linger for several frames after a skill or an Attack tap.
/// Only a confirmed animation without a modal is eligible for a skip probe.
#[derive(Debug, PartialEq, Eq)]
enum BattleControls {
    Ready,
    Dialog,
    Animating,
    Uncertain,
}

fn battle_controls(frame: Option<&crate::screen::SkillFrame>) -> BattleControls {
    let Some(f) = frame else {
        return BattleControls::Uncertain;
    };
    match (
        f.visible(BATTLE_DIALOG_CLOSE_ELEMENT),
        f.visible(ATTACK_BUTTON_ELEMENT),
        f.visible(BATTLE_ACTION_MENU_ELEMENT),
    ) {
        (Some(true), _, _) => BattleControls::Dialog,
        (Some(false), Some(true), Some(true)) => BattleControls::Ready,
        (Some(false), Some(false), Some(false)) => BattleControls::Animating,
        _ => BattleControls::Uncertain,
    }
}

impl BattleRunHandle {
    /// The accepted transition is the only point that records a team. Running
    /// status is visible before disk I/O, so a concurrent stop cannot erase it.
    pub(crate) fn begin_battle_worker(
        &self,
        config: &RunConfig,
        recorder: Option<&BattleRunRecorder>,
        record_team: impl FnOnce(&str),
        emit_progress: impl FnOnce(),
        announce: impl FnOnce(&str),
    ) -> bool {
        if !self.worker_started() {
            return false;
        }
        record_team(&config.project_id);
        if let Some(recorder) = recorder {
            recorder.mark_running();
        }
        emit_progress();
        announce("自动化已启动");
        true
    }
}

impl Runner {
    // -- main loop -----------------------------------------------------------

    pub fn run(mut self) {
        let mut support_trace = SupportSearchTrace::default();
        let result = self.run_loop(&mut support_trace);
        if support_trace.is_active() {
            let failed = result.is_err()
                || matches!(*self.run.state.lock().unwrap(), RunnerState::Error { .. });
            support_trace.finish(SearchOutcome::on_runner_exit(failed, self.is_cancelled()));
        }
        #[cfg(dev)]
        if self.battle_trace.is_active() {
            let outcome = if result.is_err()
                || matches!(*self.run.state.lock().unwrap(), RunnerState::Error { .. })
            {
                "failed"
            } else if self.is_cancelled() {
                "cancelled"
            } else {
                "interrupted"
            };
            self.battle_trace.finish(outcome);
        }
        if let Err(message) = result {
            self.transition_lifecycle(RunnerLifecycleEvent::Failed {
                message: message.to_string(),
            });
            self.emit("CV", &message.to_string());
            self.save_recognition_failure(&message.to_string());
        }
    }

    fn run_loop(&mut self, support_trace: &mut SupportSearchTrace) -> AutomationResult<()> {
        if self.interlude.is_some() {
            self.sidecar().use_interlude_detection();
        } else {
            self.sidecar().use_battle_detection();
        }
        let timeout = self.config.unknown_screen_timeout_count;
        if let Err(error) = self.sidecar().configure_recognition_diagnostics(timeout) {
            self.emit_debug("CV", &error);
        }
        if !self.run.begin_battle_worker(
            &self.config,
            self.statistics.recorder.as_ref(),
            |id| crate::commands::projects::record_recent_battle_project(&self.app_handle, id),
            || self.emit_run_progress(),
            |message| self.emit("", message),
        ) {
            if self.is_cancelled() {
                self.emit("", "自动化已停止");
            }
            return Ok(());
        }

        let mut unknown_count: u32 = 0;
        let mut last_detected_screen = Screen::Unknown;
        let mut battle_wait = BattleWait::default();

        loop {
            self.checkpoint_run_statistics_if_due();
            if self.is_cancelled() {
                self.transition_lifecycle(RunnerLifecycleEvent::StopRequested);
                self.emit("", "自动化已停止");
                return Ok(());
            }

            // Until settlement, the AP probe owns this flow. A quantity
            // dialog can otherwise route to the Battle visible behind it.
            let detection = if let Some(pending) = self.statistics.pending_screen() {
                Ok(pending)
            } else if support_trace.is_active() {
                support_trace.in_scope(|| {
                    support_phase!("support.detect_screen", self.sidecar().detect(None))
                })
            } else {
                #[cfg(dev)]
                let span =
                    battle_span!(self, "battle.detect_screen", screen = tracing::field::Empty);
                #[cfg(dev)]
                let _entered = span.enter();
                let detection = self.sidecar().detect(None);
                #[cfg(dev)]
                if let Ok(screen) = &detection {
                    span.record("screen", tracing::field::display(screen));
                }
                detection
            };
            let screen = match detection.recoverable()? {
                Ok(s) => s,
                Err(e) => {
                    // A failed read is not an Unknown screen: do not run any
                    // popup/animation tap against the previous screen.
                    if matches!(self.battle.flow, BattleFlowState::AwaitingBattleLoad { .. }) {
                        self.transition_battle_flow(BattleFlowEvent::BattleLoadRetryDeferred);
                    }
                    if let Some(runtime) = &mut self.interlude {
                        runtime.missing_takeover_frame();
                    }
                    unknown_count = unknown_count.saturating_add(1);
                    if unknown_count >= timeout {
                        return Err(e.context("画面识别持续失败"));
                    }
                    self.emit_warn(
                        "CV",
                        &format!("画面识别暂时失败，重新读取 ({unknown_count}/{timeout})：{e}"),
                    );
                    support_trace.wait_for_poll(POLL_INTERVAL);
                    continue;
                }
            };
            battle_wait.change_screen(screen);

            #[cfg(dev)]
            self.battle_trace.observe_exit(screen, self.is_cancelled());

            if support_search_screen_exited(last_detected_screen, screen) {
                if support_trace.is_active() {
                    let outcome = if self.is_cancelled() {
                        SearchOutcome::Cancelled
                    } else {
                        SearchOutcome::on_screen_exit(screen, self.search.selected)
                    };
                    support_trace.finish(outcome);
                }
                self.release_support_ocr()?;
            }

            if self.handle_interlude_screen(screen)? {
                let finished = matches!(*self.run.state.lock().unwrap(), RunnerState::Finished);
                if finished {
                    self.emit("", "自动化已完成");
                    return Ok(());
                }
                if matches!(*self.run.state.lock().unwrap(), RunnerState::Error { .. }) {
                    return Ok(());
                }
                unknown_count = 0;
                last_detected_screen = screen;
                battle_step!(
                    self,
                    "battle.poll_wait",
                    support_trace.wait_for_poll(POLL_INTERVAL)
                );
                continue;
            }

            if !self.observe_rank_up_quest_screen(screen) {
                return Ok(());
            }

            if self.handle_battle_load_screen(screen)? {
                if matches!(*self.run.state.lock().unwrap(), RunnerState::Error { .. }) {
                    return Ok(());
                }
                battle_step!(
                    self,
                    "battle.poll_wait",
                    support_trace.wait_for_poll(POLL_INTERVAL)
                );
                continue;
            }

            // Battle needs an attack-button probe first; other observations
            // either keep animation skips running (Unknown) or stop them.
            if screen != Screen::Battle {
                self.skip_attack_animation_if_due(screen, false)?;
            }

            self.settlement.observe(screen);

            match screen {
                Screen::RankUpQuest => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    self.handle_rank_up_quest()?;
                }
                Screen::TeamConfirm => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    self.handle_team_confirm()?;
                }
                Screen::TeamChange => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    self.handle_team_change();
                }
                Screen::OwnedGrandCePopup => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    self.handle_owned_grand_ce_popup();
                }
                Screen::SupportSelect => {
                    unknown_count = 0;
                    let entry_wait = support_select_entry_wait(last_detected_screen, screen);
                    last_detected_screen = screen;
                    if let Some(wait) = entry_wait {
                        self.search.selected = false;
                        support_trace.begin();
                        #[cfg(dev)]
                        support_trace.record_quest(
                            self.battle_trace.run_id(),
                            self.run.completed_runs().saturating_add(1),
                        );
                        self.emit("SupportSelect", "等待助战页面就绪…");
                        support_trace.in_scope(|| {
                            support_phase!("support.entry_wait", thread::sleep(wait));
                        });
                        // Detect again after the entry animation before any
                        // class-filter, CE-only, or first-row selection tap.
                        continue;
                    }
                    support_trace.in_scope(|| self.handle_support_select())?;
                }
                Screen::ServantSelect => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    self.handle_servant_select()?;
                }
                Screen::Battle => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    #[cfg(dev)]
                    self.battle_trace
                        .begin(self.run.completed_runs().saturating_add(1), "resumed");
                    self.handle_battle(&mut battle_wait)?;
                }
                Screen::Attack => {
                    let just_entered = last_detected_screen != screen;
                    unknown_count = 0;
                    last_detected_screen = screen;
                    #[cfg(dev)]
                    self.battle_trace
                        .begin(self.run.completed_runs().saturating_add(1), "resumed");
                    if self.battle.awaiting_attack_resolution() {
                        match attack_submission_wait_gate(
                            self.battle.attack_submission_started_at(),
                            Instant::now(),
                            SKILL_WAIT_TIMEOUT.max(POLL_INTERVAL.saturating_mul(timeout)),
                        ) {
                            AttackSubmissionWaitGate::TimedOut => {
                                self.fail_action(
                                    "Attack",
                                    "等待已提交的攻击",
                                    "仍停留在选卡界面，未再次点击或返回".into(),
                                );
                            }
                            AttackSubmissionWaitGate::Waiting
                            | AttackSubmissionWaitGate::NotWaiting => {
                                if just_entered {
                                    self.emit("Attack", "已提交本轮选卡，等待攻击动画");
                                }
                            }
                        }
                    } else {
                        self.transition_battle_flow(BattleFlowEvent::AttackScreenDetected);
                        self.handle_attack()?;
                    }
                }
                Screen::BattleResultBond => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    self.handle_battle_result_bond()?;
                }
                Screen::BattleResultExp => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    self.handle_battle_result_exp()?;
                }
                Screen::BattleResultLoot => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    self.handle_battle_result_loot()?;
                }
                Screen::BattleResultFriendRequest => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    self.handle_battle_result_friend_request()?;
                }
                Screen::BattleResultContinue => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    self.handle_battle_result_continue()?;
                }
                Screen::APRecovery => {
                    unknown_count = 0;
                    last_detected_screen = screen;
                    self.handle_ap_recovery()?;
                }
                Screen::Unknown
                | Screen::InterludeList
                | Screen::InterludeMap
                | Screen::InterludeStory
                | Screen::InterludeCompletion => {
                    unknown_count += 1;
                    let timeout = self.config.unknown_screen_timeout_count;
                    if unknown_count >= timeout {
                        #[cfg(dev)]
                        self.battle_trace
                            .finish_with_reason("timed_out", "screen_detection");
                        if screen == Screen::Unknown {
                            self.save_interlude_settlement_timeout_sample();
                        }
                        let message = if let Some(guidance) = self
                            .interlude
                            .as_ref()
                            .and_then(InterludeRuntime::pending_start_guidance)
                        {
                            format!("无法识别当前画面。{guidance}")
                        } else if self.rank_up_quest_transition_message().is_some() {
                            "等待强化任务页面切换超时".into()
                        } else {
                            "无法识别当前画面".into()
                        };
                        self.transition_lifecycle(RunnerLifecycleEvent::Failed {
                            message: message.clone(),
                        });
                        self.emit(
                            if self.rank_up_quest_transition_message().is_some() {
                                "RankUpQuest"
                            } else {
                                "Unknown"
                            },
                            &format!("{message}，已停止"),
                        );
                        self.save_recognition_failure(&message);
                        return Ok(());
                    }
                    if let Some(message) = self.rank_up_quest_transition_message() {
                        self.emit(
                            "RankUpQuest",
                            &format!("{message} ({unknown_count}/{timeout})"),
                        );
                        if is_battle_result_screen(last_detected_screen) {
                            self.emit_debug(
                                "RankUpQuest",
                                "返回任务列表时可能被结算弹窗遮挡，尝试点击跳过区域",
                            );
                            if self.tap_at("RankUpQuest", BATTLE_RESULT_POPUP_SKIP) {
                                thread::sleep(ACTION_DELAY);
                            }
                        }
                        battle_step!(
                            self,
                            "battle.poll_wait",
                            support_trace.wait_for_poll(POLL_INTERVAL)
                        );
                        continue;
                    }
                    if self.try_continue_interlude_settlement()? {
                        thread::sleep(ACTION_DELAY);
                        continue;
                    }
                    self.emit(
                        "Unknown",
                        &unknown_screen_wait_message(self.server, unknown_count, timeout),
                    );
                    if self.interlude.is_none() && is_battle_result_screen(last_detected_screen) {
                        self.emit_debug("Unknown", "结算页可能被弹窗遮挡，尝试点击跳过区域");
                        if self.tap_at("Unknown", BATTLE_RESULT_POPUP_SKIP) {
                            thread::sleep(ACTION_DELAY);
                        }
                    }
                }
            }

            if matches!(*self.run.state.lock().unwrap(), RunnerState::Error { .. }) {
                return Ok(());
            }

            if matches!(*self.run.state.lock().unwrap(), RunnerState::Finished) {
                self.emit("", "自动化已完成");
                return Ok(());
            }

            battle_step!(
                self,
                "battle.poll_wait",
                support_trace.wait_for_poll(POLL_INTERVAL)
            );
        }
    }

    // -- battle screen handlers ----------------------------------------------

    pub(super) fn transition_battle_flow(
        &mut self,
        event: BattleFlowEvent,
    ) -> BattleFlowTransition {
        let transition = self.battle.transition(event);
        #[cfg(dev)]
        self.battle_trace
            .on_transition(transition, self.run.completed_runs().saturating_add(1));
        transition
    }

    fn skip_attack_animation_if_due(
        &mut self,
        screen: Screen,
        actionable: bool,
    ) -> AutomationResult<()> {
        if self
            .battle
            .attack_animation_skip_due(screen, actionable, Instant::now())
            && self.can_skip_after_submission()?
            && !self.is_cancelled()
        {
            battle_step!(
                self,
                "battle.skip_animation",
                self.tap_skip_animation_button("出卡后等待战斗动作")
            );
        }
        Ok(())
    }

    /// Consume transient screen observations after a successful start tap.
    /// Keep the normal screen router from treating them as fresh setup pages.
    fn handle_battle_load_screen(&mut self, screen: Screen) -> AutomationResult<bool> {
        Ok(
            match self
                .transition_battle_flow(BattleFlowEvent::BattleLoadObserved {
                    screen,
                    at: Instant::now(),
                    timeout_count: self.config.unknown_screen_timeout_count,
                })
                .battle_load_gate
                .unwrap_or(BattleLoadGate::NotWaiting)
            {
                BattleLoadGate::NotWaiting => false,
                BattleLoadGate::Waiting => {
                    self.emit("TeamConfirm", "等待进入战斗页面…");
                    true
                }
                BattleLoadGate::RetryStart { attempt } => {
                    battle_step!(self, "battle.start_retry", self.retry_quest_start(attempt))?;
                    true
                }
                gate @ (BattleLoadGate::TimedOut | BattleLoadGate::StartRetriesExhausted) => {
                    let message = if gate == BattleLoadGate::TimedOut {
                        "等待进入战斗超时"
                    } else {
                        "开始任务点击后仍停留在队伍确认页，已达到重试上限"
                    };
                    self.transition_lifecycle(RunnerLifecycleEvent::Failed {
                        message: message.into(),
                    });
                    self.emit("TeamConfirm", &format!("{message}，已停止"));
                    self.save_recognition_failure(message);
                    true
                }
            },
        )
    }

    fn wait_for_battle_progress(&mut self, wait: &mut BattleWait, reason: &str) -> bool {
        match wait.observe(
            false,
            self.battle.awaiting_attack_resolution(),
            Instant::now(),
            self.config.unknown_screen_timeout_count,
        ) {
            BattleReadiness::TimedOut => {
                let message = format!("{reason}超时，仍无法确认战斗可操作，未重放行动");
                self.transition_lifecycle(RunnerLifecycleEvent::Failed {
                    message: message.clone(),
                });
                self.emit("Battle", &message);
                self.save_recognition_failure(&message);
                return false;
            }
            BattleReadiness::Warn => self.emit_warn(
                "Battle",
                &format!("{reason}时间较长，仍在自动重试。如有遮挡，移除后会继续"),
            ),
            _ => self.emit("Battle", &format!("{reason}…")),
        }
        true
    }

    fn handle_battle(&mut self, wait: &mut BattleWait) -> AutomationResult<()> {
        match attack_screen_wait_gate(
            self.battle.attack_screen_wait_started_at(),
            Instant::now(),
            ATTACK_SCREEN_WAIT_TIMEOUT,
        ) {
            AttackScreenWaitGate::Waiting => {
                self.emit("Battle", "已点击攻击按钮，等待指令卡画面…");
                return Ok(());
            }
            AttackScreenWaitGate::TimedOut => {
                self.transition_battle_flow(BattleFlowEvent::AttackScreenWaitTimedOut);
                self.emit_warn("Battle", "等待指令卡画面超时，恢复 Battle 处理");
            }
            AttackScreenWaitGate::NotWaiting => {}
        }

        // A modal can leave the entire Battle HUD visible. Even the animation
        // skip tap must wait, and an entry probe must not consume a skill frame.
        let frame = battle_step!(
            self,
            "battle.actionable_probe",
            self.sidecar().probe_skill_frame(serde_json::json!({
                "elements": [ATTACK_BUTTON_ELEMENT, BATTLE_ACTION_MENU_ELEMENT, BATTLE_DIALOG_CLOSE_ELEMENT]
            }))
        )
        .recoverable()?
        .ok();
        let controls = battle_controls(frame.as_ref());
        if controls != BattleControls::Ready {
            let reason = match controls {
                BattleControls::Dialog => "等待战斗弹窗关闭",
                BattleControls::Animating => "等待战斗动作",
                _ => "等待重新识别战斗控件",
            };
            if self.wait_for_battle_progress(wait, reason) && controls == BattleControls::Animating
            {
                self.skip_attack_animation_if_due(Screen::Battle, false)?;
            }
            return Ok(());
        }
        self.skip_attack_animation_if_due(Screen::Battle, true)?;

        // Read the current battle scene (m of n) from the BATTLE label HUD.
        let screen_scene = match battle_step!(
            self,
            "battle.read_hud",
            self.sidecar().read_battle_scene(None, BATTLE_SCENE_REGION)
        )
        .recoverable()?
        {
            Ok(scene) => scene,
            Err(error) => {
                if wait.started.is_none() {
                    self.emit_warn("Battle", &format!("战斗场次读取暂时失败：{error}"));
                }
                self.wait_for_battle_progress(wait, "等待读取战斗场次");
                return Ok(());
            }
        };
        wait.observe(
            true,
            self.battle.awaiting_attack_resolution(),
            Instant::now(),
            self.config.unknown_screen_timeout_count,
        );
        let attack_returned_after_submit = self.battle.awaiting_attack_resolution();
        if !attack_returned_after_submit {
            self.transition_battle_flow(BattleFlowEvent::BattleActionable);
        }
        #[cfg(dev)]
        if attack_returned_after_submit {
            self.battle_trace.begin_hud_wait();
        }

        let now = Instant::now();
        let requires_initial_scene = !self.advanced_mode && !self.scenes.is_empty();
        match self
            .battle
            .initial_hud_read_gate(requires_initial_scene, screen_scene, now)
        {
            HudReadGate::Ready => {}
            HudReadGate::Waiting { .. } => {
                self.emit("Battle", "等待识别当前战斗场次…");
                return Ok(());
            }
            HudReadGate::TimedOut => {
                return Err("战斗场次识别超时，自动化已停止。".into());
            }
        }
        match post_attack_hud_read_gate(
            self.advanced_mode,
            attack_returned_after_submit,
            screen_scene,
            self.battle.post_attack_hud_wait_started_at(),
            now,
            BATTLE_HUD_READ_TIMEOUT,
        ) {
            HudReadGate::Ready => {
                if attack_returned_after_submit {
                    self.transition_battle_flow(BattleFlowEvent::PostAttackHudResolved);
                }
            }
            HudReadGate::Waiting { started_at } => {
                self.transition_battle_flow(BattleFlowEvent::PostAttackHudWaitStarted {
                    at: started_at,
                });
                self.emit("Battle", "等待读取 Battle HUD…");
                return Ok(());
            }
            HudReadGate::TimedOut => {
                #[cfg(dev)]
                self.battle_trace.hud_timed_out();
                self.transition_battle_flow(BattleFlowEvent::PostAttackHudResolved);
                self.emit("Battle", "Battle HUD 读取超时，沿用当前 Turn 推进逻辑");
            }
        }
        #[cfg(dev)]
        self.battle_trace.record_scene(screen_scene);
        let scene_m = screen_scene.map(|(m, _)| m);

        // Decide what to do based on (prior scene, fresh read). See
        // `tick_scene_state` for the full state-transition rules; the
        // key invariant is that a failed CV read (`scene_m == None`)
        // never advances the index, never re-locks `last_screen_scene`,
        // and never re-fires skills for an already-executed scene.
        let tick = tick_scene_state(
            self.battle.last_screen_scene,
            self.battle.current_scene_index,
            self.battle.executed_scene_index,
            scene_m,
        );
        let previous_scene_index = self.battle.current_scene_index;
        self.battle.current_scene_index = tick.current_scene_index;
        self.battle.last_screen_scene = tick.last_screen_scene;
        let scene_changed = self.battle.current_scene_index != previous_scene_index;
        if !self.advanced_mode {
            self.battle
                .update_normal_turn(scene_changed, attack_returned_after_submit);
        }

        if self.advanced_mode && tick.needs_exec {
            self.battle.scene_config_used = false;
            let scene_str = match screen_scene {
                Some((m, n)) => format!("{m}/{n}"),
                None => "?".into(),
            };
            self.emit(
                "Battle",
                &format!(
                    "执行第 {} 组指令 (画面场景: {})",
                    self.battle.current_scene_index + 1,
                    scene_str,
                ),
            );
            self.battle.scene_config_used = self
                .advanced_scenes
                .get(self.battle.current_scene_index)
                .is_some();
            self.battle.executed_scene_index = Some(self.battle.current_scene_index);
        } else if self.advanced_mode {
            self.emit("Battle", "场景未变更，直接攻击");
        } else {
            self.battle.scene_config_used = false;
            let turn_key = (
                self.battle.current_scene_index,
                self.battle.current_turn_index,
            );
            if let Some((turn_cfg, over_configured_turns)) = normal_turn_for_current_state(
                &self.scenes,
                self.battle.current_scene_index,
                self.battle.current_turn_index,
            ) {
                let scene_str = match screen_scene {
                    Some((m, n)) => format!("{m}/{n}"),
                    None => "?".into(),
                };
                if over_configured_turns {
                    self.emit(
                        "Battle",
                        &format!(
                            "Battle {} Turn {} 超出配置，沿用最后 Turn 的攻击配置 (画面场景: {})",
                            self.battle.current_scene_index + 1,
                            self.battle.current_turn_index + 1,
                            scene_str,
                        ),
                    );
                } else if self.battle.executed_turn_key != Some(turn_key) {
                    self.emit(
                        "Battle",
                        &format!(
                            "执行 Battle {} Turn {} 指令 (画面场景: {})",
                            self.battle.current_scene_index + 1,
                            self.battle.current_turn_index + 1,
                            scene_str,
                        ),
                    );
                    let resolved_turn = self.resolve_normal_turn_for_current_members(&turn_cfg);
                    if !self.execute_turn_skills(&resolved_turn)? {
                        return Ok(());
                    }
                    self.battle.executed_turn_key = Some(turn_key);
                    self.battle.scene_config_used = true;
                } else {
                    self.emit("Battle", "Turn 未变更，直接攻击");
                    self.battle.scene_config_used = true;
                }
            } else {
                self.emit(
                    "Battle",
                    &format!(
                        "无第 {} 组 Battle 配置，直接攻击",
                        self.battle.current_scene_index + 1
                    ),
                );
            }
        }

        if !self.advanced_mode {
            if let Some((turn_cfg, over_configured_turns)) = normal_turn_for_current_state(
                &self.scenes,
                self.battle.current_scene_index,
                self.battle.current_turn_index,
            ) {
                if !over_configured_turns {
                    if !self.select_enemy_target(turn_cfg.enemy_target.as_deref())?
                        || self.is_cancelled()
                    {
                        return Ok(());
                    }
                }
            }
        }

        if self.advanced_mode && attack_returned_after_submit {
            if let Some(scene) = self
                .advanced_scenes
                .get(self.battle.current_scene_index)
                .cloned()
            {
                if !self.execute_next_grand_turn_skills(&scene)? {
                    return Ok(());
                }
            }
        }

        if self.advanced_mode {
            if let Some(scene) = self
                .advanced_scenes
                .get(self.battle.current_scene_index)
                .cloned()
            {
                let grand_servants = self.grand_servant_runtime_configs();
                if grand_startup_can_run_before_attack(
                    &scene,
                    &grand_servants,
                    self.config.grand_class,
                ) {
                    if !self.prepare_grand_startup_before_attack(&scene)? {
                        return Ok(());
                    }
                }
            }
        }

        if self.advanced_mode {
            let target = advanced_enemy_target_for_current_scene(
                &self.advanced_scenes,
                self.battle.current_scene_index,
                tick.needs_exec,
            )
            .map(str::to_owned);
            if !self.select_enemy_target(target.as_deref())? || self.is_cancelled() {
                return Ok(());
            }
        }

        // Click the attack button
        self.emit("Battle", "点击攻击按钮");
        if !self.tap_attack_button()? {
            return Ok(());
        }
        self.handle_attack()
    }
}

#[cfg(test)]
mod replay;

#[cfg(test)]
mod tests {
    use super::*;
    use BattleReadiness::*;

    #[test]
    fn lingering_attack_does_not_authorize_another_turn_or_an_animation_skip() {
        let mut frame = crate::screen::SkillFrame::default();
        assert_eq!(battle_controls(None), BattleControls::Uncertain);
        frame.elements.insert(ATTACK_BUTTON_ELEMENT.into(), true);
        frame
            .elements
            .insert(BATTLE_DIALOG_CLOSE_ELEMENT.into(), false);
        frame
            .elements
            .insert(BATTLE_ACTION_MENU_ELEMENT.into(), false);
        assert_eq!(battle_controls(Some(&frame)), BattleControls::Uncertain);
        frame.elements.insert(ATTACK_BUTTON_ELEMENT.into(), false);
        assert_eq!(battle_controls(Some(&frame)), BattleControls::Animating);
        frame.elements.insert(ATTACK_BUTTON_ELEMENT.into(), true);
        frame
            .elements
            .insert(BATTLE_ACTION_MENU_ELEMENT.into(), true);
        assert_eq!(battle_controls(Some(&frame)), BattleControls::Ready);
        frame
            .elements
            .insert(BATTLE_DIALOG_CLOSE_ELEMENT.into(), true);
        assert_eq!(battle_controls(Some(&frame)), BattleControls::Dialog);
    }

    #[test]
    fn repeated_battle_does_not_hide_a_stuck_dialog_and_success_clears_the_wait() {
        let start = Instant::now();
        let mut wait = BattleWait::default();
        let budget = POLL_INTERVAL * 100;
        assert_eq!(wait.observe(false, false, start, 100), Wait);
        for screen in [Screen::Battle, Screen::Unknown, Screen::Battle] {
            wait.change_screen(screen);
        }
        assert_eq!(wait.observe(false, false, start + budget, 100), Warn);
        assert_eq!(
            wait.observe(false, false, start + budget + POLL_INTERVAL, 100),
            Wait
        );
        assert_eq!(
            wait.observe(false, false, start + budget * 2, 100),
            TimedOut
        );
        assert_eq!(wait.observe(true, false, start + budget * 2, 100), Ready);
        assert_eq!(wait.observe(false, false, start + budget * 3, 100), Wait);
        wait.change_screen(Screen::Attack);
        assert_eq!(wait.observe(false, false, start + budget * 6, 100), Wait);
    }

    #[test]
    fn a_long_np_chain_can_resume_even_at_the_deadline() {
        let start = Instant::now();
        let mut wait = BattleWait::default();
        assert_eq!(wait.observe(false, true, start, 1), Wait);
        assert_eq!(
            wait.observe(false, true, start + SKILL_WAIT_TIMEOUT * 2, 1),
            Wait
        );
        assert_eq!(
            wait.observe(false, true, start + SKILL_WAIT_TIMEOUT * 3, 1),
            Warn
        );
        assert_eq!(
            wait.observe(true, true, start + SKILL_WAIT_TIMEOUT * 6, 1),
            Ready
        );
    }
}
