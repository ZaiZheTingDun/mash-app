//! Follow a secondary choice into an ally picker or an animation. Several
//! pickers use the same close icon at nearly the same coordinates.
use super::*;
use crate::screen::SkillFrame;

#[derive(Debug, PartialEq)]
enum ChoiceState {
    Same,
    Unknown,
    Advanced(SkillPostTapExpectation),
}

fn choice_state(
    kind: SelectionDialogKind,
    sample: &[u8; 32],
    targeted: bool,
    frame: &SkillFrame,
) -> ChoiceState {
    let target = frame.visible(SKILL_TARGET_CLOSE_BUTTON_ELEMENT) == Some(true);
    let title = frame.visible(TARGET_PICKER_TITLE_ELEMENT);
    // The target title rules out another option tap even while its close
    // button is still fading in. The two dialogs can share that button.
    if title == Some(true) {
        return if targeted && target {
            ChoiceState::Advanced(SkillPostTapExpectation::TargetPicker)
        } else {
            ChoiceState::Unknown
        };
    }
    match frame.selection {
        Some(false) => {
            if targeted && target {
                return ChoiceState::Advanced(SkillPostTapExpectation::TargetPicker);
            }
            if !targeted && !target && SkillPostTapExpectation::ActivationStart.reached(frame) {
                return ChoiceState::Advanced(SkillPostTapExpectation::ActivationStart);
            }
            // The option closed, but the next stage may not have appeared yet.
            ChoiceState::Advanced(SkillPostTapExpectation::SelectionDialog(kind))
        }
        Some(true) => {
            let Some(current) = frame.selection_sample else {
                return ChoiceState::Unknown;
            };
            let delta: usize = sample
                .iter()
                .zip(current)
                .map(|(old, new)| old.abs_diff(new) as usize)
                .sum();
            // Only servers without a title template need the legacy transition cue.
            if title.is_none() && targeted && target && delta >= 20 * sample.len() {
                ChoiceState::Advanced(SkillPostTapExpectation::TargetPicker)
            } else if delta <= 8 * sample.len() {
                ChoiceState::Same
            } else {
                ChoiceState::Unknown
            }
        }
        None => ChoiceState::Unknown,
    }
}

impl Runner {
    pub(super) fn execute_skill_selection(
        &mut self,
        selection: &crate::SkillSelection,
        sample: Option<[u8; 32]>,
        targeted: bool,
    ) -> AutomationResult<Option<SkillPostTapExpectation>> {
        let (Some(point), Some(kind)) = (
            skill_selection_option_position(selection),
            selection_dialog_kind(&selection.selection_type),
        ) else {
            self.emit_warn("Battle", "技能二次选择配置无效或暂不支持该选项数量");
            return Ok(None);
        };
        // A game confirmation can close before the options become visible.
        let start = Instant::now();
        let mut sample = sample;
        while sample.is_none() && start.elapsed() < SKILL_WAIT_TIMEOUT {
            if self.is_cancelled() {
                return Ok(None);
            }
            if let Some(frame) =
                self.next_skill_frame(&[SKILL_TARGET_CLOSE_BUTTON_ELEMENT], true, Some(kind), None)?
            {
                if SkillPostTapExpectation::SelectionDialog(kind).reached(&frame)
                    && frame.dialog.as_ref().is_some_and(|d| !d.found)
                {
                    sample = frame.selection_sample;
                }
            }
            if sample.is_none() {
                battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_POLL_INTERVAL));
            }
        }
        let Some(sample) = sample else {
            return Ok(None);
        };
        self.emit(
            "Battle",
            &format!(
                "选择技能选项: {}",
                selection.label.as_deref().unwrap_or("未命名选项")
            ),
        );
        self.emit_skill_tap_debug("点击技能二次选择", point);
        if !self.tap_skill_step(point) {
            return Ok(None);
        }
        let start = Instant::now();
        let mut retry = StepRetry::default();
        while !self.is_cancelled() && start.elapsed() < SKILL_WAIT_TIMEOUT {
            if let Some(frame) = self.next_skill_frame(
                &[
                    SKILL_TARGET_CLOSE_BUTTON_ELEMENT,
                    BATTLE_ACTION_MENU_ELEMENT,
                ],
                false,
                Some(kind),
                None,
            )? {
                let state = choice_state(kind, &sample, targeted, &frame);
                if let ChoiceState::Advanced(stage) = state {
                    return Ok(Some(stage));
                }
                if retry.due(
                    state == ChoiceState::Same,
                    start.elapsed(),
                    self.config.verify_skill_activation,
                ) {
                    self.emit_warn("Battle", "二次选择框未变化，仅重试当前选项");
                    if !self.tap_skill_step(point) {
                        return Ok(None);
                    }
                }
            }
            battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_POLL_INTERVAL));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_title_disambiguates_a_shared_close_button_before_or_after_the_option_tap() {
        let kind = SelectionDialogKind::SelfTreasureDevice;
        let mut frame = SkillFrame {
            selection: Some(true),
            selection_sample: Some([80; 32]),
            ..Default::default()
        };
        let option = SkillPostTapExpectation::SelectionDialog(kind);
        let state = |frame: &SkillFrame| choice_state(kind, &[80; 32], true, frame);
        frame
            .elements
            .insert(TARGET_PICKER_TITLE_ELEMENT.into(), false);
        assert!(option.reached(&frame));
        assert_eq!(state(&frame), ChoiceState::Same);
        frame.selection_sample = Some([130; 32]);
        assert_eq!(state(&frame), ChoiceState::Unknown);

        frame
            .elements
            .insert(TARGET_PICKER_TITLE_ELEMENT.into(), true);
        frame.selection_sample = Some([80; 32]);
        assert!(!option.reached(&frame));
        assert_eq!(state(&frame), ChoiceState::Unknown);
        frame
            .elements
            .insert(SKILL_TARGET_CLOSE_BUTTON_ELEMENT.into(), true);
        for sample in [Some([80; 32]), None] {
            frame.selection_sample = sample;
            assert_eq!(
                state(&frame),
                ChoiceState::Advanced(SkillPostTapExpectation::TargetPicker)
            );
            assert_eq!(
                choice_state(kind, &[80; 32], false, &frame),
                ChoiceState::Unknown
            );
        }
    }

    #[test]
    fn overlapping_close_buttons_without_a_title_template_use_the_original_content_check() {
        let mut frame = SkillFrame {
            selection: Some(true),
            ..Default::default()
        };
        frame
            .elements
            .insert(SKILL_TARGET_CLOSE_BUTTON_ELEMENT.into(), true);
        let state = |frame: &SkillFrame| {
            choice_state(SelectionDialogKind::TreasureDevice, &[80; 32], true, frame)
        };
        assert_eq!(state(&frame), ChoiceState::Unknown);
        frame.selection_sample = Some([85; 32]);
        assert_eq!(state(&frame), ChoiceState::Same);
        frame.selection_sample = Some([94; 32]);
        assert_eq!(state(&frame), ChoiceState::Unknown);
        frame.selection_sample = Some([110; 32]);
        assert_eq!(
            state(&frame),
            ChoiceState::Advanced(SkillPostTapExpectation::TargetPicker)
        );
    }

    #[test]
    fn option_closure_preserves_short_activation() {
        let mut frame = SkillFrame {
            selection: Some(false),
            ..Default::default()
        };
        frame
            .elements
            .insert(BATTLE_ACTION_MENU_ELEMENT.into(), false);
        frame
            .elements
            .insert(SKILL_TARGET_CLOSE_BUTTON_ELEMENT.into(), false);
        assert_eq!(
            choice_state(SelectionDialogKind::AddInfo, &[0; 32], false, &frame),
            ChoiceState::Advanced(SkillPostTapExpectation::ActivationStart)
        );
    }
}
