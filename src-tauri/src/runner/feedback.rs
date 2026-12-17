//! One input and its observations. Owned by the current action, never by
//! the decoder. Reconnecting cannot give an in-flight input a second retry.
use crate::screen::SkillCursor;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Observation {
    Complete,
    Progressing,
    /// Positive evidence that the very same control is still actionable.
    Unchanged,
    Unknown,
    Unexpected,
}

#[derive(Debug)]
pub(super) struct StepRetry {
    last: Option<SkillCursor>,
    consecutive: u8,
    retried: bool,
}

impl StepRetry {
    pub(super) fn new(before: Option<&SkillCursor>) -> Self {
        Self {
            last: before.cloned(),
            consecutive: 0,
            retried: false,
        }
    }

    pub(super) fn cursor(&self) -> Option<&SkillCursor> {
        self.last.as_ref()
    }

    pub(super) fn missing(&mut self) {
        self.consecutive = 0;
    }

    pub(super) fn still_unchanged(&self) -> bool {
        self.consecutive >= 2 && self.last.is_some()
    }

    pub(super) fn retried(&self) -> bool {
        self.retried
    }

    pub(super) fn due(
        &mut self,
        state: Observation,
        cursor: Option<&SkillCursor>,
        elapsed: Duration,
        retry_after: Duration,
    ) -> bool {
        if matches!(
            state,
            Observation::Complete | Observation::Progressing | Observation::Unexpected
        ) {
            self.last = None;
            self.consecutive = 0;
            return false;
        }
        let Some((last, frame)) = self.last.as_mut().zip(cursor) else {
            self.consecutive = 0;
            return false;
        };
        if last.stream_id != frame.stream_id {
            self.last = None;
            self.consecutive = 0;
            return false;
        }
        if frame.frame_id <= last.frame_id {
            // Keep the high-water mark. A replay of this frame cannot count later.
            self.consecutive = 0;
            return false;
        }
        last.frame_id = frame.frame_id;
        self.consecutive = if state == Observation::Unchanged {
            self.consecutive.saturating_add(1)
        } else {
            0
        };
        if self.retried || elapsed < retry_after || !self.still_unchanged() {
            return false;
        }
        self.retried = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Observation::*, *};
    const WAIT: Duration = Duration::from_secs(2);
    fn frame(id: u64) -> SkillCursor {
        SkillCursor {
            stream_id: "run".into(),
            decoded_at_ms: None,
            frame_id: id,
        }
    }

    #[test]
    fn only_two_consecutive_fresh_confirmations_after_input_can_retry() {
        for gap in [None, Some(frame(9)), Some(frame(11)), Some(frame(12))] {
            let mut r = StepRetry::new(Some(&frame(10)));
            assert!(!r.due(Unchanged, Some(&frame(11)), Duration::ZERO, WAIT));
            let state = if gap.as_ref().is_some_and(|c| c.frame_id == 12) {
                Unknown
            } else {
                Unchanged
            };
            assert!(!r.due(state, gap.as_ref(), WAIT, WAIT));
            assert!(!r.due(Unchanged, Some(&frame(13)), WAIT, WAIT));
            assert!(r.due(Unchanged, Some(&frame(14)), WAIT, WAIT));
            assert!(!r.due(Unchanged, Some(&frame(15)), WAIT * 2, WAIT));
        }
    }

    #[test]
    fn progress_or_a_different_screen_permanently_retires_the_tap() {
        for state in [Complete, Progressing, Unexpected] {
            let mut r = StepRetry::new(Some(&frame(1)));
            assert!(!r.due(state, Some(&frame(2)), Duration::ZERO, WAIT));
            for id in 3..8 {
                assert!(!r.due(Unchanged, Some(&frame(id)), WAIT, WAIT));
            }
        }
    }

    #[test]
    fn missing_marker_reconnect_and_new_action_have_separate_budgets() {
        for before in [None, Some(frame(1))] {
            let mut r = StepRetry::new(before.as_ref());
            let mut other = frame(2);
            other.stream_id = "other".into();
            assert!(!r.due(Unchanged, Some(&other), WAIT, WAIT));
            for id in 3..6 {
                assert!(!r.due(Unchanged, Some(&frame(id)), WAIT, WAIT));
            }
        }
        for _ in 0..2 {
            let mut r = StepRetry::new(Some(&frame(1)));
            for id in 2..6 {
                assert!(!r.due(Unchanged, Some(&frame(id)), WAIT / 2, WAIT));
            }
            assert!(r.due(Unchanged, Some(&frame(6)), WAIT, WAIT));
            assert!(r.retried());
        }
    }
}
