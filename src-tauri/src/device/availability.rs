//! Automation availability belongs to the reserved connection. Device discovery
//! and transport failures retain their own status and error handling.
use std::sync::Arc;

pub(crate) enum Availability<'a> {
    AlwaysAvailable,
    #[cfg_attr(not(test), allow(dead_code))] // Until a driver reports interruptions.
    Observable(&'a dyn Source),
}

/// None means the observation was inconclusive.
pub(crate) type Report = Arc<dyn Fn(Option<bool>) + Send + Sync>;

pub(crate) trait Source {
    /// Deliver the current observation before returning, then every change in
    /// order, outside driver locks. A brief interruption must survive recovery.
    /// On error no callback has been invoked or retained.
    fn subscribe(&self, report: Report) -> Result<Subscription, String>;
}

/// Owned independently of the connection and released without waiting for
/// another observation. An already dispatched callback can still arrive.
pub(crate) struct Subscription(Option<Box<dyn FnOnce() + Send>>);

impl Subscription {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn new(unsubscribe: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(unsubscribe)))
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(unsubscribe) = self.0.take() {
            unsubscribe();
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::TestSource;
