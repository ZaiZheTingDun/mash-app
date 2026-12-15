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
    fn press(&mut self, skill: &OrdinarySkill<'_>, retry: bool) -> AutomationResult<bool>;
    fn confirm(
        &mut self,
        skill: &OrdinarySkill<'_>,
        expected: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>>;
    fn choose(
        &mut self,
        selection: &crate::SkillSelection,
        sample: Option<[u8; 32]>,
        targeted: bool,
    ) -> AutomationResult<Option<SkillPostTapExpectation>>;
    fn wait_target(&mut self, clicked: Option<Point>) -> AutomationResult<bool>;
    fn target(&mut self, point: Point) -> bool;
    fn wait_activation(&mut self) -> AutomationResult<bool>;
    fn finish(&mut self) -> AutomationResult<bool>;
    fn fail(&mut self, label: &str, reason: &str) -> bool;
}

impl OrdinarySkill<'_> {
    pub(super) fn play(&self, io: &mut impl SkillIo, verify: bool) -> AutomationResult<bool> {
        let expected = skill_post_tap_expectation(self.selection, self.target, false);
        let mut retry = false;
        loop {
            if !io.press(self, retry)? {
                let reason = match self.actor {
                    SkillActor::Servant => "点击技能按钮失败",
                    SkillActor::Master => "点击御主技能失败",
                };
                return Ok(io.fail(self.label, reason));
            }
            let can_retry = verify && !retry && matches!(self.actor, SkillActor::Servant);
            retry = true;
            let outcome = io.confirm(self, expected)?;
            let mut observed = match outcome {
                Some(SkillPostTapOutcome::Unchanged) if can_retry => continue,
                Some(SkillPostTapOutcome::MasterPanelOpen) => {
                    return Ok(io.fail(self.label, MASTER_PANEL_STILL_OPEN_MESSAGE));
                }
                None | Some(SkillPostTapOutcome::Unchanged) => {
                    return Ok(io.fail(self.label, SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE))
                }
                Some(SkillPostTapOutcome::AlreadyUsed) => return Ok(true),
                Some(SkillPostTapOutcome::Confirmed | SkillPostTapOutcome::OptionsReady(_)) => None,
                Some(SkillPostTapOutcome::Observed(stage)) => Some(stage),
            };
            if let Some(option) = self.selection {
                let sample = match outcome {
                    Some(SkillPostTapOutcome::OptionsReady(sample)) => Some(sample),
                    _ => None,
                };
                observed = io.choose(option, sample, self.target.is_some())?;
                if observed.is_none() {
                    return Ok(io.fail(self.label, "技能二次选择未确认"));
                }
            }
            if let Some(point) = self.target {
                if observed != Some(SkillPostTapExpectation::TargetPicker)
                    && !io.wait_target(None)?
                {
                    return Ok(io.fail(self.label, "等待目标选择框出现超时"));
                }
                // The skill may already have fired. No failures past this tap
                // can safely send another activation.
                if !io.target(point) {
                    return Ok(io.fail(self.label, "点击技能目标失败"));
                }
                if !io.wait_target(Some(point))? {
                    return Ok(io.fail(self.label, "等待目标选择框关闭超时"));
                }
            } else if verify
                && observed != Some(SkillPostTapExpectation::ActivationStart)
                && !io.wait_activation()?
            {
                return Ok(io.fail(self.label, SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE));
            }
            if !io.finish()? {
                return Ok(io.fail(self.label, "等待攻击按钮超时"));
            }
            return Ok(true);
        }
    }
}

impl<D: SkillDevice> SkillIo for SkillExecutor<'_, D> {
    fn press(&mut self, skill: &OrdinarySkill<'_>, retry: bool) -> AutomationResult<bool> {
        if matches!(skill.actor, SkillActor::Master) {
            return self.press_master_skill(skill.button);
        }
        if retry {
            self.emit_warn("Battle", "技能点击未确认生效，重试一次");
        }
        self.io.emit_skill_tap_debug("点击从者技能", skill.button);
        Ok(self.tap_skill_step(skill.button))
    }
    fn confirm(
        &mut self,
        skill: &OrdinarySkill<'_>,
        expected: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>> {
        let icon = matches!(skill.actor, SkillActor::Master).then_some(skill.button);
        self.handle_skill_post_tap(skill.label, expected, icon)
    }
    fn choose(
        &mut self,
        selection: &crate::SkillSelection,
        sample: Option<[u8; 32]>,
        targeted: bool,
    ) -> AutomationResult<Option<SkillPostTapExpectation>> {
        self.execute_skill_selection(selection, sample, targeted)
    }
    fn wait_target(&mut self, clicked: Option<Point>) -> AutomationResult<bool> {
        if let Some(point) = clicked {
            self.wait_target_closed(point)
        } else {
            self.wait_for_element_visible(
                "Battle",
                SKILL_TARGET_CLOSE_BUTTON_ELEMENT,
                SKILL_WAIT_TIMEOUT,
                "等待目标选择框出现…",
                "等待目标选择框出现超时",
            )
        }
    }
    fn target(&mut self, point: Point) -> bool {
        self.io.emit_skill_tap_debug("点击技能目标", point);
        self.tap_skill_step(point)
    }
    fn wait_activation(&mut self) -> AutomationResult<bool> {
        self.wait_for_skill_activation_start()
    }
    fn finish(&mut self) -> AutomationResult<bool> {
        if self.io.is_cancelled() {
            return Ok(false);
        }
        let _ = self.tap_skip_animation_button("普通技能后跳过");
        self.io.sleep(ACTION_DELAY);
        self.wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)
    }
    fn fail(&mut self, label: &str, reason: &str) -> bool {
        self.fail_skill_execution(label, reason)
    }
}

#[cfg(test)]
mod tests;
