//! Optional device operations for packet capture. The command layer owns
//! progress, cancellation and history. Only the provider knows the transport.
use super::manager::Lease;
use crate::device_operation::{DeviceOperationCoordinator, OperationCancellation};
use crate::packet_capture::{
    self, CaptureAppList, CaptureClientContext, CaptureConfiguration, CaptureStarted,
    CaptureTargetStore, CertificateInstallation, ResponseState, ResponseStore, StopIntent,
};
use crate::runner::LogLevel;
use crate::{ProfileApp, Server};
use std::{path::PathBuf, sync::Arc};

#[derive(Debug)]
pub(crate) struct CaptureTarget {
    pub server: Server,
    pub serial: String,
    pub package: String,
}

type Log<'a> = dyn FnMut(LogLevel, &str) + 'a;
type Message<'a> = dyn FnMut(&str) + 'a;
pub(crate) type CaptureSession = Arc<dyn CaptureBackend>;

pub(crate) trait CaptureBackend: Send + Sync {
    fn list(&self, targets: &CaptureTargetStore, server: Server) -> Result<CaptureAppList, String>;
    fn select(
        &self,
        targets: &CaptureTargetStore,
        server: Server,
        serial: &str,
        package: &str,
    ) -> Result<CaptureAppList, String>;
    fn resolve(
        &self,
        targets: &CaptureTargetStore,
        server: Server,
        expected: Option<&CaptureClientContext>,
        log: &mut Log<'_>,
    ) -> Result<(String, String), String>;
    fn reserve(&self, operation: &OperationCancellation, serial: &str) -> Result<(), String>;
    fn setup(
        &self,
        target: &CaptureTarget,
        log: &mut Log<'_>,
        cancel: &OperationCancellation,
    ) -> Result<CaptureConfiguration, String>;
    fn install(
        &self,
        target: &CaptureTarget,
        cancel: &OperationCancellation,
    ) -> Result<CertificateInstallation, String>;
    fn configure(
        &self,
        target: &CaptureTarget,
        cancel: &OperationCancellation,
    ) -> Result<CaptureConfiguration, String>;
    fn start(
        &self,
        app: &ProfileApp,
        target: &CaptureTarget,
        cancel: &OperationCancellation,
        progress: &mut Message<'_>,
        debug: &mut Message<'_>,
    ) -> Result<CaptureStarted, String>;
    fn poll(
        &self,
        responses: &ResponseStore,
        generation: u64,
        debug: &mut Message<'_>,
    ) -> ResponseState;
    fn stop(
        &self,
        coordinator: &DeviceOperationCoordinator,
        responses: &ResponseStore,
        intent: StopIntent,
        log: &mut Log<'_>,
    ) -> Result<(), String>;
}

struct AndroidCapture {
    _connection: Lease,
    adb_path: PathBuf,
    selected: Option<String>,
}

pub(super) fn android(
    connection: Lease,
    adb_path: PathBuf,
    selected: Option<String>,
) -> CaptureSession {
    Arc::new(AndroidCapture {
        _connection: connection,
        adb_path,
        selected,
    })
}

impl CaptureBackend for AndroidCapture {
    fn list(&self, targets: &CaptureTargetStore, server: Server) -> Result<CaptureAppList, String> {
        targets.list(server, &self.adb_path, self.selected.as_deref())
    }
    fn select(
        &self,
        targets: &CaptureTargetStore,
        server: Server,
        serial: &str,
        package: &str,
    ) -> Result<CaptureAppList, String> {
        targets.select(
            server,
            &self.adb_path,
            self.selected.as_deref(),
            serial,
            package,
        )
    }
    fn resolve(
        &self,
        targets: &CaptureTargetStore,
        server: Server,
        expected: Option<&CaptureClientContext>,
        log: &mut Log<'_>,
    ) -> Result<(String, String), String> {
        targets.resolve(
            server,
            &self.adb_path,
            self.selected.as_deref(),
            expected,
            log,
        )
    }
    fn reserve(&self, operation: &OperationCancellation, serial: &str) -> Result<(), String> {
        operation.bind_device(serial)
    }
    fn setup(
        &self,
        target: &CaptureTarget,
        log: &mut Log<'_>,
        cancel: &OperationCancellation,
    ) -> Result<CaptureConfiguration, String> {
        packet_capture::setup(
            target.server,
            &target.package,
            &self.adb_path,
            Some(&target.serial),
            log,
            cancel,
        )
    }
    fn install(
        &self,
        target: &CaptureTarget,
        cancel: &OperationCancellation,
    ) -> Result<CertificateInstallation, String> {
        packet_capture::install(
            target.server,
            &target.package,
            &self.adb_path,
            Some(&target.serial),
            cancel,
        )
    }
    fn configure(
        &self,
        target: &CaptureTarget,
        cancel: &OperationCancellation,
    ) -> Result<CaptureConfiguration, String> {
        packet_capture::configure(
            target.server,
            &target.package,
            &self.adb_path,
            Some(&target.serial),
            cancel,
        )
    }
    fn start(
        &self,
        app: &ProfileApp,
        target: &CaptureTarget,
        cancel: &OperationCancellation,
        progress: &mut Message<'_>,
        debug: &mut Message<'_>,
    ) -> Result<CaptureStarted, String> {
        let authorization = app.state::<packet_capture::AuthorizationStore>();
        let keys =
            packet_capture::ApiKeyStore::new(app.data_root().join("packet-capture/api-keys.json"));
        let jar = crate::resolve_scrcpy_jar(app).unwrap_or_default();
        packet_capture::start_capture(
            target.server,
            &target.package,
            &self.adb_path,
            Some(&target.serial),
            cancel,
            &keys,
            &jar,
            &authorization,
            progress,
            debug,
        )
    }
    fn poll(
        &self,
        responses: &ResponseStore,
        generation: u64,
        debug: &mut Message<'_>,
    ) -> ResponseState {
        responses.poll(generation, &self.adb_path, debug)
    }
    fn stop(
        &self,
        coordinator: &DeviceOperationCoordinator,
        responses: &ResponseStore,
        intent: StopIntent,
        log: &mut Log<'_>,
    ) -> Result<(), String> {
        packet_capture::stop_task(&self.adb_path, coordinator, responses, intent, log)
    }
}
