//! Attack-card reads, taps, and stuck-selection recovery.

use super::*;

impl AttackRetryPlan {
    fn contains_np(&self) -> bool {
        self.picks
            .iter()
            .any(|pick| matches!(pick, Pick::Np { .. }))
    }

    pub(super) fn retry_nps(
        &self,
        read: impl FnOnce() -> AutomationResult<Option<Vec<NoblePhantasmMatch>>>,
    ) -> AutomationResult<Option<Vec<NoblePhantasmMatch>>> {
        if self.contains_np() {
            read()
        } else {
            Ok(Some(Vec::new()))
        }
    }
}

// A configured NP may already have been replaced by a command card on submission.
pub(super) fn should_sample_np_gauge(
    mode: NoblePhantasmDetectionMode,
    retry: Option<&AttackRetryPlan>,
    turn_requires_np: impl FnOnce() -> bool,
) -> bool {
    mode == NoblePhantasmDetectionMode::GaugeBeforeAttack
        && retry.map_or_else(turn_requires_np, AttackRetryPlan::contains_np)
}

impl Runner {
    /// Sample the Battle HUD before Attack and vote on each slot independently.
    fn read_noble_phantasm_gauges(&mut self) -> AutomationResult<Option<Vec<NoblePhantasmMatch>>> {
        loop {
            let started = self.now();
            let mut samples = Vec::new();

            loop {
                let sample = match battle_step!(
                    self,
                    "battle.recognize_np",
                    self.sidecar().find_battle_noble_phantasms(None, None)
                )
                .recoverable()?
                {
                    Ok(n) => n,
                    Err(err) => {
                        self.fail_action("Battle", "读取宝具数字", err.to_string());
                        return Ok(None);
                    }
                };

                samples.push(sample);

                if self.is_cancelled() {
                    return Ok(None);
                }
                if np_gauge_sample_window_complete(
                    self.now().duration_since(started),
                    samples.len(),
                ) {
                    break;
                }
                battle_step!(
                    self,
                    "battle.poll_wait",
                    thread::sleep(NP_GAUGE_SAMPLE_INTERVAL)
                );
            }

            let nps = aggregate_np_gauge_digit_samples(&samples);
            if np_gauge_digit_read_complete(&nps) {
                self.emit("Battle", &diagnostics::format_np_gauge_log(&nps, &samples));
                return Ok(Some(nps));
            }
            if self.is_cancelled() {
                return Ok(None);
            }
            self.emit("Battle", "宝具数字未识别完整，等待遮挡消失后重试");
            battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
        }
    }

    /// Every tap, including a retry, starts with a fresh gauge sample if needed.
    pub(in crate::runner) fn prepare_noble_phantasm_gauge_before_attack(
        &mut self,
        retry: Option<&AttackRetryPlan>,
    ) -> AutomationResult<bool> {
        self.battle.pre_attack_nps = None;
        if !should_sample_np_gauge(self.config.noble_phantasm_detection_mode, retry, || {
            self.current_attack_requires_np_recognition()
        }) {
            return Ok(true);
        }

        if !self.battle.pre_attack_np_warning_emitted {
            self.emit_warn(
                "Battle",
                "当前使用攻击前宝具条识别，从者台词可能遮挡识别结果，请关闭台词",
            );
            self.battle.pre_attack_np_warning_emitted = true;
        }
        let Some(nps) = self.read_noble_phantasm_gauges()? else {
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

        let mut pending: VecDeque<Pick> = picks.iter().cloned().collect();
        let mut replacements = replacement_command_card_picks_with_crit(
            picks,
            cards,
            self.config.prefer_higher_critical_chance,
        );
        while pending.len() < 3 {
            let Some(replacement) = replacements.pop_front() else {
                self.fail_action(screen, "补足选卡", "没有其他可用指令卡".into());
                return Ok(());
            };
            pending.push_back(replacement);
        }

        let mut selected_count = 0usize;
        let mut submitted_picks = Vec::with_capacity(3);
        while selected_count < 3 {
            self.check_stop()?;
            let Some(pick) = pending.pop_front() else {
                self.fail_action(screen, "补足选卡", "没有其他可用指令卡".into());
                return Ok(());
            };
            let is_np = matches!(&pick, Pick::Np { .. });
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
            if !self.tap_pick_with_stuck_selection_test(screen, point, selected_count) {
                return Ok(());
            }
            battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));

            if is_np {
                self.check_stop()?;
                let cannot_use_np = match self
                    .sidecar()
                    .find_element_by_name(None, ATTACK_SCREEN, CANNOT_USE_NP_CLOSE_BUTTON_ELEMENT)
                    .recoverable()?
                {
                    Ok(matched) => matched.found,
                    Err(err) => {
                        self.fail_action(screen, "检测宝具是否可用", err.to_string());
                        return Ok(());
                    }
                };
                if cannot_use_np {
                    self.emit_warn(screen, "宝具无法使用，关闭提示并改用其他指令卡");
                    if !self.tap_at(screen, CANNOT_USE_NP_CLOSE_POINT) {
                        return Ok(());
                    }
                    battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
                    let Some(replacement) = replacements.pop_front() else {
                        self.fail_action(screen, "替换无法使用的宝具", "没有其他可用指令卡".into());
                        return Ok(());
                    };
                    pending.push_back(replacement);
                    continue;
                }
            }

            submitted_picks.push(submitted_pick);
            selected_count += 1;
        }

        #[cfg(dev)]
        drop(submission);
        let transition =
            self.transition_battle_flow(BattleFlowEvent::AttackCardsSubmitted { at: self.now() });
        if transition.accepted {
            self.ensure_observed_party().submit_picks(&submitted_picks);
            #[cfg(dev)]
            self.battle_trace.record_submission(&submitted_picks);
        }
        self.last_attack_plan = Some(AttackRetryPlan {
            picks: submitted_picks,
            cards: cards.to_vec(),
            party_ids: *party_ids,
        });

        // Reset for next cycle
        self.battle.scene_config_used = false;
        Ok(())
    }

    /// Use the same readiness source for the initial hand and for stuck selections.
    pub(super) fn read_attack_nps(
        &mut self,
        retry: bool,
    ) -> AutomationResult<Option<Vec<NoblePhantasmMatch>>> {
        match self.config.noble_phantasm_detection_mode {
            NoblePhantasmDetectionMode::GaugeBeforeAttack => {
                let Some(mut nps) = self.battle.pre_attack_nps.take() else {
                    let (action, reason) = if retry {
                        ("重试时读取攻击前宝具条", "未找到重新识别的宝具条结果")
                    } else {
                        ("读取攻击前宝具条", "未找到攻击前缓存的宝具条识别结果")
                    };
                    self.fail_action("Attack", action, reason.into());
                    return Ok(None);
                };
                let slots = touko_candidates(&nps);
                if !slots.is_empty() {
                    match battle_step!(
                        self,
                        "battle.recognize_np",
                        self.sidecar().find_touko_np(&slots)
                    )
                    .recoverable()?
                    {
                        Ok(matches) => {
                            apply_touko_matches(&mut nps, &slots, &matches);
                            if !matches.is_empty() {
                                self.emit("Attack", "识别到苍崎橙子宝具，0% NP 可用");
                            }
                        }
                        Err(err) => self.emit_warn(
                            "Attack",
                            &format!("橙子宝具识别失败，沿用宝具条结果：{err}"),
                        ),
                    }
                }
                Ok(Some(nps))
            }
            NoblePhantasmDetectionMode::Card => loop {
                let nps = match battle_step!(
                    self,
                    "battle.recognize_np",
                    self.sidecar().find_noble_phantasms(None, None)
                )
                .recoverable()?
                {
                    Ok(n) => n,
                    Err(err) => {
                        let action = if retry {
                            "重试时识别宝具卡"
                        } else {
                            "识别宝具卡"
                        };
                        self.fail_action("Attack", action, err.to_string());
                        return Ok(None);
                    }
                };
                self.emit_np_recognition_diagnostics("Attack", &nps);
                if let Some(cards) = resolve_np_cards(nps) {
                    return Ok(Some(cards));
                }
                if self.is_cancelled() {
                    return Ok(None);
                }
                if retry {
                    self.emit("Attack", "重试时宝具卡尚未识别完整，等待卡面稳定后重试");
                    battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
                } else {
                    self.emit("Attack", "宝具卡尚未识别完整，等待卡面稳定后重试");
                    battle_step!(self, "battle.card_settle_wait", thread::sleep(ACTION_DELAY));
                }
            },
        }
    }

    /// Recover a chain whose three issued taps left the game on the Attack
    /// screen. The command-card hand is reused after returning to Battle, but
    /// NP readiness is re-read because the original result may be stale.
    pub(crate) fn recover_stuck_attack_selection(&mut self) -> AutomationResult<()> {
        if self.last_attack_plan.is_none() {
            self.emit_warn("Attack", "选卡未完成，但没有可复用的选卡记录");
            return Ok(());
        }
        #[cfg(dev)]
        self.battle_trace.begin_retry();
        #[cfg(dev)]
        let _retry = battle_span!(self, "battle.attack_retry").entered();

        self.emit_warn(
            "Attack",
            "选卡提交后仍停留在指令卡画面，返回并复用本轮选卡重试",
        );
        self.handle_attack_reentry(reentry::AttackReentryAction::ReturnToBattle)
    }

    /// A slow screen change may resume here on a later pass of the main loop.
    pub(super) fn resume_attack_retry(&mut self, screen: Screen) -> AutomationResult<()> {
        let Some(plan) = self.last_attack_plan.clone() else {
            self.emit_warn("Attack", "选卡未完成，但没有可复用的选卡记录");
            return Ok(());
        };
        if screen == Screen::Battle && !self.tap_attack_button_for_plan(Some(&plan))? {
            return Ok(());
        }
        if !self.wait_for_retry_attack_screen_stable(ATTACK_RETRY_NAVIGATION_TIMEOUT)? {
            self.emit_warn("Attack", "选卡重试等待指令卡画面稳定超时");
            return Ok(());
        }
        self.transition_battle_flow(BattleFlowEvent::AttackScreenDetected);
        battle_step!(
            self,
            "battle.poll_wait",
            self.run.control.wait_for_stop(ATTACK_RETRY_SCREEN_SETTLE)
        )?;

        let Some(nps) = plan.retry_nps(|| self.read_attack_nps(true))? else {
            return Ok(());
        };
        let retry_picks = battle_step!(
            self,
            "battle.card_decision",
            refresh_retry_picks_for_np_state(
                &plan.picks,
                &plan.cards,
                &nps,
                self.config.prefer_higher_critical_chance,
            )
        );
        if retry_picks.len() < 3 {
            self.fail_action(
                "Attack",
                "重试选卡",
                "宝具不可用且没有足够的指令卡补位".into(),
            );
            return Ok(());
        }
        self.emit("Attack", "指令卡画面已稳定，按当前可用状态重试选卡");
        self.tap_picks("Attack", &retry_picks, &plan.cards, &plan.party_ids)?;
        if !self.battle.awaiting_attack_resolution() {
            return Ok(());
        }

        self.confirm_retried_attack_submission()
    }

    fn wait_for_retry_attack_screen_stable(&mut self, timeout: Duration) -> AutomationResult<bool> {
        let started_at = self.now();
        let mut consecutive_attack_polls = 0u32;
        loop {
            self.check_stop()?;
            match self.sidecar().detect(None).recoverable()? {
                Ok(Screen::Attack) => {
                    consecutive_attack_polls += 1;
                    if consecutive_attack_polls >= ATTACK_RETRY_SCREEN_STABLE_POLLS {
                        return Ok(true);
                    }
                }
                Ok(_) | Err(_) => consecutive_attack_polls = 0,
            }
            self.check_stop()?;
            if self.now().duration_since(started_at) >= timeout {
                return Ok(false);
            }
            battle_step!(
                self,
                "battle.poll_wait",
                self.run.control.wait_for_stop(SKILL_POLL_INTERVAL)
            )?;
        }
    }

    fn confirm_retried_attack_submission(&mut self) -> AutomationResult<()> {
        let mut confirmation = RetryConfirmation::new(self.now());
        loop {
            self.check_stop()?;
            let screen = self.sidecar().detect(None).recoverable()?.ok();
            self.check_stop()?;
            let observed_at = self.now();
            match confirmation.observe(&mut self.battle, screen, observed_at) {
                RetryStatus::Confirmed => {
                    self.emit("Attack", "已确认重试选卡成功");
                    break;
                }
                RetryStatus::TimedOut => {
                    self.emit("Attack", "尚未确认离开指令卡画面，继续观察");
                    break;
                }
                RetryStatus::Waiting => {}
            }
            battle_step!(
                self,
                "battle.poll_wait",
                self.run.control.wait_for_stop(SKILL_POLL_INTERVAL)
            )?;
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
enum RetryStatus {
    Waiting,
    Confirmed,
    TimedOut,
}

struct RetryConfirmation {
    deadline: Instant,
    previous_non_attack: bool,
}

impl RetryConfirmation {
    fn new(now: Instant) -> Self {
        Self {
            deadline: now + ATTACK_RETRY_CONFIRMATION_TIMEOUT,
            previous_non_attack: false,
        }
    }

    fn observe(
        &mut self,
        battle: &mut BattleState,
        screen: Option<Screen>,
        now: Instant,
    ) -> RetryStatus {
        // Keep the last uninterrupted Attack interval for the main loop, even
        // when this confirmation window expires. A failed read is not an exit.
        battle.observe_attack_submission(screen, now);
        let non_attack = screen.is_some_and(|s| s != Screen::Attack);
        if non_attack && self.previous_non_attack {
            return RetryStatus::Confirmed;
        }
        self.previous_non_attack = non_attack;
        if now >= self.deadline {
            RetryStatus::TimedOut
        } else {
            RetryStatus::Waiting
        }
    }
}

#[cfg(test)]
mod tests;
