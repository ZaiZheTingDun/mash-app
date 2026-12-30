//! Cooperative execution for a single automation run. The top-level task holds
//! an [`AutomationRun`](run::AutomationRun) and distributes control handles.

mod clock;
pub(crate) mod run;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;

use crate::control_signal::ControlSignal;
pub(crate) use clock::AutomationClock;
use clock::RunClock;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::WeakSender;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ControlPhase {
    Ready,
    Pausing,
    Paused,
    Stopping,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DeviceState {
    Available,
    Unavailable,
    #[cfg_attr(not(test), allow(dead_code))] // Until a device reports availability.
    AwaitingResume,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ControlSnapshot {
    pub(crate) phase: ControlPhase,
    pub(crate) manual_pause: bool,
    pub(crate) device: DeviceState,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ControlError {
    Cancelled,
    DeviceUnavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WaitEvent {
    Paused,
    Maintenance,
    Resumed,
}

#[derive(Debug)]
struct ControlState {
    manual_pause: bool,
    device: DeviceState,
    clock: RunClock,
}

impl ControlState {
    fn new() -> Self {
        Self {
            manual_pause: false,
            device: DeviceState::Available,
            clock: RunClock::new(),
        }
    }

    fn resume(&mut self) -> Result<(), ControlError> {
        if self.device == DeviceState::Unavailable {
            return Err(ControlError::DeviceUnavailable);
        }
        self.manual_pause = false;
        self.device = DeviceState::Available;
        self.clock.resume();
        Ok(())
    }

    fn pause_requested(&self) -> bool {
        self.manual_pause || self.device != DeviceState::Available
    }

    fn snapshot(&self, stopped: bool) -> ControlSnapshot {
        let phase = if stopped {
            ControlPhase::Stopping
        } else if self.clock.is_paused() {
            ControlPhase::Paused
        } else if self.pause_requested() {
            ControlPhase::Pausing
        } else {
            ControlPhase::Ready
        };
        ControlSnapshot {
            phase,
            manual_pause: self.manual_pause,
            device: self.device,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct AutomationControl {
    signal: ControlSignal,
    state: Arc<Mutex<ControlState>>,
    changes: Arc<OnceLock<WeakSender<()>>>,
}

impl AutomationControl {
    /// Registration supplies the same optional wake-up channel to all handles.
    pub(crate) fn observe_changes(&self, sender: WeakSender<()>) {
        let _ = self.changes.set(sender);
    }

    /// Only enqueue a hint to resample. A full channel already has a refresh pending.
    pub(crate) fn notify_change(&self) {
        if let Some(sender) = self.changes.get().and_then(WeakSender::upgrade) {
            let _ = sender.try_send(());
        }
    }

    pub(crate) fn clock(&self) -> AutomationClock {
        AutomationClock {
            state: self.state.clone(),
        }
    }

    // Lock the signal before the control state, and release the state before sleeping.
    pub(crate) fn snapshot(&self) -> ControlSnapshot {
        let signal = self.signal.lock();
        self.state.lock().unwrap().snapshot(signal.is_cancelled())
    }

    pub(crate) fn request_stop(&self) {
        if let Some(mut signal) = self.signal.lock_if_active() {
            signal.cancel();
            self.notify_change();
        }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.signal.is_cancelled()
    }

    fn update(
        &self,
        change: impl FnOnce(&mut ControlState) -> Result<(), ControlError>,
    ) -> Result<(), ControlError> {
        let signal = self
            .signal
            .lock_if_active()
            .ok_or(ControlError::Cancelled)?;
        let mut state = self.state.lock().unwrap();
        let before = state.snapshot(false);
        change(&mut state)?;
        if state.snapshot(false) != before {
            signal.notify_all();
            self.notify_change();
        }
        Ok(())
    }

    pub(crate) fn request_pause(&self) -> Result<(), ControlError> {
        self.update(|state| {
            state.manual_pause = true;
            Ok(())
        })
    }

    /// A business decision can take precedence over a pending manual request.
    /// It cannot resume an acknowledged pause or clear a device hold.
    pub(crate) fn clear_pending_pause(&self) -> Result<(), ControlError> {
        self.update(|state| {
            if !state.clock.is_paused() {
                state.manual_pause = false;
            }
            Ok(())
        })
    }

    pub(crate) fn request_resume(&self) -> Result<(), ControlError> {
        self.update(ControlState::resume)
    }

    /// Ignore inconclusive observations. Recovery still needs explicit resume.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn set_device_available(&self, available: Option<bool>) {
        let Some(available) = available else { return };
        let _ = self.update(|state| {
            state.device = match (available, state.device) {
                (false, _) => DeviceState::Unavailable,
                (true, DeviceState::Unavailable) => DeviceState::AwaitingResume,
                (true, current) => current,
            };
            Ok(())
        });
    }

    /// An indivisible action can be stopped but cannot be paused mid-step.
    pub(crate) fn wait_for_stop(&self, duration: Duration) -> Result<(), ControlError> {
        self.signal.wait(duration);
        if self.is_cancelled() {
            Err(ControlError::Cancelled)
        } else {
            Ok(())
        }
    }

    // Runners that publish pause events use wait_observed instead.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn checkpoint(&self) -> Result<(), ControlError> {
        self.wait(Duration::ZERO)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn wait(&self, duration: Duration) -> Result<(), ControlError> {
        self.wait_observed(duration, |_| None).map(|_| ())
    }

    /// Returns whether this wait actually paused. The observer runs outside
    /// both locks and can schedule its next paused maintenance in real time.
    pub(crate) fn wait_observed(
        &self,
        duration: Duration,
        mut observe: impl FnMut(WaitEvent) -> Option<Instant>,
    ) -> Result<bool, ControlError> {
        let mut signal = self.signal.lock();
        let deadline = self
            .state
            .lock()
            .unwrap()
            .clock
            .elapsed()
            .saturating_add(duration);
        let mut was_paused = false;
        let mut reported_pause = false;
        let mut maintenance: Option<Instant> = None;
        loop {
            if signal.is_cancelled() {
                return Err(ControlError::Cancelled);
            }
            let mut state = self.state.lock().unwrap();
            let paused = state.pause_requested();
            if paused && state.clock.pause() {
                signal.notify_all();
                self.notify_change();
            }

            let event = if paused != reported_pause {
                reported_pause = paused;
                was_paused |= paused;
                if paused {
                    WaitEvent::Paused
                } else {
                    WaitEvent::Resumed
                }
            } else if paused && maintenance.is_some_and(|due| due <= Instant::now()) {
                WaitEvent::Maintenance
            } else {
                let timeout = if paused {
                    maintenance.map(|due| due.saturating_duration_since(Instant::now()))
                } else {
                    let remaining = deadline.saturating_sub(state.clock.elapsed());
                    if remaining.is_zero() {
                        return Ok(was_paused);
                    }
                    Some(remaining)
                };
                drop(state);
                signal = signal.wait_for_change(timeout);
                continue;
            };

            drop(state);
            drop(signal);
            let next = observe(event);
            // A deadline that already fired must not wake us in a tight loop.
            maintenance = match event {
                WaitEvent::Paused => next,
                WaitEvent::Maintenance => {
                    next.filter(|due| maintenance.is_none_or(|last| *due > last))
                }
                WaitEvent::Resumed => None,
            };
            // Requests during the callback take effect before any further sleep.
            signal = self.signal.lock();
        }
    }

    #[cfg(test)]
    pub(crate) fn set_test_time(&self, elapsed: Duration) {
        self.set_test_time_with(elapsed, || {});
    }

    // Test observers can drain the previous instant's notifications while the
    // worker is unable to report another wait. Do not re-enter the control here.
    #[cfg(test)]
    pub(crate) fn set_test_time_with(&self, elapsed: Duration, before_advance: impl FnOnce()) {
        let signal = self.signal.lock();
        before_advance();
        self.state.lock().unwrap().clock.set_time(elapsed);
        signal.notify_all();
    }
}
