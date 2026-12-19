//! The master toggle can also close the panel. Inspect it before each attempt.
//! Once the icon is tapped the ordinary skill flow owns the response.
use super::*;
use crate::screen::MasterSkillFrame as Frame;

const OPEN_RECHECK: Duration = Duration::from_secs(3);

pub(super) trait PanelIo {
    fn now(&self) -> Instant;
    fn cancelled(&self) -> bool;
    fn wait(&mut self, delay: Duration);
    fn read_panel(&mut self) -> AutomationResult<Option<Frame>>;
    fn toggle(&mut self);
}

impl PanelIo for Runner {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn cancelled(&self) -> bool {
        self.is_cancelled()
    }
    fn wait(&mut self, delay: Duration) {
        battle_step!(self, "battle.poll_wait", thread::sleep(delay));
    }
    fn read_panel(&mut self) -> AutomationResult<Option<Frame>> {
        Ok(self
            .sidecar()
            .probe_master_skill(
                SKILL_USE_DIALOG_TEMPLATE,
                SKILL_USE_DIALOG_REGION,
                SKILL_USE_DIALOG_THRESHOLD,
                SKILL_USE_CONFIRM_REGION,
            )
            .recoverable()?
            .ok())
    }
    fn toggle(&mut self) {
        self.tap_master_control(EQUIPMENT_BUTTON, "打开御主技能面板");
    }
}

impl Runner {
    pub(super) fn tap_master_control(&mut self, point: Point, label: &str) {
        self.emit_skill_tap_debug(label, point);
        if let Err(err) = self.try_tap_at(point) {
            self.emit_warn("Battle", &format!("{label}回执异常，等待画面确认（{err}）"));
        } else {
            self.emit("Battle", label);
        }
    }
}

impl Frame {
    fn obstructed(&self) -> bool {
        self.target == Some(true)
            || self.order_change == Some(true)
            || self.dialog.as_ref().is_some_and(|d| d.found)
            || self.menu == Some(false)
            || self.attack == Some(false)
    }

    fn clear_hud(&self) -> bool {
        self.menu == Some(true)
            && self.attack == Some(true)
            && self.target == Some(false)
            && self.order_change == Some(false)
            && self
                .dialog
                .as_ref()
                .is_some_and(|d| !d.found && d.error.is_none())
    }

    fn matches_response(&self, expected: SkillPostTapExpectation) -> bool {
        match expected {
            SkillPostTapExpectation::TargetPicker => self.target == Some(true),
            SkillPostTapExpectation::OrderChange => self.order_change == Some(true),
            SkillPostTapExpectation::ActivationStart => {
                self.menu == Some(false)
                    && self.target != Some(true)
                    && self.order_change != Some(true)
            }
            SkillPostTapExpectation::SelectionDialog(_) => false,
        }
    }

    fn newer_than(&self, before: &Self) -> bool {
        self.stream_id.is_some()
            && self.stream_id == before.stream_id
            && self
                .frame_id
                .zip(before.frame_id)
                .is_some_and(|(id, last)| id > last)
    }
}

pub(super) enum Panel {
    Ready(Frame),
    MissedToggle(Frame),
    PendingDialog,
    Observed,
    Unavailable,
}

/// A late response belongs to the previous input, even if its normal wait expired.
/// Recheck the panel on consecutive fresh frames before replaying either control.
pub(super) fn prepare(
    io: &mut impl PanelIo,
    previous: Option<&Frame>,
    expected: SkillPostTapExpectation,
) -> AutomationResult<Panel> {
    let start = io.now();
    let mut opened_at = None;
    // A missed toggle spends the retry too, but no icon has been pressed yet.
    let waiting_for_skill = previous.is_some_and(|f| f.master_panel == Some(true));
    let mut last = previous.cloned();
    let mut stable = None;
    let mut may_repeat_toggle = true;
    while !io.cancelled() && io.now() - start < SKILL_WAIT_TIMEOUT {
        let sampled = io.now();
        let frame = io.read_panel()?;
        let now = io.now();
        if io.cancelled() || now - start >= SKILL_WAIT_TIMEOUT {
            break;
        }
        let prior = stable.take();
        if let Some(f) = frame {
            let fresh = last.as_ref().is_some_and(|old| f.newer_than(old));
            if let Some(old) = &last {
                if old.stream_id.is_some() && f.stream_id.is_some() && old.stream_id != f.stream_id
                {
                    return Ok(Panel::Unavailable);
                }
            }
            if waiting_for_skill && fresh {
                if f.dialog.as_ref().is_some_and(|d| d.found) {
                    return Ok(Panel::PendingDialog);
                }
                if f.matches_response(expected) {
                    return Ok(Panel::Observed);
                }
            }
            if fresh && f.clear_hud() {
                stable = f.master_panel;
            }
            let repeated = stable.is_some() && stable == prior;
            if !f.obstructed() && (previous.is_none() || repeated) {
                match f.master_panel {
                    Some(true) => return Ok(Panel::Ready(f)),
                    Some(false) if opened_at.is_none() => {
                        io.toggle();
                        opened_at = Some(io.now());
                        stable = None;
                    }
                    _ => {}
                }
            }
            if let Some(sent) = opened_at {
                if f.master_panel != Some(false) || f.obstructed() {
                    may_repeat_toggle = false;
                }
                if previous.is_none()
                    && may_repeat_toggle
                    && repeated
                    && sampled.saturating_duration_since(sent) >= OPEN_RECHECK
                    && now - sampled < ACTION_DELAY
                {
                    return Ok(Panel::MissedToggle(f));
                }
            }
            if fresh || last.is_none() {
                last = Some(f);
            }
        }
        io.wait(ACTION_DELAY);
    }
    Ok(Panel::Unavailable)
}

#[cfg(test)]
pub(super) mod tests;
