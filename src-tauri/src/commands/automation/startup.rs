//! Shared startup for device automations. Callers own their lifecycle events,
//! worker lease and runner; this module prepares the device and video session.
use super::{availability, debug, screen, take_or_spawn_sidecar, AutomationRun, Server};
use crate::automation_error::{AutomationError, AutomationResult};
use crate::commands::stream::validate_stream_resolution;
use crate::device::availability::Availability;
pub(crate) use crate::device::AutomationSession;
use crate::device_operation::OperationCancellation;
use crate::operation_log::{self, DebugSource};

/// Move the session into the runner, leaving the binding in the worker's
/// execution scope. It must end before terminal bookkeeping takes a mode lock.
pub(super) struct Prepared<T> {
    pub(super) session: T,
    _availability: Option<availability::Binding>,
}

impl<T> Prepared<T> {
    pub(super) fn new(session: T, binding: Option<availability::Binding>) -> Self {
        Self {
            session,
            _availability: binding,
        }
    }

    #[cfg(test)]
    pub(super) fn observed(
        session: T,
        run: &AutomationRun,
        source: &crate::device::availability::TestSource,
    ) -> Self {
        Self::new(
            session,
            availability::bind(source.availability(), &run.control()),
        )
    }
}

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

fn check_cancelled(is_cancelled: &dyn Fn() -> bool) -> Result<(), StartupError> {
    if is_cancelled() {
        Err(StartupError::Cancelled)
    } else {
        Ok(())
    }
}

fn reserve_device<'a>(
    run: &AutomationRun,
    reserve: impl FnOnce(&OperationCancellation) -> Result<(), String>,
    source: impl FnOnce() -> Availability<'a>,
) -> Result<Option<availability::Binding>, StartupError> {
    let operation = run.lease().cancellation();
    let cancelled = || operation.is_cancelled();
    // Stop wins even if reservation also failed. Don't subscribe until the
    // device is ours, or start a stream if stop raced with the initial report.
    let result = reserve(&operation);
    check_cancelled(&cancelled)?;
    result?;
    let binding = availability::bind(source(), &run.control());
    check_cancelled(&cancelled)?;
    Ok(binding)
}

fn stream_size(
    source: &crate::device::FrameSource<'_>,
    result: Result<(u32, u32), screen::CvError>,
    is_cancelled: &dyn Fn() -> bool,
) -> Result<(u32, u32), StartupError> {
    // Both backends finish their in-flight request. MuMu has no retry gate.
    check_cancelled(is_cancelled)?;
    result.map_err(|error| {
        let (message, debug_message) = source.startup_failure(error);
        StartupError::Failed {
            message,
            debug_message,
        }
    })
}

/// Keep startup progress immediate but defer the terminal event to the run owner.
/// The preparation callback decides cancellation vs failure at its own boundary.
pub(super) fn prepare_for_run<T>(
    run: &AutomationRun,
    scope: &str,
    prepare: impl FnOnce(&AutomationRun, &dyn Fn() -> bool, StartupFeedback<'_>) -> Option<T>,
    progress: impl Fn(&str),
) -> AutomationResult<T> {
    let control = run.control();
    let failure = std::cell::Cell::new(None);
    prepare(
        run,
        &|| control.is_cancelled(),
        StartupFeedback {
            scope,
            progress: &progress,
            failed: &|message| failure.set(Some(AutomationError::at("", message))),
            cancelled: &|| {},
        },
    )
    .ok_or_else(|| failure.into_inner().unwrap_or(AutomationError::Cancelled))
}

/// Only the worker owns the session. A nested executor borrows the same client
/// and cannot put it back in the debug cache while another step still needs it.
pub(super) fn with_sidecar<T>(
    mut client: screen::SidecarClient,
    cache: &debug::DebugSidecar,
    execute: impl FnOnce(&mut screen::SidecarClient) -> T,
) -> T {
    let result = execute(&mut client);
    client.return_to_cache(Some(&cache.0));
    result
}

pub(super) fn prepare_automation_session(
    app: &crate::ProfileApp,
    server: Server,
    device_target: crate::device::DeviceTarget,
    run: &AutomationRun,
    shared_sidecar: &debug::DebugSidecar,
    is_cancelled: &dyn Fn() -> bool,
    feedback: StartupFeedback<'_>,
    configure: impl FnOnce(&mut screen::SidecarClient) -> Result<(), String>,
) -> Option<Prepared<AutomationSession>> {
    crate::recognition_diagnostics::logs::begin(app);
    let prepared = (|| -> Result<Prepared<AutomationSession>, StartupError> {
        check_cancelled(is_cancelled)?;
        (feedback.progress)(device_target.connection_message());
        let device = device_target.connect(app, crate::device::ConnectionPurpose::Automation)?;
        let binding = reserve_device(
            run,
            |operation| device.reserve(operation),
            || device.automation_availability(),
        )?;
        let source = device.frame_source(app)?;
        (feedback.progress)("正在启动视频流…");
        let mut sidecar = take_or_spawn_sidecar(shared_sidecar, server, |server| {
            super::spawn_configured_sidecar(app, server)
        })
        .map_err(StartupError::runtime)?;
        configure(&mut sidecar)?;
        check_cancelled(is_cancelled)?;

        let stream_result = source.start(app, &mut sidecar, Some(is_cancelled));
        let frame_size = stream_size(&source, stream_result, is_cancelled)?;
        validate_stream_resolution(app, &mut sidecar, &device, frame_size)?;
        let session = device.into_automation(app, feedback.scope, sidecar, frame_size)?;
        Ok(Prepared::new(session, binding))
    })();

    finish_startup(prepared, is_cancelled, feedback, |message| {
        operation_log::emit_debug(app, DebugSource::App, message)
    })
}

fn finish_startup<T>(
    result: Result<T, StartupError>,
    is_cancelled: &dyn Fn() -> bool,
    feedback: StartupFeedback<'_>,
    emit_debug: impl FnOnce(String),
) -> Option<T> {
    match check_cancelled(is_cancelled).and(result) {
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
    use crate::device::availability::TestSource;
    use crate::device_operation::{AutomationKind, DeviceOperation, DeviceOperationCoordinator};
    use std::cell::{Cell, RefCell};
    use uuid::Uuid;

    #[test]
    fn closing_during_device_reservation_stops_battle_without_a_second_request() {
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
        let owner = AutomationRun::new(lease);
        let id = Uuid::new_v4();
        let run = Arc::new(BattleRunHandle::new(
            id,
            RunnerState::Starting,
            None,
            owner.control(),
        ));
        let notifications = RefCell::new(Vec::new());
        let finish = BattleFinish {
            run: run.clone(),
            recorder: Some(BattleRunRecorder::start_at(path.clone(), None, id, || {}).unwrap()),
            notify: |body| {
                notifications.borrow_mut().push(body);
                Ok(())
            },
        };

        let device = TestSource::new(Some(false));
        let result = reserve_device(
            &owner,
            |operation| {
                assert!(coordinator.begin_close());
                operation.bind_device("device-a")
            },
            || device.availability(),
        );
        assert_eq!(device.counts(), (0, 0));
        assert!(run.control.is_cancelled());
        let session = finish_startup(
            result,
            &|| run.control.is_cancelled(),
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
        assert!(!coordinator.is_drained());
        drop(owner);
        assert!(coordinator.is_drained());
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
    fn mumu_checks_cancellation_before_using_the_returned_stream() {
        use crate::device::{mumu, FrameSource};
        use serde_json::json;

        let devices = DeviceOperationCoordinator::default();
        let owner = AutomationRun::new(
            devices
                .reserve(DeviceOperation::Automation(AutomationKind::Battle))
                .unwrap(),
        );
        let control = owner.control();
        let binding = mumu::game_binding();
        let source = FrameSource::Mumu(&binding);
        let mut client = screen::SidecarClient::scripted([json!({
            "ok": true, "width": 1920, "height": 1080, "displayId": 7,
            "control": {"version": 1, "streamId": "native", "source": "mumu"}
        })]);
        let size = client.start_mumu(&binding);
        assert_eq!(size, Ok((1920, 1080)));
        assert!(devices.begin_close());
        assert_eq!(
            stream_size(&source, size, &|| control.is_cancelled()),
            Err(StartupError::Cancelled),
        );
        assert_eq!(client.scripted_requests().len(), 1);
        assert!(client.scripted_requests()[0].get("confirmRetry").is_none());
    }

    #[test]
    fn enhancement_and_summon_preparation_use_the_same_stop_as_the_lease() {
        for (kind, scope) in [
            (AutomationKind::ServantEnhancement, "enhancement"),
            (AutomationKind::CraftEssenceEnhancement, "ce-enhancement"),
            (AutomationKind::FriendPointSummon, "friend-point-summon"),
        ] {
            let operation = DeviceOperation::Automation(kind);
            for close_profile in [false, true] {
                let devices = DeviceOperationCoordinator::default();
                let run = AutomationRun::new(devices.reserve(operation).unwrap());
                let control = run.control();
                let cancelled = || control.is_cancelled();
                let result = reserve_device(
                    &run,
                    |binding| {
                        if close_profile {
                            assert!(devices.begin_close());
                        } else {
                            run.control().request_stop();
                        }
                        binding.bind_device("device-a")
                    },
                    || panic!("cancelled before subscribing"),
                )
                .map(drop);
                assert_eq!(result, Err(StartupError::Cancelled));
                for result in [
                    result,
                    Ok(()),
                    Err(StartupError::stream("device offline".into())),
                ] {
                    let stopped = Cell::new(false);
                    let session = finish_startup(
                        result,
                        &cancelled,
                        StartupFeedback {
                            scope,
                            progress: &|_| {},
                            cancelled: &|| stopped.set(true),
                            failed: &|_| panic!("cancelled startup must not fail"),
                        },
                        |_| panic!("cancelled startup must not report a stream error"),
                    );
                    assert!(stopped.get());
                    assert!(session.is_none());
                }
            }
        }
    }

    #[test]
    fn device_reservation_preserves_the_original_conflict_without_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let profile = || DeviceOperationCoordinator::for_profile(dir.path(), Uuid::new_v4());
        let battle = DeviceOperation::Automation(AutomationKind::Battle);
        let owner = AutomationRun::new(profile().reserve(battle).unwrap());
        let other = AutomationRun::new(profile().reserve(battle).unwrap());
        let device = TestSource::new(Some(false));
        let reserve = |operation: &OperationCancellation| operation.bind_device("device-a");
        reserve_device(&owner, reserve, || Availability::AlwaysAvailable).unwrap();
        let conflict = other.lease().bind_device("device-a").unwrap_err();
        assert_eq!(
            reserve_device(&other, reserve, || device.availability()).map(drop),
            Err(StartupError::from(conflict))
        );
        assert_eq!(device.counts(), (0, 0));
    }

    #[test]
    fn cancellation_during_subscription_or_after_preparation_releases_before_feedback() {
        for at_subscribe in [true, false] {
            let devices = DeviceOperationCoordinator::default();
            let operation = DeviceOperation::Automation(AutomationKind::Battle);
            let run = AutomationRun::new(devices.reserve(operation).unwrap());
            let device = TestSource::new(Some(false));
            let prepared = reserve_device(
                &run,
                |op| op.bind_device("device-a"),
                || {
                    if at_subscribe {
                        run.control().request_stop();
                    }
                    device.availability()
                },
            )
            .map(|binding| {
                assert!(!at_subscribe);
                assert_eq!(device.counts(), (1, 0));
                Prepared::new((), binding)
            });
            if !at_subscribe {
                assert!(devices.begin_close());
            }
            let cancelled = Cell::new(false);
            let session = finish_startup(
                prepared,
                &|| run.control().is_cancelled(),
                StartupFeedback {
                    scope: "runner",
                    progress: &|_| {},
                    failed: &|_| panic!("cancelled startup must not fail"),
                    cancelled: &|| {
                        assert_eq!(device.counts(), (1, 1));
                        cancelled.set(true);
                    },
                },
                |_| panic!("unexpected diagnostic"),
            );
            assert!(session.is_none() && cancelled.get());
            drop(run);
            assert!(devices.is_drained());
        }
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
        let owner = AutomationRun::new(devices.reserve(operation).unwrap());
        let run =
            BattleRunHandle::new(Uuid::new_v4(), RunnerState::Starting, None, owner.control());
        let messages = RefCell::new(Vec::new());
        let device = TestSource::new(Some(false));
        {
            let binding = reserve_device(
                &owner,
                |op| op.bind_device("device-a"),
                || device.availability(),
            )
            .unwrap();
            let result = take_or_spawn_sidecar(&shared, primary.server, |server| {
                assert_eq!(device.counts(), (1, 0));
                assert_eq!(server, Server::Cn);
                screen::SidecarClient::spawn_on_old_macos(server)
            })
            .map(|session| Prepared::new(session, binding))
            .map_err(StartupError::runtime);
            let session = finish_startup(
                result,
                &|| run.control.is_cancelled(),
                StartupFeedback {
                    scope: "runner",
                    progress: &|_| {},
                    failed: &|message| {
                        assert_eq!(device.counts(), (1, 1));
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
        drop(owner);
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

        let cancel = Cell::new(false);
        let is_cancelled = || cancel.get();
        assert_eq!(
            finish_startup(Ok(42), &is_cancelled, feedback(), debug),
            Some(42)
        );
        assert!(events.borrow().is_empty());
        cancel.set(true);
        for result in [
            Ok(()),
            Err(StartupError::stream("device offline".into())),
            screen::SidecarClient::spawn_on_old_macos(Server::Cn)
                .map(|_| ())
                .map_err(StartupError::runtime),
        ] {
            assert_eq!(
                finish_startup(result, &is_cancelled, feedback(), debug),
                None
            );
            assert_eq!(*events.borrow(), ["cancelled"]);
            events.borrow_mut().clear();
        }
        cancel.set(false);

        assert_eq!(
            finish_startup::<()>(
                Err(StartupError::stream("device offline".into())),
                &is_cancelled,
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
        let run = Arc::new(BattleRunHandle::for_test(id, RunnerState::Starting, None));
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
            &|| run.control.is_cancelled(),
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
        assert_eq!(check_cancelled(&|| false), Ok(()));
    }
}
