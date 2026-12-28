use super::shared::{SharedDeviceLease, SharedDevices};
use crate::control_signal::{ControlSignal, SignalGuard};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug)]
struct Binding {
    device: String,
    _leases: Vec<SharedDeviceLease>,
}

#[derive(Debug, Default)]
struct Operation {
    signal: ControlSignal,
    binding: Mutex<Option<Binding>>,
    devices: Option<SharedDevices>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct OperationCancellation {
    inner: Arc<Operation>,
}

impl OperationCancellation {
    pub(super) fn with_devices(devices: Option<SharedDevices>) -> Self {
        Self {
            inner: Arc::new(Operation {
                devices,
                ..Operation::default()
            }),
        }
    }

    /// A clone of this signal does not retain the binding or the lease.
    pub(crate) fn signal(&self) -> &ControlSignal {
        &self.inner.signal
    }

    fn active(&self) -> Result<SignalGuard<'_>, String> {
        self.signal()
            .lock_if_active()
            .ok_or_else(|| "操作已停止".into())
    }

    pub(crate) fn cancel(&self) {
        self.signal().cancel();
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.signal().is_cancelled()
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        self.active().map(drop)
    }

    pub(crate) fn bind_device(&self, serial: &str) -> Result<(), String> {
        self.bind(serial, |devices| Ok(vec![devices.reserve_device(serial)?]))
    }

    pub(crate) fn bind_native(&self, key: &str, local_port: Option<u16>) -> Result<(), String> {
        self.bind(key, |devices| devices.reserve_native(key, local_port))
    }

    fn bind(
        &self,
        serial: &str,
        reserve: impl FnOnce(&SharedDevices) -> Result<Vec<SharedDeviceLease>, String>,
    ) -> Result<(), String> {
        let mut binding = self.inner.binding.lock().unwrap();
        self.check()?;
        if let Some(previous) = binding.as_ref() {
            return if previous.device == serial {
                Ok(())
            } else {
                Err("操作设备发生变化，已取消后续操作".into())
            };
        }

        // Serialize binders, but let cancellation proceed during file I/O. Only
        // publishing the binding needs to be atomic with respect to stopping.
        let leases = self.inner.devices.as_ref().map(reserve).transpose();
        let _active = self.active()?;
        *binding = Some(Binding {
            device: serial.into(),
            _leases: leases?.unwrap_or_default(),
        });
        Ok(())
    }

    pub(crate) fn device(&self) -> Option<String> {
        self.inner
            .binding
            .lock()
            .unwrap()
            .as_ref()
            .map(|b| b.device.clone())
    }

    /// Interrupt polling waits immediately, but leave atomic device commands to finish safely.
    pub(crate) fn wait(&self, duration: Duration) {
        self.signal().wait(duration);
    }

    pub(super) fn same_operation(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}

#[cfg(test)]
mod tests;
