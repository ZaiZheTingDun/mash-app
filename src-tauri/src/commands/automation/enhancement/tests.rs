use super::startup::Prepared;
use super::*;
use crate::device::availability::TestSource;
use serde_json::json;
use std::cell::RefCell;
use EnhancementRunnerState::*;

fn config() -> EnhancementConfig {
    EnhancementConfig {
        target_servant_id: 7,
        target_servant_variant_key: "7-a".into(),
    }
}

fn target(key: &str) -> Result<EnhancementTarget, String> {
    assert_eq!(key, "7-a");
    Ok(EnhancementTarget {
        id: 7,
        variant_key: key.to_string(),
        name_jp: "テスト".into(),
        class_name: "Caster".into(),
        rarity: 4,
        face_template_paths: vec![],
    })
}

fn device() -> Result<(DeviceTarget, Server), String> {
    Ok((DeviceTarget::Adb { serial: None }, Server::Jp))
}

fn launch(
    handle: &Mutex<EnhancementRunnerHandle>,
    coordinator: &DeviceOperationCoordinator,
    publisher: &ControlPublisher,
) -> (AutomationRun, EnhancementTarget) {
    let mut started = None;
    start(
        handle,
        coordinator,
        publisher,
        config(),
        device,
        target,
        |run, _, _, target| {
            started = Some((run, target));
            Ok(())
        },
        |_| panic!("unexpected startup failure"),
    )
    .unwrap();
    assert_eq!(handle.lock().unwrap().status(), Starting);
    assert_eq!(
        publisher.snapshot().active.unwrap().kind,
        AutomationKind::ServantEnhancement
    );
    started.unwrap()
}

#[test]
fn invalid_requests_release_the_reservation_without_publishing_starting() {
    let handle = Mutex::new(EnhancementRunnerHandle::new_idle());
    let publisher = ControlPublisher::default();
    *handle.lock().unwrap().state.lock().unwrap() = Finished;
    let devices = DeviceOperationCoordinator::default();
    for (server, expected) in [
        (Server::Cn, "当前仅支持日服强化自动化"),
        (Server::Tw, "当前仅支持日服强化自动化"),
        (Server::Jp, "目标从者 id 与 variantKey 不匹配"),
    ] {
        let result = start(
            &handle,
            &devices,
            &publisher,
            EnhancementConfig {
                target_servant_id: 8,
                ..config()
            },
            || Ok((DeviceTarget::Adb { serial: None }, server)),
            |key| {
                assert_eq!(server, Server::Jp);
                target(key)
            },
            |_, _, _, _| panic!("invalid request spawned a worker"),
            |_| panic!("invalid request published an event"),
        );
        assert_eq!(result, Err(expected.into()));
        assert_eq!(publisher.snapshot().revision, 0);
        assert_eq!(handle.lock().unwrap().status(), Finished);
        assert!(handle.lock().unwrap().control.is_none());
        assert!(devices.reserve(OPERATION).is_ok());
    }
}

#[test]
fn busy_start_does_not_replace_active_control_and_old_handles_are_isolated() {
    let devices = DeviceOperationCoordinator::default();
    let handle = Mutex::new(EnhancementRunnerHandle::new_idle());
    handle.lock().unwrap().stop();
    let publisher = ControlPublisher::default();
    let (run, servant) = launch(&handle, &devices, &publisher);
    let initial = publisher.snapshot();
    let rejected = start(
        &handle,
        &devices,
        &publisher,
        config(),
        || panic!("busy device should prevent target lookup"),
        target,
        |_, _, _, _| panic!("unexpected worker"),
        |_| panic!("unexpected status"),
    );
    assert!(rejected.is_err());
    assert_eq!(publisher.snapshot(), initial);
    let old = run.control();
    let other = Mutex::new(EnhancementRunnerHandle::new_idle());
    let (parallel, _) = launch(
        &other,
        &DeviceOperationCoordinator::default(),
        &ControlPublisher::default(),
    );
    execute(
        &handle,
        run,
        servant,
        |_, _, _| Some(Prepared::new((), None)),
        |_, control, _| {
            let current = handle.try_lock().unwrap();
            assert_eq!(current.status(), Running);
            current.stop();
            current.stop();
            assert!(control.is_cancelled());
            assert!(old.is_cancelled());
            assert!(!parallel.control().is_cancelled());
            EnhancementOutcome::Stopped
        },
        |_| panic!("running task wrote a startup diagnostic"),
        |_| {},
    );
    assert_eq!(handle.lock().unwrap().status(), Idle);
    assert!(publisher.snapshot().active.is_none());
    let (next, _) = launch(&handle, &devices, &publisher);
    assert_ne!(
        publisher.snapshot().active.unwrap().run_id,
        initial.active.unwrap().run_id
    );
    old.request_stop();
    assert!(!next.control().is_cancelled());
    assert!(!parallel.control().is_cancelled());
}

#[test]
fn failed_spawn_reports_one_error_and_releases_the_run() {
    let devices = DeviceOperationCoordinator::default();
    let publisher = ControlPublisher::default();
    let handle = Mutex::new(EnhancementRunnerHandle::new_idle());
    let mut failed = None;
    let message = start(
        &handle,
        &devices,
        &publisher,
        config(),
        device,
        target,
        |_, _, _, _| {
            assert!(publisher.snapshot().active.is_some());
            Err(std::io::Error::other("no thread"))
        },
        |event| {
            assert!(publisher.snapshot().active.is_none());
            assert!(devices.reserve(OPERATION).is_ok());
            failed = Some(event);
        },
    )
    .unwrap_err();
    assert!(message.contains("no thread"));
    let event = failed.unwrap();
    assert_eq!(event.status, "error");
    assert_eq!(event.message, format!("启动失败: {message}"));
    let current = handle.lock().unwrap();
    assert!(current.control.is_none());
    assert_eq!(current.status(), Error { message });
}

#[test]
fn stop_and_close_reach_the_live_retry_check_and_the_worker_start_gate() {
    for close in [false, true] {
        for session_ready in [false, true] {
            let devices = DeviceOperationCoordinator::default();
            let handle = Mutex::new(EnhancementRunnerHandle::new_idle());
            let (run, target) = launch(&handle, &devices, &ControlPublisher::default());
            let events = RefCell::new(Vec::new());
            let diagnostics = RefCell::new(Vec::new());
            let source = TestSource::new(Some(true));
            execute(
                &handle,
                run,
                target,
                |run, cancelled, feedback| {
                    assert!(!cancelled());
                    (feedback.progress)("正在启动视频流…");
                    let prepared = Prepared::observed((), run, &source);
                    if close {
                        assert!(devices.begin_close());
                    } else {
                        handle.try_lock().unwrap().stop();
                    }
                    assert!(run.lease().cancellation().is_cancelled());
                    // The same closure gates the scrcpy retry and startup result.
                    assert!(cancelled());
                    if session_ready {
                        Some(prepared)
                    } else {
                        (feedback.cancelled)();
                        None
                    }
                },
                |_, _, _| panic!("cancelled preparation started the runner"),
                |message| {
                    assert!(!devices.is_drained());
                    diagnostics.borrow_mut().push(message.to_owned());
                },
                |event| {
                    if event.status == "idle" {
                        assert!(devices.is_drained());
                    }
                    events.borrow_mut().push((event.status, event.message));
                },
            );
            assert_eq!(source.counts(), (1, 1));
            assert_eq!(
                diagnostics.into_inner(),
                ["正在启动视频流…", "强化自动化已停止"]
            );
            assert_eq!(
                events.into_inner(),
                [
                    ("starting", "正在启动视频流…".to_string()),
                    ("idle", "强化自动化已停止".to_string()),
                ]
            );
            assert!(devices.is_drained());
            let current = handle.lock().unwrap();
            assert_eq!(current.status(), Idle);
            assert!(current.control.is_none());
        }
    }
}

#[test]
fn pause_before_first_recognition_keeps_running_status_and_allows_stop() {
    check_initial_pause(None);
}

#[test]
fn unavailable_device_pauses_before_the_first_probe_and_allows_stop() {
    check_initial_pause(Some(TestSource::new(Some(false))));
}

fn check_initial_pause(source: Option<TestSource>) {
    let devices = DeviceOperationCoordinator::default();
    let handle = Mutex::new(EnhancementRunnerHandle::new_idle());
    let publisher = ControlPublisher::default();
    let (run, target) = launch(&handle, &devices, &publisher);
    let id = publisher.snapshot().active.unwrap().run_id;
    let statuses = RefCell::new(Vec::new());
    execute(
        &handle,
        run,
        target,
        |run, _, _| {
            if let Some(source) = &source {
                return Some(Prepared::observed((), run, source));
            }
            handle
                .lock()
                .unwrap()
                .control
                .as_ref()
                .unwrap()
                .request_pause()
                .unwrap();
            Some(Prepared::new((), None))
        },
        |(), control, _| {
            let result = control.wait_observed(std::time::Duration::ZERO, |event| {
                assert_eq!(event, crate::automation_control::WaitEvent::Paused);
                if let Some(source) = &source {
                    assert_eq!(source.counts(), (1, 0));
                    assert_eq!(
                        control.snapshot().device,
                        crate::automation_control::DeviceState::Unavailable
                    );
                    assert!(!control.snapshot().manual_pause);
                }
                let active = handle.try_lock().unwrap();
                assert_eq!(active.status(), Running);
                assert_eq!(active.control.as_ref().unwrap().id().to_string(), id);
                assert_eq!(*statuses.borrow(), ["running"]);
                assert!(devices.reserve(OPERATION).is_err());
                active.stop();
                assert!(control.is_cancelled());
                None
            });
            assert_eq!(
                result,
                Err(crate::automation_control::ControlError::Cancelled)
            );
            EnhancementOutcome::Stopped
        },
        |_| panic!("running task wrote a startup diagnostic"),
        |event| statuses.borrow_mut().push(event.status),
    );
    if let Some(source) = &source {
        assert_eq!(source.counts(), (1, 1));
    }
    assert_eq!(statuses.into_inner(), ["running", "idle"]);
    assert!(publisher.snapshot().active.is_none());
    assert_eq!(handle.lock().unwrap().status(), Idle);
    assert!(devices.is_drained());
}

#[test]
fn startup_failure_records_before_releasing_the_lease_and_publishes_afterwards() {
    let devices = DeviceOperationCoordinator::default();
    let handle = Mutex::new(EnhancementRunnerHandle::new_idle());
    let (run, target) = launch(&handle, &devices, &ControlPublisher::default());
    let count = Cell::new(0);
    let diagnostics = RefCell::new(Vec::new());
    execute(
        &handle,
        run,
        target,
        |_, _, feedback| {
            (feedback.failed)("connection refused".into());
            None::<Prepared<()>>
        },
        |_, _, _| panic!("failed startup ran the worker"),
        |message| {
            assert!(devices
                .reserve(DeviceOperation::Automation(AutomationKind::Battle))
                .is_err());
            diagnostics.borrow_mut().push(message.to_owned());
        },
        |event| {
            count.set(count.get() + 1);
            assert_eq!(*diagnostics.borrow(), ["启动失败: connection refused"]);
            assert_eq!(event.status, "error");
            assert_eq!(event.message, "启动失败: connection refused");
            assert!(devices
                .reserve(DeviceOperation::Automation(AutomationKind::Battle))
                .is_ok());
        },
    );
    assert_eq!(count.get(), 1);
    assert_eq!(
        handle.lock().unwrap().status(),
        Error {
            message: "connection refused".into()
        }
    );
}

#[test]
fn cleanup_owns_the_device_until_terminal_publication_and_cannot_change_the_result() {
    struct Session<'a> {
        handle: &'a Mutex<EnhancementRunnerHandle>,
        other: &'a DeviceOperationCoordinator,
    }
    impl Drop for Session<'_> {
        fn drop(&mut self) {
            let handle = self.handle.try_lock().unwrap();
            // The late stop arrives after the runner has decided its own result.
            handle.stop();
            assert_eq!(handle.status(), Running);
            assert!(self
                .other
                .reserve(OPERATION)
                .unwrap()
                .bind_device("device")
                .is_err());
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let profile = || DeviceOperationCoordinator::for_profile(dir.path(), uuid::Uuid::new_v4());
    let devices = profile();
    let other = profile();
    let handle = Arc::new(Mutex::new(EnhancementRunnerHandle::new_idle()));
    for (outcome, state, screen, text) in [
        (EnhancementOutcome::Stopped, Idle, "", "强化自动化已停止"),
        (
            EnhancementOutcome::Finished {
                message: "满级".into(),
            },
            Finished,
            "ServantEnhance",
            "满级",
        ),
        (
            EnhancementOutcome::Failed {
                screen: "FilterDialog",
                message: "点击失败".into(),
            },
            Error {
                message: "点击失败".into(),
            },
            "FilterDialog",
            "点击失败",
        ),
    ] {
        let publisher = ControlPublisher::default();
        let (run, target) = launch(&handle, &devices, &publisher);
        let old = run.control();
        let events = RefCell::new(Vec::new());
        let source = TestSource::new(Some(true));
        let during_cleanup = handle.clone();
        source.on_unsubscribe(move || {
            let current = during_cleanup.try_lock().unwrap();
            assert_eq!(current.status(), Running);
            assert!(current.control.is_some());
        });
        execute(
            &handle,
            run,
            target,
            |run, _, _| {
                run.lease().bind_device("device").unwrap();
                Some(Prepared::observed(
                    Session {
                        handle: &handle,
                        other: &other,
                    },
                    run,
                    &source,
                ))
            },
            |_session, _, _| outcome,
            |_| panic!("running task wrote a startup diagnostic"),
            |event| {
                if event.status != "running" {
                    assert_eq!(source.counts(), (1, 1));
                    assert!(publisher.snapshot().active.is_none());
                    assert!(devices.reserve(OPERATION).is_ok());
                    other
                        .reserve(OPERATION)
                        .unwrap()
                        .bind_device("device")
                        .unwrap();
                }
                events
                    .borrow_mut()
                    .push(serde_json::to_value(event).unwrap());
            },
        );
        assert!(old.is_cancelled());
        let current = handle.lock().unwrap();
        current.stop();
        assert_eq!(current.status(), state);
        assert!(current.control.is_none());
        assert_eq!(
            events.into_inner(),
            [
                json!({"state": "Running", "status": "running", "currentScreen": "",
                "message": "强化自动化已启动，目标: テスト / Caster / 4星 / 7-a", "level": "info"}),
                json!({"state": format!("{state:?}"), "status": state.status(), "currentScreen": screen,
                "message": text, "level": "info"}),
            ]
        );
    }
}
