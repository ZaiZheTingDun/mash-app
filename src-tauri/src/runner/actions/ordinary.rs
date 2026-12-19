//! One ordinary servant or master skill. Panel opening, order changes and
//! command spells have distinct confirmation sequences in the caller.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum SkillStart {
    Servant(Point),
    // The panel and icon have already been handled with their own retry limits.
    Master(SkillPostTapOutcome),
}

pub(super) struct OrdinarySkill<'a> {
    pub(super) start: SkillStart,
    pub(super) label: &'a str,
    pub(super) target: Option<Point>,
    pub(super) selection: Option<&'a crate::SkillSelection>,
}

pub(super) trait SkillIo {
    fn press(&mut self, button: Point, retry: bool) -> bool;
    fn confirm(
        &mut self,
        label: &str,
        expected: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>>;
    fn choose(&mut self, selection: &crate::SkillSelection, label: &str) -> bool;
    fn wait_target(&mut self, visible: bool) -> AutomationResult<bool>;
    fn target(&mut self, point: Point) -> bool;
    fn wait_activation(&mut self) -> AutomationResult<bool>;
    fn finish(&mut self, master_confirmed: bool) -> AutomationResult<bool>;
    fn fail(&mut self, label: &str, reason: &str) -> bool;
}

impl OrdinarySkill<'_> {
    pub(super) fn play(&self, io: &mut impl SkillIo, verify: bool) -> AutomationResult<bool> {
        let expected = skill_post_tap_expectation(self.selection, self.target, false);
        let mut retry = false;
        loop {
            let can_retry = verify && !retry && matches!(self.start, SkillStart::Servant(_));
            let outcome = match self.start {
                SkillStart::Master(response) => Some(response),
                SkillStart::Servant(button) => {
                    if !io.press(button, retry) {
                        return Ok(io.fail(self.label, "点击技能按钮失败"));
                    }
                    retry = true;
                    io.confirm(self.label, expected)?
                }
            };
            match outcome {
                None if can_retry => continue,
                None => return Ok(io.fail(self.label, SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE)),
                Some(SkillPostTapOutcome::AlreadyUsed) => return Ok(true),
                Some(
                    SkillPostTapOutcome::Confirmed | SkillPostTapOutcome::ProceedWithoutDialog,
                ) => {}
            }
            if let Some(option) = self.selection {
                if !io.choose(option, self.label) {
                    return Ok(false);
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
            } else if verify
                && !matches!(
                    self.start,
                    SkillStart::Master(SkillPostTapOutcome::ProceedWithoutDialog)
                )
                && !io.wait_activation()?
            {
                if can_retry {
                    continue;
                }
                return Ok(io.fail(self.label, SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE));
            }
            let confirmed = matches!(
                self.start,
                SkillStart::Master(SkillPostTapOutcome::Confirmed)
            );
            if !io.finish(confirmed)? {
                return Ok(io.fail(self.label, "等待攻击按钮超时"));
            }
            return Ok(true);
        }
    }
}

impl SkillIo for Runner {
    fn press(&mut self, button: Point, retry: bool) -> bool {
        if retry {
            self.emit_warn("Battle", "技能点击未确认生效，重试一次");
        }
        self.emit_skill_tap_debug("点击从者技能", button);
        if !self.tap_at("Battle", button) {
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
    fn finish(&mut self, master_confirmed: bool) -> AutomationResult<bool> {
        if master_confirmed {
            // A lingering confirmation must not receive another tap.
            self.skip_skill_animation();
        } else {
            self.skip_after_skill()?;
        }
        self.wait_for_attack_button("Battle", SKILL_WAIT_TIMEOUT)
    }
    fn fail(&mut self, label: &str, reason: &str) -> bool {
        self.fail_skill_execution(label, reason)
    }
}

#[cfg(test)]
mod tests;
