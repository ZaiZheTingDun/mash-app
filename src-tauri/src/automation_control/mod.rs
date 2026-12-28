//! Cooperative execution for a single automation run. The top-level task holds
//! an [`AutomationRun`](run::AutomationRun) and distributes control handles.

// The automation API is exercised by simulated workers until runners migrate.
#![cfg_attr(not(test), allow(dead_code))]

mod clock;
pub(crate) mod run;
#[cfg(test)]
mod tests;

use crate::control_signal::ControlSignal;
pub(crate) use clock::AutomationClock;
use clock::RunClock;
use std::sync::{Arc, Mutex};
use std::time::Duration;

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
}

impl AutomationControl {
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
        self.signal.cancel();
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.signal.is_cancelled()
    }

    pub(crate) fn request_pause(&self) -> Result<(), ControlError> {
        let signal = self
            .signal
            .lock_if_active()
            .ok_or(ControlError::Cancelled)?;
        self.state.lock().unwrap().manual_pause = true;
        signal.notify_all();
        Ok(())
    }

    pub(crate) fn request_resume(&self) -> Result<(), ControlError> {
        let signal = self
            .signal
            .lock_if_active()
            .ok_or(ControlError::Cancelled)?;
        self.state.lock().unwrap().resume()?;
        signal.notify_all();
        Ok(())
    }

    /// Ignore inconclusive observations. Recovery still needs explicit resume.
    pub(crate) fn set_device_available(&self, available: Option<bool>) {
        let Some(available) = available else { return };
        let Some(signal) = self.signal.lock_if_active() else {
            return;
        };
        let mut state = self.state.lock().unwrap();
        state.device = match (available, state.device) {
            (false, _) => DeviceState::Unavailable,
            (true, DeviceState::Unavailable) => DeviceState::AwaitingResume,
            (true, _) => return,
        };
        signal.notify_all();
    }

    pub(crate) fn checkpoint(&self) -> Result<(), ControlError> {
        self.wait(Duration::ZERO)
    }

    /// Keep a single active-time deadline across pauses and spurious wakes.
    pub(crate) fn wait(&self, duration: Duration) -> Result<(), ControlError> {
        let mut signal = self.signal.lock();
        let deadline = self
            .state
            .lock()
            .unwrap()
            .clock
            .elapsed()
            .saturating_add(duration);
        loop {
            if signal.is_cancelled() {
                return Err(ControlError::Cancelled);
            }
            let timeout = {
                let mut state = self.state.lock().unwrap();
                if state.pause_requested() {
                    if state.clock.pause() {
                        signal.notify_all();
                    }
                    None
                } else {
                    let remaining = deadline.saturating_sub(state.clock.elapsed());
                    if remaining.is_zero() {
                        return Ok(());
                    }
                    Some(remaining)
                }
            };
            signal = signal.wait_for_change(timeout);
        }
    }
}
