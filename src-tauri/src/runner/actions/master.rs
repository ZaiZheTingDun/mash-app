//! The master toggle can also close the panel. Inspect it before each attempt.
//! Once the icon is tapped the ordinary skill flow owns the response.
use super::*;
use crate::screen::MasterSkillFrame as Frame;

const OPEN_RECHECK: Duration = Duration::from_secs(3);

pub(super) trait PanelIo {
    fn now(&self) -> Instant;
    fn cancelled(&self) -> bool;
    fn wait(&mut self, delay: Duration);
    fn read_panel(&mut self, remaining: Duration) -> AutomationResult<Frame>;
    fn toggle(&mut self);
}

impl PanelIo for Runner {
    fn now(&self) -> Instant {
        Runner::now(self)
    }
    fn cancelled(&self) -> bool {
        self.is_cancelled()
    }
    fn wait(&mut self, delay: Duration) {
        battle_step!(self, "battle.poll_wait", thread::sleep(delay));
    }
    fn read_panel(&mut self, remaining: Duration) -> AutomationResult<Frame> {
        Ok(self.sidecar().probe_master_skill(
            SKILL_USE_DIALOG_TEMPLATE,
            SKILL_USE_DIALOG_REGION,
            SKILL_USE_DIALOG_THRESHOLD,
            SKILL_USE_CONFIRM_REGION,
            remaining,
        )?)
    }
    fn toggle(&mut self) {
        self.tap_master_control(EQUIPMENT_BUTTON, "打开御主技能面板");
    }
}

impl Runner {
    pub(super) fn tap_master_control(&mut self, point: Point, label: &str) {
        if self.is_cancelled() {
            return;
        }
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
    PendingDialog(Frame),
    Observed,
    Unavailable(Option<String>),
}

/// Track the last input independently from the observed panel state.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Check {
    AfterToggle,
    AfterIcon,
    AfterConfirmation,
    BeforeSkip,
    AfterRecheck,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Evidence {
    Panel(bool),
    Dialog,
}

/// A late response belongs to the previous input, even if its normal wait expired.
/// Recheck the panel on consecutive fresh frames before replaying either control.
pub(super) fn prepare(
    io: &mut impl PanelIo,
    previous: Option<(Check, Frame)>,
    expected: SkillPostTapExpectation,
) -> AutomationResult<Panel> {
    let deadline = io.now() + SKILL_WAIT_TIMEOUT;
    let mut opened_at = None;
    let (check, mut last) = previous.unzip();
    let waiting_for_skill = matches!(check, Some(Check::AfterIcon | Check::AfterConfirmation));
    let before_skip = matches!(check, Some(Check::BeforeSkip | Check::AfterRecheck));
    let mut stable = None;
    let mut last_error = None;
    let mut may_repeat_toggle = true;
    while !io.cancelled() {
        let sampled = io.now();
        if sampled >= deadline {
            break;
        }
        let frame = match io.read_panel(deadline - sampled).recoverable()? {
            Ok(frame) => Some(frame),
            Err(error) => {
                last_error = Some(error.to_string());
                None
            }
        };
        if io.cancelled() || io.now() >= deadline {
            break;
        }
        let prior = stable.take();
        if let Some(f) = frame {
            let fresh = last.as_ref().is_some_and(|old| f.newer_than(old));
            if let Some(old) = &last {
                if old.stream_id.is_some() && f.stream_id.is_some() && old.stream_id != f.stream_id
                {
                    return Ok(Panel::Unavailable(Some("视频串流已切换".into())));
                }
            }
            if fresh && (waiting_for_skill || before_skip) {
                if f.dialog.as_ref().is_some_and(|d| d.found) {
                    // The first observation may still be the frame on which we tapped
                    // confirm. A second publication is required before tapping it again.
                    if check == Some(Check::AfterIcon)
                        || (check != Some(Check::AfterRecheck) && prior == Some(Evidence::Dialog))
                    {
                        return Ok(Panel::PendingDialog(f));
                    }
                    stable = Some(Evidence::Dialog);
                } else if (waiting_for_skill && f.matches_response(expected))
                    || (before_skip && f.dialog.as_ref().is_some_and(|d| d.error.is_none()))
                {
                    return Ok(Panel::Observed);
                }
            }
            if fresh && f.clear_hud() {
                stable = f.master_panel.map(Evidence::Panel);
            }
            let repeated = stable.is_some() && stable == prior;
            // A pre-skip check can only observe the dialog, never reopen the panel.
            if !before_skip && !f.obstructed() && (check.is_none() || repeated) {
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
                if check.is_none()
                    && may_repeat_toggle
                    && repeated
                    && sampled.duration_since(sent) >= OPEN_RECHECK
                {
                    return Ok(Panel::MissedToggle(f));
                }
            }
            if fresh || last.is_none() {
                last = Some(f);
            }
        }
        io.wait(ACTION_DELAY.min(deadline.duration_since(io.now())));
    }
    Ok(Panel::Unavailable(last_error))
}

#[cfg(test)]
pub(super) mod tests;
