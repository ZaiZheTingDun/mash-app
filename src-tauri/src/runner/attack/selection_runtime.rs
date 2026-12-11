//! Attack-card reads, taps, and stuck-selection recovery.

use super::*;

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
        #[cfg(dev)]
        let decision = battle_span!(self, "battle.card_decision").entered();
        let mut used_card_slots: HashSet<u32> = HashSet::new();
        let mut used_np_slots: HashSet<u32> = HashSet::new();
        let mut picks: Vec<Pick> = Vec::with_capacity(3);
        let actionable_cards = actionable_command_cards(cards);

        if let Some(priority) = attack_priority_override {
            picks = pick_by_priority_with_crit(
                priority,
                &actionable_cards,
                nps,
                party_ids,
                party_supports,
                &mut used_card_slots,
                &mut used_np_slots,
                self.config.prefer_higher_critical_chance,
                self.config.command_code_mode,
                &mut |skip| self.emit_skipped_code(skip),
            );
        } else if let Some(priority) = attack_priority_for_current_scene(
            self.advanced_mode,
            self.battle.scene_config_used,
            &self.scenes,
            self.battle.current_scene_index,
            self.battle.current_turn_index,
        ) {
            picks = pick_by_priority_with_crit(
                priority,
                &actionable_cards,
                nps,
                party_ids,
                party_supports,
                &mut used_card_slots,
                &mut used_np_slots,
                self.config.prefer_higher_critical_chance,
                self.config.command_code_mode,
                &mut |skip| self.emit_skipped_code(skip),
            );
        } else {
            self.emit("Attack", "场景未变更，按默认顺序补位");
        }

        if picks.len() < 3 {
            fill_remaining(
                &mut picks,
                &actionable_cards,
                &mut used_card_slots,
                self.config.prefer_higher_critical_chance,
            );
        }
        if picks.len() < 3 {
            fill_remaining(
                &mut picks,
                cards,
                &mut used_card_slots,
                self.config.prefer_higher_critical_chance,
            );
        }

        if picks.is_empty() {
            self.emit("Attack", "未能选出任何卡，跳过");
            self.battle.scene_config_used = false;
            return Ok(());
        }

        #[cfg(dev)]
        drop(decision);
        self.tap_picks("Attack", &picks, cards, party_ids)?;
        Ok(())
    }

    fn command_code_log(&self, id: u32, outcome: CommandCodeOutcome, suit: Option<String>) -> CommandCodeLog {
        use crate::commands::catalog::{load_command_codes, CommandCodeCatalog};

        let root = crate::paths::app_assets_dir(&self.app_handle).ok();
        let name = root.as_ref().and_then(|assets| {
            let catalog = self.command_code_catalog.get_or_init(|| load_command_codes(assets, self.server));
            match catalog {
                CommandCodeCatalog::Ready { entries } => entries.iter()
                    .find(|entry| entry.id == id)
                    .map(|entry| entry.name.clone()),
                _ => None,
            }
        });
        let icon_path = root.map(|assets|
            assets.join("icons/command-codes").join(self.server.dir_token()).join(format!("{id}.png")));
        CommandCodeLog { id, name, outcome, icon_path, suit }
    }

    pub(crate) fn emit_skipped_code(&self, skip: SkippedCode) {
        let message = format!("{}：纹章 #{} 未命中，严格模式跳过", skip.source, skip.id);
        self.emit_attack(&message, AttackLogMeta {
            command_code: Some(self.command_code_log(skip.id, CommandCodeOutcome::StrictSkip, skip.suit)),
            front_servant_ids: [None; 3],
            candidate_servant_ids: None,
            command_cards: None,
            ready_np_slots: None,
            selected_pick: None,
        });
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
            let Some(pick) = pending.pop_front() else {
                self.fail_action(screen, "补足选卡", "没有其他可用指令卡".into());
                return Ok(());
            };
            let is_np = matches!(&pick, Pick::Np { .. });
            let submitted_pick = pick.clone();
            let command_code = match &pick {
                Pick::Card { code_match: Some((id, outcome)), suit, .. } =>
                    Some(self.command_code_log(*id, *outcome, suit.clone())),
                _ => None,
            };
            let (mut msg, point, selected_pick) = match pick {
                Pick::Card {
                    slot,
                    point,
                    servant_id,
                    suit,
                    from_priority, ..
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
                let reason = if code.outcome == CommandCodeOutcome::Matched { "命中纹章" } else { "纹章未命中，按颜色补选" };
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

        self.last_attack_plan = Some(AttackRetryPlan {
            picks: submitted_picks,
            cards: cards.to_vec(),
            party_ids: *party_ids,
        });
        #[cfg(dev)]
        drop(submission);
        let transition = self
            .transition_battle_flow(BattleFlowEvent::AttackCardsSubmitted { at: Instant::now() });
        #[cfg(dev)]
        if transition.accepted {
            if let Some(plan) = &self.last_attack_plan {
                self.battle_trace.record_submission(&plan.picks);
            }
        }
        #[cfg(not(dev))]
        let _ = transition;

        // Reset for next cycle
        self.battle.scene_config_used = false;
        Ok(())
    }

    fn read_noble_phantasms_for_retry(
        &mut self,
    ) -> AutomationResult<Option<Vec<NoblePhantasmMatch>>> {
        Ok(match self.config.noble_phantasm_detection_mode {
            NoblePhantasmDetectionMode::Card => loop {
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
            },
            NoblePhantasmDetectionMode::Gauge => {
                self.read_noble_phantasm_gauges("Attack", false)?
            }
            NoblePhantasmDetectionMode::GaugeBeforeAttack => {
                let nps = self.battle.pre_attack_nps.clone();
                if nps.is_none() {
                    self.fail_action(
                        "Attack",
                        "重试时读取攻击前宝具条",
                        "未找到重新识别的宝具条结果".into(),
                    );
                }
                nps
            }
        })
    }

    /// Recover a chain whose three issued taps left the game on the Attack
    /// screen. The command-card hand is reused after returning to Battle, but
    /// NP readiness is re-read because the original result may be stale.
    pub(crate) fn recover_stuck_attack_selection(&mut self) -> AutomationResult<()> {
        let Some(plan) = self.last_attack_plan.clone() else {
            self.emit_warn("Attack", "选卡未完成，但没有可复用的选卡记录");
            return Ok(());
        };
        #[cfg(dev)]
        self.battle_trace.begin_retry();
        #[cfg(dev)]
        let _retry = battle_span!(self, "battle.attack_retry").entered();

        self.emit_warn(
            "Attack",
            "选卡提交后仍停留在指令卡画面，返回并复用本轮选卡重试",
        );
        if !self.tap_at("Attack", ATTACK_SCREEN_RETURN) {
            return Ok(());
        }
        battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
        if !self.wait_for_attack_button("Battle", ATTACK_RETRY_NAVIGATION_TIMEOUT)? {
            self.emit_warn("Attack", "选卡重试返回 Battle 超时，稍后继续恢复");
            return Ok(());
        }

        self.transition_battle_flow(BattleFlowEvent::BattleActionable);
        if !self.tap_attack_button()? {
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
            thread::sleep(ATTACK_RETRY_SCREEN_SETTLE)
        );

        let Some(nps) = self.read_noble_phantasms_for_retry()? else {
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
        self.emit("Attack", "指令卡画面已稳定，已重新识别宝具状态并重试选卡");
        self.tap_picks("Attack", &retry_picks, &plan.cards, &plan.party_ids)?;
        if !self.battle.awaiting_attack_resolution() {
            return Ok(());
        }

        Ok(
            if self.confirm_retried_attack_submission(ATTACK_SUBMISSION_STUCK_TIMEOUT)? {
                self.emit("Attack", "已确认重试选卡成功");
            } else {
                self.emit_warn("Attack", "重试选卡后仍未离开指令卡画面，将再次恢复");
            },
        )
    }

    fn wait_for_retry_attack_screen_stable(&mut self, timeout: Duration) -> AutomationResult<bool> {
        let started_at = Instant::now();
        let mut consecutive_attack_polls = 0u32;
        loop {
            if self.is_cancelled() {
                return Ok(false);
            }
            match self.sidecar().detect(None).recoverable()? {
                Ok(Screen::Attack) => {
                    consecutive_attack_polls += 1;
                    if consecutive_attack_polls >= ATTACK_RETRY_SCREEN_STABLE_POLLS {
                        return Ok(true);
                    }
                }
                Ok(_) | Err(_) => consecutive_attack_polls = 0,
            }
            if started_at.elapsed() >= timeout {
                return Ok(false);
            }
            battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_POLL_INTERVAL));
        }
    }

    fn confirm_retried_attack_submission(&mut self, timeout: Duration) -> AutomationResult<bool> {
        let started_at = Instant::now();
        let mut consecutive_non_attack_polls = 0u32;
        loop {
            if self.is_cancelled() {
                return Ok(false);
            }
            match self.sidecar().detect(None).recoverable()? {
                Ok(Screen::Attack) => consecutive_non_attack_polls = 0,
                Ok(_) => {
                    consecutive_non_attack_polls += 1;
                    if consecutive_non_attack_polls >= 2 {
                        return Ok(true);
                    }
                }
                Err(_) => consecutive_non_attack_polls = 0,
            }
            if started_at.elapsed() >= timeout {
                return Ok(false);
            }
            battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_POLL_INTERVAL));
        }
    }
}
