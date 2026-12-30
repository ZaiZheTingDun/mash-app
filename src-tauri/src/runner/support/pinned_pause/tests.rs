use super::*;
use crate::commands::automation::availability::bind;
use crate::device::availability::TestSource;
use crate::pinned_support::{test_target, PinnedSupports};
use PinnedSupportDecision::{Retry, Stop};

fn running() -> BattleRunHandle {
    BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, Some(3))
}

#[test]
fn pinned_pause_supersedes_a_pending_manual_pause() {
    use crate::automation_control::DeviceState;
    use crate::automation_protocol::{ControlPublisher, ErrorCode, Phase};
    use crate::device_operation::AutomationKind;

    let run = running();
    let publisher = ControlPublisher::default();
    let _guard = publisher.register(AutomationKind::Battle, run.run_id, &run.control);
    let target = publisher.snapshot().active.unwrap();
    let sample = |paused| {
        let state = run.state.lock().unwrap();
        let lifecycle = state.control_lifecycle();
        publisher
            .sample(&target, run.run_id, lifecycle, &run.control, paused)
            .map(|snapshot| snapshot.active.unwrap())
    };
    run.set_paused(true).unwrap();
    let report = run
        .pause_for_support("p1", &test_target(), SearchIssue::Exhausted, 99)
        .unwrap();

    // Device recovery before Retry cannot approve the report or release the hold.
    let source = TestSource::new(Some(true));
    let _binding = bind(source.availability(), &run.control);
    source.report(Some(false));
    source.report(Some(true));
    assert_eq!(sample(None).unwrap().phase, Phase::AwaitingDecision);
    assert_eq!(sample(Some(false)), Err(ErrorCode::DecisionRequired));
    assert_eq!(sample(Some(true)), Err(ErrorCode::DecisionRequired));
    let message = run.set_paused(false).unwrap_err();
    assert!(message.contains("运行状态") && message.contains("固定助战"));
    assert!(!run.finish_support_pause_if_ready());
    assert!(run.state.lock().unwrap().awaiting_decision());

    run.resolve_pinned_support_pause(&report.run_id, report.check_id, Retry)
        .unwrap();
    assert!(run.finish_support_pause_if_ready());
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
    let held = sample(None).unwrap();
    assert_eq!(held.phase, Phase::Pausing);
    assert_eq!(held.device, DeviceState::AwaitingResume);
    assert!(!held.manual_pause);
    assert_eq!(sample(Some(false)).unwrap().phase, Phase::Running);
}

#[test]
fn retry_waits_for_explicit_resume_before_the_next_support_detection() {
    use std::sync::mpsc;

    const LIMIT: Duration = Duration::from_secs(5);
    for stop in [false, true] {
        let run = Arc::new(running());
        let source = TestSource::new(Some(true));
        let _binding = bind(source.availability(), &run.control);
        let report = run
            .pause_for_support("p1", &test_target(), SearchIssue::Exhausted, 99)
            .unwrap();
        source.report(Some(false));
        source.report(Some(true));
        assert!(!run.finish_support_pause_if_ready());
        run.resolve_pinned_support_pause(&report.run_id, report.check_id, Retry)
            .unwrap();
        assert!(run.finish_support_pause_if_ready());

        let (send, events) = mpsc::channel();
        let worker = run.clone();
        let thread = thread::spawn(move || {
            let mut client =
                SidecarClient::scripted([serde_json::json!({"screen": "TeamConfirm"})]);
            let probe = send.clone();
            client.before_next_reply(move || probe.send("detect".to_owned()).unwrap());
            match worker.detect_next_screen(
                &mut RunStatistics::new(None),
                |message| {
                    send.send(message.to_owned()).unwrap();
                },
                || client.detect(None),
            ) {
                Ok(screen) => assert_eq!(screen, Screen::TeamConfirm),
                Err(error) if error.is_cancelled() => assert!(worker.finish_cancelled()),
                Err(error) => panic!("unexpected detection failure: {error}"),
            }
            assert_eq!(client.scripted_requests().len(), usize::from(!stop));
            send.send("done".to_owned()).unwrap();
        });
        let next = || events.recv_timeout(LIMIT).unwrap();
        assert_eq!(next(), "已暂停，进度已保留");
        assert!(run.pinned_support_pause().is_none());
        assert!(run
            .resolve_pinned_support_pause(&report.run_id, report.check_id, Retry)
            .is_err());
        assert!(events.try_recv().is_err());
        if stop {
            run.request_stop();
        } else {
            run.set_paused(false).unwrap();
            assert_eq!(next(), "继续运行");
            assert_eq!(next(), "detect");
        }
        assert_eq!(next(), "done");
        thread.join().unwrap();
    }
}

#[test]
fn account_shutdown_wins_over_a_pending_retry_and_clears_the_report() {
    use crate::automation_control::run::AutomationRun;
    use crate::device_operation::{AutomationKind, DeviceOperation, DeviceOperationCoordinator};
    let devices = DeviceOperationCoordinator::default();
    let owner = AutomationRun::new(
        devices
            .reserve(DeviceOperation::Automation(AutomationKind::Battle))
            .unwrap(),
    );
    let run = BattleRunHandle::new(
        uuid::Uuid::new_v4(),
        RunnerState::Running,
        None,
        owner.control(),
    );
    let report = run
        .pause_for_support("p1", &test_target(), SearchIssue::Exhausted, 99)
        .unwrap();
    run.resolve_pinned_support_pause(&report.run_id, report.check_id, Retry)
        .unwrap();
    assert!(devices.begin_close());
    assert!(run.finish_support_pause_if_ready());
    assert!(run.pinned_support_pause().is_none());
    assert!(run.state.lock().unwrap().awaiting_decision());
    assert!(run.finish_cancelled());
    assert!(run
        .resolve_pinned_support_pause(&report.run_id, report.check_id, Retry)
        .is_err());
    assert!(run
        .pause_for_support("p1", &test_target(), SearchIssue::Exhausted, 99)
        .is_none());
}

#[test]
fn report_is_current_per_run_and_cannot_be_skipped_or_resolved_twice() {
    let run = running();
    let another = running();
    let target = test_target();
    let first = run
        .pause_for_support("p1", &target, SearchIssue::Exhausted, 99)
        .unwrap();
    another
        .pause_for_support("p1", &target, SearchIssue::Cooldown, 1)
        .unwrap();
    let id = first.run_id.as_str();
    let report = serde_json::to_value(run.pinned_support_pause()).unwrap();
    assert_eq!(report["runId"], id);
    assert_eq!(report["checkId"], first.check_id);
    assert_eq!(report["projectId"], "p1");
    assert_eq!(report["masterName"], target.master_name);
    assert_eq!(report["servantName"], target.servant_name);
    assert!(report.get("avatarPng").is_none());
    assert!(!report.to_string().contains(&target.preview_png));
    assert_eq!(report["refreshCount"], 99);
    assert!(report["reason"].as_str().unwrap().contains("99"));
    assert!(!report.to_string().contains("secret-pixels"));
    assert!(serde_json::from_str::<PinnedSupportDecision>(r#""skip""#).is_err());
    assert!(run
        .team_verification
        .lock()
        .unwrap()
        .resolve(id, first.check_id, TeamVerificationDecision::Skip)
        .is_err());
    assert!(another
        .resolve_pinned_support_pause(id, first.check_id, Stop)
        .is_err());
    assert!(!another.control.is_cancelled());
    assert!(!run.finish_support_pause_if_ready());
    assert!(run.state.lock().unwrap().awaiting_decision());
    run.resolve_pinned_support_pause(id, first.check_id, Retry)
        .unwrap();
    assert!(run
        .resolve_pinned_support_pause(id, first.check_id, Stop)
        .is_err());
    assert!(run.finish_support_pause_if_ready());
    assert!(run.pinned_support_pause().is_none());
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
    let next = run
        .pause_for_support("p1", &target, SearchIssue::Unreadable, 0)
        .unwrap();
    assert_ne!(next.check_id, first.check_id);
    assert_ne!(next.reason, first.reason);
    assert!(!next.reason.contains("99"));
    assert!(run
        .resolve_pinned_support_pause(id, first.check_id, Retry)
        .is_err());
    run.resolve_pinned_support_pause(id, next.check_id, Stop)
        .unwrap();
    assert!(run
        .resolve_pinned_support_pause(id, next.check_id, Retry)
        .is_err());
    assert!(run.control.is_cancelled());
    assert!(run.finish_support_pause_if_ready());
    assert!(run.pinned_support_pause().is_none());
    assert_eq!(
        run.transition_lifecycle(RunnerLifecycleEvent::StopRequested)
            .next,
        RunnerState::Idle
    );
    assert!(!another.finish_support_pause_if_ready());
    another.request_stop();
    assert!(another.finish_support_pause_if_ready());
    assert!(another.pinned_support_pause().is_none());
}

#[test]
fn retry_after_manual_selection_preserves_the_settled_round_and_recovery() {
    let run = running();
    let config: RunConfig =
        serde_json::from_value(crate::runner::tests::minimal_run_config_json()).unwrap();
    let mut settlement = Settlement::default();
    assert_eq!(
        settlement.observe(Screen::BattleResultContinue, &config, &run),
        Some(1)
    );
    assert_eq!(settlement.observe(Screen::Battle, &config, &run), None);
    assert_eq!(
        settlement.observe(Screen::BattleResultLoot, &config, &run),
        None
    );
    assert_eq!(
        settlement.observe(Screen::SupportSelect, &config, &run),
        Some(2)
    );
    assert!(run
        .next_battle_after_settlement(Screen::SupportSelect, true, |_| panic!(
            "already on support page"
        ))
        .is_some());
    run.record_recovery(ApRecoveryItem::Gold);
    let progress = run.progress_snapshot();
    let pause = run
        .pause_for_support(
            &config.project_id,
            &test_target(),
            SearchIssue::Exhausted,
            99,
        )
        .unwrap();
    for _ in 0..100 {
        assert!(!run.finish_support_pause_if_ready());
        assert_eq!(run.progress_snapshot(), progress);
    }
    run.resolve_pinned_support_pause(&pause.run_id, pause.check_id, Retry)
        .unwrap();
    assert!(run.finish_support_pause_if_ready());
    for screen in [
        Screen::TeamConfirm,
        Screen::SupportSelect,
        Screen::TeamConfirm,
    ] {
        assert_eq!(settlement.observe(screen, &config, &run), None);
    }
    assert_eq!(run.progress_snapshot(), progress);
    assert_eq!(progress.completed_runs, 2);
    assert_eq!(progress.ap_recovery_usage.gold, 1);
}

#[test]
fn stopping_finishing_or_failing_a_run_never_releases_the_next_runs_pin() {
    let pins = PinnedSupports::default();
    let profile = uuid::Uuid::new_v4();
    let target = test_target();
    pins.replace(profile, "p1".into(), target.clone());
    let config: RunConfig =
        serde_json::from_value(crate::runner::tests::minimal_run_config_json()).unwrap();
    for end in [
        "stop-paused",
        "stop",
        "after-round",
        "finished",
        "early",
        "failed",
    ] {
        let run = running();
        let pinned = pins.get(profile, &config.project_id, Server::Cn).unwrap();
        match end {
            "stop-paused" => {
                let report = run
                    .pause_for_support("p1", &pinned, SearchIssue::Exhausted, 99)
                    .unwrap();
                run.resolve_pinned_support_pause(&report.run_id, report.check_id, Stop)
                    .unwrap();
                assert!(run.finish_support_pause_if_ready());
                run.transition_lifecycle(RunnerLifecycleEvent::StopRequested);
            }
            "stop" => {
                run.request_stop();
                run.transition_lifecycle(RunnerLifecycleEvent::StopRequested);
            }
            "after-round" | "finished" => {
                let mut settlement = Settlement::default();
                if end == "after-round" {
                    run.stop_after_current.store(true, Ordering::Relaxed);
                } else {
                    run.count_settled_round();
                    run.count_settled_round();
                }
                settlement.observe(Screen::BattleResultLoot, &config, &run);
                assert!(settlement
                    .observe(Screen::SupportSelect, &config, &run)
                    .is_some());
                assert!(run
                    .next_battle_after_settlement(Screen::SupportSelect, true, |_| panic!(
                        "no tap permitted"
                    ))
                    .is_none());
                assert_eq!(*run.state.lock().unwrap(), RunnerState::Finished);
            }
            "early" => run.finish_with_reason(BattleStopReason::BondLevel),
            _ => {
                run.transition_lifecycle(RunnerLifecycleEvent::Failed {
                    message: "中断".into(),
                });
            }
        }
        drop(run);
        drop(pinned);
        assert!(Arc::ptr_eq(
            &target,
            &pins.get(profile, "p1", Server::Cn).unwrap()
        ));
    }
}
