//! Attack-card reads, taps, and stuck-selection recovery.

use super::controls::{Slot, POLL};
use super::*;
use crate::runner::feedback::{Observation, StepRetry};
use crate::screen::{AttackObservation as Frame, SkillCursor};

/// Keep navigation and sampling replaceable while sharing the actual retry
/// transitions and the decision about which NP reading to use.
trait RetryIo {
    fn return_to_battle(&mut self, timeout: Duration) -> AutomationResult<bool>;
    fn reopen_attack(&mut self, timeout: Duration) -> AutomationResult<bool>;
    fn transition(&mut self, event: BattleFlowEvent);
    fn read_live_nps(&mut self) -> AutomationResult<Option<Vec<NoblePhantasmMatch>>>;
    fn battle(&self) -> &BattleState;
    fn fail_missing_gauge(&mut self);
    #[cfg(dev)]
    fn decision_span(&self) -> tracing::Span;
}

fn prepare_retry(
    io: &mut impl RetryIo,
    plan: &AttackRetryPlan,
    mode: NoblePhantasmDetectionMode,
    prefer_crit: bool,
) -> AutomationResult<Option<Vec<Pick>>> {
    if io.battle().awaiting_attack_resolution() {
        return Ok(None);
    }
    if !io.return_to_battle(ATTACK_RETRY_NAVIGATION_TIMEOUT)? {
        return Ok(None);
    }
    io.transition(BattleFlowEvent::BattleActionable);
    if !io.reopen_attack(ATTACK_RETRY_NAVIGATION_TIMEOUT)? {
        return Ok(None);
    }
    io.transition(BattleFlowEvent::AttackScreenDetected);
    if !plan.picks.iter().any(|p| matches!(p, Pick::Np { .. })) {
        return Ok(Some(plan.picks.clone()));
    }
    let nps = match mode {
        NoblePhantasmDetectionMode::GaugeBeforeAttack => {
            let Some(nps) = io.battle().pre_attack_nps.clone() else {
                io.fail_missing_gauge();
                return Ok(None);
            };
            nps
        }
        NoblePhantasmDetectionMode::Card | NoblePhantasmDetectionMode::Gauge => {
            let Some(nps) = io.read_live_nps()? else {
                return Ok(None);
            };
            nps
        }
    };
    #[cfg(dev)]
    let _span = io.decision_span().entered();
    Ok(Some(refresh_retry_picks_for_np_state(
        &plan.picks,
        &plan.cards,
        &nps,
        prefer_crit,
    )))
}

impl Runner {
    /// Read the bottom NP gauges while the Battle screen is still visible.
    /// A one-second median-sample window avoids treating a transient dialogue
    /// overlay or visual effect as the final readiness state.
    pub(crate) fn read_noble_phantasm_gauges(
        &mut self,
        screen: &str,
        use_digit_readiness: bool,
    ) -> AutomationResult<Option<Vec<NoblePhantasmMatch>>> {
        loop {
            let started = Instant::now();
            let mut samples: Vec<Vec<NoblePhantasmMatch>> = Vec::new();

            loop {
                let sample = match if use_digit_readiness {
                    battle_step!(
                        self,
                        "battle.recognize_np",
                        self.sidecar().find_battle_noble_phantasms(None, None)
                    )
                    .recoverable()?
                } else {
                    battle_step!(
                        self,
                        "battle.recognize_np",
                        self.sidecar().find_noble_phantasms(None, None)
                    )
                    .recoverable()?
                } {
                    Ok(n) => n,
                    Err(err) => {
                        self.fail_action(screen, "读取宝具数字", err.to_string());
                        return Ok(None);
                    }
                };

                samples.push(sample);

                if self.is_cancelled() {
                    return Ok(None);
                }
                if np_gauge_sample_window_complete(started.elapsed(), samples.len()) {
                    break;
                }
                battle_step!(
                    self,
                    "battle.poll_wait",
                    thread::sleep(NP_GAUGE_SAMPLE_INTERVAL)
                );
            }

            let nps = if use_digit_readiness {
                aggregate_np_gauge_digit_samples(&samples)
            } else {
                aggregate_np_gauge_samples(&samples)
            };
            self.emit_np_recognition_diagnostics(screen, &nps);
            let read_complete = if use_digit_readiness {
                np_gauge_digit_read_complete(&nps)
            } else {
                np_gauge_read_complete(&nps)
            };
            if read_complete {
                return Ok(Some(nps));
            }
            if self.is_cancelled() {
                return Ok(None);
            }
            self.emit(screen, "宝具数字未识别完整，等待遮挡消失后重试");
            battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
        }
    }

    /// Capture NP readiness before the attack button changes the screen to
    /// the command-card view. The result is consumed by `read_attack_state`.
    pub(crate) fn prepare_noble_phantasm_gauge_before_attack(&mut self) -> AutomationResult<bool> {
        if !self.current_attack_requires_np_recognition() {
            self.battle.pre_attack_nps = None;
            return Ok(true);
        }
        if !reads_np_gauge_before_attack(self.config.noble_phantasm_detection_mode) {
            return Ok(true);
        }

        self.battle.pre_attack_nps = None;
        if !self.battle.pre_attack_np_warning_emitted {
            self.emit_warn(
                "Battle",
                "当前使用攻击前宝具条识别，从者台词可能遮挡识别结果，请关闭台词",
            );
            self.battle.pre_attack_np_warning_emitted = true;
        }
        let Some(nps) = self.read_noble_phantasm_gauges("Battle", true)? else {
            return Ok(false);
        };
        self.battle.pre_attack_nps = Some(nps);
        Ok(true)
    }

    pub(crate) fn pick_and_tap_attack_cards(
        &mut self,
        cards: &[CommandCardMatch],
        nps: &[NoblePhantasmMatch],
        party_ids: &[Option<u32>; 3],
        party_supports: &[bool; 3],
        attack_priority_override: Option<&[AttackCard]>,
    ) -> AutomationResult<()> {
        NormalAttackHand {
            cards,
            nps,
            party_ids,
            party_supports,
            preferences: AttackPreferences::from(&self.config),
        }
        .play(self, attack_priority_override)
    }

    fn command_code_log(
        &self,
        id: u32,
        outcome: CommandCodeOutcome,
        suit: Option<String>,
    ) -> CommandCodeLog {
        use crate::commands::catalog::{
            command_code_icon_path, load_command_codes, CommandCodeCatalog,
        };

        let root = crate::paths::app_assets_dir(&self.app_handle).ok();
        let name = root.as_ref().and_then(|assets| {
            let catalog = self
                .command_code_catalog
                .get_or_init(|| load_command_codes(assets, self.server));
            match catalog {
                CommandCodeCatalog::Ready { entries } => entries
                    .iter()
                    .find(|entry| entry.id == id)
                    .map(|entry| entry.name.clone()),
                _ => None,
            }
        });
        let icon_path = root.map(|assets| command_code_icon_path(&assets, self.server, id));
        CommandCodeLog {
            id,
            name,
            outcome,
            icon_path,
            suit,
        }
    }

    pub(crate) fn emit_skipped_code(&self, skip: SkippedCode) {
        let message = format!("{}：纹章 #{} 未命中，严格模式跳过", skip.source, skip.id);
        self.emit_attack(
            &message,
            AttackLogMeta {
                command_code: Some(self.command_code_log(
                    skip.id,
                    CommandCodeOutcome::StrictSkip,
                    skip.suit,
                )),
                front_servant_ids: [None; 3],
                candidate_servant_ids: None,
                command_cards: None,
                ready_np_slots: None,
                selected_pick: None,
            },
        );
    }

    pub(crate) fn tap_picks(
        &mut self,
        screen: &str,
        picks: &[Pick],
        cards: &[CommandCardMatch],
        party_ids: &[Option<u32>; 3],
    ) -> AutomationResult<()> {
        #[cfg(dev)]
        let submission = battle_span!(self, "battle.submit_cards").entered();
        if picks.is_empty() {
            self.emit(screen, "未能选出任何卡，跳过");
            self.battle.scene_config_used = false;
            return Ok(());
        }

        let mut plan = AttackRetryPlan {
            picks: picks.to_vec(),
            cards: cards.to_vec(),
            party_ids: *party_ids,
        };
        let mut retried = HashSet::new();
        let mut unavailable = HashSet::new();
        let mut history: Vec<Pick> = Vec::new();
        let Some(mut before) = self.wait_editable(None)? else {
            return Ok(());
        };

        // Bounded even if someone is also tapping the game and repeatedly
        // changing their selection. Reconcile from the actual badges each time.
        for _ in 0..12 {
            if self.is_cancelled() {
                return Ok(());
            }
            let candidate = next_pick(
                &plan,
                &before,
                &unavailable,
                self.config.prefer_higher_critical_chance,
            );
            let Some(pick) = candidate else {
                self.fail_action(screen, "补足选卡", "没有其他可用指令卡".into());
                return Ok(());
            };
            let selected_count = before.badges.len();
            history.retain(|p| before.selected(Slot::from(p)));
            let submitted_pick = pick.clone();
            let command_code = match &pick {
                Pick::Card {
                    code_match: Some((id, outcome)),
                    suit,
                    ..
                } => Some(self.command_code_log(*id, *outcome, suit.clone())),
                _ => None,
            };
            let (mut msg, point, selected_pick) = match pick {
                Pick::Card {
                    slot,
                    point,
                    servant_id,
                    suit,
                    from_priority,
                    ..
                } => {
                    let label = match from_priority.as_deref() {
                        Some(p) => format!("选择 {p} → C{}", slot + 1),
                        None => format!("补位: C{}", slot + 1),
                    };
                    let detail = format!(
                        " ({}{})",
                        suit.as_deref().unwrap_or("?"),
                        servant_id.map(|id| format!("/{id}")).unwrap_or_default(),
                    );
                    (
                        format!("{}/3 {}{}", selected_count + 1, label, detail),
                        point,
                        AttackLogSelectedPick {
                            step: selected_count + 1,
                            total: 3,
                            from_priority,
                            kind: AttackLogPickKind::Card,
                            slot,
                            suit,
                            servant_id,
                        },
                    )
                }
                Pick::Np {
                    slot,
                    point,
                    from_priority,
                } => (
                    format!(
                        "{}/3 选择 {} → NP{}",
                        selected_count + 1,
                        from_priority,
                        slot + 1,
                    ),
                    point,
                    AttackLogSelectedPick {
                        step: selected_count + 1,
                        total: 3,
                        from_priority: Some(from_priority),
                        kind: AttackLogPickKind::Np,
                        slot,
                        suit: None,
                        servant_id: party_ids.get(slot as usize).copied().flatten(),
                    },
                ),
            };
            if let Some(code) = &command_code {
                let reason = if code.outcome == CommandCodeOutcome::Matched {
                    "命中纹章"
                } else {
                    "纹章未命中，按颜色补选"
                };
                msg.push_str(&format!("（{reason} #{}）", code.id));
            }
            if screen == "Attack" {
                self.emit_attack(
                    &msg,
                    AttackLogMeta {
                        command_code,
                        front_servant_ids: *party_ids,
                        candidate_servant_ids: None,
                        command_cards: None,
                        ready_np_slots: None,
                        selected_pick: Some(selected_pick),
                    },
                );
            } else {
                self.emit(screen, &msg);
            }

            let slot = Slot::from(&submitted_pick);
            if self.is_cancelled()
                || !self.tap_pick_with_stuck_selection_test(screen, point, selected_count)
            {
                return Ok(());
            }
            let outcome = self.confirm_pick(screen, &before, slot, point, &mut retried)?;
            match outcome {
                PickOutcome::Observed(current) => {
                    if current.selected(slot) {
                        history.push(submitted_pick);
                    }
                    before = current;
                }
                PickOutcome::Unavailable(current) => {
                    unavailable.insert(slot);
                    plan.picks.retain(|p| Slot::from(p) != slot);
                    before = current;
                }
                PickOutcome::Submitted => {
                    history.push(submitted_pick);
                    #[cfg(dev)]
                    drop(submission);
                    self.mark_hand_submitted(&history);
                    return Ok(());
                }
                PickOutcome::Recover if !self.battle.selection_return_used => {
                    self.battle.selection_return_used = true;
                    #[cfg(dev)]
                    self.battle_trace.begin_retry();
                    self.emit_warn(screen, "确认选卡仍可编辑，返回并重新核对本轮牌面");
                    let mode = self.config.noble_phantasm_detection_mode;
                    let prefer = self.config.prefer_higher_critical_chance;
                    let Some(fresh_picks) = prepare_retry(self, &plan, mode, prefer)? else {
                        return Ok(());
                    };
                    let mut read = self.attack_decision().recognition();
                    read.recognize_noble_phantasms = false;
                    let Some((cards, _)) = self.read_attack_state_for(&plan.party_ids, read)?
                    else {
                        return Ok(());
                    };
                    // No preparation action is executed during recovery. If
                    // the hand changed, never replay a stale physical slot.
                    if !same_cards(&plan.cards, &cards) {
                        self.emit_warn(screen, "重进后牌面已变，废弃原选卡顺序");
                        return Ok(());
                    }
                    plan.cards = cards;
                    plan.picks = fresh_picks;
                    let Some(current) = self.wait_editable(None)? else {
                        return Ok(());
                    };
                    before = current;
                }
                PickOutcome::Recover => {
                    self.fail_action(
                        screen,
                        "恢复选卡",
                        format!(
                            "已重进一次，仍未确认行动 {}，已补点={}",
                            selected_count + 1,
                            retried.contains(&slot)
                        ),
                    );
                    return Ok(());
                }
                PickOutcome::Stop => return Ok(()),
            }
        }
        self.fail_action(
            screen,
            "恢复选卡",
            "手牌选择持续变化，无法核对剩余卡牌".into(),
        );
        Ok(())
    }
}

fn next_pick(
    plan: &AttackRetryPlan,
    current: &Frame,
    blocked: &HashSet<Slot>,
    prefer_crit: bool,
) -> Option<Pick> {
    let eligible = |p: &Pick| {
        let slot = Slot::from(p);
        !current.selected(slot) && !blocked.contains(&slot)
    };
    plan.picks
        .iter()
        .find(|p| eligible(p))
        .cloned()
        .or_else(|| {
            replacement_command_card_picks_with_crit(&plan.picks, &plan.cards, prefer_crit)
                .into_iter()
                .find(eligible)
        })
}

fn same_cards(old: &[CommandCardMatch], new: &[CommandCardMatch]) -> bool {
    old.len() == new.len()
        && old.iter().all(|a| {
            new.iter().any(|b| {
                a.slot == b.slot
                    && a.suit == b.suit
                    && a.is_stunned == b.is_stunned
                    && a.servant_id.zip(b.servant_id).is_none_or(|(a, b)| a == b)
            })
        })
}

/// Keep each tap's observations local. A closing NP notice, a selection in
/// flight and a changed prefix must never authorize the original input again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PickAction {
    Wait,
    Observe,
    CloseNotice,
    Substitute,
    Retry,
    Recover,
    Submitted,
}

struct PickFeedback<'a> {
    before: &'a Frame,
    slot: Slot,
    retry: StepRetry,
    closing: bool,
    saw_marker: bool,
    changed: Option<Frame>,
    last: Observation,
    retry_at: Option<Duration>,
}

impl<'a> PickFeedback<'a> {
    fn new(before: &'a Frame, slot: Slot) -> Self {
        Self {
            before,
            slot,
            retry: StepRetry::new(before.frame.as_ref()),
            closing: false,
            saw_marker: false,
            changed: None,
            last: Observation::Unknown,
            retry_at: None,
        }
    }

    fn observe(&mut self, frame: Option<&Frame>, elapsed: Duration) -> PickAction {
        use PickAction::*;
        let Some(f) = frame else {
            self.retry.missing();
            self.changed = None;
            self.last = Observation::Unknown;
            return Wait;
        };
        self.last = f.after_pick(self.before, self.slot);
        if f.submitted() {
            return Submitted;
        }
        if self.closing {
            return if f.editable() && !f.selected(self.slot) {
                Substitute
            } else {
                Wait
            };
        }
        if f.np_unavailable
            && f.dialog == Some(true)
            && matches!(self.slot, Slot::Np(_))
            && !self.saw_marker
        {
            self.closing = true;
            return CloseNotice;
        }
        self.saw_marker |= f.selected(self.slot);
        if f.editable() && f.selected(self.slot) {
            return Observe;
        }
        if f.editable() && (self.saw_marker || !f.same_selection(self.before)) {
            // Require a repeat before treating a missing badge as an undo.
            if self
                .changed
                .as_ref()
                .is_some_and(|p| f.same_selection(p) && f.same_hand(p))
            {
                return Observe;
            }
            self.changed = Some(f.clone());
        } else {
            self.changed = None;
        }
        if self.retry.due(
            self.last,
            f.frame.as_ref(),
            elapsed,
            ATTACK_SCREEN_WAIT_TIMEOUT,
        ) {
            self.retry_at = Some(elapsed);
            self.retry.missing();
            return Retry;
        }
        if self.retry.still_unchanged()
            && elapsed >= ATTACK_SUBMISSION_STUCK_TIMEOUT
            && self
                .retry_at
                .is_some_and(|at| elapsed.saturating_sub(at) >= SKILL_ACTIVATION_START_TIMEOUT)
        {
            return Recover;
        }
        Wait
    }
}

enum PickOutcome {
    Observed(Frame),
    Unavailable(Frame),
    Submitted,
    Recover,
    Stop,
}

impl Runner {
    fn wait_editable(&mut self, after: Option<&SkillCursor>) -> AutomationResult<Option<Frame>> {
        let at = Instant::now();
        let mut cursor = after.cloned();
        while !self.is_cancelled() && at.elapsed() < SKILL_WAIT_TIMEOUT {
            if let Some(frame) = self.attack_observation(cursor.as_ref(), false)? {
                if frame.submitted() {
                    self.mark_hand_submitted(&[]);
                    return Ok(None);
                }
                if frame.editable() && (!frame.revealing || at.elapsed() >= Duration::from_secs(1))
                {
                    return Ok(Some(frame));
                }
                cursor = frame.frame;
            }
            thread::sleep(POLL);
        }
        if !self.is_cancelled() {
            self.fail_action(
                "Attack",
                "核对选卡界面",
                "未确认手牌可操作，未发送选卡输入".into(),
            );
        }
        Ok(None)
    }

    fn confirm_pick(
        &mut self,
        screen: &str,
        before: &Frame,
        slot: Slot,
        point: Point,
        retried: &mut HashSet<Slot>,
    ) -> AutomationResult<PickOutcome> {
        let start = Instant::now();
        let mut cursor = before.frame.clone();
        let mut feedback = PickFeedback::new(before, slot);
        while !self.is_cancelled() && start.elapsed() < SKILL_WAIT_TIMEOUT {
            thread::sleep(POLL);
            let fresh = self.attack_observation(cursor.as_ref(), false)?;
            if self.is_cancelled() || start.elapsed() >= SKILL_WAIT_TIMEOUT {
                break;
            }
            let action = feedback.observe(fresh.as_ref(), start.elapsed());
            let Some(frame) = fresh else { continue };
            cursor = frame.frame.clone();
            match action {
                PickAction::Submitted => return Ok(PickOutcome::Submitted),
                PickAction::Observe => return Ok(PickOutcome::Observed(frame)),
                PickAction::Substitute => return Ok(PickOutcome::Unavailable(frame)),
                PickAction::CloseNotice => {
                    self.emit_warn(screen, "宝具无法使用，关闭提示后核对已选手牌");
                    if self.is_cancelled() || !self.tap_at(screen, CANNOT_USE_NP_CLOSE_POINT) {
                        return Ok(PickOutcome::Stop);
                    }
                }
                PickAction::Retry if retried.insert(slot) => {
                    self.emit_warn(screen, "确认手牌和已选顺序未变，仅补点当前未选卡");
                    if self.is_cancelled() || !self.tap_at(screen, point) {
                        return Ok(PickOutcome::Stop);
                    }
                }
                PickAction::Recover => return Ok(PickOutcome::Recover),
                PickAction::Wait | PickAction::Retry => {}
            }
        }
        if !self.is_cancelled() {
            self.fail_action(
                screen,
                "确认选卡",
                format!(
                    "未确认 {slot:?} 选中结果，最后反馈={:?}，已补点={}，等待提示关闭={}",
                    feedback.last,
                    retried.contains(&slot),
                    feedback.closing
                ),
            );
        }
        Ok(PickOutcome::Stop)
    }
}

impl RetryIo for Runner {
    fn return_to_battle(&mut self, timeout: Duration) -> AutomationResult<bool> {
        if !self.return_from_attack_if_editable()? {
            return Ok(false);
        }
        battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
        if !self.wait_for_attack_button("Battle", timeout)?
            && !self.is_cancelled()
            && !self.wait_for_attack_button("Battle", timeout)?
        {
            self.emit_warn("Attack", "选卡重试返回 Battle 超时，稍后继续恢复");
            return Ok(false);
        }
        Ok(true)
    }

    fn reopen_attack(&mut self, _timeout: Duration) -> AutomationResult<bool> {
        if self.is_cancelled() || !self.tap_attack_button()? {
            return Ok(false);
        }
        if !self.ensure_battle_speed_level_two()? {
            self.emit_warn("Attack", "选卡重试等待指令卡画面稳定超时");
            return Ok(false);
        }
        Ok(true)
    }

    fn transition(&mut self, event: BattleFlowEvent) {
        self.transition_battle_flow(event);
    }

    fn battle(&self) -> &BattleState {
        &self.battle
    }

    #[cfg(dev)]
    fn decision_span(&self) -> tracing::Span {
        battle_span!(self, "battle.card_decision")
    }

    fn fail_missing_gauge(&mut self) {
        self.fail_action(
            "Attack",
            "重试时读取攻击前宝具条",
            "未找到重新识别的宝具条结果".into(),
        );
    }

    fn read_live_nps(&mut self) -> AutomationResult<Option<Vec<NoblePhantasmMatch>>> {
        if self.config.noble_phantasm_detection_mode == NoblePhantasmDetectionMode::Gauge {
            return self.read_noble_phantasm_gauges("Attack", false);
        }
        loop {
            let mut nps = match battle_step!(
                self,
                "battle.recognize_np",
                self.sidecar().find_noble_phantasms(None, None)
            )
            .recoverable()?
            {
                Ok(n) => n,
                Err(err) => {
                    self.fail_action("Attack", "重试时识别宝具卡", err.to_string());
                    return Ok(None);
                }
            };
            self.emit_np_recognition_diagnostics("Attack", &nps);
            apply_np_detection_mode(&mut nps, NoblePhantasmDetectionMode::Card);
            if np_card_read_complete(&nps) {
                return Ok(Some(nps));
            }
            if self.is_cancelled() {
                return Ok(None);
            }
            self.emit("Attack", "重试时宝具卡尚未识别完整，等待卡面稳定后重试");
            battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
        }
    }
}

impl Runner {
    pub(super) fn return_from_attack_if_editable(&mut self) -> AutomationResult<bool> {
        if self.wait_editable(None)?.is_none() || self.is_cancelled() {
            return Ok(false);
        }
        Ok(self.tap_at("Attack", ATTACK_SCREEN_RETURN))
    }
}

#[cfg(test)]
mod battle_simulation;
