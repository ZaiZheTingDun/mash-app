//! Device-facing attack flow orchestration.
//!
//! Selection and condition policies remain in the parent module; this module
//! owns screen reads, taps, retries, and battle-state transitions.

use super::*;

impl Runner {
    fn capture_unrecognized_critical_chance_screenshot(&mut self) -> AutomationResult<PathBuf> {
        let dir = unrecognized_critical_chance_screenshot_dir_in_root(&crate::profile_data_dir(
            &self.app_handle,
        ));
        std::fs::create_dir_all(&dir).context("创建暴击率识别截图目录失败")?;
        let path = dir.join(unrecognized_critical_chance_screenshot_filename(
            std::time::SystemTime::now(),
            self.run.completed_runs(),
        ));
        let jpeg = self
            .sidecar()
            .get_frame_jpeg(0.0)
            .context("获取暴击率识别视频帧失败")?;
        std::fs::write(&path, jpeg).context("写入暴击率识别截图失败")?;
        Ok(path)
    }

    pub(crate) fn execute_next_grand_turn_skills(
        &mut self,
        scene: &AdvancedBattleScene,
    ) -> AutomationResult<bool> {
        let scene_index = self.battle.current_scene_index;
        let (startup_done, completed_turn_count) = {
            let progress = self.battle.grand_progress();
            (progress.started(), progress.prepared_turns)
        };
        // Startup is normally driven from the Battle branch, but a scene whose
        // startup had to be decided on the Attack screen can still reach here
        // with the flag unset. Run the auto plan for Turn 1 instead of
        // stalling the whole fight.
        let takeover_turn_index = if startup_done {
            completed_turn_count
        } else {
            0
        };
        if self.grand_takeover_for_turn(scene_index, takeover_turn_index) {
            if !self.execute_grand_takeover_skills(takeover_turn_index)? {
                return Ok(false);
            }
            let controls = scene.control_actions.len();
            let progress = self.battle.grand_progress_mut();
            progress.controls = controls;
            progress.startup_controls = Some(controls);
            progress.prepared_turns = takeover_turn_index + 1;
            return Ok(true);
        }
        let progress = self.battle.grand_progress();
        let Some((turn_number, turn_actions)) = progress.next_turn(scene) else {
            return Ok(true);
        };
        let active_actions = progress.active_actions(scene);
        let (resolved_actions, _) = self.advanced_actions_and_members_after(
            active_actions.into_iter(),
            turn_actions.iter().cloned(),
        );

        if !resolved_actions.is_empty() {
            self.emit("Battle", &format!("执行 Turn {turn_number} 技能"));
            let turn = super::advanced_runtime::grand_preparation_turn(
                format!("{}_turn_{turn_number}", scene.id),
                resolved_actions,
            );
            if !self.execute_turn_skills(&turn)? {
                return Ok(false);
            }
        }

        self.battle.grand_progress_mut().prepared_turns = turn_number;
        Ok(true)
    }

    pub(crate) fn prepare_grand_startup_before_attack(
        &mut self,
        scene: &AdvancedBattleScene,
    ) -> AutomationResult<bool> {
        if self.battle.grand_progress().started() {
            return Ok(true);
        }
        let scene_index = self.battle.current_scene_index;
        if self.grand_takeover_for_turn(scene_index, 0) {
            let controls = scene.control_actions.len();
            let progress = self.battle.grand_progress_mut();
            progress.controls = controls;
            progress.startup_controls = Some(controls);
            progress.prepared_turns = 1;
            if !self.execute_grand_takeover_skills(0)? {
                return Ok(false);
            }
            self.emit("Battle", "自动战斗接管：Turn 1 技能完成，进入自动战斗");
            return Ok(true);
        }
        let (prep_turn, _) =
            self.prepare_grand_startup(scene, super::advanced_runtime::StartupRoute::BeforeAttack);
        if prep_turn.preparation_actions.is_empty() {
            return Ok(true);
        }
        if !self.execute_turn_skills(&prep_turn)? {
            return Ok(false);
        }
        self.emit("Battle", "Turn 1 技能完成，进入自动战斗");
        Ok(true)
    }

    pub(crate) fn handle_attack(&mut self) -> AutomationResult<()> {
        if !battle_step!(
            self,
            "battle.speed_check",
            self.ensure_battle_speed_level_two()
        )? {
            return Ok(());
        }

        let auto_takeover = self.auto_takeover_for_current_state()
            || (self.advanced_mode && self.grand_takeover_for_current_attack());
        if auto_takeover {
            // Takeover owns this turn: the profile's card, NP and target
            // policy replaces the configured strategy, so command-card
            // owners are not needed for the selection.
            let party_ids = self.auto_attack_party_ids();
            let mut read = self.attack_decision().recognition();
            read.recognize_command_cards = false;
            read.tolerate_missing_owners = true;
            read.ids.clear();
            read.recognize_noble_phantasms = self.current_attack_requires_np_recognition();
            let Some((cards, nps)) = self.read_attack_state_for(&party_ids, read)? else {
                return Ok(());
            };
            self.pick_and_tap_auto(&cards, &nps)?;
            return Ok(());
        }

        let decision = self.attack_decision();
        let read = decision.recognition();
        let preferences = decision.preferences;
        let current_turn = match decision.rules {
            AttackRules::Normal(turn) => turn.cloned(),
            AttackRules::Advanced { scene, strategy } => {
                let (party_ids, party_supports) = scene
                    .filter(|_| strategy.is_some())
                    .map(|scene| self.advanced_current_frontline(scene))
                    .unwrap_or_else(|| {
                        frontline_party_ids_and_supports(&frontline_party_members(
                            &self.build_full_party_members(),
                        ))
                    });
                let plan = super::advanced_runtime::AdvancedPlan {
                    scene: scene.cloned(),
                    strategy: strategy.cloned(),
                    preferences,
                };
                let Some((cards, nps)) = self.read_attack_state_for(&party_ids, read)? else {
                    return Ok(());
                };
                return self.handle_advanced_attack(plan, cards, nps, party_ids, party_supports);
            }
        };
        let party_members = self.normal_current_party_members();
        let (party_ids, party_supports) = frontline_party_ids_and_supports(&party_members);
        let Some((cards, nps)) = self.read_attack_state_for(&party_ids, read)? else {
            return Ok(());
        };
        Ok(
            match current_turn
                .as_ref()
                .map(|turn| turn.attack_mode)
                .unwrap_or_default()
            {
                AttackMode::Normal => {
                    self.emit("Attack", "普通模式：按配置的攻击优先级选卡");
                    self.pick_and_tap_attack_cards(
                        &cards,
                        &nps,
                        &party_ids,
                        &party_supports,
                        current_turn
                            .as_ref()
                            .map(|turn| turn.attack_priority.as_slice()),
                    )?;
                }
                AttackMode::Critical => {
                    let strategy = current_turn
                        .as_ref()
                        .map(|turn| &turn.critical_strategy)
                        .cloned()
                        .unwrap_or_default();
                    let (picks, summary) = battle_step!(
                        self,
                        "battle.card_decision",
                        choose_critical_picks(&cards, &party_members, &strategy)
                    );
                    let selection = match summary.bonus {
                        Some(CriticalBonusType::MightyChain) => "精湛连携 +20% 暴击率",
                        Some(CriticalBonusType::QuickChain) => "迅击连携 +20% 暴击率",
                        Some(CriticalBonusType::QuickFirst) => "首张迅击 +20% 暴击率",
                        None => match summary.chain {
                            Some(CriticalChainType::Buster) => "力击连携",
                            Some(CriticalChainType::Arts) => "技击连携",
                            _ => "无额外暴击率加成",
                        },
                    };
                    self.emit(
                        "Attack",
                        &format!(
                            "暴击模式：{selection}，成员顺序 {}",
                            if summary.owner_labels.is_empty() {
                                "待补位".into()
                            } else {
                                summary.owner_labels.join(" → ")
                            }
                        ),
                    );
                    if summary.relaxed_alternation {
                        self.emit_warn(
                            "Attack",
                            &format!(
                                "暴击模式因{}，放宽相邻成员限制并补足选卡",
                                summary.relaxed_reason.unwrap_or("无法确认可交错的三张卡")
                            ),
                        );
                    }
                    self.tap_picks("Attack", &picks, &cards, &party_ids)?;
                }
                AttackMode::Advanced => {
                    let strategy = current_turn
                        .as_ref()
                        .map(|turn| &turn.advanced_card_strategy)
                        .cloned()
                        .unwrap_or_default();
                    let (picks, matched_rule) = battle_step!(
                        self,
                        "battle.card_decision",
                        choose_ordinary_advanced_picks_with_crit(
                            &cards,
                            &nps,
                            &party_members,
                            &strategy,
                            preferences.prefer_crit,
                            preferences.code_mode,
                            &mut |skip| self.emit_skipped_code(skip),
                        )
                    );
                    if let Some(rule) = matched_rule {
                        self.emit("Attack", &format!("高级模式：命中 {rule}"));
                    } else {
                        self.emit("Attack", "高级模式：无规则命中，按可行动卡从左至右补位");
                    }
                    self.tap_picks("Attack", &picks, &cards, &party_ids)?;
                }
            },
        )
    }

    fn ensure_battle_speed_level_two(&mut self) -> AutomationResult<bool> {
        let mut switch_requested = false;
        loop {
            if self.is_cancelled() {
                return Ok(false);
            }
            let speed_two = match self
                .sidecar()
                .find_element_by_name(None, ATTACK_SCREEN, ATTACK_SCREEN_SPEED_2_ELEMENT)
                .recoverable()?
            {
                Ok(matched) => matched.found,
                Err(err) => {
                    self.fail_action("Attack", "检测战斗速度", err.to_string());
                    return Ok(false);
                }
            };
            if speed_two {
                return Ok(true);
            }
            let speed_one = match self
                .sidecar()
                .find_element_by_name(None, ATTACK_SCREEN, ATTACK_SCREEN_SPEED_1_ELEMENT)
                .recoverable()?
            {
                Ok(matched) => matched.found,
                Err(err) => {
                    self.fail_action("Attack", "检测战斗速度", err.to_string());
                    return Ok(false);
                }
            };
            if speed_one && !switch_requested {
                self.emit("Attack", "检测到战斗速度为一级，现在切换为二级。");
                if !self.tap_at("Attack", ATTACK_SCREEN_SPEED_BUTTON) {
                    return Ok(false);
                }
                switch_requested = true;
            }
            battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_POLL_INTERVAL));
        }
    }

    pub(super) fn read_attack_state(
        &mut self,
        party_ids: &[Option<u32>; 3],
    ) -> AutomationResult<Option<(Vec<CommandCardMatch>, Vec<NoblePhantasmMatch>)>> {
        let read = self.attack_decision().recognition();
        self.read_attack_state_for(party_ids, read)
    }

    fn read_attack_state_for(
        &mut self,
        party_ids: &[Option<u32>; 3],
        read: AttackRead,
    ) -> AutomationResult<Option<(Vec<CommandCardMatch>, Vec<NoblePhantasmMatch>)>> {
        let AttackRead {
            recognize_command_cards,
            tolerate_missing_owners,
            recognize_critical_chance,
            include_critical_chance,
            recognize_noble_phantasms,
            ids,
        } = read;
        let recognition_settle_delay =
            command_card_recognition_settle_delay(recognize_critical_chance);
        if !recognition_settle_delay.is_zero() {
            self.emit("Attack", "等待 1 秒后识别指令卡暴击率");
            battle_step!(
                self,
                "battle.card_settle_wait",
                thread::sleep(recognition_settle_delay)
            );
        }

        // Start with the expected front line for speed. If owner recognition
        // repeatedly fails, a servant probably died and a back-line member
        // moved forward, so broaden the template candidates to the full team.
        let full_candidate_ids = command_card_candidate_ids(&self.build_full_party_ids());
        let configured_frontline_count = party_ids.iter().flatten().count();
        let mut candidate_ids = if self.battle.command_card_owner_fallback_to_full_party {
            full_candidate_ids.clone()
        } else {
            command_card_candidate_ids(party_ids)
        };

        let np_detection_mode = self.config.noble_phantasm_detection_mode;
        let mut await_card_presentation =
            should_wait_for_command_card_presentation(np_detection_mode);
        let cards = if recognize_command_cards {
            self.emit_attack(
                &format!("指令卡候选从者: {:?}", candidate_ids),
                AttackLogMeta {
                    command_code: None,
                    front_servant_ids: *party_ids,
                    candidate_servant_ids: Some(candidate_ids.clone()),
                    command_cards: None,
                    ready_np_slots: None,
                    selected_pick: None,
                },
            );

            if self.resources.assets_dir.is_none() {
                self.emit("Attack", "未找到从者资源目录，将无法按从者匹配指令卡");
            }

            let assets_dir = self.resources.assets_dir.clone();
            let mut owner_fallback_failures: u32 = 0;
            let templates = if ids.is_empty() {
                None
            } else {
                crate::commands::catalog::command_code_templates(
                    &self.app_handle,
                    self.server,
                    ids.clone(),
                )
                .ok()
                .flatten()
            };
            let mut previous_warning = None;
            loop {
                let used_full_party_candidates =
                    self.battle.command_card_owner_fallback_to_full_party;
                let cards = match battle_step!(
                    self,
                    "battle.recognize_cards",
                    self.sidecar().find_command_cards_with_codes(
                        None,
                        None,
                        &candidate_ids,
                        assets_dir.as_deref(),
                        std::mem::take(&mut await_card_presentation),
                        include_critical_chance,
                        templates.as_ref(),
                    )
                )
                .recoverable()?
                {
                    Ok(read) => {
                        let warning = command_code_read_warning(&ids, &read);
                        if warning != previous_warning {
                            if let Some(message) = &warning {
                                self.emit_warn("Attack", message);
                            }
                            previous_warning = warning;
                        }
                        read.cards
                    }
                    Err(err) => {
                        self.fail_action("Attack", "识别指令卡", err.to_string());
                        return Ok(None);
                    }
                };
                if !command_cards_visible(&cards) {
                    if self.is_cancelled() {
                        return Ok(None);
                    }
                    self.emit("Attack", "指令卡尚未完全出现，等待卡面稳定后重试");
                    battle_step!(self, "battle.card_settle_wait", thread::sleep(ACTION_DELAY));
                    continue;
                }
                if !should_retry_command_card_owner_detection(
                    &cards,
                    &candidate_ids,
                    configured_frontline_count,
                ) {
                    if configured_frontline_count < 3
                        && cards
                            .iter()
                            .any(|card| !card.is_stunned && card.servant_id.is_none())
                    {
                        self.emit_warn(
                            "Attack",
                            "当前从者配置不满三位，跳过强制识别所有指令卡归属。",
                        );
                    }
                    if !self.battle.command_card_owner_fallback_to_full_party {
                        self.battle.command_card_owner_failure_count = 0;
                    }
                    break cards;
                }
                if tolerate_missing_owners && used_full_party_candidates {
                    self.emit_warn(
                        "Attack",
                        "警告：全队候选仍有指令卡成员未识别，将按未识别成员的原卡位处理",
                    );
                    break cards;
                }
                if !self.battle.command_card_owner_fallback_to_full_party {
                    self.battle.command_card_owner_failure_count += 1;
                }
                if self.battle.command_card_owner_failure_count
                    >= COMMAND_CARD_FRONTLINE_OWNER_FAILURE_LIMIT
                    && !self.battle.command_card_owner_fallback_to_full_party
                {
                    self.battle.command_card_owner_fallback_to_full_party = true;
                    candidate_ids = full_candidate_ids.clone();
                    self.emit_warn(
                        "Attack",
                        "警告：指令卡归属已连续 3 次识别失败，本场战斗后续将改为检测全队六人",
                    );
                    self.emit_attack(
                        "指令卡归属连续识别失败，改用全队六人候选",
                        AttackLogMeta {
                            command_code: None,
                            front_servant_ids: *party_ids,
                            candidate_servant_ids: Some(candidate_ids.clone()),
                            command_cards: None,
                            ready_np_slots: None,
                            selected_pick: None,
                        },
                    );
                }
                if self.is_cancelled() {
                    return Ok(None);
                }
                if used_full_party_candidates {
                    owner_fallback_failures += 1;
                }
                if should_degrade_command_card_owner_detection(
                    used_full_party_candidates,
                    owner_fallback_failures,
                ) {
                    self.emit_warn(
                        "Attack",
                        "警告：全队候选仍有指令卡未识别归属，按未识别成员的原卡位继续选卡",
                    );
                    break cards;
                }
                self.emit("Attack", "指令卡从者未识别，等待卡面稳定后重试");
                battle_step!(self, "battle.card_settle_wait", thread::sleep(ACTION_DELAY));
            }
        } else {
            let cards = loop {
                let cards = match battle_step!(
                    self,
                    "battle.recognize_cards",
                    self.sidecar().find_command_cards(
                        None,
                        None,
                        &[],
                        None,
                        std::mem::take(&mut await_card_presentation),
                        include_critical_chance,
                    )
                )
                .recoverable()?
                {
                    Ok(c) => c,
                    Err(err) => {
                        self.fail_action("Attack", "等待指令卡出现", err.to_string());
                        return Ok(None);
                    }
                };
                if command_cards_visible(&cards) {
                    break cards;
                }
                if self.is_cancelled() {
                    return Ok(None);
                }
                self.emit("Attack", "指令卡尚未完全出现，等待卡面稳定后重试");
                battle_step!(self, "battle.card_settle_wait", thread::sleep(ACTION_DELAY));
            };
            let message = if self.auto_takeover_for_current_state()
                || (self.advanced_mode && self.grand_takeover_for_current_attack())
            {
                "自动战斗：跳过指令卡归属识别，按卡面颜色选卡"
            } else {
                "未配置普通指令卡，跳过指令卡归属识别"
            };
            self.emit("Attack", message);
            cards
        };
        if recognize_critical_chance {
            self.emit(
                "Attack",
                &format!("指令卡暴击率：{}", format_command_card_crit_chances(&cards)),
            );
        }
        if should_capture_unrecognized_critical_chance(
            self.config.auto_capture_unrecognized_critical_chance,
            recognize_critical_chance,
            &cards,
        ) {
            match self
                .capture_unrecognized_critical_chance_screenshot()
                .recoverable()?
            {
                Ok(path) => self.emit(
                    "Attack",
                    &format!("无法识别暴击率截图已保存: {}", path.display()),
                ),
                Err(err) => self.emit_warn(
                    "Attack",
                    &format!("无法识别暴击率截图保存失败，继续选卡: {err}"),
                ),
            }
        }
        let nps = if !recognize_noble_phantasms {
            self.battle.pre_attack_nps = None;
            Vec::new()
        } else {
            match np_detection_mode {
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
                            self.fail_action("Attack", "识别宝具卡", err.to_string());
                            return Ok(None);
                        }
                    };
                    self.emit_np_recognition_diagnostics("Attack", &nps);
                    apply_np_detection_mode(&mut nps, np_detection_mode);

                    if np_card_read_complete(&nps) {
                        break nps;
                    }
                    if self.is_cancelled() {
                        return Ok(None);
                    }
                    self.emit("Attack", "宝具卡尚未识别完整，等待卡面稳定后重试");
                    battle_step!(self, "battle.card_settle_wait", thread::sleep(ACTION_DELAY));
                },
                NoblePhantasmDetectionMode::Gauge => {
                    let Some(nps) = self.read_noble_phantasm_gauges("Attack", false)? else {
                        return Ok(None);
                    };
                    nps
                }
                NoblePhantasmDetectionMode::GaugeBeforeAttack => {
                    let Some(nps) = self.battle.pre_attack_nps.clone() else {
                        self.fail_action(
                            "Attack",
                            "读取攻击前宝具条",
                            "未找到攻击前缓存的宝具条识别结果".into(),
                        );
                        return Ok(None);
                    };
                    nps
                }
            }
        };

        if recognize_command_cards {
            let card_summary: Vec<String> = cards
                .iter()
                .map(|c| {
                    let owner = c
                        .servant_id
                        .and_then(|id| {
                            Some(format!("{id}{}", if c.is_support { "[支]" } else { "" }))
                        })
                        .unwrap_or_else(|| "未识别".into());
                    format!(
                        "C{}={}/{}",
                        c.slot + 1,
                        c.suit.as_deref().unwrap_or("?"),
                        owner,
                    )
                })
                .collect();
            self.emit_attack(
                &format!("指令卡: {}", card_summary.join(" ")),
                AttackLogMeta {
                    command_code: None,
                    front_servant_ids: *party_ids,
                    candidate_servant_ids: None,
                    command_cards: Some(command_cards_log_meta(&cards)),
                    ready_np_slots: None,
                    selected_pick: None,
                },
            );
        }
        if recognize_noble_phantasms {
            let ready: Vec<String> = nps
                .iter()
                .filter(|n| n.ready)
                .map(|n| format!("NP{}", n.slot + 1))
                .collect();
            let ready_np_slots: Vec<u32> = nps.iter().filter(|n| n.ready).map(|n| n.slot).collect();
            if ready.is_empty() {
                self.emit_attack(
                    "宝具就绪: 无",
                    AttackLogMeta {
                        command_code: None,
                        front_servant_ids: *party_ids,
                        candidate_servant_ids: None,
                        command_cards: None,
                        ready_np_slots: Some(ready_np_slots),
                        selected_pick: None,
                    },
                );
            } else {
                self.emit_attack(
                    &format!("宝具就绪: {}", ready.join(" ")),
                    AttackLogMeta {
                        command_code: None,
                        front_servant_ids: *party_ids,
                        candidate_servant_ids: None,
                        command_cards: None,
                        ready_np_slots: Some(ready_np_slots),
                        selected_pick: None,
                    },
                );
            }
        }

        if reads_np_gauge_before_attack(np_detection_mode) {
            self.battle.pre_attack_nps = None;
        }

        Ok(Some((cards, nps)))
    }
}
