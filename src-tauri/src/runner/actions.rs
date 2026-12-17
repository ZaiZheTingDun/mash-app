//! Battle action execution helpers.
//!
//! This module owns servant skills, master skills, command spells, order
//! change execution, and target-position resolution for battle actions.

use super::*;

const MASTER_PANEL_STILL_OPEN_MESSAGE: &str = "御主技能面板仍展开，未观察到技能响应";
const SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE: &str = "等待技能响应超时，尚未确认技能是否生效";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SkillUseDialogState {
    Confirm,
    Transition,
    AlreadyUsed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SkillPostTapOutcome {
    Unchanged,
    MasterPanelOpen,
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

mod enemy;
mod spells;
pub(super) use spells::SpellProgress;
mod device;
pub(super) use device::{SkillDevice, SkillExecutor};

impl Runner {
    pub(crate) fn execute_turn_skills(&mut self, turn: &BattleTurn) -> AutomationResult<bool> {
        SkillExecutor { io: self }.execute_turn_skills(turn)
    }

    pub(crate) fn select_enemy_target(&mut self, target: Option<&str>) -> AutomationResult<bool> {
        SkillExecutor { io: self }.select_enemy_target(target)
    }

    pub(super) fn tap_skip_animation_button(&mut self, reason: &str) {
        SkillExecutor { io: self }.tap_skip_animation_button(reason)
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
}

impl<D: SkillDevice> SkillExecutor<'_, D> {
    fn execute_turn_skills(&mut self, turn: &BattleTurn) -> AutomationResult<bool> {
        #[cfg(dev)]
        let _span = battle_span!(self, "battle.skills").entered();
        let Some(resume) = self.io.spells().resume_index(turn) else {
            return Ok(self.fail_skill_execution("令咒", "前一令咒行动仍待确认，未执行新的行动"));
        };
        for (index, action) in turn_preparation_actions(turn).enumerate().skip(resume) {
            if self.io.is_cancelled() {
                return Ok(false);
            }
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
                    self.io.emit_action(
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
                    let verify = self.io.verify();
                    match skill.play(self, verify)? {
                        SkillResult::Applied => self.io.record_lineup_action(index, action),
                        SkillResult::AlreadyUsed => continue,
                        SkillResult::Failed => return Ok(false),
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

                    self.io.emit_action(
                        "御主技能",
                        ActionLogMeta::EquipmentSkill {
                            skill_index,
                            target_servant_id: *target_servant_id,
                        },
                    );
                    if let Some(change) = order_change {
                        if !self.press_master_skill(pos)? {
                            return Ok(self.fail_skill_execution(&action_label, "点击御主技能失败"));
                        }
                        let outcome = match self.handle_skill_post_tap(
                            &action_label,
                            SkillPostTapExpectation::OrderChange,
                            &SkillPress::Master(pos),
                        )? {
                            Some(SkillPostTapOutcome::MasterPanelOpen) => {
                                return Ok(self.fail_skill_execution(
                                    &action_label,
                                    MASTER_PANEL_STILL_OPEN_MESSAGE,
                                ));
                            }
                            None | Some(SkillPostTapOutcome::Unchanged) => {
                                return Ok(self.fail_skill_execution(
                                    &action_label,
                                    SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE,
                                ))
                            }
                            Some(outcome) => outcome,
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
                        self.io.record_lineup_action(index, action);
                        self.io.sleep(ORDER_CHANGE_EXTRA_SETTLE);
                    } else {
                        let skill = OrdinarySkill {
                            actor: SkillActor::Master,
                            label: &action_label,
                            button: pos,
                            target: skill_target_position(target.as_deref()),
                            selection: None,
                        };
                        let verify = self.io.verify();
                        if skill.play(self, verify)? == SkillResult::Failed {
                            return Ok(false);
                        }
                    }
                }
                Action::CommandSpell {
                    id,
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

                    self.io.emit_action(
                        "使用令咒",
                        ActionLogMeta::CommandSpell {
                            spell: spell.clone().unwrap_or_default(),
                            target_servant_id: *target_servant_id,
                        },
                    );
                    let key = spells::SpellKey {
                        turn: turn.id.clone(),
                        index,
                        id: id.clone(),
                        option: option_idx,
                        target: target.clone(),
                    };
                    if !self.execute_spell(key, &action_label, option_idx, target_pos)? {
                        return Ok(false);
                    }
                }
                Action::EnemyTarget { target, .. } => {
                    if !self.select_enemy_target(target.as_deref())? || self.io.is_cancelled() {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }

    fn fail_skill_execution(&mut self, action_label: &str, reason: &str) -> bool {
        let message = format!("{action_label} 执行失败: {reason}");
        self.io.failed(&message);
        self.emit_warn("Battle", &message);
        false
    }

    // A choice can close between polls and hide the entire animation. Keep
    // using the original icon, without ever re-entering the skill tap step.
    fn wait_for_skill_activation_start(&mut self, press: &SkillPress) -> AutomationResult<bool> {
        let before = match press {
            SkillPress::Servant(Some(icon)) | SkillPress::Retried(icon) => Some(icon),
            _ => None,
        };
        let mut query = self.skill_response_request(SkillPostTapExpectation::ActivationStart);
        if let Some(icon) = before {
            query["skillIcon"] = serde_json::json!(icon.point);
        }
        let start = self.io.now();
        let mut cooled = false;
        while !self.io.is_cancelled() && self.io.now().duration_since(start) < SKILL_WAIT_TIMEOUT {
            let frame = self.read_skill_frame(query.clone())?;
            if frame
                .as_ref()
                .is_some_and(|f| SkillPostTapExpectation::ActivationStart.reached(f))
            {
                return Ok(true);
            }
            let now = before
                .zip(frame.as_ref())
                .is_some_and(|(icon, f)| icon.state(f) == SkillIconState::Cooldown);
            if now && cooled {
                return Ok(true);
            }
            cooled = now;
            self.io.sleep(SKILL_POLL_INTERVAL);
        }
        Ok(false)
    }

    fn handle_skill_post_tap(
        &mut self,
        action_label: &str,
        expectation: SkillPostTapExpectation,
        press: &SkillPress,
    ) -> AutomationResult<Option<SkillPostTapOutcome>> {
        #[cfg(dev)]
        let _span = battle_span!(self, "battle.skill_response_wait").entered();
        let mut start = self.io.now();
        let mut confirming = false;
        let mut retry = StepRetry::new(self.io.cursor().as_ref());
        let (master_icon, servant) = match press {
            SkillPress::Master(icon) => (Some(*icon), None),
            SkillPress::Servant(before) => (None, before.as_ref()),
            SkillPress::Retried(before) => (None, Some(before)),
        };
        let mut previous_gray = None;
        let mut cooled = false;
        let mut panel = master_icon.map(|icon| {
            feedback::MasterPanelRetry::new(icon, self.io.cursor().as_ref(), expectation)
        });
        let mut query = self.skill_response_request(expectation);
        if let Some(icon) = servant {
            query["skillIcon"] = serde_json::json!(icon.point);
        }
        if master_icon.is_some() {
            query["masterPanel"] = serde_json::Value::Bool(true);
        }
        loop {
            if self.io.is_cancelled() {
                return Ok(None);
            }
            let mut frame = self.read_skill_frame(query.clone())?;
            if self.io.is_cancelled() {
                return Ok(None);
            }
            // The menu can fade before the confirmation dialog becomes legible.
            // Retain the observed activation unless a late dialog supersedes it.
            if !confirming
                && expectation == SkillPostTapExpectation::ActivationStart
                && frame.as_ref().is_some_and(feedback::possible_late_dialog)
            {
                self.io.sleep(ACTION_DELAY);
                if let Some(late) = self.next_skill_frame(&[], true, None)? {
                    if late.dialog.as_ref().is_some_and(|d| d.found) {
                        frame = Some(late);
                    }
                }
            }
            if self.io.is_cancelled() {
                return Ok(None);
            }
            let elapsed = self.io.now().duration_since(start);
            if elapsed >= SKILL_WAIT_TIMEOUT {
                break;
            }
            if let Some(panel) = &mut panel {
                if panel.due(frame.as_ref(), self.io.cursor().as_ref(), elapsed) {
                    self.emit_warn("Battle", "御主技能面板仍展开，仅补点一次当前技能");
                    self.io.emit_skill_tap_debug("补点御主技能", panel.icon);
                    if !self.tap_skill_step(panel.icon)? {
                        return Ok(None);
                    }
                    continue;
                }
            }
            if let Some(frame) = frame {
                let dialog = frame
                    .dialog
                    .as_ref()
                    .and_then(classify_skill_use_dialog_probe);
                let icon_state = servant
                    .map(|s| s.state(&frame))
                    .unwrap_or(SkillIconState::Unknown);
                let on_cooldown = icon_state == SkillIconState::Cooldown;
                let stable_cooldown = cooled && on_cooldown;
                cooled = on_cooldown;
                let disabled = dialog == Some(SkillUseDialogState::AlreadyUsed) && !confirming;
                let stable_gray = disabled
                    && previous_gray.as_ref() == frame.frame.as_ref().map(|f| &f.stream_id);
                previous_gray = frame
                    .frame
                    .as_ref()
                    .filter(|_| disabled)
                    .map(|f| f.stream_id.clone());
                match dialog {
                    Some(SkillUseDialogState::AlreadyUsed) if stable_gray => {
                        self.emit(
                            "Battle",
                            &format!("{action_label}: 技能确认弹窗显示该技能已使用，已跳过"),
                        );
                        self.tap_skip_animation_button("技能确认弹窗已使用，跳过该技能");
                        self.io.sleep(ACTION_DELAY);
                        return Ok(self
                            .wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)?
                            .then_some(SkillPostTapOutcome::AlreadyUsed));
                    }
                    Some(SkillUseDialogState::Transition | SkillUseDialogState::AlreadyUsed) => {
                        // Fading in or pressed. A dimmed decision cannot authorize another tap.
                        retry.due(
                            Observation::Progressing,
                            frame.frame.as_ref(),
                            elapsed,
                            Duration::ZERO,
                        );
                    }
                    Some(SkillUseDialogState::Confirm) => {
                        if !confirming
                            || (self.io.verify()
                                && retry.due(
                                    Observation::Unchanged,
                                    frame.frame.as_ref(),
                                    elapsed,
                                    SKILL_ACTIVATION_START_TIMEOUT,
                                ))
                        {
                            if !self.tap_skill_step(SKILL_USE_CONFIRM_POINT)? {
                                return Ok(None);
                            }
                            if confirming {
                                self.emit_warn("Battle", "技能确认弹窗仍可用，仅重试确认");
                            } else {
                                retry = StepRetry::new(self.io.cursor().as_ref());
                            }
                            confirming = true;
                            panel = None;
                            start = self.io.now();
                            continue;
                        }
                    }
                    None if expectation.reached(&frame)
                        || (stable_cooldown
                            && expectation == SkillPostTapExpectation::ActivationStart) =>
                    {
                        self.emit_local_debug("Battle",&format!(
                            "{action_label} step={expectation:?} observed={:?} frame={:?} elapsedMs={}",
                            Observation::Complete,frame.frame,elapsed.as_millis()
                        ));
                        return Ok(Some(SkillPostTapOutcome::Observed(expectation)));
                    }
                    None if confirming => {
                        retry.missing();
                        if frame
                            .dialog
                            .as_ref()
                            .is_some_and(|d| !d.found && d.error.is_none())
                        {
                            retry.due(
                                Observation::Progressing,
                                frame.frame.as_ref(),
                                elapsed,
                                Duration::ZERO,
                            );
                            if expectation != SkillPostTapExpectation::ActivationStart {
                                return Ok(Some(SkillPostTapOutcome::Confirmed));
                            }
                        }
                    }
                    None => {
                        if matches!(press, SkillPress::Servant(Some(_)))
                            && self.io.verify()
                            && retry.due(
                                if on_cooldown
                                    || frame.visible(BATTLE_ACTION_MENU_ELEMENT) == Some(false)
                                    || frame.visible(ATTACK_BUTTON_ELEMENT) == Some(false)
                                {
                                    Observation::Progressing
                                } else if icon_state == SkillIconState::Ready
                                    && expectation.unchanged(&frame)
                                {
                                    Observation::Unchanged
                                } else if frame.battle_dialog_open() {
                                    Observation::Unexpected
                                } else {
                                    Observation::Unknown
                                },
                                frame.frame.as_ref(),
                                elapsed,
                                Duration::from_secs(3),
                            )
                        {
                            return Ok(Some(SkillPostTapOutcome::Unchanged));
                        }
                    }
                }
            } else {
                retry.missing();
                previous_gray = None;
                cooled = false;
            }
            self.io.sleep(SKILL_POLL_INTERVAL);
        }
        if panel.as_ref().is_some_and(|p| p.still_open()) {
            return Ok(Some(SkillPostTapOutcome::MasterPanelOpen));
        }
        self.emit_local_debug("Battle", &format!(
            "{action_label} 技能状态未确认 step={expectation:?} confirming={confirming} elapsedMs={} retried={}",
            self.io.now().duration_since(start).as_millis(),retry.retried()
        ));
        Ok(None)
    }

    fn execute_order_change(
        &mut self,
        change: &crate::OrderChangeSelection,
        outcome: SkillPostTapOutcome,
    ) -> AutomationResult<bool> {
        #[cfg(dev)]
        let _span = battle_span!(self, "battle.order_change").entered();
        let Some(front_pos) = order_change_slot_position(change.front.as_deref(), 0..3) else {
            self.io.emit_action(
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
            self.io.emit_action(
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

        self.io.emit_action(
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
        if !self.tap_skill_step(ORDER_CHANGE_CONFIRM)? {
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
        let start = self.io.now();
        // A selection may already be visible when resuming an open dialog.
        // Never tap that marker again, even if the decision is still fading.
        let current = loop {
            if self.io.is_cancelled() || self.io.now().duration_since(start) >= SKILL_WAIT_TIMEOUT {
                return Ok(false);
            }
            if let Some(frame) = self.next_order_change_frame(probe_pos, front_probe)? {
                if frame.visible(ORDER_CHANGE_CLOSE_BUTTON_ELEMENT) == Some(true)
                    && frame.slot.is_some()
                {
                    break frame;
                }
            }
            self.io.sleep(SKILL_POLL_INTERVAL);
        };
        let mut wait;
        let mut start;
        if current.slot.as_ref().is_some_and(|s| s.selected) {
            start = self.io.now();
            wait = feedback::SlotWait::new(None);
            if wait.observe(&current, completing, Duration::ZERO) == feedback::SlotAction::Ready {
                return Ok(true);
            }
        } else {
            self.io.emit_skill_tap_debug("点击换人槽位", tap_pos);
            if !self.tap_skill_step(tap_pos)? {
                return Ok(false);
            }
            start = self.io.now();
            wait = feedback::SlotWait::new(self.io.cursor().as_ref());
            self.io.sleep(ORDER_CHANGE_SELECTION_CONFIRM_DELAY);
        }
        while !self.io.is_cancelled()
            && self.io.now().duration_since(start)
                < if wait.saw_selected {
                    SKILL_WAIT_TIMEOUT
                } else {
                    ORDER_CHANGE_SELECTION_TIMEOUT
                }
        {
            if let Some(frame) = self.next_order_change_frame(probe_pos, front_probe)? {
                match wait.observe(&frame, completing, self.io.now().duration_since(start)) {
                    feedback::SlotAction::Ready => return Ok(true),
                    feedback::SlotAction::Observe => {}
                    feedback::SlotAction::Retry => {
                        self.emit_warn(
                            "Battle",
                            &format!("Order Change {line}连续未选中，仅补点当前槽位"),
                        );
                        if !self.tap_skill_step(tap_pos)? {
                            return Ok(false);
                        }
                        // A late retry still needs a full observation window.
                        // Keep the original SlotWait so it cannot tap again.
                        start = self.io.now();
                    }
                }
            } else {
                wait.missing();
            }
            self.io.sleep(SKILL_POLL_INTERVAL);
        }
        if completing && wait.saw_selected {
            self.emit_warn("Battle", "未能同时确认换人前后排和进行更替按钮");
        } else {
            self.emit_warn("Battle", &format!("Order Change {line}选择未确认"));
        }
        Ok(false)
    }

    fn tap_skip_animation_button(&mut self, reason: &str) {
        if self.io.is_cancelled() {
            return;
        }
        self.emit_local_debug("Battle", &format!("点击战斗跳过区: {reason}"));
        if let Err(error) = self.io.try_tap(SKIP_ANIMATION_BUTTON) {
            self.emit_warn(
                "Battle",
                &format!("{reason}点击失败，继续等待画面恢复（{error}）"),
            );
        }
    }
}

mod feedback;
mod selection;
use crate::runner::feedback::{Observation, StepRetry};
mod ordinary;
use crate::screen::SkillIconState;
use ordinary::{OrdinarySkill, SkillActor, SkillPress, SkillResult};

mod helpers;
pub(crate) use helpers::*;

#[cfg(test)]
pub(super) mod battle_simulation;
