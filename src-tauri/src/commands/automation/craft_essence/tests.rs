use super::startup::Prepared;
use super::*;
use crate::device::availability::TestSource;
use serde_json::json;

fn device() -> Result<DeviceTarget, String> {
    Ok(DeviceTarget::Adb { serial: None })
}

fn launch(
    handle: &Mutex<Handle>,
    devices: &DeviceOperationCoordinator,
    publisher: &ControlPublisher,
    mode: Option<Mode>,
) -> AutomationRun {
    let mut started = None;
    start(
        handle,
        devices,
        publisher,
        mode,
        || Server::Cn,
        device,
        |run, _, _| {
            started = Some(run);
            Ok(())
        },
        |_| panic!("unexpected failure"),
    )
    .unwrap();
    assert_eq!(
        publisher.snapshot().active.unwrap().kind,
        AutomationKind::CraftEssenceEnhancement
    );
    started.unwrap()
}

#[test]
fn rejected_requests_keep_the_prior_strategy_and_snapshot() {
    let handle = Mutex::new(Handle::new_idle());
    let publisher = ControlPublisher::default();
    let devices = DeviceOperationCoordinator::default();
    for server in [Server::Jp, Server::Tw, Server::Cn] {
        let error = start(
            &handle,
            &devices,
            &publisher,
            Some(Mode::Fast),
            || server,
            || {
                assert_eq!(server, Server::Cn);
                Err("missing device".into())
            },
            |_, _, _| panic!("worker started"),
            |_| panic!("published on rejection"),
        )
        .unwrap_err();
        assert_eq!(
            error,
            if server == Server::Cn {
                "missing device"
            } else {
                "当前仅支持国服概念礼装强化自动化"
            }
        );
        let current = handle.lock().unwrap();
        assert_eq!(publisher.snapshot().revision, 0);
        assert_eq!(
            serde_json::to_value(current.snapshot()).unwrap(),
            json!({"status":"idle","mode":"qpEfficient"})
        );
        assert!(current.control.is_none());
        assert!(devices.is_drained());
    }
    let run = launch(&handle, &devices, &publisher, Some(Mode::Fast));
    let initial = publisher.snapshot();
    assert!(start(
        &handle,
        &devices,
        &publisher,
        None,
        || panic!("busy"),
        device,
        |_, _, _| unreachable!(),
        |_| unreachable!()
    )
    .is_err());
    assert_eq!(publisher.snapshot(), initial);
    let current = handle.lock().unwrap();
    assert_eq!(
        serde_json::to_value(current.snapshot()).unwrap(),
        json!({"status":"starting","mode":"fast"})
    );
    current.stop();
    assert!(run.control().is_cancelled());
}

#[test]
fn spawn_failure_releases_the_run_and_publishes_one_error_with_the_selected_mode() {
    let devices = DeviceOperationCoordinator::default();
    let publisher = ControlPublisher::default();
    let handle = Mutex::new(Handle::new_idle());
    let mut failed = None;
    let message = start(
        &handle,
        &devices,
        &publisher,
        Some(Mode::Fast),
        || Server::Cn,
        device,
        |_, _, _| Err(std::io::Error::other("no thread")),
        |event| {
            assert!(publisher.snapshot().active.is_none());
            assert!(devices.reserve(OPERATION).is_ok());
            failed = Some(event);
        },
    )
    .unwrap_err();
    let event = failed.unwrap();
    assert_eq!(event.status, "error");
    assert_eq!(event.mode, Mode::Fast);
    assert_eq!(event.message, format!("启动失败: {message}"));
    let current = handle.lock().unwrap();
    assert!(current.control.is_none());
    assert_eq!(*current.state.lock().unwrap(), State::Error { message });
}

#[test]
fn stop_and_close_prevent_stream_retry_and_entry_into_the_runner() {
    use std::cell::RefCell;
    for close in [false, true] {
        for ready in [false, true] {
            let devices = DeviceOperationCoordinator::default();
            let handle = Mutex::new(Handle::new_idle());
            let run = launch(&handle, &devices, &ControlPublisher::default(), None);
            let diagnostics = RefCell::new(vec![]);
            let events = RefCell::new(vec![]);
            let source = TestSource::new(Some(true));
            execute(
                &handle,
                run,
                |run, cancelled, feedback| {
                    assert_eq!(feedback.scope, "ce-enhancement");
                    (feedback.progress)("connecting");
                    assert!(!cancelled());
                    let prepared = Prepared::observed((), run, &source);
                    if close {
                        assert!(devices.begin_close());
                    } else {
                        handle.try_lock().unwrap().stop();
                    }
                    assert!(cancelled());
                    assert!(run.lease().cancellation().is_cancelled());
                    if ready {
                        Some(prepared)
                    } else {
                        (feedback.cancelled)();
                        None
                    }
                },
                |_, _, _| panic!("cancelled task entered runner"),
                |message| {
                    assert!(!devices.is_drained());
                    diagnostics.borrow_mut().push(message.to_string());
                },
                |event| {
                    assert_eq!(event.mode, Mode::QpEfficient);
                    assert_eq!(event.status == "idle", devices.is_drained());
                    events.borrow_mut().push(event.status);
                },
            );
            assert_eq!(source.counts(), (1, 1));
            assert_eq!(
                diagnostics.into_inner(),
                ["connecting", "概念礼装强化自动化已停止"]
            );
            assert_eq!(events.into_inner(), ["starting", "idle"]);
            let current = handle.lock().unwrap();
            assert!(current.control.is_none());
            assert_eq!(*current.state.lock().unwrap(), State::Idle);
        }
    }
}

#[test]
fn pause_before_first_probe_preserves_strategy_and_stop_is_local_to_this_run() {
    check_initial_pause(None);
}

#[test]
fn unavailable_device_pauses_before_the_first_probe_and_allows_stop() {
    check_initial_pause(Some(TestSource::new(Some(false))));
}

fn check_initial_pause(source: Option<TestSource>) {
    use crate::automation_control::WaitEvent;
    let devices = DeviceOperationCoordinator::default();
    let handle = Mutex::new(Handle::new_idle());
    handle.lock().unwrap().stop();
    let publisher = ControlPublisher::default();
    let run = launch(&handle, &devices, &publisher, Some(Mode::Fast));
    let first_id = publisher.snapshot().active.unwrap().run_id;
    let old = run.control();
    let other = launch(
        &Mutex::new(Handle::new_idle()),
        &DeviceOperationCoordinator::default(),
        &ControlPublisher::default(),
        None,
    );
    let events = std::cell::RefCell::new(Vec::new());
    execute(
        &handle,
        run,
        |run, _, _| {
            if let Some(source) = &source {
                return Some(Prepared::observed((), run, source));
            }
            old.request_pause().unwrap();
            Some(Prepared::new((), None))
        },
        |_, control, mode| {
            assert_eq!(mode, Mode::Fast);
            control.wait_observed(std::time::Duration::ZERO, |event| {
                assert_eq!(event, WaitEvent::Paused);
                if let Some(source) = &source {
                    assert_eq!(source.counts(), (1, 0));
                    assert_eq!(
                        control.snapshot().device,
                        crate::automation_control::DeviceState::Unavailable
                    );
                    assert!(!control.snapshot().manual_pause);
                }
                let current = handle.try_lock().unwrap();
                assert_eq!(
                    serde_json::to_value(current.snapshot()).unwrap(),
                    json!({"status":"running","mode":"fast"})
                );
                assert!(devices.reserve(OPERATION).is_err());
                current.stop();
                current.stop();
                assert!(control.is_cancelled());
                None
            })?;
            panic!("resumed after stop")
        },
        |_| unreachable!(),
        |event| {
            events
                .borrow_mut()
                .push(serde_json::to_value(event).unwrap())
        },
    );
    if let Some(source) = &source {
        assert_eq!(source.counts(), (1, 1));
    }
    let events = events.into_inner();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["status"], "running");
    assert_eq!(
        events[1],
        json!({
            "state":"Idle", "status":"idle", "mode":"fast", "currentScreen":"",
            "message":"概念礼装强化自动化已停止", "level":"info"
        })
    );
    {
        let current = handle.lock().unwrap();
        assert_eq!(*current.state.lock().unwrap(), State::Idle);
        assert!(current.control.is_none());
    }
    assert!(devices.is_drained());
    assert!(old.is_cancelled());
    assert!(publisher.snapshot().active.is_none());
    let next = launch(&handle, &devices, &publisher, None);
    assert_ne!(publisher.snapshot().active.unwrap().run_id, first_id);
    old.request_stop();
    assert!(!next.control().is_cancelled());
    assert!(!other.control().is_cancelled());
}

#[test]
fn both_strategies_keep_their_mode_when_resuming_the_registered_run() {
    use crate::automation_control::WaitEvent;
    use crate::automation_protocol::{Lifecycle, Phase};

    let devices = DeviceOperationCoordinator::default();
    let publisher = ControlPublisher::default();
    let handle = Mutex::new(Handle::new_idle());
    for mode in [Mode::QpEfficient, Mode::Fast] {
        let run = launch(&handle, &devices, &publisher, Some(mode));
        let target = publisher.snapshot().active.unwrap();
        let statuses = std::cell::RefCell::new(Vec::new());
        execute(
            &handle,
            run,
            |_, _, _| Some(Prepared::new((), None)),
            |_, control, selected| {
                assert_eq!(selected, mode);
                let sample = |paused| {
                    let current = handle.lock().unwrap();
                    assert_eq!(current.status(), State::Running);
                    assert_eq!(current.mode, mode);
                    let binding = current.control.as_ref().unwrap();
                    publisher
                        .sample(&target, binding.id(), Lifecycle::Running, binding, paused)
                        .unwrap()
                        .active
                        .unwrap()
                        .phase
                };
                assert_eq!(sample(Some(true)), Phase::Pausing);
                let paused = control.wait_observed(std::time::Duration::ZERO, |event| {
                    if event == WaitEvent::Paused {
                        assert_eq!(sample(None), Phase::Paused);
                        assert_eq!(sample(Some(false)), Phase::Running);
                    }
                    None
                })?;
                assert!(paused);
                handle.lock().unwrap().stop();
                control.checkpoint()?;
                panic!("continued after stop")
            },
            |_| unreachable!(),
            |event| statuses.borrow_mut().push((event.status, event.mode)),
        );
        assert_eq!(statuses.into_inner(), [("running", mode), ("idle", mode)]);
        assert!(publisher.snapshot().active.is_none());
    }
}

#[test]
fn completed_and_failed_runs_release_the_device_before_the_single_terminal_event() {
    use std::cell::RefCell;
    let dir = tempfile::tempdir().unwrap();
    let profile = || DeviceOperationCoordinator::for_profile(dir.path(), uuid::Uuid::new_v4());
    let devices = profile();
    let other = profile();
    let handle = Arc::new(Mutex::new(Handle::new_idle()));
    for (result, status, screen, message) in [
        (
            Ok(CraftEssenceCompletion {
                screen: "Main",
                message: "耗尽".into(),
                enhancements: 1,
            }),
            "finished",
            "Main",
            "耗尽",
        ),
        (
            Err(AutomationError::at("Filter", "点击失败")),
            "error",
            "Filter",
            "点击失败",
        ),
    ] {
        let run = launch(
            &handle,
            &devices,
            &ControlPublisher::default(),
            Some(Mode::Fast),
        );
        let old = run.control();
        let cache = debug::DebugSidecar::new();
        let events = RefCell::new(vec![]);
        let source = TestSource::new(Some(true));
        let during_cleanup = handle.clone();
        source.on_unsubscribe(move || {
            let current = during_cleanup.try_lock().unwrap();
            assert_eq!(current.status(), State::Running);
            assert!(current.control.is_some());
        });
        execute(
            &handle,
            run,
            |run, _, _| {
                run.lease().bind_device("device").unwrap();
                Some(Prepared::observed(
                    screen::SidecarClient::scripted([
                        json!({"ok":true,"running":false}),
                        json!({"ok":true}),
                    ]),
                    run,
                    &source,
                ))
            },
            |client, _, _| {
                let result = startup::with_sidecar(client, &cache, |_| result);
                // Late cancellation during cleanup cannot replace the runner's result.
                handle.try_lock().unwrap().stop();
                assert!(other
                    .reserve(OPERATION)
                    .unwrap()
                    .bind_device("device")
                    .is_err());
                result
            },
            |_| unreachable!(),
            |event| {
                if event.status != "running" {
                    assert_eq!(source.counts(), (1, 1));
                    assert!(devices.reserve(OPERATION).is_ok());
                    other
                        .reserve(OPERATION)
                        .unwrap()
                        .bind_device("device")
                        .unwrap();
                    assert_eq!(
                        cache
                            .0
                            .lock()
                            .unwrap()
                            .as_ref()
                            .unwrap()
                            .scripted_requests(),
                        &[json!({"cmd":"stop_stream"}), json!({"cmd":"release_ocr"})]
                    );
                }
                events.borrow_mut().push(event);
            },
        );
        assert!(old.is_cancelled());
        let events = events.into_inner();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].status, "running");
        assert_eq!(
            (
                events[1].status,
                events[1].current_screen.as_str(),
                events[1].message.as_str()
            ),
            (status, screen, message)
        );
        assert_eq!(events[1].mode, Mode::Fast);
        let current = handle.lock().unwrap();
        assert_eq!(current.state.lock().unwrap().status(), status);
        assert!(current.control.is_none());
    }
}
