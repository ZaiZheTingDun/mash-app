//! One ordinary servant or master skill. Panel opening, order changes and
//! command spells have distinct confirmation sequences in the caller.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum SkillActor {
    Servant,
    Master,
}

pub(super) struct OrdinarySkill<'a> {
    pub(super) actor: SkillActor,
    pub(super) label: &'a str,
    pub(super) button: Point,
    pub(super) target: Option<Point>,
    pub(super) selection: Option<&'a crate::SkillSelection>,
}

pub(super) trait SkillIo {
    fn press(&mut self, skill: &OrdinarySkill<'_>, retry: bool) -> bool;
    fn confirm(
        &mut self,
        label: &str,
        expected: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>>;
    fn choose(&mut self, selection: &crate::SkillSelection, label: &str) -> bool;
    fn wait_target(&mut self, visible: bool) -> AutomationResult<bool>;
    fn target(&mut self, point: Point) -> bool;
    fn wait_activation(&mut self) -> AutomationResult<bool>;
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
        let expected = skill_post_tap_expectation(self.selection, self.target, false);
        let mut retry = false;
        loop {
            if !io.press(self, retry) {
                let reason = match self.actor {
                    SkillActor::Servant => "点击技能按钮失败",
                    SkillActor::Master => "点击御主技能失败",
                };
                return Ok(io.fail(self.label, reason));
            }
            let can_retry = verify && !retry;
            retry = true;
            match io.confirm(self.label, expected)? {
                None if can_retry => continue,
                None => return Ok(io.fail(self.label, SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE)),
                Some(SkillPostTapOutcome::AlreadyUsed) => return Ok(SkillExecution::AlreadyUsed),
                Some(
                    SkillPostTapOutcome::Confirmed | SkillPostTapOutcome::ProceedWithoutDialog,
                ) => {}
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
                if !io.target(point) {
                    return Ok(io.fail(self.label, "点击技能目标失败"));
                }
                if !io.wait_target(false)? {
                    return Ok(io.fail(self.label, "等待目标选择框关闭超时"));
                }
            } else if verify && !io.wait_activation()? {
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
    }
}

impl SkillIo for Runner {
    fn press(&mut self, skill: &OrdinarySkill<'_>, retry: bool) -> bool {
        if retry {
            self.emit_warn("Battle", "技能点击未确认生效，重试一次");
        }
        let label = match skill.actor {
            SkillActor::Servant => "点击从者技能",
            SkillActor::Master => "点击御主技能",
        };
        self.emit_skill_tap_debug(label, skill.button);
        if !self.tap_at("Battle", skill.button) {
            return false;
        }
        battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_TAP_DELAY));
        true
    }
    fn confirm(
        &mut self,
        label: &str,
        expected: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>> {
        self.handle_skill_post_tap(label, expected)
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
