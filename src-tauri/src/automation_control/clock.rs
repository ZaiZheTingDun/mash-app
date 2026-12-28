//! Elapsed time shared by one automation run and its serial children.

use super::ControlState;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A read-only view. Clock reads never acquire the cancellation lock.
#[derive(Clone, Debug)]
pub(crate) struct AutomationClock {
    pub(super) state: Arc<Mutex<ControlState>>,
}

impl AutomationClock {
    pub(crate) fn elapsed(&self) -> Duration {
        self.state.lock().unwrap().clock.elapsed()
    }
}

#[derive(Debug)]
pub(super) struct RunClock {
    started: Instant,
    paused_at: Option<Instant>,
    held: Duration,
    #[cfg(test)]
    now: Option<Instant>,
}

impl RunClock {
    pub(super) fn new() -> Self {
        Self {
            started: Instant::now(),
            paused_at: None,
            held: Duration::ZERO,
            #[cfg(test)]
            now: None,
        }
    }

    fn now(&self) -> Instant {
        #[cfg(test)]
        if let Some(now) = self.now {
            return now;
        }
        Instant::now()
    }

    #[cfg(test)]
    pub(super) fn set_time(&mut self, elapsed: Duration) {
        self.now = Some(self.started + elapsed);
    }

    pub(super) fn elapsed(&self) -> Duration {
        let end = self.paused_at.unwrap_or_else(|| self.now());
        end.duration_since(self.started) - self.held
    }

    pub(super) fn is_paused(&self) -> bool {
        self.paused_at.is_some()
    }

    /// Only the first acknowledgement starts a new pause interval.
    pub(super) fn pause(&mut self) -> bool {
        if self.is_paused() {
            return false;
        }
        self.paused_at = Some(self.now());
        true
    }

    pub(super) fn resume(&mut self) {
        if let Some(start) = self.paused_at.take() {
            self.held += self.now().duration_since(start);
        }
    }
}
