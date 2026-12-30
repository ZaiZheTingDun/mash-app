//! Bridge a reserved connection to exactly one execution. The device only
//! receives a revocable callback, never the profile, lease or stop handle.
use crate::automation_control::AutomationControl;
use crate::device::availability::{Availability, Subscription};
use std::sync::{Arc, Mutex};

pub(crate) struct Binding {
    target: Arc<Mutex<Option<AutomationControl>>>,
    _subscription: Subscription,
}

impl Drop for Binding {
    fn drop(&mut self) {
        // Serialize revocation with in-flight reports. Release the lock before
        // unsubscribing, since even unsubscribe may dispatch a last callback.
        self.target.lock().unwrap().take();
    }
}

pub(crate) fn bind(availability: Availability<'_>, control: &AutomationControl) -> Option<Binding> {
    let Availability::Observable(source) = availability else {
        return None;
    };
    let target = Arc::new(Mutex::new(Some(control.clone())));
    let weak = Arc::downgrade(&target);
    let subscription = source
        .subscribe(Arc::new(move |observation| {
            if let Some(target) = weak.upgrade() {
                if let Some(control) = target.lock().unwrap().as_ref() {
                    control.set_device_available(observation);
                }
            }
        }))
        .ok()?;
    Some(Binding {
        target,
        _subscription: subscription,
    })
}

#[cfg(test)]
mod tests;
