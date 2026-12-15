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
    let same_options = frame.selection == Some(true)
        && frame.selection_sample.is_some_and(|current| {
            let delta: usize = sample
                .iter()
                .zip(current)
                .map(|(old, new)| old.abs_diff(new) as usize)
                .sum();
            delta <= 8 * sample.len()
        });
    if targeted && SkillPostTapExpectation::TargetPicker.reached(frame) {
        // A shared X and a transient title cannot override the original
        // option artwork or a positively identified option control.
        if same_options || frame.selection_enabled.is_some() {
            return ChoiceState::Unknown;
        }
        return ChoiceState::Advanced(SkillPostTapExpectation::TargetPicker);
    }
    // A shared close button cannot identify the original options by itself.
    if frame.visible(TARGET_PICKER_TITLE_ELEMENT) != Some(false) {
        return ChoiceState::Unknown;
    }
    match frame.selection {
        Some(false) => {
            if !targeted && SkillPostTapExpectation::ActivationStart.reached(frame) {
                return ChoiceState::Advanced(SkillPostTapExpectation::ActivationStart);
            }
            // The option closed, but the next stage may not have appeared yet.
            ChoiceState::Advanced(SkillPostTapExpectation::SelectionDialog(kind))
        }
        Some(true) if same_options => ChoiceState::Same,
        _ => ChoiceState::Unknown,
    }
}

impl<D: SkillDevice> SkillExecutor<'_, D> {
    pub(super) fn execute_skill_selection(
        &mut self,
        selection: &crate::SkillSelection,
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
        let start = self.io.now();
        let mut query = self.skill_frame_request(
            &[
                SKILL_TARGET_CLOSE_BUTTON_ELEMENT,
                BATTLE_ACTION_MENU_ELEMENT,
            ],
            true,
            Some(kind),
        );
        query["selection"]["option"] = serde_json::json!(point);
        query["selection"]["kind"] = serde_json::json!(selection.selection_type);
        query["selection"]["optionCount"] = serde_json::json!(selection.option_count);
        let mut sample = None;
        while sample.is_none() && self.io.now().duration_since(start) < SKILL_WAIT_TIMEOUT {
            if self.io.is_cancelled() {
                return Ok(None);
            }
            if let Some(frame) = self.read_skill_frame(query.clone())? {
                if SkillPostTapExpectation::SelectionDialog(kind).reached(&frame)
                    && frame.selection_enabled == Some(true)
                    && frame
                        .dialog
                        .as_ref()
                        .is_some_and(|d| !d.found && d.error.is_none())
                {
                    sample = frame.selection_sample;
                }
            }
            if sample.is_none() {
                self.io.sleep(SKILL_POLL_INTERVAL);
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
        self.io.emit_skill_tap_debug("点击技能二次选择", point);
        if !self.tap_skill_step(point)? {
            return Ok(None);
        }
        let start = self.io.now();
        let mut retry = StepRetry::new(self.io.cursor().as_ref());
        while !self.io.is_cancelled() && self.io.now().duration_since(start) < SKILL_WAIT_TIMEOUT {
            if let Some(frame) = self.read_skill_frame(query.clone())? {
                let state = choice_state(kind, &sample, targeted, &frame);
                if let ChoiceState::Advanced(stage) = state {
                    return Ok(Some(stage));
                }
                let elapsed = self.io.now().duration_since(start);
                if self.io.verify()
                    && elapsed < SKILL_WAIT_TIMEOUT
                    && retry.due(
                        if state == ChoiceState::Same
                            && frame.selection_enabled == Some(true)
                            && frame
                                .dialog
                                .as_ref()
                                .is_some_and(|d| !d.found && d.error.is_none())
                        {
                            Observation::Unchanged
                        } else {
                            Observation::Unknown
                        },
                        frame.frame.as_ref(),
                        elapsed,
                        SKILL_ACTIVATION_START_TIMEOUT,
                    )
                {
                    self.emit_warn("Battle", "二次选择框未变化，仅重试当前选项");
                    if !self.tap_skill_step(point)? {
                        return Ok(None);
                    }
                }
            } else {
                retry.missing();
            }
            self.io.sleep(SKILL_POLL_INTERVAL);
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
        frame.spell_target = Some(false);
        assert_eq!(state(&frame), ChoiceState::Unknown);
        frame.selection_sample = Some([130; 32]);
        for enabled in [true, false] {
            frame.selection_enabled = Some(enabled);
            assert_eq!(state(&frame), ChoiceState::Unknown);
        }
        frame.selection_enabled = None;
        for sample in [Some([130; 32]), None] {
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
    fn missing_title_cannot_authorize_an_option_tap_retry_or_target() {
        let kind = SelectionDialogKind::TreasureDevice;
        let mut frame = SkillFrame::default();
        frame
            .elements
            .insert(SKILL_TARGET_CLOSE_BUTTON_ELEMENT.into(), true);
        for selection in [Some(true), Some(false), None] {
            frame.selection = selection;
            assert!(!SkillPostTapExpectation::SelectionDialog(kind).reached(&frame));
            for sample in [Some([80; 32]), Some([130; 32]), None] {
                frame.selection_sample = sample;
                assert_eq!(
                    choice_state(kind, &[80; 32], true, &frame),
                    ChoiceState::Unknown
                );
            }
        }
    }

    #[test]
    fn option_closure_preserves_short_activation() {
        let mut frame = SkillFrame {
            selection: Some(false),
            ..Default::default()
        };
        frame
            .elements
            .insert(TARGET_PICKER_TITLE_ELEMENT.into(), false);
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
