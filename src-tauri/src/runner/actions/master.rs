//! Master skill controls share their screen with the battle HUD. A toggle and
//! the icon inside the panel are different inputs, with independent retries.
use super::*;
use crate::screen::MasterSkillFrame as Frame;

const OPEN_RECHECK: Duration = Duration::from_secs(3);

trait MasterIo {
    fn now(&self) -> Instant;
    fn cancelled(&self) -> bool;
    fn wait(&mut self, delay: Duration);
    fn read(&mut self, after_icon: bool) -> AutomationResult<Option<Frame>>;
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
    fn read(&mut self, after_icon: bool) -> AutomationResult<Option<Frame>> {
        let capture = after_icon && self.config.auto_capture_skill_use_probe;
        let probe = self.sidecar().probe_master_skill(
            SKILL_USE_DIALOG_TEMPLATE,
            SKILL_USE_DIALOG_REGION,
            SKILL_USE_DIALOG_THRESHOLD,
            SKILL_USE_CONFIRM_REGION,
            capture,
        );
        let mut frame = probe.recoverable()?.ok();
        if let Some(data) = frame.as_mut().and_then(|f| f.jpeg_b64.take()) {
            use base64::Engine;
            let saved = base64::engine::general_purpose::STANDARD
                .decode(data)
                .map_err(crate::automation_error::AutomationError::from)
                .and_then(|bytes| self.save_skill_use_probe_frame(&bytes));
            match saved {
                Ok(path) => {
                    self.emit_local_debug("Battle", &format!("御主技能探测截图 {}", path.display()))
                }
                Err(err) => {
                    self.emit_local_debug("Battle", &format!("御主技能探测截图保存失败 {err}"))
                }
            }
        }
        Ok(frame)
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
    panel: Option<bool>,
    stream: Option<String>,
    last: Option<u64>,
    previous: bool,
}

impl Retry {
    fn new(frame: &Frame) -> Self {
        Self {
            panel: frame.master_panel,
            stream: frame.stream_id.clone().filter(|_| frame.frame_id.is_some()),
            last: frame.frame_id,
            previous: false,
        }
    }

    fn unchanged(&mut self, frame: Option<&Frame>, latency: Duration) -> bool {
        let prior = std::mem::take(&mut self.previous);
        let Some(f) = frame else { return false };
        if f.obstructed() || f.master_panel != self.panel || f.stream_id != self.stream {
            self.stream = None;
        }
        let Some(id) = f.frame_id else { return false };
        if self.stream.is_none() || self.last.is_some_and(|last| id <= last) {
            return false;
        }
        self.last = Some(id);
        // A slow probe (including optional diagnostic I/O) cannot authorize
        // a toggle that could close a panel which opened during the read.
        self.previous = (self.panel == Some(true) || latency < ACTION_DELAY) && f.clear_hud();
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
        let frame = io.read(false)?;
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
            let unchanged = retry.unchanged(frame.as_ref(), now - sampled);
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

#[derive(Debug, PartialEq)]
enum Response {
    Observed,
    Dialog(SkillUseDialogState),
    Legacy,
    Unconfirmed(&'static str),
    Cancelled,
}

fn press_icon(
    io: &mut impl MasterIo,
    panel: &Frame,
    point: Point,
    expected: SkillPostTapExpectation,
) -> AutomationResult<Response> {
    use Response::*;
    if io.cancelled() {
        return Ok(Cancelled);
    }
    io.send(point, "点击御主技能");
    if panel.master_panel.is_none() {
        io.wait(SKILL_TAP_DELAY);
        return Ok(Legacy);
    }
    let mut retry = Retry::new(panel);
    let mut started = io.now();
    let mut retried = false;
    let mut activation_seen = false;
    let mut gray = None;
    let mut still_open = false;
    while !io.cancelled() && io.now() - started < SKILL_WAIT_TIMEOUT {
        io.wait(SKILL_POLL_INTERVAL);
        if io.cancelled() {
            return Ok(Cancelled);
        }
        let sampled = io.now();
        if sampled - started >= SKILL_WAIT_TIMEOUT {
            break;
        }
        let frame = io.read(true)?;
        if io.cancelled() {
            return Ok(Cancelled);
        }
        let previous_gray = gray.take();
        if let Some(f) = &frame {
            if let Some(dialog) = f.dialog.as_ref().and_then(classify_skill_use_dialog_probe) {
                // A fading-in confirmation can briefly look disabled.
                if dialog == SkillUseDialogState::AlreadyUsed {
                    if let Some(cursor) = f.stream_id.clone().zip(f.frame_id) {
                        let stable = matches!(previous_gray, Some((ref stream, id))
                            if stream == &cursor.0 && id < cursor.1);
                        if !stable {
                            gray = Some(cursor);
                            retry.stream = None;
                            activation_seen = false;
                            continue;
                        }
                    }
                }
                return Ok(Dialog(dialog));
            }
            match expected {
                SkillPostTapExpectation::TargetPicker if f.target == Some(true) => {
                    return Ok(Observed)
                }
                SkillPostTapExpectation::OrderChange if f.order_change == Some(true) => {
                    return Ok(Observed)
                }
                SkillPostTapExpectation::ActivationStart
                    if f.menu == Some(false)
                        && f.target != Some(true)
                        && f.order_change != Some(true) =>
                {
                    // The menu can fade before the confirmation text. Allow one
                    // more sample without discarding a short activation.
                    if f.attack == Some(false) || activation_seen {
                        return Ok(Observed);
                    }
                    activation_seen = true;
                    continue;
                }
                _ => {}
            }
        }
        if activation_seen {
            return Ok(Observed);
        }
        let now = io.now();
        still_open = retry.unchanged(frame.as_ref(), now - sampled);
        if !retried
            && still_open
            && sampled - started >= SKILL_ACTIVATION_START_TIMEOUT
            && now - started < SKILL_WAIT_TIMEOUT
        {
            io.send(point, "御主面板仍展开，补点一次当前技能");
            started = io.now();
            retried = true;
        }
    }
    if activation_seen {
        return Ok(Observed);
    }
    Ok(Unconfirmed(if still_open {
        "御主技能面板仍展开，未观察到技能响应"
    } else if retried {
        "已补点一次御主技能图标，仍未确认响应"
    } else {
        "未确认御主技能响应，未补点"
    }))
}

fn press_master(
    io: &mut impl MasterIo,
    point: Point,
    expected: SkillPostTapExpectation,
) -> AutomationResult<Response> {
    let Some(panel) = open_panel(io)? else {
        return Ok(if io.cancelled() {
            Response::Cancelled
        } else {
            Response::Unconfirmed("未确认御主面板展开，未点击技能图标")
        });
    };
    press_icon(io, &panel, point, expected)
}

impl Runner {
    pub(super) fn use_master_skill(
        &mut self,
        label: &str,
        point: Point,
        expected: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>> {
        let response = press_master(self, point, expected)?;
        if self.is_cancelled() {
            return Ok(None);
        }
        let outcome = match response {
            Response::Observed => return Ok(Some(SkillPostTapOutcome::ProceedWithoutDialog)),
            Response::Dialog(state) => self.respond_to_skill_dialog(label, state),
            Response::Legacy => self.handle_skill_post_tap(label, expected)?,
            Response::Unconfirmed(reason) => {
                self.fail_skill_execution(label, reason);
                return Ok(None);
            }
            Response::Cancelled => return Ok(None),
        };
        if self.is_cancelled() {
            return Ok(None);
        }
        if outcome.is_none() {
            self.fail_skill_execution(label, SKILL_ACTIVATION_NOT_OBSERVED_MESSAGE);
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests;
