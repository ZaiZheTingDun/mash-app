//! Snapshot and prepare a device target while retaining exclusive ownership.
use crate::device::capture::{CaptureSession, CaptureTarget};
use crate::device_operation::{DeviceOperation, DeviceOperationLease, OperationCancellation};
use crate::packet_capture::{CaptureClientContext, CaptureTargetStore, ResponseStore};
use crate::Server;
use std::sync::Mutex;

pub(super) struct CaptureOperation {
    server: Server,
    pub(super) session: CaptureSession,
    targets: CaptureTargetStore,
    pub(super) cancellation: OperationCancellation,
    pub(super) responses: ResponseStore,
    // Keep ownership through worker cleanup and release it after the other fields.
    pub(super) lease: DeviceOperationLease,
}

impl CaptureOperation {
    pub(super) fn reserve(
        app: &crate::ProfileApp,
        operation: DeviceOperation,
    ) -> Result<Self, String> {
        let session = crate::device::manager::capture(app)?;
        let lease = app
            .state::<crate::device_operation::DeviceOperationCoordinator>()
            .reserve(operation)?;
        let cancellation = lease.cancellation();
        let server = *app.state::<Mutex<Server>>().lock().unwrap();
        Ok(Self {
            lease,
            server,
            session,
            targets: app.state::<CaptureTargetStore>().inner().clone(),
            responses: app.state::<ResponseStore>().inner().clone(),
            cancellation,
        })
    }

    pub(super) fn prepare(
        &self,
        app: &crate::ProfileApp,
        expected: Option<&CaptureClientContext>,
    ) -> Result<CaptureTarget, String> {
        self.prepare_using(|| {
            self.session.resolve(
                &self.targets,
                self.server,
                expected,
                &mut |level, message| crate::operation_log::emit(app, level, message),
            )
        })
    }

    fn prepare_using(
        &self,
        resolve: impl FnOnce() -> Result<(String, String), String>,
    ) -> Result<CaptureTarget, String> {
        self.cancellation.check()?;
        self.responses.ensure_client_selection_allowed()?;
        let (serial, package) = resolve()?;
        self.session.reserve(&self.cancellation, &serial)?;
        self.cancellation.check()?;
        // Failed resolution or cancellation must preserve the previous response.
        self.responses.reset();
        Ok(CaptureTarget {
            server: self.server,
            serial,
            package,
        })
    }
}

#[cfg(test)]
mod tests;
