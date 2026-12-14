use super::*;
use crate::screen::SkillFrame;
use serde_json::json;

/// Only the current step can be replayed. A timeout without another
/// matching frame, including a stalled decoder, never authorizes input.
#[derive(Default)]
pub(super) struct StepRetry {
    consecutive: u32,
    retried: bool,
}

impl StepRetry {
    pub(super) fn due(&mut self, same: bool, elapsed: Duration, enabled: bool) -> bool {
        self.consecutive = if same { self.consecutive + 1 } else { 0 };
        if enabled
            && !self.retried
            && self.consecutive >= 2
            && elapsed >= SKILL_ACTIVATION_START_TIMEOUT
        {
            self.retried = true;
            return true;
        }
        false
    }
}

impl Runner {
    pub(super) fn wait_target_closed(&mut self, point: Point) -> AutomationResult<bool> {
        let start = Instant::now();
        let mut retry = StepRetry::default();
        while !self.is_cancelled() && start.elapsed() < SKILL_WAIT_TIMEOUT {
            let frame =
                self.next_skill_frame(&[SKILL_TARGET_CLOSE_BUTTON_ELEMENT], false, None, None)?;
            if let Some(frame) = frame {
                let visible = frame.visible(SKILL_TARGET_CLOSE_BUTTON_ELEMENT);
                if visible == Some(false) {
                    return Ok(true);
                }
                if retry.due(
                    visible == Some(true),
                    start.elapsed(),
                    self.config.verify_skill_activation,
                ) {
                    self.emit_warn("Battle", "目标选择框仍在，仅重试技能目标");
                    if !self.tap_skill_step(point) {
                        return Ok(false);
                    }
                }
            }
            battle_step!(self, "battle.poll_wait", thread::sleep(SKILL_POLL_INTERVAL));
        }
        Ok(false)
    }

    pub(super) fn tap_skill_step(&mut self, point: Point) -> bool {
        if self.is_cancelled() {
            return false;
        }
        match self
            .sidecar()
            .probe_skill_frame(json!({"cursorOnly": true}))
        {
            Ok(mark) => self.skill_cursor = mark.frame,
            Err(err) => self.emit_local_debug("Battle", &format!("读取技能点击前帧号失败: {err}")),
        }
        !self.is_cancelled() && self.tap_at("Battle", point)
    }

    pub(in crate::runner) fn next_skill_frame(
        &mut self,
        elements: &[&str],
        dialog: bool,
        selection: Option<SelectionDialogKind>,
        slot: Option<Point>,
    ) -> AutomationResult<Option<SkillFrame>> {
        let request = json!({
            "after": self.skill_cursor,
            "elements": elements,
            "dialog": dialog.then(|| json!({
                "templateKey": SKILL_USE_DIALOG_TEMPLATE,
                "dialogRegion": SKILL_USE_DIALOG_REGION,
                "dialogThreshold": SKILL_USE_DIALOG_THRESHOLD,
                "confirmRegion": SKILL_USE_CONFIRM_REGION,
            })),
            "capture": dialog && self.config.auto_capture_skill_use_probe,
            "selection": selection.map(|kind| json!({
                "templateKey": SKILL_SELECTION_CLOSE_BUTTON_TEMPLATE,
                "region": skill_selection_close_region(kind),
            })),
            "slot": slot,
        });
        let mut snapshot = match self.sidecar().probe_skill_frame(request).recoverable()? {
            Ok(frame) => frame,
            Err(error) => {
                self.emit_local_debug("Battle", &format!("技能画面探测失败: {error}"));
                return Ok(None);
            }
        };
        let Some(cursor) = snapshot.frame.take() else {
            return Ok(None);
        };
        self.skill_cursor = Some(cursor);
        if let Some(probe) = snapshot.dialog.as_ref().filter(|probe| probe.found) {
            self.emit_local_debug(
                "Battle",
                &format!(
                    "技能确认 probe: score={:.3}, meanLuma={:.1}",
                    probe.score, probe.mean_luma
                ),
            );
        }
        if let Some(jpeg) = snapshot.jpeg_b64.take() {
            match self.capture_skill_use_probe_frame(&jpeg) {
                Ok(path) => {
                    self.emit_local_debug("Battle", &format!("技能确认截图: {}", path.display()))
                }
                Err(err) => self.emit_local_debug("Battle", &format!("技能确认截图失败: {err}")),
            }
        }
        Ok(Some(snapshot))
    }
}

impl SkillPostTapExpectation {
    pub(super) fn selection(self) -> Option<SelectionDialogKind> {
        match self {
            Self::SelectionDialog(kind) => Some(kind),
            _ => None,
        }
    }

    pub(super) fn unchanged(self, frame: &SkillFrame) -> bool {
        frame.visible(BATTLE_ACTION_MENU_ELEMENT) == Some(true)
            && frame.visible(ATTACK_BUTTON_ELEMENT) == Some(true)
            && frame.visible(SKILL_TARGET_CLOSE_BUTTON_ELEMENT) == Some(false)
            && frame.visible(ORDER_CHANGE_CLOSE_BUTTON_ELEMENT) == Some(false)
            && frame
                .dialog
                .as_ref()
                .is_some_and(|d| !d.found && d.error.is_none())
            && (self.selection().is_none() || frame.selection == Some(false))
    }

    pub(super) fn reached(self, frame: &SkillFrame) -> bool {
        match self {
            Self::ActivationStart => frame.visible(BATTLE_ACTION_MENU_ELEMENT) == Some(false),
            Self::TargetPicker => frame.visible(SKILL_TARGET_CLOSE_BUTTON_ELEMENT) == Some(true),
            Self::OrderChange => frame.visible(ORDER_CHANGE_CLOSE_BUTTON_ELEMENT) == Some(true),
            Self::SelectionDialog(_) => frame.selection == Some(true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_persistent_positive_observation_can_retry_once() {
        let mut retry = StepRetry::default();
        let timeout = SKILL_ACTIVATION_START_TIMEOUT;
        assert!(!retry.due(true, Duration::ZERO, true));
        assert!(!retry.due(false, timeout, true));
        assert!(!retry.due(true, timeout, true));
        assert!(!retry.due(true, timeout, false));
        assert!(retry.due(true, timeout, true));
        assert!(!retry.due(true, timeout * 2, true));
    }

    #[test]
    fn only_the_original_battle_hud_allows_replaying_the_skill() {
        let mut frame: SkillFrame = serde_json::from_value(json!({
            "elements": {"attack_button": true, "battle_action_menu": true, "skill_target_close_button": false, "order_change_close_button": false},
            "dialog": {"found":false,"score":0.0,"meanLuma":0.0}
        })).unwrap();
        let expected = SkillPostTapExpectation::ActivationStart;
        assert!(expected.unchanged(&frame));
        assert!(
            !SkillPostTapExpectation::SelectionDialog(SelectionDialogKind::AddInfo)
                .unchanged(&frame)
        );
        frame
            .elements
            .insert(SKILL_TARGET_CLOSE_BUTTON_ELEMENT.into(), true);
        assert!(!expected.unchanged(&frame));
        frame.elements.remove(SKILL_TARGET_CLOSE_BUTTON_ELEMENT);
        assert!(!expected.unchanged(&frame));
    }

    #[test]
    fn missing_observations_do_not_imply_activation() {
        let frame: SkillFrame = serde_json::from_value(json!({
            "frame": {"streamId":"s", "frameId": 10},
            "elements": {"attack_button": true, "skill_target_close_button":true},
            "dialog": {"found":false,"score":0.0,"meanLuma":0.0}
        }))
        .unwrap();
        assert!(!SkillPostTapExpectation::ActivationStart.reached(&frame));
        assert!(SkillPostTapExpectation::TargetPicker.reached(&frame));
        assert!(!SkillPostTapExpectation::OrderChange.reached(&frame));
    }
}
