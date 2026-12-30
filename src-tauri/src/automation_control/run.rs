//! The top-level task owns the lease until its worker has finished cleanup.

use super::{AutomationControl, ControlState};
use crate::device_operation::DeviceOperationLease;
use std::sync::{Arc, Mutex};

#[derive(Debug)]
pub(crate) struct AutomationRun {
    lease: DeviceOperationLease,
    control: AutomationControl,
}

impl AutomationRun {
    /// Consuming the non-cloneable lease makes this the only control for this operation.
    pub(crate) fn new(lease: DeviceOperationLease) -> Self {
        let control = AutomationControl {
            signal: lease.cancellation().signal().clone(),
            state: Arc::new(Mutex::new(ControlState::new())),
            changes: Arc::default(),
        };
        Self { lease, control }
    }

    pub(crate) fn lease(&self) -> &DeviceOperationLease {
        &self.lease
    }

    /// The handle shares pause state, time and cancellation without retaining the lease.
    pub(crate) fn control(&self) -> AutomationControl {
        self.control.clone()
    }
}
