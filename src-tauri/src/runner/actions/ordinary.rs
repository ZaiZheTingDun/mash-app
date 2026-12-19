//! Servant and master skills share a single retry boundary before commitment.
use super::*;
use master::{Panel, PanelIo};

#[derive(Clone, Copy)]
pub(super) enum SkillActor<'a> {
    Servant,
    Master,
    OrderChange(&'a crate::OrderChangeSelection),
}

pub(super) struct OrdinarySkill<'a> {
    pub(super) actor: SkillActor<'a>,
    pub(super) label: &'a str,
    pub(super) button: Point,
    pub(super) target: Option<Point>,
    pub(super) selection: Option<&'a crate::SkillSelection>,
}

pub(super) trait SkillIo: PanelIo {
    fn press(&mut self, skill: &OrdinarySkill<'_>, retry: bool) -> bool;
    fn confirm(
        &mut self,
        skill: &OrdinarySkill<'_>,
        expected: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>>;
    fn choose(&mut self, selection: &crate::SkillSelection, label: &str) -> bool;
    fn wait_target(&mut self, visible: bool) -> AutomationResult<bool>;
    fn target(&mut self, point: Point) -> bool;
    fn wait_activation(&mut self) -> AutomationResult<bool>;
    fn wait_order_change(&mut self) -> AutomationResult<bool>;
    fn order_change(&mut self, change: &crate::OrderChangeSelection) -> AutomationResult<bool>;
    fn finish(&mut self) -> AutomationResult<bool>;
    fn fail(&mut self, label: &str, reason: &str) -> SkillExecution;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SkillExecution {
    Applied,
    AlreadyUsed,
    Failed,
}

impl OrdinarySkill<'_> {
    pub(super) fn play(
        &self,
        io: &mut impl SkillIo,
        verify: bool,
    ) -> AutomationResult<SkillExecution> {
        let master = !matches!(self.actor, SkillActor::Servant);
        let expected = skill_post_tap_expectation(
            self.selection,
            self.target,
            matches!(self.actor, SkillActor::OrderChange(_)),
        );
        let mut previous = None;
        for retry in [false, true] {
            if io.cancelled() {
                return Ok(SkillExecution::Failed);
            }
            let can_retry = !retry && (master || verify);
            let panel = if master {
                Some(master::prepare(io, previous.as_ref(), expected)?)
            } else {
                None
            };
            let outcome = match panel {
                Some(Panel::MissedToggle(frame)) if can_retry => {
                    previous = Some(frame);
                    continue;
                }
                Some(Panel::Unavailable | Panel::MissedToggle(_)) => {
                    if io.cancelled() {
                        return Ok(SkillExecution::Failed);
                    }
                    let message = if retry {
                        "未能确认御主面板可操作，未重发技能"
                    } else {
                        "未确认御主面板展开，未点击技能图标"
                    };
                    return Ok(io.fail(self.label, message));
                }
                Some(Panel::Observed) => Some(SkillPostTapOutcome::ProceedWithoutDialog),
                Some(Panel::PendingDialog) => io.confirm(self, expected)?,
                Some(Panel::Ready(_)) | None => {
                    if let Some(Panel::Ready(frame)) = panel {
                        previous = Some(frame);
                    }
                    if !io.press(self, retry) {
                        return Ok(io.fail(self.label, "点击技能按钮失败"));
                    }
                    io.confirm(self, expected)?
                }
            };
            if io.cancelled() {
                return Ok(SkillExecution::Failed);
            }
            match outcome {
                None if can_retry => continue,
                None => return Ok(io.fail(self.label, SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE)),
                Some(SkillPostTapOutcome::AlreadyUsed) => return Ok(SkillExecution::AlreadyUsed),
                Some(
                    SkillPostTapOutcome::Confirmed | SkillPostTapOutcome::ProceedWithoutDialog,
                ) => {}
            }
            if let SkillActor::OrderChange(change) = self.actor {
                if !io.wait_order_change()? {
                    if can_retry {
                        continue;
                    }
                    return Ok(io.fail(self.label, "等待换人框出现超时"));
                }
                // Once slot selection begins, never replay the master skill.
                if io.cancelled() {
                    return Ok(SkillExecution::Failed);
                }
                if !io.order_change(change)? {
                    return Ok(io.fail(self.label, "Order Change 执行失败"));
                }
                return Ok(SkillExecution::Applied);
            }
            if let Some(option) = self.selection {
                if !io.choose(option, self.label) {
                    return Ok(SkillExecution::Failed);
                }
            }
            if let Some(point) = self.target {
                if !io.wait_target(true)? {
                    if can_retry {
                        continue;
                    }
                    return Ok(io.fail(self.label, "等待目标选择框出现超时"));
                }
                // The skill may already have fired. No failures past this tap
                // can safely send another activation.
                if io.cancelled() {
                    return Ok(SkillExecution::Failed);
                }
                if !io.target(point) {
                    return Ok(io.fail(self.label, "点击技能目标失败"));
                }
                if !io.wait_target(false)? {
                    return Ok(io.fail(self.label, "等待目标选择框关闭超时"));
                }
            } else if verify
                && !(master && outcome == Some(SkillPostTapOutcome::ProceedWithoutDialog))
                && !io.wait_activation()?
            {
                if can_retry {
                    continue;
                }
                return Ok(io.fail(self.label, SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE));
            }
            if !io.finish()? {
                return Ok(io.fail(self.label, "等待攻击按钮超时"));
            }
            return Ok(SkillExecution::Applied);
        }
        Ok(io.fail(self.label, SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE))
    }
}

impl SkillIo for Runner {
    fn press(&mut self, skill: &OrdinarySkill<'_>, retry: bool) -> bool {
        if retry {
            self.emit_warn("Battle", &format!("{} 未确认生效，重试一次", skill.label));
        }
        if matches!(skill.actor, SkillActor::Servant) {
            self.emit_skill_tap_debug("点击从者技能", skill.button);
            if !self.tap_at("Battle", skill.button) {
                return false;
            }
        } else {
            self.tap_master_control(skill.button, "点击御主技能");
        }
        battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_TAP_DELAY));
        true
    }
    fn confirm(
        &mut self,
        skill: &OrdinarySkill<'_>,
        expected: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>> {
        self.handle_skill_post_tap(skill, expected)
    }
    fn choose(&mut self, selection: &crate::SkillSelection, label: &str) -> bool {
        self.execute_skill_selection(selection, label)
    }
    fn wait_target(&mut self, visible: bool) -> AutomationResult<bool> {
        if visible {
            self.emit_debug("Battle", "等待目标选择框出现");
            self.wait_for_element_visible(
                "Battle",
                SKILL_TARGET_CLOSE_BUTTON_ELEMENT,
                SKILL_WAIT_TIMEOUT,
                "等待目标选择框出现…",
                "等待目标选择框出现超时",
            )
        } else {
            self.emit_debug("Battle", "等待目标选择框关闭");
            self.wait_for_element_hidden(
                "Battle",
                SKILL_TARGET_CLOSE_BUTTON_ELEMENT,
                SKILL_WAIT_TIMEOUT,
                "等待目标选择框关闭…",
                "等待目标选择框关闭超时",
            )
        }
    }
    fn target(&mut self, point: Point) -> bool {
        self.emit_skill_tap_debug("点击技能目标", point);
        self.tap_at("Battle", point)
    }
    fn wait_activation(&mut self) -> AutomationResult<bool> {
        self.wait_for_skill_activation_start()
    }
    fn wait_order_change(&mut self) -> AutomationResult<bool> {
        self.emit_debug("Battle", "等待换人框出现");
        self.wait_for_element_visible(
            "Battle",
            ORDER_CHANGE_CLOSE_BUTTON_ELEMENT,
            SKILL_WAIT_TIMEOUT,
            "等待换人框出现…",
            "等待换人框出现超时",
        )
    }
    fn order_change(&mut self, change: &crate::OrderChangeSelection) -> AutomationResult<bool> {
        if !self.execute_order_change(change)?
            || !self.wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)?
        {
            return Ok(false);
        }
        battle_step!(
            self,
            "battle.poll_wait",
            thread::sleep(ORDER_CHANGE_EXTRA_SETTLE)
        );
        Ok(true)
    }
    fn finish(&mut self) -> AutomationResult<bool> {
        self.skip_after_skill()?;
        self.wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)
    }
    fn fail(&mut self, label: &str, reason: &str) -> SkillExecution {
        self.fail_skill_execution(label, reason);
        SkillExecution::Failed
    }
}

#[cfg(test)]
mod tests;
