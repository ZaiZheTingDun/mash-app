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
) -> AutomationRun {
    let mut started = None;
    start(
        handle,
        devices,
        publisher,
        None,
        || Server::Cn,
        device,
        |run, _, _, _| {
            started = Some(run);
            Ok(())
        },
        |_| panic!("unexpected failure"),
    )
    .unwrap();
    assert_eq!(
        publisher.snapshot().active.unwrap().kind,
        AutomationKind::FriendPointSummon
    );
    started.unwrap()
}

#[test]
fn rejected_requests_keep_the_reference_and_status() {
    let handle = Mutex::new(Handle::new_idle());
    let publisher = ControlPublisher::default();
    let devices = DeviceOperationCoordinator::default();
    let previous = handle.lock().unwrap().home_reference.clone();
    for (server, options, expected) in [
        (
            Server::Cn,
            json!({"batchLimit":0}),
            "请填写正整数批次，或选择持续召唤",
        ),
        (
            Server::Cn,
            json!({"cleanupOnly":true}),
            "单独清理时请至少选择一项清理操作",
        ),
        (Server::Jp, json!({}), "当前仅支持国服友情点抽取自动化"),
        (Server::Tw, json!({}), "当前仅支持国服友情点抽取自动化"),
        (Server::Cn, json!({}), "missing device"),
    ] {
        let result = start(
            &handle,
            &devices,
            &publisher,
            Some(serde_json::from_value(options).unwrap()),
            || server,
            || {
                assert_eq!(server, Server::Cn);
                Err("missing device".into())
            },
            |_, _, _, _| panic!("worker started"),
            |_| panic!("published on rejection"),
        );
        assert_eq!(result, Err(expected.into()));
        assert_eq!(publisher.snapshot().revision, 0);
        let current = handle.lock().unwrap();
        assert_eq!(
            serde_json::to_value(current.status()).unwrap(),
            json!({"status":"idle"})
        );
        assert!(Arc::ptr_eq(&previous, &current.home_reference));
        assert!(current.control.is_none());
        assert!(devices.is_drained());
    }
    let run = launch(&handle, &devices, &publisher);
    let initial = publisher.snapshot();
    let active = handle.lock().unwrap().home_reference.clone();
    assert!(!Arc::ptr_eq(&previous, &active));
    assert!(start(
        &handle,
        &devices,
        &publisher,
        None,
        || panic!("busy"),
        device,
        |_, _, _, _| unreachable!(),
        |_| unreachable!()
    )
    .is_err());
    assert_eq!(publisher.snapshot(), initial);
    let current = handle.lock().unwrap();
    assert!(Arc::ptr_eq(&active, &current.home_reference));
    assert_eq!(current.status(), State::Starting);
    current.stop();
    assert!(run.control().is_cancelled());
}

#[test]
fn accepted_cleanup_replaces_reference_even_when_spawn_fails() {
    let devices = DeviceOperationCoordinator::default();
    let publisher = ControlPublisher::default();
    let handle = Mutex::new(Handle::new_idle());
    let previous = handle.lock().unwrap().home_reference.clone();
    let mut failed = None;
    let options = serde_json::from_value(json!({"cleanupOnly":true,"craftMode":"fast"})).unwrap();
    let message = start(
        &handle,
        &devices,
        &publisher,
        Some(options),
        || Server::Cn,
        device,
        |_, _, _, _| {
            assert_eq!(
                publisher.snapshot().active.unwrap().kind,
                AutomationKind::FriendPointSummon
            );
            Err(std::io::Error::other("no thread"))
        },
        |event| {
            assert!(publisher.snapshot().active.is_none());
            assert!(devices.reserve(OPERATION).is_ok());
            failed = Some(event);
        },
    )
    .unwrap_err();
    let event = failed.unwrap();
    assert_eq!(
        (event.status, event.completed_batches, event.summoned_count),
        ("error", 0, 0)
    );
    assert_eq!(event.message, format!("启动失败: {message}"));
    let current = handle.lock().unwrap();
    assert!(!Arc::ptr_eq(&previous, &current.home_reference));
    assert!(current.control.is_none());
    assert_eq!(current.status(), State::Error { message });
}

#[test]
fn preparation_cancelled_by_either_source_never_starts_cleanup_or_summoning() {
    use std::cell::RefCell;
    for close in [false, true] {
        for ready in [false, true] {
            let devices = DeviceOperationCoordinator::default();
            let handle = Mutex::new(Handle::new_idle());
            let run = launch(&handle, &devices, &ControlPublisher::default());
            let accepted = handle.lock().unwrap().home_reference.clone();
            let events = RefCell::new(vec![]);
            let source = TestSource::new(Some(true));
            execute(
                &handle,
                run,
                |run, cancelled, feedback| {
                    assert_eq!(feedback.scope, "friend-point-summon");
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
                |_| assert!(!devices.is_drained()),
                |event| {
                    assert_eq!(event.status == "idle", devices.is_drained());
                    events.borrow_mut().push((
                        event.status,
                        event.completed_batches,
                        event.summoned_count,
                    ));
                },
            );
            assert_eq!(source.counts(), (1, 1));
            assert_eq!(events.into_inner(), [("starting", 0, 0), ("idle", 0, 0)]);
            let current = handle.lock().unwrap();
            assert!(current.control.is_none());
            assert!(Arc::ptr_eq(&accepted, &current.home_reference));
            assert_eq!(current.status(), State::Idle);
        }
    }
}

#[test]
fn startup_error_is_recorded_before_another_task_can_replace_diagnostics() {
    use std::cell::RefCell;
    let devices = DeviceOperationCoordinator::default();
    let handle = Mutex::new(Handle::new_idle());
    let run = launch(&handle, &devices, &ControlPublisher::default());
    let diagnostics = RefCell::new(vec![]);
    let count = std::cell::Cell::new(0);
    execute(
        &handle,
        run,
        |_, _, feedback| {
            (feedback.failed)("设备冲突".into());
            handle.lock().unwrap().stop();
            None::<Prepared<()>>
        },
        |_, _, _| unreachable!(),
        |message| {
            assert!(devices
                .reserve(DeviceOperation::Automation(AutomationKind::Battle))
                .is_err());
            diagnostics.borrow_mut().push(message.to_string());
        },
        |event| {
            assert_eq!(*diagnostics.borrow(), ["启动失败: 设备冲突"]);
            assert_eq!(event.message, "启动失败: 设备冲突");
            assert_eq!(event.status, "error");
            assert!(devices.reserve(OPERATION).is_ok());
            count.set(count.get() + 1);
        },
    );
    assert_eq!(count.get(), 1);
    assert_eq!(
        handle.lock().unwrap().status(),
        State::Error {
            message: "设备冲突".into()
        }
    );
}

#[test]
fn paused_run_can_stop_without_affecting_another_profile_or_the_next_generation() {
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
    let run = launch(&handle, &devices, &publisher);
    let first_id = publisher.snapshot().active.unwrap().run_id;
    let old = run.control();
    let other = launch(
        &Mutex::new(Handle::new_idle()),
        &DeviceOperationCoordinator::default(),
        &ControlPublisher::default(),
    );
    // The device hold precedes the first probe. The manual case pauses during cleanup.
    let batches = if source.is_some() { 0 } else { 2 };
    let events = std::cell::RefCell::new(Vec::new());
    execute(
        &handle,
        run,
        |run, _, _| {
            Some(match &source {
                Some(source) => Prepared::observed((), run, source),
                None => Prepared::new((), None),
            })
        },
        |_, control, home| {
            if source.is_none() {
                old.request_pause().unwrap();
            }
            let err = control
                .wait_observed(std::time::Duration::ZERO, |event| {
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
                    assert_eq!(current.control.as_ref().unwrap().id().to_string(), first_id);
                    assert_eq!(
                        serde_json::to_value(current.status()).unwrap(),
                        json!({"status":"running"})
                    );
                    assert!(Arc::ptr_eq(&home, &current.home_reference));
                    assert!(devices.reserve(OPERATION).is_err());
                    current.stop();
                    current.stop();
                    assert!(control.is_cancelled());
                    None
                })
                .unwrap_err();
            Outcome {
                batches,
                result: Err(AutomationError::from(err).context("联动")),
            }
        },
        |_| unreachable!(),
        |event| {
            events
                .borrow_mut()
                .push((event.status, event.completed_batches, event.summoned_count))
        },
    );
    if let Some(source) = &source {
        assert_eq!(source.counts(), (1, 1));
    }
    assert_eq!(events.into_inner(), [("idle", batches, batches * 100)]);
    {
        let current = handle.lock().unwrap();
        assert_eq!(current.status(), State::Idle);
        assert!(current.control.is_none());
    }
    assert!(devices.is_drained());
    assert!(old.is_cancelled());
    assert!(publisher.snapshot().active.is_none());
    let next = launch(&handle, &devices, &publisher);
    assert_ne!(publisher.snapshot().active.unwrap().run_id, first_id);
    old.request_stop();
    assert!(!next.control().is_cancelled());
    assert!(!other.control().is_cancelled());
}

#[test]
fn terminal_snapshot_keeps_the_outcome_and_committed_count_after_cleanup() {
    use std::cell::RefCell;
    struct Session<'a>(&'a Mutex<Handle>, &'a DeviceOperationCoordinator);
    impl Drop for Session<'_> {
        fn drop(&mut self) {
            let current = self.0.try_lock().unwrap();
            assert_eq!(current.status(), State::Running);
            assert!(self.1.reserve(OPERATION).is_err());
            current.stop();
        }
    }
    let devices = DeviceOperationCoordinator::default();
    let handle = Arc::new(Mutex::new(Handle::new_idle()));
    for (result, status, batches, total, screen, message) in [
        (
            Ok(("Inventory", "清理结束".into())),
            "finished",
            0,
            0,
            "Inventory",
            "清理结束",
        ),
        (
            Ok(("FriendPointSummonResult", "已达到上限".into())),
            "finished",
            u32::MAX,
            u32::MAX,
            "FriendPointSummonResult",
            "已达到上限",
        ),
        (
            Err(AutomationError::at("Crafting", "强化失败")),
            "error",
            3,
            300,
            "Crafting",
            "强化失败",
        ),
    ] {
        let publisher = ControlPublisher::default();
        let run = launch(&handle, &devices, &publisher);
        let reference = handle.lock().unwrap().home_reference.clone();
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
            |run, _, _| Some(Prepared::observed(Session(&handle, &devices), run, &source)),
            |_session, _, home| {
                assert!(Arc::ptr_eq(&reference, &home));
                Outcome { batches, result }
            },
            |_| unreachable!(),
            |event| {
                assert_eq!(source.counts(), (1, 1));
                assert!(devices.reserve(OPERATION).is_ok());
                assert!(publisher.snapshot().active.is_none());
                assert!(handle.try_lock().is_err());
                events
                    .borrow_mut()
                    .push(serde_json::to_value(event).unwrap());
            },
        );
        let current = handle.lock().unwrap();
        assert_eq!(current.status().status(), status);
        assert!(current.control.is_none());
        assert!(Arc::ptr_eq(&reference, &current.home_reference));
        assert_eq!(
            events.into_inner(),
            [
                json!({"state":format!("{:?}",current.status()),"status":status,
            "message":message,"level":"info","currentScreen":screen,
            "completedBatches":batches,"summonedCount":total})
            ]
        );
    }
}
