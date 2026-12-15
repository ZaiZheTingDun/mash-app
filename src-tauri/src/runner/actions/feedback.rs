use super::*;
use crate::screen::{SkillCursor, SkillFrame, SkillIconState};
use serde_json::json;

const PICKER_BUTTONS: [&str; 2] = [
    SKILL_TARGET_CLOSE_BUTTON_ELEMENT,
    COMMAND_SPELL_CLOSE_BUTTON_ELEMENT,
];

impl SkillFrame {
    /// Menus, confirmations and ally pickers can share a close button.
    /// Both opening and closure require agreement on the same frame.
    pub(in crate::runner) fn visible(&self, name: &str) -> Option<bool> {
        let found = self.elements.get(name)?;
        if name == SKILL_TARGET_CLOSE_BUTTON_ELEMENT && *found && self.spell_target != Some(false) {
            return None;
        }
        if PICKER_BUTTONS.contains(&name)
            && self.elements.get(TARGET_PICKER_TITLE_ELEMENT)? != found
        {
            return None;
        }
        Some(*found)
    }

    pub(in crate::runner) fn battle_dialog_open(&self) -> bool {
        self.visible(BATTLE_DIALOG_CLOSE_ELEMENT) == Some(true)
    }

    pub(super) fn unchanged_skill_hud(&self) -> bool {
        // The broad battle close region includes the ally picker and the
        // swap window. Neither the HUD nor the icon depends on a localized title.
        self.battle_ready()
            && self.visible(BATTLE_DIALOG_CLOSE_ELEMENT) == Some(false)
            && self.visible(ORDER_CHANGE_CLOSE_BUTTON_ELEMENT) == Some(false)
            && self
                .dialog
                .as_ref()
                .is_some_and(|d| !d.found && d.error.is_none())
    }

    pub(in crate::runner) fn battle_ready(&self) -> bool {
        self.visible(ATTACK_BUTTON_ELEMENT) == Some(true)
            && self.visible(BATTLE_ACTION_MENU_ELEMENT) == Some(true)
            && !self.battle_dialog_open()
    }
}

/// Fingerprint of the clicked slot and its two neighbours on the same servant.
/// A change of stream, servant or artwork invalidates the comparison.
#[derive(Clone)]
pub(super) struct ReadyIcon {
    pub(super) point: Point,
    sample: [u8; 32],
    cursor: SkillCursor,
}

impl ReadyIcon {
    fn before(point: Point, frame: &SkillFrame) -> Option<Self> {
        let icon = frame.skill_icon.as_ref()?;
        if icon.state != SkillIconState::Ready || !frame.unchanged_skill_hud() {
            return None;
        }
        Some(Self {
            point,
            sample: icon.sample,
            cursor: frame.frame.clone()?,
        })
    }

    pub(super) fn state(&self, frame: &SkillFrame) -> SkillIconState {
        let Some((cursor, icon)) = frame.frame.as_ref().zip(frame.skill_icon.as_ref()) else {
            return SkillIconState::Unknown;
        };
        let delta: usize = self
            .sample
            .iter()
            .zip(icon.sample)
            .map(|(a, b)| usize::from(a.abs_diff(b)))
            .sum();
        if cursor.stream_id == self.cursor.stream_id
            && cursor.frame_id > self.cursor.frame_id
            && frame.unchanged_skill_hud()
            && delta <= 6 * self.sample.len()
        {
            icon.state
        } else {
            SkillIconState::Unknown
        }
    }
}

pub(super) fn possible_late_dialog(frame: &SkillFrame) -> bool {
    frame.visible(BATTLE_ACTION_MENU_ELEMENT) == Some(false)
        && frame.visible(ATTACK_BUTTON_ELEMENT) == Some(true)
        && frame.dialog.as_ref().is_some_and(|d| !d.found)
}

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
    pub(super) fn new(cursor: Option<&SkillCursor>) -> Self {
        Self {
            saw_selected: false,
            retry: StepRetry::new(cursor),
        }
    }
    pub(super) fn missing(&mut self) {
        self.retry.missing();
    }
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
                && (m.front_selected != Some(true) || m.confirm_enabled != Some(m.selected))
            {
                return None;
            }
            Some(m.selected)
        });
        if selected == Some(true) {
            SlotAction::Ready
        } else if self.retry.due(
            if self.saw_selected {
                Observation::Progressing
            } else if selected == Some(false) {
                Observation::Unchanged
            } else if frame.visible(ORDER_CHANGE_CLOSE_BUTTON_ELEMENT) == Some(false) {
                Observation::Unexpected
            } else {
                Observation::Unknown
            },
            frame.frame.as_ref(),
            elapsed,
            SKILL_ACTIVATION_START_TIMEOUT,
        ) {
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

fn panel_action(frame: Option<&SkillFrame>) -> PanelAction {
    match frame {
        Some(frame) if frame.battle_dialog_open() => PanelAction::Observe,
        Some(frame) if frame.battle_ready() && frame.master_panel == Some(true) => {
            PanelAction::Press
        }
        Some(frame) if frame.battle_ready() && frame.master_panel == Some(false) => {
            PanelAction::Open
        }
        _ => PanelAction::Observe,
    }
}

/// A button inside the open panel can be missed while it slides in. Only
/// the original panel on the same stream authorizes another icon tap.
pub(super) struct MasterPanelRetry {
    pub(super) icon: Point,
    expectation: SkillPostTapExpectation,
    retry: StepRetry,
}

impl MasterPanelRetry {
    pub(super) fn new(
        icon: Point,
        cursor: Option<&SkillCursor>,
        expectation: SkillPostTapExpectation,
    ) -> Self {
        Self {
            icon,
            expectation,
            retry: StepRetry::new(cursor),
        }
    }

    pub(super) fn still_open(&self) -> bool {
        self.retry.still_unchanged()
    }

    pub(super) fn due(
        &mut self,
        frame: Option<&SkillFrame>,
        cursor: Option<&SkillCursor>,
        elapsed: Duration,
    ) -> bool {
        let state = match frame {
            None => Observation::Unknown,
            Some(f)
                if f.master_panel == Some(false)
                    || f.visible(BATTLE_ACTION_MENU_ELEMENT) == Some(false)
                    || f.visible(ATTACK_BUTTON_ELEMENT) == Some(false) =>
            {
                Observation::Progressing
            }
            Some(f)
                if f.battle_dialog_open()
                    || f.visible(ORDER_CHANGE_CLOSE_BUTTON_ELEMENT) == Some(true)
                    || f.dialog.as_ref().is_some_and(|d| d.found) =>
            {
                Observation::Unexpected
            }
            // An isolated title match on an otherwise open panel is
            // inconclusive. Require fresh unchanged frames after it.
            Some(f) if f.master_panel == Some(true) && self.expectation.unchanged(f) => {
                Observation::Unchanged
            }
            _ => Observation::Unknown,
        };
        self.retry
            .due(state, cursor, elapsed, SKILL_ACTIVATION_START_TIMEOUT)
            && elapsed < SKILL_WAIT_TIMEOUT
    }
}

impl<D: SkillDevice> SkillExecutor<'_, D> {
    pub(super) fn press_master_skill(&mut self, button: Point) -> AutomationResult<bool> {
        let query = || {
            json!({
                "masterPanel": true,
                "elements": [BATTLE_ACTION_MENU_ELEMENT, ATTACK_BUTTON_ELEMENT, BATTLE_DIALOG_CLOSE_ELEMENT],
            })
        };
        let mut panel = self.io.probe(query()).recoverable()?.ok();
        let start = self.io.now();
        let mut opening = false;
        while !self.io.is_cancelled() {
            let elapsed = self.io.now().duration_since(start);
            let action = panel_action(panel.as_ref());
            // A partially visible panel or an unrelated overlay is not an
            // instruction to switch the panel or confirm a different action.
            if action == PanelAction::Press {
                break;
            }
            if elapsed >= SKILL_WAIT_TIMEOUT {
                self.emit_warn("Battle", "等待御主技能面板展开超时");
                return Ok(false);
            }
            if !opening && action == PanelAction::Open {
                self.emit("Battle", "打开御主技能面板");
                self.io
                    .emit_skill_tap_debug("点击御主技能面板", EQUIPMENT_BUTTON);
                if !self.tap_skill_step(EQUIPMENT_BUTTON)? {
                    return Ok(false);
                }
                opening = true;
            }
            self.io.sleep(ACTION_DELAY);
            panel = self.read_skill_frame(query())?;
        }
        self.io.emit_skill_tap_debug("点击御主技能", button);
        // A failed cursor read must not leave the preceding panel tap eligible
        // for an icon retry.
        *self.io.cursor() = None;
        self.tap_skill_step(button)
    }

    pub(super) fn wait_target_closed(&mut self, point: Point) -> AutomationResult<bool> {
        let start = self.io.now();
        let mut retry = StepRetry::new(self.io.cursor().as_ref());
        while !self.io.is_cancelled() && self.io.now().duration_since(start) < SKILL_WAIT_TIMEOUT {
            let frame = self.next_skill_frame(&[SKILL_TARGET_CLOSE_BUTTON_ELEMENT], false, None)?;
            if let Some(frame) = frame {
                let visible = frame.visible(SKILL_TARGET_CLOSE_BUTTON_ELEMENT);
                if visible == Some(false) {
                    return Ok(true);
                }
                let elapsed = self.io.now().duration_since(start);
                if self.io.verify()
                    && elapsed < SKILL_WAIT_TIMEOUT
                    && retry.due(
                        if frame.spell_target == Some(true) {
                            Observation::Unexpected
                        } else if visible == Some(true) && frame.spell_target == Some(false) {
                            Observation::Unchanged
                        } else {
                            Observation::Unknown
                        },
                        frame.frame.as_ref(),
                        elapsed,
                        SKILL_ACTIVATION_START_TIMEOUT,
                    )
                {
                    self.emit_warn("Battle", "目标选择框仍在，仅重试技能目标");
                    if !self.tap_skill_step(point)? {
                        return Ok(false);
                    }
                }
            } else {
                retry.missing();
            }
            self.io.sleep(SKILL_POLL_INTERVAL);
        }
        Ok(false)
    }

    pub(super) fn tap_skill_step(&mut self, point: Point) -> AutomationResult<bool> {
        Ok(self.mark_and_tap(point, json!({"cursorOnly": true}))?.0)
    }

    pub(super) fn press_servant(
        &mut self,
        point: Point,
    ) -> AutomationResult<(bool, Option<ReadyIcon>)> {
        let mut query = self.skill_response_request(SkillPostTapExpectation::ActivationStart);
        query["skillIcon"] = json!(point);
        query["capture"] = json!(false);
        self.mark_and_tap(point, query)
    }

    fn mark_and_tap(
        &mut self,
        point: Point,
        query: serde_json::Value,
    ) -> AutomationResult<(bool, Option<ReadyIcon>)> {
        if self.io.is_cancelled() {
            return Ok((false, None));
        }
        *self.io.cursor() = None;
        let mut ready = None;
        // A transient cursor gap only disables retries. A missing required
        // template must propagate before sending an input we cannot verify.
        match self.io.probe(query).recoverable()? {
            Ok(mark) => {
                ready = ReadyIcon::before(point, &mark);
                *self.io.cursor() = mark.frame;
            }
            Err(err) => {
                self.emit_local_debug("Battle", &format!("读取技能点击前帧号失败: {err}"));
            }
        }
        if self.io.is_cancelled() {
            return Ok((false, None));
        }
        Ok((self.tap_marked_skill(point), ready))
    }

    /// The last unchanged observation already identifies the exact, actionable
    /// button. Do not lose a late picker by advancing the cursor a second time.
    pub(super) fn tap_marked_skill(&mut self, point: Point) -> bool {
        if self.io.is_cancelled() {
            return false;
        }
        let sent = self.io.now();
        let result = self.io.try_tap(point);
        let returned = self.io.now();
        let accepted = result.is_ok();
        if let Err(error) = result {
            let message = format!("点击失败: {error}");
            self.io.failed(&message);
            self.emit_warn("Battle", &message);
        }
        let cursor = self.io.cursor().clone();
        self.emit_local_debug("Battle", &format!(
            "技能输入 x={:.3} y={:.3} sent={sent:?} returned={returned:?} durationMs={} accepted={accepted} before={cursor:?}",
            point.x,point.y,returned.duration_since(sent).as_millis()
        ));
        accepted
    }

    pub(in crate::runner) fn next_skill_frame(
        &mut self,
        elements: &[&str],
        dialog: bool,
        selection: Option<SelectionDialogKind>,
    ) -> AutomationResult<Option<SkillFrame>> {
        let request = self.skill_frame_request(elements, dialog, selection);
        self.read_skill_frame(request)
    }

    pub(super) fn skill_response_request(
        &self,
        expectation: SkillPostTapExpectation,
    ) -> serde_json::Value {
        let mut elements = vec![
            BATTLE_ACTION_MENU_ELEMENT,
            ATTACK_BUTTON_ELEMENT,
            ORDER_CHANGE_CLOSE_BUTTON_ELEMENT,
        ];
        if expectation == SkillPostTapExpectation::TargetPicker {
            elements.push(SKILL_TARGET_CLOSE_BUTTON_ELEMENT);
        }
        self.skill_frame_request(&elements, true, expectation.selection())
    }

    pub(super) fn skill_frame_request(
        &self,
        elements: &[&str],
        dialog: bool,
        selection: Option<SelectionDialogKind>,
    ) -> serde_json::Value {
        let mut elements = elements.to_vec();
        if elements.contains(&BATTLE_ACTION_MENU_ELEMENT) {
            elements.push(BATTLE_DIALOG_CLOSE_ELEMENT);
        }
        if selection.is_some() || elements.iter().any(|name| PICKER_BUTTONS.contains(name)) {
            elements.push(TARGET_PICKER_TITLE_ELEMENT);
        }
        json!({
            "elements": elements,
            "excludeSpellTarget": elements.contains(&SKILL_TARGET_CLOSE_BUTTON_ELEMENT),
            "dialog": dialog.then(|| json!({
                "templateKey": SKILL_USE_DIALOG_TEMPLATE,
                "dialogRegion": SKILL_USE_DIALOG_REGION,
                "dialogThreshold": SKILL_USE_DIALOG_THRESHOLD,
                "confirmRegion": SKILL_USE_CONFIRM_REGION,
            })),
            "capture": dialog && self.io.capture_enabled(),
            "selection": selection.map(|kind| json!({
                "templateKey": SKILL_SELECTION_CLOSE_BUTTON_TEMPLATE,
                "region": skill_selection_close_region(kind),
            })),
        })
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

    pub(super) fn read_skill_frame(
        &mut self,
        mut request: serde_json::Value,
    ) -> AutomationResult<Option<SkillFrame>> {
        request["after"] = json!(self.io.cursor());
        let mut snapshot = match self.io.probe(request).recoverable()? {
            Ok(frame) => frame,
            Err(error) => {
                self.emit_local_debug("Battle", &format!("技能画面探测失败: {error}"));
                return Ok(None);
            }
        };
        let Some(cursor) = snapshot.frame.as_ref() else {
            return Ok(None);
        };
        if self.io.cursor().as_ref().is_some_and(|last| {
            last.stream_id == cursor.stream_id && cursor.frame_id <= last.frame_id
        }) {
            return Ok(None);
        }
        *self.io.cursor() = Some(cursor.clone());
        self.emit_local_debug("Battle", &format!(
            "技能反馈 stream={} frame={} decodedAtMs={:?} menu={:?} attack={:?} dialog={:?} panel={:?} selection={:?}",
            cursor.stream_id,cursor.frame_id,cursor.decoded_at_ms,snapshot.visible(BATTLE_ACTION_MENU_ELEMENT),snapshot.visible(ATTACK_BUTTON_ELEMENT),snapshot.dialog.as_ref().map(|d|d.found),snapshot.master_panel,snapshot.selection));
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
            self.io.save_capture(&jpeg);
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
        frame.unchanged_skill_hud()
            && match self {
                Self::TargetPicker => {
                    frame.visible(SKILL_TARGET_CLOSE_BUTTON_ELEMENT) == Some(false)
                }
                Self::SelectionDialog(_) => {
                    frame.selection == Some(false)
                        && frame.visible(TARGET_PICKER_TITLE_ELEMENT) == Some(false)
                }
                Self::ActivationStart | Self::OrderChange => true,
            }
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
                    && frame.visible(TARGET_PICKER_TITLE_ELEMENT) == Some(false)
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
                         "skill_target_close_button": false, "target_picker_title": false, "order_change_close_button": false},
            "dialog": {"found":false,"score":0.0,"meanLuma":0.0},
            "masterPanel": true
        })).unwrap();
        assert!(frame.battle_dialog_open());
        assert!(!frame.battle_ready());
        assert!(!SkillPostTapExpectation::ActivationStart.unchanged(&frame));
        assert_eq!(panel_action(Some(&frame)), PanelAction::Observe);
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
        assert_eq!(panel_action(Some(&frame)), PanelAction::Press);
        frame.elements.remove(BATTLE_DIALOG_CLOSE_ELEMENT);
        assert!(frame.battle_ready());
    }

    #[test]
    fn skill_and_spell_pickers_need_matching_title_and_close_button() {
        for button in PICKER_BUTTONS {
            for (close, title, expected) in [
                (true, Some(false), None), // spell menu / confirmation
                (true, None, None),
                (false, None, None),
                (true, Some(true), Some(true)),
                (false, Some(true), None),
                (false, Some(false), Some(false)),
            ] {
                let mut frame = SkillFrame {
                    spell_target: Some(false),
                    ..Default::default()
                };
                frame.elements.insert(button.into(), close);
                if let Some(value) = title {
                    frame
                        .elements
                        .insert(TARGET_PICKER_TITLE_ELEMENT.into(), value);
                }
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
    fn ambiguous_spell_origin_cannot_authorize_a_skill_target() {
        let mut frame = SkillFrame::default();
        for element in [
            SKILL_TARGET_CLOSE_BUTTON_ELEMENT,
            TARGET_PICKER_TITLE_ELEMENT,
        ] {
            frame.elements.insert(element.into(), true);
        }
        for source in [None, Some(true)] {
            frame.spell_target = source;
            assert!(!SkillPostTapExpectation::TargetPicker.reached(&frame));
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

    fn mark(frame_id: u64) -> SkillCursor {
        SkillCursor {
            stream_id: "slot".into(),
            frame_id,
            decoded_at_ms: None,
        }
    }
    #[test]
    fn panel_and_slot_require_the_matching_screen() {
        let mut frame: SkillFrame = serde_json::from_value(json!({
            "masterPanel":true, "slot":{"selected":false, "brightCount":0, "sampleLumas":[12.0]},
            "elements":{"battle_action_menu":true}
        }))
        .unwrap();
        assert_eq!(panel_action(Some(&frame)), PanelAction::Observe);
        frame.elements.insert(ATTACK_BUTTON_ELEMENT.into(), true);
        assert_eq!(panel_action(Some(&frame)), PanelAction::Press);
        frame.master_panel = Some(false);
        assert_eq!(panel_action(Some(&frame)), PanelAction::Open);
        frame.master_panel = None;
        assert_eq!(panel_action(Some(&frame)), PanelAction::Observe);
        let mut wait = SlotWait::new(Some(&mark(0)));
        let elapsed = SKILL_ACTIVATION_START_TIMEOUT;
        assert_eq!(wait.observe(&frame, false, elapsed), SlotAction::Observe);
        frame
            .elements
            .insert(ORDER_CHANGE_CLOSE_BUTTON_ELEMENT.into(), true);
        frame.frame = Some(mark(1));
        assert_eq!(wait.observe(&frame, false, elapsed), SlotAction::Observe);
        frame.frame = Some(mark(2));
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
            (Some(true), true, None, Observe),
            (Some(true), false, None, Observe),
        ] {
            let mut frame = pair_frame(front, back, enabled);
            let mut wait = SlotWait::new(Some(&mark(0)));
            frame.frame = Some(mark(1));
            wait.observe(&frame, true, Duration::ZERO);
            frame.frame = Some(mark(2));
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
        let mut wait = SlotWait::new(Some(&mark(0)));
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
    fn only_the_original_battle_hud_allows_replaying_the_skill() {
        let mut frame: SkillFrame = serde_json::from_value(json!({
            "elements": {"attack_button": true, "battle_action_menu": true, "battle_dialog_close_button": false, "order_change_close_button": false},
            "dialog": {"found":false,"score":0.0,"meanLuma":0.0}
        })).unwrap();
        let expected = SkillPostTapExpectation::ActivationStart;
        assert!(expected.unchanged(&frame));
        assert!(
            !SkillPostTapExpectation::SelectionDialog(SelectionDialogKind::AddInfo)
                .unchanged(&frame)
        );
        let picker = SkillPostTapExpectation::TargetPicker;
        assert!(!picker.unchanged(&frame));
        frame
            .elements
            .insert(SKILL_TARGET_CLOSE_BUTTON_ELEMENT.into(), false);
        assert!(!picker.unchanged(&frame));
        frame
            .elements
            .insert(TARGET_PICKER_TITLE_ELEMENT.into(), false);
        assert!(picker.unchanged(&frame));
        frame
            .elements
            .insert(SKILL_TARGET_CLOSE_BUTTON_ELEMENT.into(), true);
        assert!(!picker.unchanged(&frame));
        frame
            .elements
            .insert(BATTLE_DIALOG_CLOSE_ELEMENT.into(), true);
        assert!(!expected.unchanged(&frame));
        frame.elements.remove(BATTLE_DIALOG_CLOSE_ELEMENT);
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
        assert!(!SkillPostTapExpectation::TargetPicker.reached(&frame));
        assert!(!SkillPostTapExpectation::OrderChange.reached(&frame));
    }
}
