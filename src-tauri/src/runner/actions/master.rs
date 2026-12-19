//! Master skill controls share their screen with the battle HUD. A toggle and
//! the icon inside the panel are different inputs, with independent retries.
use super::*;
use crate::screen::MasterSkillFrame as Frame;

const OPEN_RECHECK: Duration = Duration::from_secs(3);

trait MasterIo {
    fn now(&self) -> Instant;
    fn cancelled(&self) -> bool;
    fn wait(&mut self, delay: Duration);
    fn read(&mut self) -> AutomationResult<Option<Frame>>;
    fn send(&mut self, point: Point, label: &'static str) -> bool;
}

impl MasterIo for Runner {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn cancelled(&self) -> bool {
        self.is_cancelled()
    }
    fn wait(&mut self, delay: Duration) {
        battle_step!(self, "battle.poll_wait", thread::sleep(delay));
    }
    fn read(&mut self) -> AutomationResult<Option<Frame>> {
        let probe = self.sidecar().probe_master_skill(
            SKILL_USE_DIALOG_TEMPLATE,
            SKILL_USE_DIALOG_REGION,
            SKILL_USE_DIALOG_THRESHOLD,
            SKILL_USE_CONFIRM_REGION,
            false,
        );
        Ok(probe.recoverable()?.ok())
    }
    fn send(&mut self, point: Point, label: &'static str) -> bool {
        self.emit_skill_tap_debug(label, point);
        if let Err(err) = self.try_tap_at(point) {
            self.emit_warn("Battle", &format!("{label}回执异常，等待画面确认（{err}）"));
            return false;
        }
        self.emit("Battle", label);
        true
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
}

/// A missing or repeated frame breaks the streak. A changed stream, an
/// overlay or a moving panel permanently retires the original input.
struct Retry {
    stream: Option<String>,
    last: Option<u64>,
    previous: bool,
}

impl Retry {
    fn new(frame: &Frame) -> Self {
        Self {
            stream: frame.stream_id.clone().filter(|_| frame.frame_id.is_some()),
            last: frame.frame_id,
            previous: false,
        }
    }

    fn unchanged(&mut self, frame: Option<&Frame>, open: bool, timely: bool) -> bool {
        let prior = std::mem::take(&mut self.previous);
        let Some(f) = frame else { return false };
        if f.obstructed() || f.master_panel != Some(open) || f.stream_id != self.stream {
            self.stream = None;
        }
        let Some(id) = f.frame_id else { return false };
        if self.stream.is_none() || self.last.is_some_and(|last| id <= last) {
            return false;
        }
        self.last = Some(id);
        self.previous = timely && f.clear_hud();
        self.previous && prior
    }
}

/// Return the frame that authorizes the first icon tap. With no probe support,
/// preserve the original single toggle and delay, without authorizing a retry.
fn open_panel(io: &mut impl MasterIo) -> AutomationResult<Option<Frame>> {
    let mut started = io.now();
    let mut opening: Option<Retry> = None;
    let mut retried = false;
    let mut unavailable = 0;
    let mut allow_fallback = true;
    while !io.cancelled() && io.now() - started < SKILL_WAIT_TIMEOUT {
        let sampled = io.now();
        let frame = io.read()?;
        let now = io.now();
        if io.cancelled() || now - started >= SKILL_WAIT_TIMEOUT {
            break;
        }
        if let Some(f) = frame.as_ref() {
            if !f.obstructed() && f.master_panel == Some(true) {
                return Ok(frame);
            }
        }
        let absent = frame.as_ref().is_none_or(|f| {
            f.master_panel.is_none() && f.menu.is_none() && f.attack.is_none() && !f.obstructed()
        });
        if absent {
            unavailable += 1;
        } else {
            unavailable = 0;
            allow_fallback = false;
        }
        if allow_fallback && unavailable >= 2 {
            if !io.send(EQUIPMENT_BUTTON, "按原流程打开御主技能面板") {
                return Ok(None);
            }
            io.wait(ACTION_DELAY);
            return Ok((!io.cancelled()).then(Frame::default));
        }
        if let Some(retry) = &mut opening {
            let unchanged = retry.unchanged(frame.as_ref(), false, now - sampled < ACTION_DELAY);
            if !retried && unchanged && sampled - started >= OPEN_RECHECK {
                io.send(EQUIPMENT_BUTTON, "御主面板仍收起，补点一次开关");
                retried = true;
                started = io.now();
            }
        } else if let Some(f) = frame
            .as_ref()
            .filter(|f| !f.obstructed() && f.master_panel == Some(false))
        {
            opening = Some(Retry::new(f));
            io.send(EQUIPMENT_BUTTON, "打开御主技能面板");
            started = io.now();
        }
        io.wait(ACTION_DELAY);
    }
    Ok(None)
}

impl Runner {
    pub(super) fn open_master_panel(&mut self) -> AutomationResult<Option<Frame>> {
        open_panel(self)
    }
}

#[cfg(test)]
mod tests;
