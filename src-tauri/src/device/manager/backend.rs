//! Runtime dispatch is confined to this registry and connected sessions.
//! A backend can omit optional tools without borrowing Android's implementation.
use super::*;
use std::future::Future;
use std::pin::Pin;

type Task<T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send>>;

pub(super) trait DeviceBackend: Sync {
    fn tools(&self) -> Capabilities {
        Capabilities::default()
    }
    fn capture_provider(&self) -> Option<CaptureProvider> {
        None
    }
    fn target(&self, app: &ProfileApp, selection: &Selection) -> Result<DeviceTarget, String>;
    fn connect_for_export(
        &self,
        app: &ProfileApp,
        selection: &Selection,
    ) -> Result<crate::device::DeviceSession, String> {
        self.target(app, selection)?
            .connect(app, crate::device::ConnectionPurpose::Capture)
    }
    fn status(&self, app: ProfileApp, lease: Lease) -> Task<Option<DeviceStatus>>;
    fn discover(&self, app: ProfileApp, lease: Lease) -> Task<Vec<DevicePreview>>;
    fn select(
        &self,
        app: &ProfileApp,
        lease: &mut Lease,
        id: String,
    ) -> Result<DeviceStatus, String>;
}

pub(super) struct Android;
impl DeviceBackend for Android {
    fn tools(&self) -> Capabilities {
        Capabilities {
            manual_connect: true,
            reset_connection: true,
            touch_settings: true,
            resolution: true,
            ..Default::default()
        }
    }
    fn capture_provider(&self) -> Option<CaptureProvider> {
        Some(CaptureProvider::Android)
    }
    fn target(&self, app: &ProfileApp, _: &Selection) -> Result<DeviceTarget, String> {
        Ok(DeviceTarget::from_settings(
            &app.state::<Mutex<AdbDeviceSettings>>().lock().unwrap(),
        ))
    }
    fn connect_for_export(
        &self,
        app: &ProfileApp,
        _: &Selection,
    ) -> Result<crate::device::DeviceSession, String> {
        // Preserve the Android auto-selection policy. The revision must come
        // from the same snapshot as the target, even during a concurrent poll.
        let state = app.command_state::<Mutex<AdbDeviceSettings>>();
        let snapshot = state.lock().unwrap().clone();
        let device = DeviceTarget::from_settings(&snapshot)
            .connect(app, crate::device::ConnectionPurpose::Capture)?;
        adb::persist_auto_selected_serial(
            app,
            &state,
            device.connected_serial(),
            None,
            snapshot.selection_revision,
        )?;
        Ok(device)
    }
    fn status(&self, app: ProfileApp, lease: Lease) -> Task<Option<DeviceStatus>> {
        Box::pin(async move {
            adb::check_adb(app.clone(), app.command_state(), app.command_state(), lease).await
        })
    }
    fn discover(&self, app: ProfileApp, lease: Lease) -> Task<Vec<DevicePreview>> {
        Box::pin(async move {
            adb::refresh_adb_devices_with_previews(
                app.clone(),
                app.command_state(),
                app.command_state(),
                lease,
            )
            .await
        })
    }
    fn select(
        &self,
        app: &ProfileApp,
        _: &mut Lease,
        serial: String,
    ) -> Result<DeviceStatus, String> {
        adb::select_adb_device(
            app.clone(),
            app.command_state(),
            app.command_state(),
            serial,
        )
    }
}

pub(super) struct MuMu;
impl DeviceBackend for MuMu {
    fn tools(&self) -> Capabilities {
        Capabilities {
            installations: true,
            capture_notice: Some(CAPTURE_NOTICE),
            ..Default::default()
        }
    }
    fn target(&self, _: &ProfileApp, selection: &Selection) -> Result<DeviceTarget, String> {
        Ok(DeviceTarget::Mumu {
            install_path: selection.root()?.to_owned(),
            vm_index: selection.vm_index.ok_or("请选择 MuMu 实例")?,
            window_fallback: selection.mumu_window_fallback,
        })
    }
    fn status(&self, app: ProfileApp, mut lease: Lease) -> Task<Option<DeviceStatus>> {
        Box::pin(async move {
            let Ok(work) = app.state::<ProfileWork>().reserve_io() else {
                return Ok(None);
            };
            tauri::async_runtime::spawn_blocking(move || {
                let _work = work;
                let instances = lease.native_list(&app)?;
                let Some(index) = lease.selected.vm_index else {
                    return Ok(DeviceStatus {
                        connected: false,
                        device_name: Some("请选择实例".into()),
                    });
                };
                let vm = instances
                    .into_iter()
                    .find(|vm| vm.index == index)
                    .ok_or("所选 MuMu 实例已删除，请重新选择")?;
                Ok(DeviceStatus {
                    connected: vm.running,
                    device_name: Some(format!(
                        "{} #{}{}",
                        vm.name,
                        index,
                        if vm.running { "" } else { " · 未启动" }
                    )),
                })
            })
            .await
            .map_err(|e| e.to_string())?
            .map(Some)
        })
    }
    fn discover(&self, app: ProfileApp, mut lease: Lease) -> Task<Vec<DevicePreview>> {
        Box::pin(async move {
            tauri::async_runtime::spawn_blocking(move || {
                let _work = app.state::<ProfileWork>().reserve_io()?;
                let list = lease.native_list(&app)?;
                let root = lease.selected.root()?;
                let mut client = if list.iter().any(|vm| vm.running) {
                    mumu::preview_client(&app).ok()
                } else {
                    None
                };
                Ok(list
                    .into_iter()
                    .map(|vm| {
                        let preview = client.as_mut().filter(|c| c.is_healthy()).and_then(|c| {
                            mumu::Binding::for_instance(
                                root,
                                &vm,
                                lease.selected.mumu_window_fallback,
                            )
                            .and_then(|binding| c.mumu_snapshot(&binding, true))
                            .ok()
                        });
                        DevicePreview {
                            serial: vm.index.to_string(),
                            description: format!(
                                "{} · {}",
                                vm.name,
                                if vm.running { "运行中" } else { "未启动" }
                            ),
                            selected: lease.selected.vm_index == Some(vm.index),
                            selected_mumu: false,
                            preview_path: preview
                                .map(|png| format!("data:image/png;base64,{png}"))
                                .unwrap_or_default(),
                        }
                    })
                    .collect())
            })
            .await
            .map_err(|e| e.to_string())?
        })
    }
    fn select(
        &self,
        app: &ProfileApp,
        lease: &mut Lease,
        serial: String,
    ) -> Result<DeviceStatus, String> {
        let index = serial.parse::<u32>().map_err(|_| "无效的 MuMu 实例编号")?;
        let vm = mumu::instances(lease.selected.root()?)?
            .into_iter()
            .find(|i| i.index == index)
            .ok_or("实例不存在，请刷新后重试")?;
        close_debug(app)?;
        lease.selected.vm_index = Some(index);
        Ok(DeviceStatus {
            connected: vm.running,
            device_name: Some(format!(
                "{} #{}{}",
                vm.name,
                index,
                if vm.running { "" } else { " · 未启动" }
            )),
        })
    }
}
