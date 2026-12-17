//! The skill executor owns the action sequence, including all polling and
//! retry decisions. Only the device, time and reporting live outside it.

use super::*;
use crate::screen::{CvError, SkillCursor, SkillFrame};
use serde_json::Value;

pub(in crate::runner) struct SkillExecutor<'a, D> {
    pub(in crate::runner) io: &'a mut D,
}

pub(in crate::runner) trait SkillDevice {
    fn now(&self) -> Instant;
    fn sleep(&mut self, delay: Duration);
    fn is_cancelled(&self) -> bool;
    fn verify(&self) -> bool;
    fn record_lineup_action(&mut self, _index: usize, _action: &Action) {}
    fn spells(&mut self) -> &mut SpellProgress;
    fn cursor(&mut self) -> &mut Option<SkillCursor>;
    fn probe(&mut self, request: Value) -> Result<SkillFrame, CvError>;
    fn capture_enabled(&self) -> bool {
        false
    }
    fn save_capture(&self, _jpeg: &str) {}
    // The executor decides whether an input is required or only skips animation.
    fn try_tap(&mut self, point: Point) -> Result<(), String>;
    fn failed(&mut self, message: &str);
    fn log(&self, screen: &str, level: LogLevel, message: &str);
    fn emit_action(&self, message: &str, action: ActionLogMeta);
    fn emit_skill_tap_debug(&self, label: &str, point: Point);

    #[cfg(dev)]
    fn battle_parent_span(&self) -> Option<tracing::Span> {
        None
    }
}

impl SkillDevice for Runner {
    fn now(&self) -> Instant {
        #[cfg(test)]
        if let Some(now) = self.replay_time {
            return now;
        }
        Instant::now()
    }

    fn sleep(&mut self, delay: Duration) {
        #[cfg(test)]
        if let Some(now) = &mut self.replay_time {
            *now += delay;
            return;
        }
        battle_step!(self, "battle.poll_wait", thread::sleep(delay));
    }

    fn is_cancelled(&self) -> bool {
        Runner::is_cancelled(self)
    }

    fn verify(&self) -> bool {
        self.config.verify_skill_activation
    }

    fn record_lineup_action(&mut self, index: usize, action: &Action) {
        if !self.advanced_mode {
            self.battle.applied_actions.insert(index, action.clone());
        }
    }

    fn spells(&mut self) -> &mut SpellProgress {
        &mut self.battle.spells
    }
    fn cursor(&mut self) -> &mut Option<SkillCursor> {
        &mut self.skill_cursor
    }

    fn probe(&mut self, request: Value) -> Result<SkillFrame, CvError> {
        self.sidecar().probe_skill_frame(request)
    }

    fn capture_enabled(&self) -> bool {
        self.config.auto_capture_skill_use_probe
    }

    fn save_capture(&self, jpeg: &str) {
        match self.capture_skill_use_probe_frame(jpeg) {
            Ok(path) => {
                self.emit_local_debug("Battle", &format!("技能确认截图: {}", path.display()))
            }
            Err(err) => self.emit_local_debug("Battle", &format!("技能确认截图失败: {err}")),
        }
    }

    fn try_tap(&mut self, point: Point) -> Result<(), String> {
        self.try_tap_at(point)
    }

    fn failed(&mut self, message: &str) {
        self.transition_lifecycle(RunnerLifecycleEvent::Failed {
            message: message.into(),
        });
    }

    fn log(&self, screen: &str, level: LogLevel, message: &str) {
        match level {
            LogLevel::LocalDebug => self.emit_local_debug(screen, message),
            _ => self.emit_with_level(screen, message, level),
        }
    }

    fn emit_action(&self, message: &str, action: ActionLogMeta) {
        Runner::emit_action(self, message, action);
    }

    fn emit_skill_tap_debug(&self, label: &str, point: Point) {
        self.emit_debug(
            "Battle",
            &format_skill_tap_debug(label, point, self.screen_w, self.screen_h),
        );
    }

    #[cfg(dev)]
    fn battle_parent_span(&self) -> Option<tracing::Span> {
        self.battle_trace.parent_span()
    }
}

impl<D: SkillDevice> SkillExecutor<'_, D> {
    #[cfg(dev)]
    pub(in crate::runner) fn battle_parent_span(&self) -> Option<tracing::Span> {
        self.io.battle_parent_span()
    }

    pub(in crate::runner) fn emit(&self, screen: &str, message: &str) {
        self.io.log(screen, LogLevel::Info, message);
    }
    pub(in crate::runner) fn emit_warn(&self, screen: &str, message: &str) {
        self.io.log(screen, LogLevel::Warn, message);
    }
    pub(in crate::runner) fn emit_debug(&self, screen: &str, message: &str) {
        self.io.log(screen, LogLevel::Debug, message);
    }
    pub(in crate::runner) fn emit_local_debug(&self, screen: &str, message: &str) {
        self.io.log(screen, LogLevel::LocalDebug, message);
    }
}
