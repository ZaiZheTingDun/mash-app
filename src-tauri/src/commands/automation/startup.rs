//! Shared startup for device automations. Callers own their lifecycle events,
//! worker lease and runner; this module prepares the device and video session.
use super::{debug, screen, take_or_spawn_sidecar, Server};
use crate::commands::stream::validate_stream_resolution;
pub(crate) use crate::device::AutomationSession;
use crate::device_operation::{DeviceOperationLease, OperationCancellation};
use crate::operation_log::{self, DebugSource};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct StartupFeedback<'a> {
    pub scope: &'a str,
    pub progress: &'a dyn Fn(&str),
    pub failed: &'a dyn Fn(String),
    pub cancelled: &'a dyn Fn(),
}

#[derive(Debug, PartialEq)]
enum StartupError {
    Cancelled,
    Failed {
        message: String,
        debug_message: Option<String>,
    },
}

impl From<String> for StartupError {
    fn from(message: String) -> Self {
        Self::Failed {
            message,
            debug_message: None,
        }
    }
}

impl StartupError {
    fn runtime(error: String) -> Self {
        match screen::sidecar_startup_user_message(&error) {
            Some(message) => Self::Failed {
                message: message.into(),
                debug_message: Some(format!("CV 运行时启动失败详情: {error}")),
            },
            None => error.into(),
        }
    }

    #[cfg(test)]
    fn stream(error: String) -> Self {
        let (message, debug_message) = crate::device::android::stream_failure(error);
        Self::Failed {
            message,
            debug_message,
        }
    }
}

fn check_cancelled(cancel: &AtomicBool) -> Result<(), StartupError> {
    if cancel.load(Ordering::Relaxed) {
        Err(StartupError::Cancelled)
    } else {
        Ok(())
    }
}

fn reserve_device(
    lease: &DeviceOperationLease,
    reserve: impl FnOnce(&OperationCancellation) -> Result<(), String>,
) -> Result<(), StartupError> {
    let operation = lease.cancellation();
    // Profile shutdown cancels the device operation before it signals the runner.
    match reserve(&operation) {
        Err(_) if operation.is_cancelled() => Err(StartupError::Cancelled),
        result => result.map_err(StartupError::from),
    }
}

pub(super) fn prepare_automation_session(
    app: &crate::ProfileApp,
    server: Server,
    device_target: crate::device::DeviceTarget,
    lease: &DeviceOperationLease,
    shared_sidecar: &debug::DebugSidecar,
    cancel: &AtomicBool,
    feedback: StartupFeedback<'_>,
    configure: impl FnOnce(&mut screen::SidecarClient) -> Result<(), String>,
) -> Option<AutomationSession> {
    crate::recognition_diagnostics::logs::begin(app);
    let prepared = (|| -> Result<AutomationSession, StartupError> {
        (feedback.progress)(device_target.connection_message());
        let device = device_target.connect(app, crate::device::ConnectionPurpose::Automation)?;
        reserve_device(lease, |operation| device.reserve(operation))?;
        check_cancelled(cancel)?;
        let source = device.frame_source(app)?;
        (feedback.progress)("正在启动视频流…");
        let mut sidecar = take_or_spawn_sidecar(shared_sidecar, server, |server| {
            super::spawn_configured_sidecar(app, server)
        })
        .map_err(StartupError::runtime)?;
        configure(&mut sidecar)?;
        check_cancelled(cancel)?;

        let stream_result = source.start(app, &mut sidecar, Some(cancel));
        check_cancelled(cancel)?;
        let frame_size = stream_result.map_err(|error| {
            let (message, debug_message) = source.startup_failure(error);
            StartupError::Failed {
                message,
                debug_message,
            }
        })?;
        validate_stream_resolution(app, &mut sidecar, &device, frame_size)?;
        Ok(device.into_automation(app, feedback.scope, sidecar, frame_size)?)
    })();

    finish_startup(prepared, cancel, feedback, |message| {
        operation_log::emit_debug(app, DebugSource::App, message)
    })
}

fn finish_startup<T>(
    result: Result<T, StartupError>,
    cancel: &AtomicBool,
    feedback: StartupFeedback<'_>,
    emit_debug: impl FnOnce(String),
) -> Option<T> {
    match check_cancelled(cancel).and(result) {
        Ok(session) => Some(session),
        Err(StartupError::Cancelled) => {
            (feedback.cancelled)();
            None
        }
        Err(StartupError::Failed {
            message,
            debug_message,
        }) => {
            if let Some(detail) = debug_message {
                emit_debug(detail);
            }
            (feedback.failed)(message);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_operation::{AutomationKind, DeviceOperation, DeviceOperationCoordinator};
    use std::cell::RefCell;
    use uuid::Uuid;

    #[test]
    fn closing_during_device_reservation_stops_battle_before_runner_stop_arrives() {
        use super::super::{battle_notification::BattleFinish, fail_automation_start};
        use crate::battle_statistics::BattleRunRecorder;
        use crate::runner::{BattleRunHandle, RunnerLifecycleEvent, RunnerState};
        use std::sync::Arc;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("battle.sqlite3");
        let coordinator = DeviceOperationCoordinator::default();
        let lease = coordinator
            .reserve(DeviceOperation::Automation(AutomationKind::Battle))
            .unwrap();
        let id = Uuid::new_v4();
        let run = Arc::new(BattleRunHandle::new(id, RunnerState::Starting, None));
        let notifications = RefCell::new(Vec::new());
        let finish = BattleFinish {
            run: run.clone(),
            recorder: Some(BattleRunRecorder::start_at(path.clone(), None, id, || {}).unwrap()),
            notify: |body| {
                notifications.borrow_mut().push(body);
                Ok(())
            },
        };

        let result = reserve_device(&lease, |operation| {
            assert!(coordinator.begin_close());
            operation.bind_device("device-a")
        });
        assert!(!run.cancel.load(Ordering::Relaxed));
        let session = finish_startup(
            result,
            &run.cancel,
            StartupFeedback {
                scope: "runner",
                progress: &|_| {},
                failed: &|message| fail_automation_start(&run, message, |_| {}),
                cancelled: &|| {
                    run.transition_lifecycle(RunnerLifecycleEvent::StopRequested);
                },
            },
            |_| {},
        );
        drop(finish);
        assert!(session.is_none());
        assert_eq!(*run.state.lock().unwrap(), RunnerState::Idle);
        assert!(notifications.borrow().is_empty());
        let status: String = rusqlite::Connection::open(path)
            .unwrap()
            .query_row(
                "SELECT status FROM battle_runs WHERE run_id = ?1",
                [id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(status, "stopped");
    }

    #[test]
    fn device_reservation_preserves_the_original_conflict_without_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let profile = || DeviceOperationCoordinator::for_profile(dir.path(), Uuid::new_v4());
        let battle = DeviceOperation::Automation(AutomationKind::Battle);
        let owner = profile().reserve(battle).unwrap();
        let other = profile().reserve(battle).unwrap();
        reserve_device(&owner, |operation| operation.bind_device("device-a")).unwrap();
        let conflict = other.bind_device("device-a").unwrap_err();
        assert_eq!(
            reserve_device(&other, |operation| operation.bind_device("device-a")),
            Err(StartupError::from(conflict))
        );
    }

    #[test]
    fn cn_cv_startup_failure_releases_device_and_allows_retry() {
        use super::super::fail_automation_start;
        use crate::runner::{BattleRunHandle, RunnerState};

        let dir = tempfile::tempdir().unwrap();
        let profiles = crate::profiles::Profiles::load(dir.path(), "主号", Server::Cn).unwrap();
        let primary = profiles.default_profile().unwrap();
        let other = profiles.create("小号".into(), Server::Jp).unwrap();
        let devices = DeviceOperationCoordinator::for_profile(dir.path(), primary.id);
        let other_devices = DeviceOperationCoordinator::for_profile(dir.path(), other.id);
        let operation = DeviceOperation::Automation(AutomationKind::Battle);
        let shared = debug::DebugSidecar::new();
        let run = BattleRunHandle::new(Uuid::new_v4(), RunnerState::Starting, None);
        let messages = RefCell::new(Vec::new());
        {
            let lease = devices.reserve(operation).unwrap();
            lease.bind_device("device-a").unwrap();
            let result = take_or_spawn_sidecar(&shared, primary.server, |server| {
                assert_eq!(server, Server::Cn);
                screen::SidecarClient::spawn_on_old_macos(server)
            })
            .map_err(StartupError::runtime);
            let session = finish_startup(
                result,
                &run.cancel,
                StartupFeedback {
                    scope: "runner",
                    progress: &|_| {},
                    failed: &|message| {
                        fail_automation_start(&run, message, |text| {
                            messages.borrow_mut().push(text.to_owned());
                        })
                    },
                    cancelled: &|| panic!("unexpected cancellation"),
                },
                |_| panic!("no child process diagnostics expected"),
            );
            assert!(session.is_none());
            assert!(other_devices.require_idle().is_ok());
        }
        assert_eq!(messages.into_inner(), ["启动失败: 当前系统为 macOS 13.6，CV 运行时需要 macOS 14 或更高版本。请升级系统后重试。"]);
        assert!(matches!(
            *run.state.lock().unwrap(),
            RunnerState::Error { .. }
        ));
        let retry = devices.reserve(operation).unwrap();
        retry.bind_device("device-a").unwrap();
        *shared.0.lock().unwrap() = Some(screen::SidecarClient::scripted([]));
        take_or_spawn_sidecar(&shared, primary.server, |_| {
            panic!("unexpected startup check")
        })
        .unwrap();
    }

    #[test]
    fn startup_results_dispatch_success_cancellation_and_failure_separately() {
        let events = RefCell::new(Vec::new());
        let failed = |message| events.borrow_mut().push(format!("failed:{message}"));
        let cancelled = || events.borrow_mut().push("cancelled".into());
        let feedback = || StartupFeedback {
            scope: "test",
            progress: &|_| {},
            failed: &failed,
            cancelled: &cancelled,
        };
        let debug = |message| events.borrow_mut().push(format!("debug:{message}"));

        let cancel = AtomicBool::new(false);
        assert_eq!(finish_startup(Ok(42), &cancel, feedback(), debug), Some(42));
        assert!(events.borrow().is_empty());
        cancel.store(true, Ordering::Relaxed);
        for result in [
            Ok(()),
            Err(StartupError::stream("device offline".into())),
            screen::SidecarClient::spawn_on_old_macos(Server::Cn)
                .map(|_| ())
                .map_err(StartupError::runtime),
        ] {
            assert_eq!(finish_startup(result, &cancel, feedback(), debug), None);
            assert_eq!(*events.borrow(), ["cancelled"]);
            events.borrow_mut().clear();
        }
        cancel.store(false, Ordering::Relaxed);

        assert_eq!(
            finish_startup::<()>(
                Err(StartupError::stream("device offline".into())),
                &cancel,
                feedback(),
                debug
            ),
            None
        );
        assert_eq!(
            *events.borrow(),
            [
                "debug:scrcpy 视频流启动失败详情: device offline",
                &format!("failed:{}", crate::device::android::ADB_RESET_USER_MESSAGE),
            ]
        );
    }

    #[test]
    fn battle_preparation_failure_notifies_even_when_history_cannot_open() {
        use super::super::{battle_notification::BattleFinish, fail_automation_start};
        use crate::battle_statistics::BattleRunRecorder;
        use crate::runner::{BattleRunHandle, RunnerState};
        use std::sync::Arc;

        let dir = tempfile::tempdir().unwrap();
        let id = uuid::Uuid::new_v4();
        let run = Arc::new(BattleRunHandle::new(id, RunnerState::Starting, None));
        // A directory in place of the database exercises a real recorder open error.
        let recorder = BattleRunRecorder::start_at(dir.path().to_owned(), None, id, || {});
        assert!(recorder.is_err());
        let messages = RefCell::new(Vec::new());
        let finish = BattleFinish {
            run: run.clone(),
            recorder: recorder.ok(),
            notify: |body| {
                messages.borrow_mut().push(body);
                Ok(())
            },
        };
        let session = finish_startup::<()>(
            Err(StartupError::from("ADB 尚未连接".to_owned())),
            &run.cancel,
            StartupFeedback {
                scope: "runner",
                progress: &|_| {},
                failed: &|message| fail_automation_start(&run, message, |_| {}),
                cancelled: &|| panic!("unexpected cancellation"),
            },
            |_| {},
        );
        assert!(session.is_none());
        assert!(messages.borrow().is_empty());
        drop(finish);
        assert_eq!(messages.into_inner(), ["战斗失败：ADB 尚未连接"]);
    }

    #[test]
    fn ordinary_failures_keep_original_details_and_startup_context() {
        let detail = "sidecar did not become ready: invalid JSON from sidecar: OpenCV bindings requires \"numpy\" package";
        assert_eq!(
            StartupError::runtime(detail.into()),
            StartupError::Failed {
                message: screen::SIDECAR_STARTUP_REDOWNLOAD_MESSAGE.into(),
                debug_message: Some(format!("CV 运行时启动失败详情: {detail}")),
            }
        );
        assert_eq!(
            StartupError::runtime("runtime missing".into()),
            StartupError::Failed {
                message: "runtime missing".into(),
                debug_message: None,
            }
        );
        assert_eq!(
            StartupError::stream("decoder stopped".into()),
            StartupError::Failed {
                message: "启动 scrcpy 视频流失败: decoder stopped".into(),
                debug_message: None,
            }
        );
        assert_eq!(check_cancelled(&AtomicBool::new(false)), Ok(()));
    }
}
