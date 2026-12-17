//! Shared startup for device automations. Callers own their lifecycle events,
//! worker lease and runner; this module prepares the device and video session.
use super::{debug, screen, take_or_spawn_sidecar, Server};
use crate::commands::stream::validate_stream_resolution;
pub(crate) use crate::device::AutomationSession;
use crate::device_operation::DeviceOperationLease;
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
        device.reserve(&lease.cancellation())?;
        check_cancelled(cancel)?;
        let source = device.frame_source(app)?;
        (feedback.progress)("正在启动视频流…");
        let mut sidecar =
            take_or_spawn_sidecar(app, shared_sidecar, server).map_err(StartupError::runtime)?;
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
    use std::cell::RefCell;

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
        for result in [Ok(()), Err(StartupError::stream("device offline".into()))] {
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
