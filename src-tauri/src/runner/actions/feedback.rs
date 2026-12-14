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

impl SkillFrame {
    pub(in crate::runner) fn battle_dialog_open(&self) -> bool {
        self.visible(BATTLE_DIALOG_CLOSE_ELEMENT) == Some(true)
    }

    pub(in crate::runner) fn battle_ready(&self) -> bool {
        self.visible(ATTACK_BUTTON_ELEMENT) == Some(true)
            && self.visible(BATTLE_ACTION_MENU_ELEMENT) == Some(true)
            && !self.battle_dialog_open()
    }
}

pub(super) fn possible_late_dialog(frame: &SkillFrame) -> bool {
    frame.visible(BATTLE_ACTION_MENU_ELEMENT) == Some(false)
        && frame.visible(ATTACK_BUTTON_ELEMENT) == Some(true)
        && frame.dialog.as_ref().is_some_and(|d| !d.found)
}

#[derive(Default)]
pub(super) struct SlotWait {
    pub(super) saw_selected: bool,
    retry: StepRetry,
}

#[derive(Debug, PartialEq)]
pub(super) enum SlotAction {
    Ready,
    Observe,
    Retry,
}

impl SlotWait {
    pub(super) fn observe(
        &mut self,
        frame: &SkillFrame,
        completing: bool,
        elapsed: Duration,
    ) -> SlotAction {
        let marker = frame
            .slot
            .as_ref()
            .filter(|_| frame.visible(ORDER_CHANGE_CLOSE_BUTTON_ELEMENT) == Some(true));
        // Never toggle a selected slot off, even if its marker flickers while
        // the confirmation button is still dim.
        self.saw_selected |= marker.is_some_and(|m| m.selected);
        let selected = marker.and_then(|m| {
            // A lit button with a missing marker could mean a different pair.
            if completing
                && (m.front_selected != Some(true)
                    || m.confirm_enabled
                        .is_some_and(|enabled| enabled != m.selected))
            {
                return None;
            }
            Some(m.selected)
        });
        if selected == Some(true) {
            SlotAction::Ready
        } else if self
            .retry
            .due(selected == Some(false), elapsed, !self.saw_selected)
        {
            SlotAction::Retry
        } else {
            SlotAction::Observe
        }
    }
}

#[derive(Debug, PartialEq)]
enum PanelAction {
    Open,
    Press,
    Observe,
}

fn panel_action(frame: Option<&SkillFrame>, retry: bool) -> PanelAction {
    if frame.is_some_and(SkillFrame::battle_dialog_open) {
        return PanelAction::Observe;
    }
    let hud = frame.filter(|f| f.battle_ready());
    match hud.and_then(|f| f.master_panel) {
        Some(true) => PanelAction::Press,
        Some(false) => PanelAction::Open,
        None if retry => PanelAction::Observe,
        None => PanelAction::Open,
    }
}

const PICKER_BUTTONS: [&str; 2] = [
    SKILL_TARGET_CLOSE_BUTTON_ELEMENT,
    COMMAND_SPELL_CLOSE_BUTTON_ELEMENT,
];

/// The command menu, confirmation and ally picker share a close button.
/// Conflicting cues cannot justify tapping a target, retrying it or declaring closure.
fn validate_picker(frame: &mut SkillFrame) {
    for button in PICKER_BUTTONS {
        if frame.visible(button) != frame.visible(TARGET_PICKER_TITLE_ELEMENT) {
            frame.elements.remove(button);
        }
    }
}

impl Runner {
    pub(super) fn press_master_skill(
        &mut self,
        button: Point,
        retry: bool,
    ) -> AutomationResult<bool> {
        let query = || {
            json!({
                "masterPanel": true,
                "elements": [BATTLE_ACTION_MENU_ELEMENT, ATTACK_BUTTON_ELEMENT, BATTLE_DIALOG_CLOSE_ELEMENT],
            })
        };
        // Inspect the current panel without consuming a possible late response.
        // On Observe, handle_skill_post_tap can still read that response.
        let panel = self
            .sidecar()
            .probe_skill_frame(query())
            .recoverable()?
            .ok();
        match panel_action(panel.as_ref(), retry) {
            PanelAction::Observe => {
                self.emit_debug("Battle", "御主面板或战斗界面已变化，继续观察技能响应");
                return Ok(true);
            }
            PanelAction::Press => {}
            PanelAction::Open => {
                self.emit("Battle", "打开御主技能面板");
                self.emit_skill_tap_debug("点击御主技能面板", EQUIPMENT_BUTTON);
                if !self.tap_skill_step(EQUIPMENT_BUTTON) {
                    return Ok(false);
                }
                let start = Instant::now();
                while !self.is_cancelled() {
                    battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
                    let frame = self.read_skill_frame(query())?;
                    if frame.as_ref().is_some_and(SkillFrame::battle_dialog_open) {
                        return Ok(true);
                    }
                    if panel_action(frame.as_ref(), retry) == PanelAction::Press {
                        break;
                    }
                    if start.elapsed() >= SKILL_ACTIVATION_START_TIMEOUT {
                        if retry && panel_action(frame.as_ref(), true) == PanelAction::Observe {
                            return Ok(true);
                        }
                        self.emit_debug("Battle", "未确认御主面板展开，继续通过技能响应判断");
                        break;
                    }
                }
            }
        }
        self.emit_skill_tap_debug("点击御主技能", button);
        Ok(self.tap_skill_step(button))
    }

    pub(super) fn wait_target_closed(&mut self, point: Point) -> AutomationResult<bool> {
        let start = Instant::now();
        let mut retry = StepRetry::default();
        while !self.is_cancelled() && start.elapsed() < SKILL_WAIT_TIMEOUT {
            let frame = self.next_skill_frame(&[SKILL_TARGET_CLOSE_BUTTON_ELEMENT], false, None)?;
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
    ) -> AutomationResult<Option<SkillFrame>> {
        let check_picker = matches!(self.server, Server::Cn | Server::Jp)
            && elements.iter().any(|name| PICKER_BUTTONS.contains(name));
        let mut elements = elements.to_vec();
        if elements.contains(&BATTLE_ACTION_MENU_ELEMENT) {
            elements.push(BATTLE_DIALOG_CLOSE_ELEMENT);
        }
        if check_picker {
            elements.push(TARGET_PICKER_TITLE_ELEMENT);
        }
        let request = json!({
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
        });
        let mut frame = self.read_skill_frame(request)?;
        if let Some(snapshot) = frame.as_mut().filter(|_| check_picker) {
            validate_picker(snapshot);
        }
        Ok(frame)
    }

    pub(super) fn next_order_change_frame(
        &mut self,
        slot: Point,
        front_slot: Option<Point>,
    ) -> AutomationResult<Option<SkillFrame>> {
        self.read_skill_frame(json!({
            "elements": [ORDER_CHANGE_CLOSE_BUTTON_ELEMENT],
            "slot": slot,
            "frontSlot": front_slot,
        }))
    }

    fn read_skill_frame(
        &mut self,
        mut request: serde_json::Value,
    ) -> AutomationResult<Option<SkillFrame>> {
        request["after"] = json!(self.skill_cursor);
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
        frame.battle_ready()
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
            Self::ActivationStart => {
                !frame.battle_dialog_open()
                    && frame.visible(BATTLE_ACTION_MENU_ELEMENT) == Some(false)
            }
            Self::TargetPicker => frame.visible(SKILL_TARGET_CLOSE_BUTTON_ELEMENT) == Some(true),
            Self::OrderChange => frame.visible(ORDER_CHANGE_CLOSE_BUTTON_ELEMENT) == Some(true),
            Self::SelectionDialog(_) => {
                frame.selection == Some(true)
                    && frame.visible(TARGET_PICKER_TITLE_ELEMENT) != Some(true)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_controls_cannot_release_battle_or_retry_input_through_a_dialog() {
        let mut frame: SkillFrame = serde_json::from_value(json!({
            "elements": {"attack_button": true, "battle_action_menu": true, "battle_dialog_close_button": true,
                         "skill_target_close_button": false, "order_change_close_button": false},
            "dialog": {"found":false,"score":0.0,"meanLuma":0.0},
            "masterPanel": true
        })).unwrap();
        assert!(frame.battle_dialog_open());
        assert!(!frame.battle_ready());
        assert!(!SkillPostTapExpectation::ActivationStart.unchanged(&frame));
        assert_eq!(panel_action(Some(&frame), true), PanelAction::Observe);
        frame
            .elements
            .insert(BATTLE_ACTION_MENU_ELEMENT.into(), false);
        assert!(!SkillPostTapExpectation::ActivationStart.reached(&frame));
        frame
            .elements
            .insert(BATTLE_DIALOG_CLOSE_ELEMENT.into(), false);
        assert!(!frame.battle_ready());
        frame
            .elements
            .insert(BATTLE_ACTION_MENU_ELEMENT.into(), true);
        assert!(frame.battle_ready());
        assert_eq!(panel_action(Some(&frame), false), PanelAction::Press);
        frame.elements.remove(BATTLE_DIALOG_CLOSE_ELEMENT);
        assert!(frame.battle_ready());
    }

    #[test]
    fn skill_and_spell_pickers_need_matching_title_and_close_button() {
        for button in PICKER_BUTTONS {
            for (close, title, expected) in [
                (true, Some(false), None), // spell menu / confirmation
                (true, None, None),
                (true, Some(true), Some(true)),
                (false, Some(true), None),
                (false, Some(false), Some(false)),
            ] {
                let mut frame = SkillFrame::default();
                frame.elements.insert(button.into(), close);
                if let Some(value) = title {
                    frame
                        .elements
                        .insert(TARGET_PICKER_TITLE_ELEMENT.into(), value);
                }
                validate_picker(&mut frame);
                assert_eq!(frame.visible(button), expected);
                if button == SKILL_TARGET_CLOSE_BUTTON_ELEMENT {
                    assert_eq!(
                        SkillPostTapExpectation::TargetPicker.reached(&frame),
                        expected == Some(true)
                    );
                }
            }
        }
    }

    #[test]
    fn fading_menu_checks_for_a_late_dialog_without_requiring_another_hidden_menu() {
        let mut frame: SkillFrame = serde_json::from_value(json!({
            "elements":{"battle_action_menu":false, "attack_button":true},
            "dialog":{"found":false, "score":0.0, "meanLuma":0.0}
        }))
        .unwrap();
        assert!(possible_late_dialog(&frame));
        assert!(SkillPostTapExpectation::ActivationStart.reached(&frame));
        frame.dialog.as_mut().unwrap().found = true;
        assert!(!possible_late_dialog(&frame));
        frame.dialog.as_mut().unwrap().found = false;
        frame.elements.insert(ATTACK_BUTTON_ELEMENT.into(), false);
        assert!(!possible_late_dialog(&frame));
    }

    #[test]
    fn panel_and_slot_require_the_matching_screen() {
        let mut frame: SkillFrame = serde_json::from_value(json!({
            "masterPanel":true, "slot":{"selected":false, "brightCount":0, "sampleLumas":[12.0]},
            "elements":{"battle_action_menu":true}
        }))
        .unwrap();
        assert_eq!(panel_action(Some(&frame), true), PanelAction::Observe);
        frame.elements.insert(ATTACK_BUTTON_ELEMENT.into(), true);
        assert_eq!(panel_action(Some(&frame), true), PanelAction::Press);
        assert_eq!(panel_action(Some(&frame), false), PanelAction::Press);
        frame.master_panel = Some(false);
        assert_eq!(panel_action(Some(&frame), true), PanelAction::Open);
        frame.master_panel = None;
        assert_eq!(panel_action(Some(&frame), true), PanelAction::Observe);
        let mut wait = SlotWait::default();
        let elapsed = SKILL_ACTIVATION_START_TIMEOUT;
        assert_eq!(wait.observe(&frame, false, elapsed), SlotAction::Observe);
        frame
            .elements
            .insert(ORDER_CHANGE_CLOSE_BUTTON_ELEMENT.into(), true);
        assert_eq!(wait.observe(&frame, false, elapsed), SlotAction::Observe);
        assert_eq!(wait.observe(&frame, false, elapsed), SlotAction::Retry);
        frame.slot.as_mut().unwrap().selected = true;
        assert_eq!(wait.observe(&frame, false, elapsed), SlotAction::Ready);
        frame.slot = None;
        assert_eq!(wait.observe(&frame, false, elapsed), SlotAction::Observe);
    }

    fn pair_frame(front: Option<bool>, back: bool, enabled: Option<bool>) -> SkillFrame {
        serde_json::from_value(json!({
            "elements":{"order_change_close_button":true},
            "slot":{"selected":back, "brightCount":u8::from(back), "sampleLumas":[],
                    "frontSelected":front, "confirmEnabled":enabled},
        }))
        .unwrap()
    }

    #[test]
    fn order_change_checks_both_selected_slots_and_button_on_the_same_frame() {
        use SlotAction::*;
        for (front, back, enabled, expected) in [
            (Some(true), true, Some(true), Ready),
            (Some(true), false, Some(false), Retry),
            (Some(false), true, Some(false), Observe),
            (Some(false), true, Some(true), Observe),
            (Some(true), false, Some(true), Observe),
            (Some(true), true, Some(false), Observe),
            (None, true, Some(true), Observe),
            // Unknown brightness alone must not block two matching markers.
            (Some(true), true, None, Ready),
        ] {
            let mut frame = pair_frame(front, back, enabled);
            let mut wait = SlotWait::default();
            wait.observe(&frame, true, Duration::ZERO);
            assert_eq!(
                wait.observe(&frame, true, SKILL_ACTIVATION_START_TIMEOUT),
                expected
            );
            frame
                .elements
                .insert(ORDER_CHANGE_CLOSE_BUTTON_ELEMENT.into(), false);
            assert_eq!(
                wait.observe(&frame, true, SKILL_ACTIVATION_START_TIMEOUT),
                Observe
            );
        }
    }

    #[test]
    fn selected_slot_never_retries_during_a_delayed_button_transition() {
        let mut wait = SlotWait::default();
        let pending = pair_frame(Some(true), true, Some(false));
        let flicker = pair_frame(Some(true), false, Some(false));
        let ready = pair_frame(Some(true), true, Some(true));
        assert_eq!(
            wait.observe(&pending, true, Duration::ZERO),
            SlotAction::Observe
        );
        for _ in 0..3 {
            assert_eq!(
                wait.observe(&flicker, true, SKILL_ACTIVATION_START_TIMEOUT),
                SlotAction::Observe
            );
        }
        assert_eq!(
            wait.observe(&ready, true, SKILL_ACTIVATION_START_TIMEOUT),
            SlotAction::Ready
        );
    }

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
