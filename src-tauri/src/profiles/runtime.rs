use super::{shared_resources::ProfileWork, windows::ProfileWindows, Profile};
use crate::commands::{debug, emulator, interlude, projects, rank_up_quest};
use crate::craft_essence_enhancement_runner::CraftEssenceEnhancementRunnerHandle;
use crate::device_operation::DeviceOperationCoordinator;
use crate::enhancement_runner::EnhancementRunnerHandle;
use crate::friend_point_summon_runner::FriendPointSummonRunnerHandle;
use crate::mcp::McpServerState;
use crate::packet_capture::{
    AuthorizationStore, CaptureImports, CaptureTargetStore, HistoryStore, ResponseStore,
};
use crate::recognition_diagnostics::{DiagnosticLogs, DiagnosticStore};
use crate::runner::RunnerHandle;
use crate::{
    AdbDeviceSettings, AppUiSettings, DebugSettings, RecognitionSettings,
    ResourceDownloadCancelState, Server, TouchControlSettingsState,
};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::ipc::{CommandArg, CommandItem, InvokeError};
use tauri::{AppHandle, Emitter, EventTarget, Manager, Wry};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};
use uuid::Uuid;

macro_rules! profile_values {
    ($($field:ident: $value:ty),+ $(,)?) => {
        pub(crate) struct ProfileValues { $($field: Arc<$value>),+ }

        pub(crate) trait ProfileValue: Sized + Send + Sync + 'static {
            fn from_values(values: &ProfileValues) -> &Arc<Self>;
        }

        $(impl ProfileValue for $value {
            fn from_values(values: &ProfileValues) -> &Arc<Self> {
                &values.$field
            }
        })+
    };
}

profile_values! {
    server: Mutex<Server>,
    adb: Mutex<AdbDeviceSettings>,
    emulator: emulator::EmulatorSelectionState,
    mumu_lookup: crate::platform::MuMuLookupState,
    recognition: Mutex<RecognitionSettings>,
    touch: TouchControlSettingsState,
    debug_settings: Mutex<DebugSettings>,
    ui: Mutex<AppUiSettings>,
    battle: Mutex<RunnerHandle>,
    enhancement: Mutex<EnhancementRunnerHandle>,
    craft_essence: Mutex<CraftEssenceEnhancementRunnerHandle>,
    friend_point: Mutex<FriendPointSummonRunnerHandle>,
    lottery_draw: Mutex<crate::commands::automation::LotteryDrawHandle>,
    device: DeviceOperationCoordinator,
    mcp: McpServerState,
    capture_response: ResponseStore,
    capture_authorization: AuthorizationStore,
    capture_target: CaptureTargetStore,
    capture_history: Arc<HistoryStore>,
    capture_import: CaptureImports,
    diagnostic_logs: DiagnosticLogs,
    diagnostics: DiagnosticStore,
    projects: projects::ProjectStoreLock,
    formation_share: projects::FormationSharePreviews,
    cancel_resources: Arc<ResourceDownloadCancelState>,
    work: ProfileWork,
    debug_sidecar: debug::DebugSidecar,
    rank_up: rank_up_quest::RankUpQuestCaptureState,
    interlude: interlude::InterludeCaptureState,
}

pub(crate) struct ProfileRuntime {
    pub(crate) id: Uuid,
    root: PathBuf,
    values: ProfileValues,
}

impl ProfileRuntime {
    pub(crate) fn load(
        profile: &Profile,
        root: PathBuf,
        shared_root: &Path,
    ) -> Result<Self, String> {
        let work = Arc::new(ProfileWork::default());
        let history_location = crate::storage_management::CaptureLocation::new(
            shared_root.to_path_buf(), root.clone(), profile.id,
        );
        let values = ProfileValues {
            server: Arc::new(Mutex::new(crate::load_server_setting_from_root(
                &root,
                profile.server,
            )?)),
            adb: Arc::new(Mutex::new(crate::load_adb_device_settings(&root)?)),
            emulator: Arc::new(emulator::EmulatorSelectionState::new(
                emulator::load_emulator_settings(&root)?,
            )),
            mumu_lookup: Arc::default(),
            recognition: Arc::new(Mutex::new(crate::load_recognition_settings(&root)?)),
            touch: Arc::new(TouchControlSettingsState(Arc::new(Mutex::new(
                crate::load_touch_control_settings(&root)?,
            )))),
            debug_settings: Arc::new(Mutex::new(crate::load_debug_settings(&root)?)),
            ui: Arc::new(Mutex::new(projects::read_app_ui_settings_from_path(
                &root.join("app_ui_settings.json"),
            )?)),
            battle: Arc::new(Mutex::new(RunnerHandle::new_idle())),
            enhancement: Arc::new(Mutex::new(EnhancementRunnerHandle::new_idle())),
            craft_essence: Arc::new(Mutex::new(CraftEssenceEnhancementRunnerHandle::new_idle())),
            friend_point: Arc::new(Mutex::new(FriendPointSummonRunnerHandle::new_idle())),
            lottery_draw: Arc::default(),
            device: Arc::new(DeviceOperationCoordinator::for_profile(
                shared_root,
                profile.id,
            )),
            mcp: Arc::default(),
            capture_response: Arc::default(),
            capture_authorization: Arc::default(),
            capture_target: Arc::new(CaptureTargetStore::new(
                root.join("packet-capture/clients.json"),
            )),
            capture_history: Arc::new(Arc::new(HistoryStore::for_profile(history_location))),
            capture_import: Arc::default(),
            diagnostic_logs: Arc::default(),
            diagnostics: Arc::default(),
            projects: Arc::new(projects::ProjectStoreLock::new(work.clone())),
            formation_share: Arc::default(),
            cancel_resources: Arc::default(),
            work,
            debug_sidecar: Arc::new(debug::DebugSidecar::new()),
            rank_up: Arc::default(),
            interlude: Arc::default(),
        };
        Ok(Self {
            id: profile.id,
            root,
            values,
        })
    }
}

/// A profile is resolved from the invoking native window. Workers carry this
/// handle through background work so changing focus cannot redirect them.
#[derive(Clone)]
pub(crate) struct ProfileApp {
    #[cfg(not(test))]
    app: AppHandle,
    #[cfg(test)]
    app: Option<AppHandle>,
    runtime: Arc<ProfileRuntime>,
    label: String,
}

impl ProfileApp {
    pub(crate) fn new(app: AppHandle, runtime: Arc<ProfileRuntime>, label: String) -> Self {
        #[cfg(test)]
        let app = Some(app);
        Self {
            app,
            runtime,
            label,
        }
    }

    pub(crate) fn for_window(app: &AppHandle, label: &str) -> Result<Self, String> {
        app.state::<ProfileWindows>()
            .find(app, label)
            .ok_or_else(|| "该窗口的账号配置已关闭".into())
    }

    pub(crate) fn global(&self) -> &AppHandle {
        #[cfg(test)]
        return self.app.as_ref().expect("offline profile has no desktop");
        #[cfg(not(test))]
        &self.app
    }

    #[cfg(test)]
    pub(crate) fn offline(root: &Path) -> Self {
        let profiles = super::Profiles::load(root, "Replay", Server::Cn).unwrap();
        let profile = profiles.default_profile().unwrap();
        let runtime =
            ProfileRuntime::load(&profile, profiles.data_root(profile.id).unwrap().0, root)
                .unwrap();
        Self {
            app: None,
            runtime: Arc::new(runtime),
            label: "replay".into(),
        }
    }

    pub(crate) fn id(&self) -> Uuid {
        self.runtime.id
    }

    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    pub(crate) fn data_root(&self) -> &Path {
        &self.runtime.root
    }

    pub(crate) fn window(&self) -> Option<tauri::WebviewWindow> {
        self.global().get_webview_window(&self.label)
    }

    pub(crate) fn file_dialog(&self) -> FileDialogBuilder<Wry> {
        crate::platform::with_file_dialog_parent(self.global().dialog().file(), self.window())
    }

    pub(crate) fn state<T: ProfileValue>(&self) -> ProfileStateRef<'_, T> {
        ProfileStateRef {
            value: T::from_values(&self.runtime.values),
        }
    }

    pub(crate) fn command_state<T: ProfileValue>(&self) -> ProfileState<T> {
        ProfileState {
            value: T::from_values(&self.runtime.values).clone(),
        }
    }

    pub(crate) fn emit<S: serde::Serialize + Clone>(
        &self,
        event: &str,
        payload: S,
    ) -> tauri::Result<()> {
        #[cfg(test)]
        if self.app.is_none() {
            return Ok(());
        }
        self.global()
            .emit_to(EventTarget::webview_window(&self.label), event, payload)
    }
}

impl Deref for ProfileApp {
    type Target = AppHandle;

    fn deref(&self) -> &Self::Target {
        self.global()
    }
}

impl<'de> CommandArg<'de, Wry> for ProfileApp {
    fn from_command(command: CommandItem<'de, Wry>) -> Result<Self, InvokeError> {
        let webview = command.message.webview_ref();
        Self::for_window(webview.app_handle(), webview.label()).map_err(InvokeError::from)
    }
}

pub(crate) struct ProfileStateRef<'a, T> {
    value: &'a T,
}

impl<'a, T> ProfileStateRef<'a, T> {
    pub(crate) fn inner(self) -> &'a T {
        self.value
    }
}

impl<T> Deref for ProfileStateRef<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.value
    }
}

pub(crate) struct ProfileState<T> {
    value: Arc<T>,
}

impl<T> ProfileState<T> {
    pub(crate) fn inner(&self) -> &T {
        self.value.as_ref()
    }
}

impl<T> Deref for ProfileState<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.inner()
    }
}

impl<'de, T: ProfileValue> CommandArg<'de, Wry> for ProfileState<T> {
    fn from_command(command: CommandItem<'de, Wry>) -> Result<Self, InvokeError> {
        Ok(ProfileApp::from_command(command)?.command_state())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_runtime_instances_keep_region_device_and_shutdown_separate() {
        let temp = tempfile::tempdir().unwrap();
        let profiles = super::super::Profiles::load(temp.path(), "国服主号", Server::Cn).unwrap();
        let first = profiles.default_profile().unwrap();
        let second = profiles.create("国服小号".into(), Server::Cn).unwrap();
        let load = |profile: &Profile| {
            ProfileRuntime::load(
                profile,
                profiles.data_root(profile.id).unwrap().0,
                temp.path(),
            )
            .unwrap()
        };
        let first = load(&first);
        let second = load(&second);

        *first.values.server.lock().unwrap() = Server::Jp;
        first.values.adb.lock().unwrap().selected_adb_serial = Some("device-one".into());
        assert!(first.values.device.begin_close());

        assert_eq!(*second.values.server.lock().unwrap(), Server::Cn);
        assert_eq!(second.values.adb.lock().unwrap().selected_adb_serial, None);
        assert!(!second.values.device.is_closing());
        assert!(second.values.device.require_idle().is_ok());
    }
}
