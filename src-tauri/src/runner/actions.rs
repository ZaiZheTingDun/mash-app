//! Battle action execution helpers.
//!
//! This module owns servant skills, master skills, command spells, order
//! change execution, and target-position resolution for battle actions.

use super::*;

const SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE: &str =
    "技能点击未观察到状态变化（请检查该技能目标选择是否正确，无目标请选择无目标）";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SkillUseDialogState {
    Confirm,
    AlreadyUsed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SkillPostTapOutcome {
    Unchanged,
    OptionsReady([u8; 32]),
    Confirmed,
    AlreadyUsed,
    Observed(SkillPostTapExpectation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SkillPostTapExpectation {
    ActivationStart,
    TargetPicker,
    OrderChange,
    SelectionDialog(SelectionDialogKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelectionDialogKind {
    AddInfo,
    TreasureDevice,
    SelfTreasureDevice,
}

impl Runner {
    pub(crate) fn execute_turn_skills(&mut self, turn: &BattleTurn) -> AutomationResult<bool> {
        #[cfg(dev)]
        let _span = battle_span!(self, "battle.skills").entered();
        for action in turn_preparation_actions(turn) {
            match action {
                Action::Servant {
                    servant,
                    servant_id,
                    skill,
                    skill_selection,
                    target,
                    target_servant_id,
                    ..
                } => {
                    let Some(pos) = skill_position(servant.as_deref(), skill.as_deref()) else {
                        continue;
                    };
                    let Some(skill_index) = skill
                        .as_deref()
                        .and_then(|value| parse_index(value, "skill_"))
                        .map(|index| index as u32)
                    else {
                        continue;
                    };
                    let action_label =
                        servant_skill_failure_label(servant.as_deref(), *servant_id, skill_index);
                    let target_pos = skill_target_position(target.as_deref());
                    self.emit_action(
                        "从者技能",
                        ActionLogMeta::ServantSkill {
                            servant_id: *servant_id,
                            skill_index,
                            target_servant_id: *target_servant_id,
                        },
                    );
                    let skill = OrdinarySkill {
                        actor: SkillActor::Servant,
                        label: &action_label,
                        button: pos,
                        target: target_pos,
                        selection: skill_selection.as_ref(),
                    };
                    let verify = self.config.verify_skill_activation;
                    if !skill.play(self, verify)? {
                        return Ok(false);
                    }
                }
                Action::Equipment {
                    skill,
                    target,
                    target_servant_id,
                    order_change,
                    ..
                } => {
                    let Some(pos) = equipment_skill_position(skill.as_deref()) else {
                        continue;
                    };
                    let Some(skill_index) = skill
                        .as_deref()
                        .and_then(|value| parse_index(value, "skill_"))
                        .map(|index| index as u32)
                    else {
                        continue;
                    };
                    let action_label =
                        equipment_skill_failure_label(skill_index, order_change.is_some());

                    self.emit_action(
                        "御主技能",
                        ActionLogMeta::EquipmentSkill {
                            skill_index,
                            target_servant_id: *target_servant_id,
                        },
                    );
                    if let Some(change) = order_change {
                        let mut retry = false;
                        let outcome = loop {
                            if !self.press_master_skill(pos, retry)? {
                                return Ok(
                                    self.fail_skill_execution(&action_label, "点击御主技能失败")
                                );
                            }
                            match self.handle_skill_post_tap(
                                &action_label,
                                SkillPostTapExpectation::OrderChange,
                            )? {
                                Some(SkillPostTapOutcome::Unchanged) if !retry => {
                                    retry = true;
                                }
                                None | Some(SkillPostTapOutcome::Unchanged) => {
                                    return Ok(self.fail_skill_execution(
                                        &action_label,
                                        SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE,
                                    ))
                                }
                                Some(outcome) => break outcome,
                            }
                        };
                        if matches!(outcome, SkillPostTapOutcome::AlreadyUsed) {
                            continue;
                        }
                        if !self.execute_order_change(change, outcome)? {
                            return Ok(
                                self.fail_skill_execution(&action_label, "Order Change 执行失败")
                            );
                        }
                        if !self.wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)? {
                            return Ok(self.fail_skill_execution(&action_label, "等待攻击按钮超时"));
                        }
                        battle_step!(
                            self,
                            "battle.poll_wait",
                            thread::sleep(ORDER_CHANGE_EXTRA_SETTLE)
                        );
                    } else {
                        let skill = OrdinarySkill {
                            actor: SkillActor::Master,
                            label: &action_label,
                            button: pos,
                            target: skill_target_position(target.as_deref()),
                            selection: None,
                        };
                        let verify = self.config.verify_skill_activation;
                        if !skill.play(self, verify)? {
                            return Ok(false);
                        }
                    }
                }
                // Command Spell (令咒) walks four full-screen modals:
                // button → spell row → 决定 confirm → ally target picker,
                // settling between each step because each tap pops or
                // pushes a modal.
                Action::CommandSpell {
                    spell,
                    target,
                    target_servant_id,
                    ..
                } => {
                    let Some(option_idx) = command_spell_index(spell.as_deref()) else {
                        continue;
                    };
                    let Some(target_pos) = skill_target_position(target.as_deref()) else {
                        continue;
                    };
                    let action_label =
                        command_spell_failure_label(spell.as_deref().unwrap_or_default());

                    self.emit_action(
                        "使用令咒",
                        ActionLogMeta::CommandSpell {
                            spell: spell.clone().unwrap_or_default(),
                            target_servant_id: *target_servant_id,
                        },
                    );
                    if !self.tap_at("Battle", COMMAND_SPELL_BUTTON) {
                        return Ok(self.fail_skill_execution(&action_label, "点击令咒按钮失败"));
                    }
                    battle_step!(
                        self,
                        "battle.poll_wait",
                        thread::sleep(COMMAND_SPELL_DIALOG_SETTLE)
                    );

                    if !self.tap_at("Battle", COMMAND_SPELL_OPTIONS[option_idx]) {
                        return Ok(self.fail_skill_execution(&action_label, "选择令咒行动失败"));
                    }
                    battle_step!(
                        self,
                        "battle.poll_wait",
                        thread::sleep(COMMAND_SPELL_DIALOG_SETTLE)
                    );

                    self.emit("Battle", "确认令咒");
                    if !self.tap_skill_step(COMMAND_SPELL_CONFIRM) {
                        return Ok(self.fail_skill_execution(&action_label, "确认令咒失败"));
                    }
                    battle_step!(
                        self,
                        "battle.poll_wait",
                        thread::sleep(COMMAND_SPELL_DIALOG_SETTLE)
                    );

                    self.emit_debug("Battle", "等待令咒目标选择框出现");
                    if !self.wait_for_element_visible(
                        "Battle",
                        COMMAND_SPELL_CLOSE_BUTTON_ELEMENT,
                        SKILL_WAIT_TIMEOUT,
                        "等待令咒目标选择框出现…",
                        "等待令咒目标选择框出现超时",
                    )? {
                        return Ok(
                            self.fail_skill_execution(&action_label, "等待令咒目标选择框出现超时")
                        );
                    }

                    if !self.tap_skill_step(target_pos) {
                        return Ok(self.fail_skill_execution(&action_label, "点击令咒目标失败"));
                    }
                    self.emit_debug("Battle", "等待令咒目标选择框关闭");
                    if !self.wait_for_element_hidden(
                        "Battle",
                        COMMAND_SPELL_CLOSE_BUTTON_ELEMENT,
                        SKILL_WAIT_TIMEOUT,
                        "等待令咒目标选择框关闭…",
                        "等待令咒目标选择框关闭超时",
                    )? {
                        return Ok(
                            self.fail_skill_execution(&action_label, "等待令咒目标选择框关闭超时")
                        );
                    }

                    self.skip_after_skill()?;

                    if !self.wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)? {
                        return Ok(self.fail_skill_execution(&action_label, "等待攻击按钮超时"));
                    }
                }
                Action::EnemyTarget { target, .. } => {
                    self.select_enemy_target(target.as_deref())?;
                }
            }
        }
        Ok(true)
    }

    fn fail_skill_execution(&self, action_label: &str, reason: &str) -> bool {
        let message = format!("{action_label} 执行失败: {reason}");
        self.transition_lifecycle(RunnerLifecycleEvent::Failed {
            message: message.clone(),
        });
        self.emit_warn("Battle", &message);
        false
    }

    fn emit_skill_tap_debug(&self, label: &str, point: Point) {
        self.emit_debug(
            "Battle",
            &format_skill_tap_debug(label, point, self.screen_w, self.screen_h),
        );
    }

    fn wait_for_skill_activation_start(&mut self) -> AutomationResult<bool> {
        if !self.config.verify_skill_activation {
            return Ok(true);
        }
        self.emit_debug("Battle", "等待战斗菜单隐藏…");
        Ok(self.wait_for_element_hidden(
            "Battle",
            BATTLE_ACTION_MENU_ELEMENT,
            SKILL_ACTIVATION_START_TIMEOUT,
            "等待战斗菜单隐藏…",
            SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE,
        )?)
    }

    fn handle_skill_post_tap(
        &mut self,
        action_label: &str,
        expectation: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>> {
        #[cfg(dev)]
        let _span = battle_span!(self, "battle.skill_response_wait").entered();
        let mut start = Instant::now();
        let mut confirming = false;
        let mut retry = StepRetry::default();
        loop {
            if self.is_cancelled() {
                return Ok(None);
            }
            let mut frame = self.next_skill_frame(
                &[
                    BATTLE_ACTION_MENU_ELEMENT,
                    ATTACK_BUTTON_ELEMENT,
                    SKILL_TARGET_CLOSE_BUTTON_ELEMENT,
                    ORDER_CHANGE_CLOSE_BUTTON_ELEMENT,
                ],
                true,
                expectation.selection(),
            )?;
            if self.is_cancelled() {
                return Ok(None);
            }
            // The menu can fade before the confirmation dialog becomes legible.
            // Retain the observed activation unless a late dialog supersedes it.
            if !confirming
                && expectation == SkillPostTapExpectation::ActivationStart
                && frame.as_ref().is_some_and(feedback::possible_late_dialog)
            {
                battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
                if let Some(late) = self.next_skill_frame(&[], true, None)? {
                    if late.dialog.as_ref().is_some_and(|d| d.found) {
                        frame = Some(late);
                    }
                }
            }
            if self.is_cancelled() {
                return Ok(None);
            }
            let elapsed = start.elapsed();
            if let Some(frame) = frame {
                let dialog = frame
                    .dialog
                    .as_ref()
                    .and_then(classify_skill_use_dialog_probe);
                match dialog {
                    Some(SkillUseDialogState::AlreadyUsed) => {
                        self.emit(
                            "Battle",
                            &format!("{action_label}: 技能确认弹窗显示该技能已使用，已跳过"),
                        );
                        let _ = self.tap_skip_animation_button("技能确认弹窗已使用，跳过该技能");
                        battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
                        return Ok(self
                            .wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)?
                            .then_some(SkillPostTapOutcome::AlreadyUsed));
                    }
                    Some(SkillUseDialogState::Confirm) => {
                        if !confirming
                            || retry.due(true, elapsed, self.config.verify_skill_activation)
                        {
                            if !self.tap_skill_step(SKILL_USE_CONFIRM_POINT) {
                                return Ok(None);
                            }
                            if confirming {
                                self.emit_warn("Battle", "技能确认弹窗仍可用，仅重试确认");
                            } else {
                                retry = StepRetry::default();
                            }
                            confirming = true;
                            start = Instant::now();
                            continue;
                        }
                    }
                    None if expectation.reached(&frame) => {
                        if let Some(sample) = frame.selection_sample {
                            return Ok(Some(SkillPostTapOutcome::OptionsReady(sample)));
                        }
                        return Ok(Some(SkillPostTapOutcome::Observed(expectation)));
                    }
                    None if confirming => {
                        if frame.dialog.is_some() {
                            return Ok(Some(SkillPostTapOutcome::Confirmed));
                        }
                    }
                    None => {
                        if retry.due(
                            expectation.unchanged(&frame),
                            elapsed,
                            self.config.verify_skill_activation,
                        ) {
                            return Ok(Some(SkillPostTapOutcome::Unchanged));
                        }
                    }
                }
            }
            if elapsed >= SKILL_ACTIVATION_START_TIMEOUT {
                self.emit_local_debug(
                    "Battle",
                    &format!(
                        "技能状态未确认: confirming={confirming}, elapsed={}ms",
                        elapsed.as_millis()
                    ),
                );
                return Ok(None);
            }
            battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_POLL_INTERVAL));
        }
    }

    pub(crate) fn execute_order_change(
        &mut self,
        change: &crate::OrderChangeSelection,
        outcome: SkillPostTapOutcome,
    ) -> AutomationResult<bool> {
        #[cfg(dev)]
        let _span = battle_span!(self, "battle.order_change").entered();
        let Some(front_pos) = order_change_slot_position(change.front.as_deref(), 0..3) else {
            self.emit_action(
                "Order Change 前排目标无效，已跳过",
                ActionLogMeta::SkippedAction {
                    servant_id: change.front_servant_id,
                },
            );
            return Ok(true);
        };
        let Some(front_probe_pos) = order_change_selection_position(change.front.as_deref(), 0..3)
        else {
            return Ok(true);
        };
        let Some(back_pos) = order_change_slot_position(change.back.as_deref(), 3..6) else {
            self.emit_action(
                "Order Change 后排目标无效，已跳过",
                ActionLogMeta::SkippedAction {
                    servant_id: change.back_servant_id,
                },
            );
            return Ok(true);
        };
        let Some(back_probe_pos) = order_change_selection_position(change.back.as_deref(), 3..6)
        else {
            return Ok(true);
        };

        if outcome != SkillPostTapOutcome::Observed(SkillPostTapExpectation::OrderChange)
            && !self.wait_for_element_visible(
                "Battle",
                ORDER_CHANGE_CLOSE_BUTTON_ELEMENT,
                SKILL_WAIT_TIMEOUT,
                "等待换人框出现…",
                "等待换人框出现超时",
            )?
        {
            return Ok(false);
        }

        self.emit_action(
            "Order Change",
            ActionLogMeta::OrderChange {
                front_servant_id: change.front_servant_id,
                back_servant_id: change.back_servant_id,
            },
        );
        if !self.select_order_change_slot_until_confirmed(
            "前排",
            front_pos,
            front_probe_pos,
            None,
        )? {
            return Ok(false);
        }
        if !self.select_order_change_slot_until_confirmed(
            "后排",
            back_pos,
            back_probe_pos,
            Some(front_probe_pos),
        )? {
            return Ok(false);
        }

        self.emit("Battle", "Order Change 点击进行更替");
        if !self.tap_skill_step(ORDER_CHANGE_CONFIRM) {
            return Ok(false);
        }
        self.emit_debug("Battle", "等待换人框关闭");
        if !self.wait_for_element_hidden(
            "Battle",
            ORDER_CHANGE_CLOSE_BUTTON_ELEMENT,
            SKILL_WAIT_TIMEOUT,
            "等待换人框关闭…",
            "等待换人框关闭超时",
        )? {
            return Ok(false);
        }
        Ok(true)
    }

    /// Re-clicking a selected slot would toggle it off. After seeing SELECT,
    /// only observe until the requested pair and confirmation agree.
    fn select_order_change_slot_until_confirmed(
        &mut self,
        line: &str,
        tap_pos: Point,
        probe_pos: Point,
        front_probe: Option<Point>,
    ) -> AutomationResult<bool> {
        let completing = front_probe.is_some();
        let mut wait = feedback::SlotWait::default();
        let start = Instant::now();
        self.emit_skill_tap_debug("点击换人槽位", tap_pos);
        if !self.tap_skill_step(tap_pos) {
            return Ok(false);
        }
        battle_step!(
            self,
            "battle.poll_wait",
            thread::sleep(ORDER_CHANGE_SELECTION_CONFIRM_DELAY)
        );
        while !self.is_cancelled() && start.elapsed() < ORDER_CHANGE_SELECTION_TIMEOUT {
            if let Some(frame) = self.next_order_change_frame(probe_pos, front_probe)? {
                match wait.observe(&frame, completing, start.elapsed()) {
                    feedback::SlotAction::Ready => {
                        if completing
                            && frame
                                .slot
                                .as_ref()
                                .is_some_and(|m| m.confirm_enabled.is_none())
                        {
                            self.emit_local_debug(
                                "Battle",
                                "换人按钮亮度未知，已同帧确认前后排选中",
                            );
                        }
                        return Ok(true);
                    }
                    feedback::SlotAction::Observe => {}
                    feedback::SlotAction::Retry => {
                        self.emit_warn(
                            "Battle",
                            &format!("Order Change {line}连续未选中，仅补点当前槽位"),
                        );
                        if !self.tap_skill_step(tap_pos) {
                            return Ok(false);
                        }
                    }
                }
            }
            battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_POLL_INTERVAL));
        }
        if completing && wait.saw_selected {
            self.emit_warn("Battle", "未能同时确认换人前后排和进行更替按钮");
        } else {
            self.emit_warn("Battle", &format!("Order Change {line}选择未确认"));
        }
        Ok(false)
    }

    /// Tap the in-game "skip animation" button so the cut-in / buff
    /// effect plays at full speed. The button is in the top-right corner
    /// and is safe to tap whether or not an animation is currently
    /// playing -- on a normal Battle frame this region is the turn-counter
    /// pill which has no interactive effect.
    pub(crate) fn skip_after_skill(&mut self) -> AutomationResult<()> {
        if self.handle_pending_skill_use_dialog_before_skip()? {
            return Ok(());
        }
        let _ = self.tap_skip_animation_button("普通技能后跳过");
        battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
        Ok(())
    }

    fn handle_pending_skill_use_dialog_before_skip(&mut self) -> AutomationResult<bool> {
        if self.is_cancelled() {
            return Ok(false);
        }

        let frame = self.next_skill_frame(&[], true, None)?;
        let state = frame
            .as_ref()
            .and_then(|f| f.dialog.as_ref())
            .and_then(classify_skill_use_dialog_probe);
        match state {
            Some(SkillUseDialogState::AlreadyUsed) => {
                let _ = self.tap_skip_animation_button("技能确认弹窗已使用，执行战斗跳过");
                battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
                Ok(true)
            }
            Some(SkillUseDialogState::Confirm) => {
                if self.tap_skill_step(SKILL_USE_CONFIRM_POINT) {
                    battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
                }
                Ok(false)
            }
            None => Ok(false),
        }
    }

    pub(super) fn tap_skip_animation_button(&mut self, reason: &str) -> bool {
        self.emit_local_debug("Battle", &format!("点击战斗跳过区: {reason}"));
        self.tap_at("Battle", SKIP_ANIMATION_BUTTON)
    }

    fn capture_skill_use_probe_frame(&self, encoded: &str) -> AutomationResult<PathBuf> {
        let dir = crate::profile_data_dir(&self.app_handle)
            .join("debug")
            .join("skill-use-probes");
        std::fs::create_dir_all(&dir).context("创建技能确认 probe 截图目录失败")?;
        let timestamp_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .context("获取技能确认 probe 时间戳失败")?
            .as_millis();
        let path = dir.join(format!("skill-use-probe-{timestamp_ms}.jpg"));
        use base64::Engine;
        let jpeg = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .context("视频帧解码失败")?;
        std::fs::write(&path, jpeg).context("写入技能确认 probe 截图失败")?;
        Ok(path)
    }

    pub(crate) fn select_enemy_target(&mut self, target: Option<&str>) -> AutomationResult<()> {
        let Some(point) = enemy_target_position(target) else {
            return Ok(());
        };
        self.emit(
            "Battle",
            &format!("选择敌方目标: {}", target.unwrap_or("?")),
        );
        if !self.tap_at("Battle", point) {
            return Ok(());
        }
        battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
        self.skip_after_skill()?;
        Ok(())
    }
}

mod feedback;
mod selection;
use feedback::StepRetry;
mod ordinary;
use ordinary::{OrdinarySkill, SkillActor};

mod helpers;
pub(crate) use helpers::*;
