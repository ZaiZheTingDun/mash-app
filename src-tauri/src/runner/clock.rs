//! Battle deadlines use active time relative to the owning automation run.
//! History, diagnostics and transport timeouts use real time separately.
use super::{BattleRunHandle, Runner};
use std::ops::{Add, AddAssign, Sub};
use std::time::Duration;

impl Runner {
    pub(super) fn now(&self) -> Instant {
        self.run.now()
    }
}

impl BattleRunHandle {
    pub(super) fn now(&self) -> Instant {
        Instant(self.control.clock().elapsed())
    }
}

/// A point on one run's timeline. State machines receive it as an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Instant(Duration);

impl Instant {
    #[cfg(test)]
    pub(crate) const ZERO: Self = Self(Duration::ZERO);

    pub(super) fn duration_since(self, earlier: Self) -> Duration {
        self.0.saturating_sub(earlier.0)
    }
}

impl Add<Duration> for Instant {
    type Output = Self;
    fn add(self, duration: Duration) -> Self {
        Self(self.0 + duration)
    }
}

impl Sub<Duration> for Instant {
    type Output = Self;
    fn sub(self, duration: Duration) -> Self {
        Self(self.0 - duration)
    }
}

impl Sub for Instant {
    type Output = Duration;
    fn sub(self, earlier: Self) -> Duration {
        self.duration_since(earlier)
    }
}

impl AddAssign<Duration> for Instant {
    fn add_assign(&mut self, duration: Duration) {
        *self = *self + duration;
    }
}
