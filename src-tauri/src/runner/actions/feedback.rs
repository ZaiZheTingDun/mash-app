use super::*;
use crate::screen::SkillFrame;
use serde_json::json;

impl Runner {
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
