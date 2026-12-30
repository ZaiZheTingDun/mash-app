//! A one-way stop flag and a condition variable shared by cooperating callers.
//! The signal owns no resources or caller-specific state.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Clone, Debug, Default)]
pub(crate) struct ControlSignal {
    shared: Arc<Shared>,
}

#[derive(Debug, Default)]
struct Shared {
    cancelled: Mutex<bool>,
    changed: Condvar,
    #[cfg(test)]
    observer: std::sync::OnceLock<std::sync::mpsc::Sender<Waiting>>,
}

/// Hold this across a decision that must be ordered with cancellation.
/// Waiting releases the lock atomically. Recheck all conditions on wake.
pub(crate) struct SignalGuard<'a> {
    signal: &'a ControlSignal,
    cancelled: MutexGuard<'a, bool>,
}

impl ControlSignal {
    pub(crate) fn lock(&self) -> SignalGuard<'_> {
        SignalGuard {
            signal: self,
            cancelled: self.shared.cancelled.lock().unwrap(),
        }
    }

    pub(crate) fn lock_if_active(&self) -> Option<SignalGuard<'_>> {
        let guard = self.lock();
        (!guard.is_cancelled()).then_some(guard)
    }

    pub(crate) fn cancel(&self) {
        self.lock().cancel();
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        *self.shared.cancelled.lock().unwrap()
    }

    /// The original deadline survives notifications unrelated to cancellation.
    pub(crate) fn wait(&self, duration: Duration) {
        let cancelled = self.shared.cancelled.lock().unwrap();
        #[cfg(test)]
        self.observe(Waiting::CancellationOnly);
        let _ = self
            .shared
            .changed
            .wait_timeout_while(cancelled, duration, |flag| !*flag)
            .unwrap();
    }
}

impl SignalGuard<'_> {
    pub(crate) fn cancel(&mut self) {
        *self.cancelled = true;
        self.notify_all();
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        *self.cancelled
    }

    pub(crate) fn notify_all(&self) {
        self.signal.shared.changed.notify_all();
    }

    pub(crate) fn wait_for_change(mut self, timeout: Option<Duration>) -> Self {
        #[cfg(test)]
        self.signal.observe(Waiting::Change(timeout));
        let changed = &self.signal.shared.changed;
        self.cancelled = match timeout {
            Some(duration) => {
                let (guard, _) = changed.wait_timeout(self.cancelled, duration).unwrap();
                guard
            }
            None => changed.wait(self.cancelled).unwrap(),
        };
        self
    }
}

#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Waiting {
    CancellationOnly,
    Change(Option<Duration>),
}

#[cfg(test)]
impl ControlSignal {
    // Sent while locked so a test can issue a request exactly as a wait begins.
    pub(crate) fn observe_waits(&self) -> std::sync::mpsc::Receiver<Waiting> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.shared.observer.set(tx).unwrap();
        rx
    }

    fn observe(&self, event: Waiting) {
        if let Some(tx) = self.shared.observer.get() {
            let _ = tx.send(event);
        }
    }
}
