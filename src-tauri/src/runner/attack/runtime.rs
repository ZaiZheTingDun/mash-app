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
        let Some(dealt) = battle_step!(self, "battle.speed_check", self.wait_for_dealt_hand())?
        else {
            return Ok(());
        };

        if !self.advanced_mode && !self.scenes.is_empty() && self.battle.last_screen_scene.is_none()
        {
            // Prefer the dealt frame. With fewer than two picks the ordinary
            // attack probe skips the HUD, so read it once before choosing.
            let scene = match dealt.scene {
                Some(scene) => Some(scene),
                None => self
                    .sidecar()
                    .read_battle_scene(None, BATTLE_SCENE_REGION)
                    .recoverable()?
                    .ok()
                    .flatten(),
            };
            self.battle.align_takeover_scene(scene);
        }
        let decision = self.attack_decision();
        if let AttackRules::Advanced { scene, strategy } = decision.rules {
            let read = decision.recognition();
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
                preferences: decision.preferences,
            };
            let Some((cards, nps)) = self.read_attack_state_for(&party_ids, read)? else {
                return Ok(());
            };
            return self.handle_advanced_attack(
                plan,
                &dealt,
                cards,
                nps,
                party_ids,
                party_supports,
            );
        }
        let Some(plan) = self.read_normal_plan()? else {
            return Ok(());
        };
        self.submit_attack_plan("Attack", plan)
    }

    /// The recognition request, front line and priorities all belong to
    /// the same wave, including critical and custom normal-battle turns.
    pub(super) fn read_normal_plan(&mut self) -> AutomationResult<Option<AttackPlan>> {
        let decision = self.attack_decision();
        let AttackRules::Normal(turn) = decision.rules else {
            return Ok(None);
        };
        let current_turn = turn.cloned();
        let read = decision.recognition();
        let preferences = decision.preferences;
        let party_members = self.normal_current_party_members();
        let (party_ids, party_supports) = frontline_party_ids_and_supports(&party_members);
        let Some((cards, nps)) = self.read_attack_state_for(&party_ids, read)? else {
            return Ok(None);
        };
        let picks = match current_turn
            .as_ref()
            .map(|turn| turn.attack_mode)
            .unwrap_or_default()
        {
            AttackMode::Normal => {
                self.emit("Attack", "普通模式：按配置的攻击优先级选卡");
                NormalAttackHand {
                    cards: &cards,
                    nps: &nps,
                    party_ids: &party_ids,
                    party_supports: &party_supports,
                    preferences,
                }
                .picks(
                    self,
                    current_turn
                        .as_ref()
                        .map(|turn| turn.attack_priority.as_slice()),
                )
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
                picks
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
                picks
            }
        };
        Ok(Some(AttackPlan {
            scene_index: self.battle.current_scene_index,
            picks,
            cards,
            party_ids,
        }))
    }

    pub(super) fn read_attack_state(
        &mut self,
        party_ids: &[Option<u32>; 3],
    ) -> AutomationResult<Option<(Vec<CommandCardMatch>, Vec<NoblePhantasmMatch>)>> {
        let read = self.attack_decision().recognition();
        self.read_attack_state_for(party_ids, read)
    }

    fn read_attack_command_cards(
        &mut self,
        party_ids: &[Option<u32>; 3],
        request: &AttackRead,
    ) -> AutomationResult<Option<Vec<CommandCardMatch>>> {
        let AttackRead {
            recognize_command_cards,
            tolerate_missing_owners,
            include_critical_chance,
            ref ids,
            ..
        } = *request;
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

        if recognize_command_cards {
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
        } else {
            self.emit("Attack", "未配置普通指令卡，跳过指令卡归属识别");
        }
        let assets_dir = self.resources.assets_dir.clone();
        let templates = if !recognize_command_cards || ids.is_empty() {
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

        // One deadline covers both CV errors and incomplete reads, including
        // the switch from front-line to full-party templates.
        let started = Instant::now();
        let mut recovery = CommandCardRecovery::default();
        let mut first = true;
        let mut previous: Option<crate::screen::AttackObservation> = None;
        let mut previous_warning = None;
        let mut last_error = None;
        while !self.is_cancelled() && started.elapsed() < SKILL_WAIT_TIMEOUT {
            let result = if recognize_command_cards {
                battle_step!(
                    self,
                    "battle.recognize_cards",
                    self.sidecar().find_command_cards_with_codes(
                        None,
                        None,
                        &candidate_ids,
                        assets_dir.as_deref(),
                        first,
                        include_critical_chance,
                        templates.as_ref(),
                    )
                )
                .recoverable()?
                .map(|read| {
                    let warning = command_code_read_warning(ids, &read);
                    if warning != previous_warning {
                        if let Some(message) = &warning {
                            self.emit_warn("Attack", message);
                        }
                        previous_warning = warning;
                    }
                    read.cards
                })
            } else {
                battle_step!(
                    self,
                    "battle.recognize_cards",
                    self.sidecar().find_command_cards(
                        None,
                        None,
                        &[],
                        None,
                        first,
                        include_critical_chance,
                    )
                )
                .recoverable()?
            };
            let mut cards = match result {
                Ok(cards) => {
                    last_error = None;
                    cards
                }
                Err(err) => {
                    if last_error.is_none() {
                        self.emit_warn("Attack", &format!("指令卡读取暂时失败，等待重试：{err}"));
                    }
                    last_error = Some(err.to_string());
                    Vec::new()
                }
            };
            if self.is_cancelled() || started.elapsed() >= SKILL_WAIT_TIMEOUT {
                break;
            }

            let retry_owners = recognize_command_cards
                && should_retry_command_card_owner_detection(
                    &cards,
                    &candidate_ids,
                    configured_frontline_count,
                );
            let status = recovery.observe(
                &mut cards,
                &mut self.battle,
                retry_owners,
                tolerate_missing_owners,
            );
            if status == CommandCardStatus::ExpandCandidates {
                candidate_ids = full_candidate_ids.clone();
                self.emit_attack(
                    "指令卡归属连续 3 次识别失败，本场战斗改用全队候选",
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

            // The first complete read follows a confirmed deal. Any recovery
            // must instead bracket this read with fresh editable observations.
            let confirmed = if first && status == CommandCardStatus::Complete {
                true
            } else {
                let current = self.attack_observation(
                    previous.as_ref().and_then(|frame| frame.frame.as_ref()),
                    false,
                )?;
                if let Some(submitted) = current.as_ref().filter(|frame| frame.submitted()) {
                    self.mark_hand_submitted(&[], submitted.submitted_nps());
                    return Ok(None);
                }
                let stable = previous
                    .as_ref()
                    .zip(current.as_ref())
                    .is_some_and(|(a, b)| same_editable_command_hand(a, b));
                previous = current;
                stable
            };
            if self.is_cancelled() || started.elapsed() >= SKILL_WAIT_TIMEOUT {
                break;
            }
            if confirmed
                && matches!(
                    status,
                    CommandCardStatus::Complete | CommandCardStatus::Partial
                )
            {
                if status == CommandCardStatus::Partial {
                    self.emit_warn("Attack", "已确认手牌可操作，未识别的指令卡信息将按未知处理");
                } else if recognize_command_cards
                    && configured_frontline_count < 3
                    && cards
                        .iter()
                        .any(|card| !card.is_stunned && card.servant_id.is_none())
                {
                    self.emit_warn(
                        "Attack",
                        "当前从者配置不满三位，跳过强制识别所有指令卡归属。",
                    );
                }
                return Ok(Some(cards));
            }
            if first && last_error.is_none() {
                self.emit("Attack", "指令卡信息不完整，等待卡面稳定后重试");
            }
            first = false;
            battle_step!(self, "battle.card_settle_wait", thread::sleep(ACTION_DELAY));
        }
        if !self.is_cancelled() {
            self.fail_action(
                "Attack",
                "识别指令卡",
                last_error.unwrap_or_else(|| {
                    "未确认五个有效卡位和稳定可操作的手牌，未发送选卡输入".into()
                }),
            );
        }
        Ok(None)
    }

    pub(super) fn read_attack_state_for(
        &mut self,
        party_ids: &[Option<u32>; 3],
        read: AttackRead,
    ) -> AutomationResult<Option<(Vec<CommandCardMatch>, Vec<NoblePhantasmMatch>)>> {
        let AttackRead {
            recognize_command_cards,
            recognize_critical_chance,
            recognize_noble_phantasms,
            ..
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

        let mut np_detection_mode = self.config.noble_phantasm_detection_mode;
        if recognize_noble_phantasms
            && reads_np_gauge_before_attack(np_detection_mode)
            && self.battle.pre_attack_nps.is_none()
        {
            self.emit_warn("Attack", "接管选卡时无攻击前宝具条记录，本次按宝具卡识别");
            np_detection_mode = NoblePhantasmDetectionMode::Card;
        }
        let Some(cards) = self.read_attack_command_cards(party_ids, &read)? else {
            return Ok(None);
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
                NoblePhantasmDetectionMode::Card | NoblePhantasmDetectionMode::Gauge => {
                    let Some(nps) = self.read_current_nps("Attack", np_detection_mode)? else {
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
