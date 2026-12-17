//! Attack-card reads, taps, and stuck-selection recovery.

use super::controls::{Slot, POLL};
use super::*;
use crate::runner::feedback::{Observation, StepRetry};
use crate::screen::{AttackObservation as Frame, SkillCursor};

/// Keep navigation and sampling replaceable while sharing the actual retry
/// transitions and the decision about which NP reading to use.
trait RetryIo {
    fn return_to_battle(&mut self, timeout: Duration) -> AutomationResult<bool>;
    fn reopen_attack(&mut self) -> AutomationResult<bool>;
    fn transition(&mut self, event: BattleFlowEvent);
    fn read_live_nps(&mut self) -> AutomationResult<Option<Vec<NoblePhantasmMatch>>>;
    fn battle(&self) -> &BattleState;
    fn fail_missing_gauge(&mut self);
    #[cfg(dev)]
    fn decision_span(&self) -> tracing::Span;
}

fn reopen_for_retry(io: &mut impl RetryIo) -> AutomationResult<bool> {
    if io.battle().awaiting_attack_resolution() {
        return Ok(false);
    }
    if !io.return_to_battle(ATTACK_RETRY_NAVIGATION_TIMEOUT)? {
        return Ok(false);
    }
    io.transition(BattleFlowEvent::BattleActionable);
    if !io.reopen_attack()? {
        return Ok(false);
    }
    io.transition(BattleFlowEvent::AttackScreenDetected);
    Ok(true)
}

fn prepare_retry(
    io: &mut impl RetryIo,
    plan: &AttackPlan,
    mode: NoblePhantasmDetectionMode,
    prefer_crit: bool,
) -> AutomationResult<Option<Vec<Pick>>> {
    if !reopen_for_retry(io)? {
        return Ok(None);
    }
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

impl BattleState {
    fn take_attack_turn(&mut self, first: &Frame) -> Option<AttackTurn> {
        let turn = self.attack_turn.take()?;
        // Check the artwork before the first pick moves any portraits.
        // Both reads may see the same snapshot on a slow stream.
        let dealt = turn.dealt.as_ref()?;
        let (a, b) = (dealt.frame.as_ref()?, first.frame.as_ref()?);
        (a.stream_id == b.stream_id
            && a.frame_id <= b.frame_id
            && first.same_selection(dealt)
            && first.same_hand(dealt))
        .then_some(turn)
    }
}

impl Runner {
    /// One policy for both the original hand and a hand reopened after a
    /// missed pick. Never merge readings across windows, modes or hands.
    pub(super) fn read_current_nps(
        &mut self,
        screen: &str,
        mode: NoblePhantasmDetectionMode,
    ) -> AutomationResult<Option<Vec<NoblePhantasmMatch>>> {
        use NoblePhantasmDetectionMode::*;
        let started = Instant::now();
        let mut attempts = 0;
        while !self.is_cancelled() {
            attempts += 1;
            let window = Instant::now();
            let mut samples = Vec::new();
            let nps = loop {
                let read = battle_step!(
                    self,
                    "battle.recognize_np",
                    if mode == GaugeBeforeAttack {
                        self.sidecar().find_battle_noble_phantasms(None, None)
                    } else {
                        self.sidecar().find_noble_phantasms(None, None)
                    }
                )
                .recoverable()?;
                if self.is_cancelled() {
                    return Ok(None);
                }
                let sample = match read {
                    Ok(nps) => nps,
                    Err(error) => {
                        if samples.is_empty() && attempts == 1 {
                            self.emit_warn(screen, &format!("宝具读取暂时失败，重新采样：{error}"));
                        }
                        Vec::new()
                    }
                };
                if mode == Card {
                    break sample;
                }
                // Failed reads count towards the end of the sampling window
                // but never contribute a vote for any slot.
                samples.push(sample);
                if np_gauge_sample_window_complete(window.elapsed(), samples.len()) {
                    break if mode == GaugeBeforeAttack {
                        aggregate_np_gauge_digit_samples(&samples)
                    } else {
                        aggregate_np_gauge_samples(&samples)
                    };
                }
                battle_step!(
                    self,
                    "battle.poll_wait",
                    thread::sleep(NP_GAUGE_SAMPLE_INTERVAL)
                );
                if self.is_cancelled() {
                    return Ok(None);
                }
            };
            self.emit_np_recognition_diagnostics(screen, &nps);
            if let Some(known) = usable_np_read(nps, mode, attempts, started.elapsed()) {
                if known.len() < 3 {
                    self.emit_warn(
                        screen,
                        &format!(
                            "宝具读数仍不完整，仅使用已确认的 {} 个槽位，其余位置由普通卡补足",
                            known.len()
                        ),
                    );
                }
                return Ok(Some(known));
            }
            self.emit(screen, "宝具读数不完整，等待遮挡消失后重试");
            battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
        }
        Ok(None)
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
        let Some(nps) =
            self.read_current_nps("Battle", NoblePhantasmDetectionMode::GaugeBeforeAttack)?
        else {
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
        self.submit_attack_plan(
            screen,
            AttackPlan {
                scene_index: self.battle.current_scene_index,
                picks: picks.to_vec(),
                cards: cards.to_vec(),
                party_ids: *party_ids,
            },
        )
    }

    pub(super) fn submit_attack_plan(
        &mut self,
        screen: &str,
        mut plan: AttackPlan,
    ) -> AutomationResult<()> {
        #[cfg(dev)]
        let submission = battle_span!(self, "battle.submit_cards").entered();
        if plan.picks.is_empty() {
            self.emit(screen, "未能选出任何卡，跳过");
            self.battle.scene_config_used = false;
            return Ok(());
        }

        let mut retried = HashSet::new();
        let mut unavailable = HashSet::new();
        let mut history: Vec<Pick> = Vec::new();
        let Some(mut before) = self.wait_editable(None)? else {
            return Ok(());
        };
        let mut turn = self.battle.take_attack_turn(&before);

        // Bounded even if someone is also tapping the game and repeatedly
        // changing their selection. Reconcile from the actual badges each time.
        for _ in 0..12 {
            if self.is_cancelled() {
                return Ok(());
            }
            // The editable pair before the last tap carries its own HUD.
            // A subsequent confirmation frame may already show the next wave.
            if !self.advanced_mode && before.badges.len() == 2 {
                self.battle.align_takeover_scene(before.scene);
            }
            if plan.scene_index != self.battle.current_scene_index {
                // A late wave changes the party, recognition mode and priority
                // together. Preserve actual taps and the per-slot retry budget.
                let Some(fresh) = self.read_normal_plan()? else {
                    return Ok(());
                };
                let Some(mut current) = self.wait_editable(before.frame.as_ref())? else {
                    return Ok(());
                };
                if !same_editable_command_hand(&before, &current) {
                    self.emit_warn(screen, "重新识别期间已选槽位或手牌变化，重新核对当前选卡");
                    return Ok(());
                }
                retain_pair_hud(&mut current, &before);
                plan = fresh;
                before = current;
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
                        servant_id: plan.party_ids.get(slot as usize).copied().flatten(),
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
                        front_servant_ids: plan.party_ids,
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
            let outcome =
                self.confirm_pick(screen, &before, slot, point, &mut retried, turn.as_ref())?;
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
                PickOutcome::Submitted(slots) => {
                    let slots = slots.or_else(|| before.nps_after_last_pick(slot));
                    history.push(submitted_pick);
                    #[cfg(dev)]
                    drop(submission);
                    self.mark_hand_submitted(&history, slots);
                    return Ok(());
                }
                PickOutcome::Recover if !self.battle.selection_return_used => {
                    self.battle.selection_return_used = true;
                    #[cfg(dev)]
                    self.battle_trace.begin_retry();
                    self.emit_warn(screen, "确认选卡仍可编辑，返回并重新核对本轮牌面");
                    let Some(fresh) = self.recover_attack_plan(screen, plan)? else {
                        return Ok(());
                    };
                    plan = fresh;
                    let Some(current) = self.wait_editable(None)? else {
                        return Ok(());
                    };
                    turn = self.battle.take_attack_turn(&current);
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
    plan: &AttackPlan,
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

/// Carry only previously observed HUD values across a verified re-read.
/// A conflicting wave or turn must not inherit evidence from an older frame.
fn retain_pair_hud(current: &mut Frame, earlier: &Frame) {
    if earlier.badges.len() != 2
        || earlier.scene.is_none()
        || current
            .scene
            .zip(earlier.scene)
            .is_some_and(|(a, b)| a != b)
        || current.turn.zip(earlier.turn).is_some_and(|(a, b)| a != b)
    {
        return;
    }
    current.scene = current.scene.or(earlier.scene);
    current.turn = current.turn.or(earlier.turn);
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

/// After the last tap a slow stream may skip the entire chain. Never
/// interpret a bare Battle screen (also visible after Back) as a turn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HandExit {
    Result(Screen),
    Wave(u32),
    Turn(u32),
}

fn confirmed_destination(
    before: &Frame,
    current: &Frame,
    entry: Option<&AttackTurn>,
) -> Option<HandExit> {
    if before.badges.len() != 2
        || current.return_visible
        || current.upright
        || !current.badges.is_empty()
        || current.dialog != Some(false)
    {
        return None;
    }
    let screen = current.exit_screen.as_deref()?.parse::<Screen>().ok()?;
    if is_battle_result_screen(screen) {
        return Some(HandExit::Result(screen));
    }
    if screen != Screen::Battle
        || current.attack != Some(true)
        || current.menu != Some(true)
        || current.battle_dialog != Some(false)
    {
        return None;
    }
    let ((wave, total), (next, count)) = before.scene.zip(current.scene)?;
    if wave == 0 || count != total || next > count {
        return None;
    }
    if next == wave.checked_add(1)? {
        return Some(HandExit::Wave(next));
    }
    let old = before.turn.or_else(|| {
        let hud = entry?;
        let (a, b) = before.frame.as_ref().zip(current.frame.as_ref())?;
        (hud.scene == (wave, total)
            && hud.tap.stream_id == a.stream_id
            && a.stream_id == b.stream_id
            && a.frame_id < b.frame_id)
            .then_some(hud.turn)
    })?;
    let turn = current.turn?;
    (next == wave && old > 0 && turn == old.checked_add(1)?).then_some(HandExit::Turn(turn))
}

struct PickFeedback<'a> {
    before: &'a Frame,
    late_pair: Option<Frame>,
    entry: Option<&'a AttackTurn>,
    slot: Slot,
    retry: StepRetry,
    closing: bool,
    marked: Option<Frame>,
    changed: Option<Frame>,
    last: Observation,
    retry_at: Option<Duration>,
    exit: Option<(HandExit, SkillCursor)>,
    awaiting_exit: bool,
}

impl<'a> PickFeedback<'a> {
    fn new(before: &'a Frame, slot: Slot) -> Self {
        Self {
            before,
            late_pair: None,
            entry: None,
            slot,
            retry: StepRetry::new(before.frame.as_ref()),
            closing: false,
            marked: None,
            changed: None,
            last: Observation::Unknown,
            retry_at: None,
            exit: None,
            awaiting_exit: false,
        }
    }

    fn timeout(&self) -> Duration {
        if self.awaiting_exit {
            SKILL_WAIT_TIMEOUT * 3
        } else {
            SKILL_WAIT_TIMEOUT
        }
    }

    fn observe(&mut self, frame: Option<&Frame>, elapsed: Duration) -> PickAction {
        use PickAction::*;
        let last_exit = self.exit.take();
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
        // A missed third tap can leave the same pair readable for several
        // seconds. Save its first usable HUD, never an exit or a new hand.
        if self.before.badges.len() == 2
            && self.before.scene.is_none()
            && self.late_pair.is_none()
            && f.scene.is_some_and(|(m, n)| (1..=n).contains(&m))
            && self.last == Observation::Unchanged
            && self.retry.cursor().is_some_and(|last| {
                f.frame
                    .as_ref()
                    .is_some_and(|c| c.stream_id == last.stream_id && c.frame_id > last.frame_id)
            })
        {
            self.late_pair = Some(f.clone());
        }
        // Long NP chains may outlast a normal tap. A missing hand buys
        // read-only time to observe the outcome, never an extra tap.
        self.awaiting_exit = self.before.badges.len() == 2
            && !f.upright
            && !f.return_visible
            && f.badges.is_empty()
            && f.dialog == Some(false);
        if let Some((destination, cursor)) = confirmed_destination(
            self.late_pair.as_ref().unwrap_or(self.before),
            f,
            self.entry,
        )
        .zip(f.frame.as_ref())
        {
            if last_exit.is_some_and(|(previous, frame)| {
                previous == destination
                    && frame.stream_id == cursor.stream_id
                    && frame.frame_id < cursor.frame_id
            }) {
                return Submitted;
            }
            self.exit = Some((destination, cursor.clone()));
        }
        if elapsed >= SKILL_WAIT_TIMEOUT {
            return Wait;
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
            && self.marked.is_none()
        {
            self.closing = true;
            return CloseNotice;
        }
        if f.selected(self.slot) {
            if f.editable() && f.retains_selection(self.before) {
                return Observe;
            }
            self.marked = Some(f.clone());
        }
        if f.editable() && (self.marked.is_some() || !f.same_selection(self.before)) {
            // While the third ring appears, one of the three badges may be
            // missed. If the underlying art is unchanged, wait for the chain
            // rather than tapping a possibly selected card.
            let final_pick = self.before.badges.len() == 2;
            let lost_ring = self.marked.as_ref().is_some_and(|marked| {
                f.lost_mark_on_unchanged_art(self.before) || f.lost_mark_on_unchanged_art(marked)
            });
            if (!final_pick || (elapsed >= ACTION_DELAY && !lost_ring))
                && self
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
    Submitted(Option<Vec<usize>>),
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
                    self.mark_hand_submitted(&[], frame.submitted_nps());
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

    fn recover_attack_plan(
        &mut self,
        screen: &str,
        mut plan: AttackPlan,
    ) -> AutomationResult<Option<AttackPlan>> {
        // The HUD may have appeared only *after* the one allowed retry.
        // Reopening now samples gauges for the newly identified wave.
        if plan.scene_index != self.battle.current_scene_index {
            if !reopen_for_retry(self)? {
                return Ok(None);
            }
            return self.read_normal_plan();
        }
        let mode = self.config.noble_phantasm_detection_mode;
        let prefer = self.config.prefer_higher_critical_chance;
        let Some(fresh_picks) = prepare_retry(self, &plan, mode, prefer)? else {
            return Ok(None);
        };
        let mut read = self.attack_decision().recognition();
        read.recognize_noble_phantasms = false;
        let Some((cards, _)) = self.read_attack_state_for(&plan.party_ids, read)? else {
            return Ok(None);
        };
        // No preparation action is executed during recovery. If
        // the hand changed, never replay a stale physical slot.
        if !same_cards(&plan.cards, &cards) {
            self.emit_warn(screen, "重进后牌面已变，废弃原选卡顺序");
            return Ok(None);
        }
        plan.cards = cards;
        plan.picks = fresh_picks;
        Ok(Some(plan))
    }

    fn confirm_pick(
        &mut self,
        screen: &str,
        before: &Frame,
        slot: Slot,
        point: Point,
        retried: &mut HashSet<Slot>,
        entry: Option<&AttackTurn>,
    ) -> AutomationResult<PickOutcome> {
        let start = self.now();
        let mut cursor = before.frame.clone();
        let sent_scene = self.battle.current_scene_index;
        let mut feedback = PickFeedback::new(before, slot);
        feedback.entry = entry;
        while !self.is_cancelled() && self.now() - start < feedback.timeout() {
            self.sleep(POLL);
            let fresh = self.attack_snapshot(cursor.as_ref(), false, before.badges.len() == 2)?;
            let elapsed = self.now() - start;
            if self.is_cancelled() || elapsed >= feedback.timeout() {
                break;
            }
            let action = feedback.observe(fresh.as_ref(), elapsed);
            if !self.advanced_mode && self.battle.last_screen_scene.is_none() {
                if let Some(pair) = &feedback.late_pair {
                    self.battle.align_takeover_scene(pair.scene);
                }
            }
            let Some(frame) = fresh else { continue };
            cursor = frame.frame.clone();
            match action {
                PickAction::Submitted => return Ok(PickOutcome::Submitted(frame.submitted_nps())),
                PickAction::Observe => return Ok(PickOutcome::Observed(frame)),
                PickAction::Substitute => return Ok(PickOutcome::Unavailable(frame)),
                PickAction::CloseNotice => {
                    self.emit_warn(screen, "宝具无法使用，关闭提示后核对已选手牌");
                    if self.is_cancelled() || !self.tap_at(screen, CANNOT_USE_NP_CLOSE_POINT) {
                        return Ok(PickOutcome::Stop);
                    }
                }
                PickAction::Retry if retried.insert(slot) => {
                    if self.battle.current_scene_index != sent_scene {
                        // Only the confirmed retry authorizes another input.
                        // Let the outer loop choose it under the corrected plan.
                        let mut frame = frame;
                        if let Some(pair) = &feedback.late_pair {
                            if same_editable_command_hand(pair, &frame) {
                                retain_pair_hud(&mut frame, pair);
                            }
                        }
                        return Ok(PickOutcome::Observed(frame));
                    }
                    self.emit_warn(screen, "确认手牌和已选槽位未变，仅补点当前未选卡");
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
        if !self.wait_for_attack_button("Battle", timeout)? {
            if !self.is_cancelled() {
                self.emit_warn("Attack", "等待返回战斗界面超时，尚未提交本轮攻击");
            }
            return Ok(false);
        }
        Ok(true)
    }

    fn reopen_attack(&mut self) -> AutomationResult<bool> {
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
        self.read_current_nps("Attack", self.config.noble_phantasm_detection_mode)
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
