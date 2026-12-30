use super::*;

fn project() -> Project {
    serde_json::from_value(serde_json::json!({"id": "project", "name": "测试"})).unwrap()
}

fn issue() -> TeamCheckIssue {
    TeamCheckIssue {
        slot_index: Some(2),
        kind: TeamCheckKind::Servant,
        grand_ce_slot: None,
        expected_name: "测试从者".into(),
        reason: "未匹配到预期对象".into(),
    }
}

#[test]
fn mystic_code_stops_at_the_first_matching_icon() {
    let templates = [
        PathBuf::from("item-female.png"),
        PathBuf::from("item-male.png"),
    ];
    for (index, matching_template) in templates.iter().enumerate() {
        let mut checked = Vec::new();
        let failure = mystic_code_check_failure(&templates, |path| {
            checked.push(path.to_path_buf());
            Ok(path == matching_template)
        });
        assert_eq!(failure, None);
        assert_eq!(checked, templates[..=index]);
    }

    assert_eq!(
        mystic_code_check_failure(&templates, |_| Ok(false)).as_deref(),
        Some("未匹配到预期御主礼装")
    );
}

#[test]
fn mystic_code_accepts_an_available_match_even_if_the_other_icon_fails() {
    let templates = [
        PathBuf::from("item-female.png"),
        PathBuf::from("item-male.png"),
    ];
    let failed_template = &templates[0];
    assert_eq!(
        mystic_code_check_failure(&templates, |path| {
            if path == failed_template {
                Err("无法读取模板".into())
            } else {
                Ok(true)
            }
        }),
        None
    );
    assert_eq!(
        mystic_code_check_failure(&templates[1..], |_| Ok(true)),
        None
    );
    assert_eq!(
        mystic_code_check_failure(&[], |_| panic!("没有可匹配的图标")).as_deref(),
        Some("缺少御主礼装图片，请更新资源")
    );
}

#[test]
fn empty_and_support_slots_are_skipped_and_unconfigured_ordinary_ce_is_ignored() {
    let mut project = project();
    project.slots[0].craft_essence_id = Some(1);
    project.slots[0].empty_grand_mode = crate::EmptyGrandMode::Grand;
    project.slots[1].empty_grand_mode = crate::EmptyGrandMode::Auto;
    project.slots[2].servant_id = Some(1);
    project.slots[2].craft_essence_id = Some(1);
    for server in [Server::Cn, Server::Jp] {
        assert!(build_team_check_targets(&project, None, None, server)
            .unwrap()
            .formation
            .is_empty());
    }
    project.slots[4].servant_id = Some(1);
    for server in [Server::Cn, Server::Jp] {
        let plan = build_team_check_targets(&project, None, None, server).unwrap();
        assert!(plan.owned_grand.is_empty());
        let [target] = plan.formation.as_slice() else {
            panic!("expected only the configured servant target");
        };
        assert_eq!(target.slot_index, 4);
        assert_eq!(target.kind, TeamCheckKind::Servant);
        assert!(target.template_paths.is_empty());
    }
}

#[test]
fn only_grand_members_ce_is_excluded() {
    let mut project = project();
    project.advanced_mode = true;
    for index in [0, 4] {
        project.slots[index].servant_id = Some(1);
        project.slots[index].craft_essence_id = Some(1);
    }
    project.grand_servants = serde_json::from_value(serde_json::json!([{
        "memberId": project.slots[4].id, "slotIndex": 0, "servantId": 1, "isSupport": false
    }]))
    .unwrap();
    // Stable member identity wins over stale position, never servant id alone.
    let targets = build_team_check_targets(&project, None, None, Server::Jp)
        .unwrap()
        .formation;
    assert_eq!(
        targets
            .iter()
            .map(|t| (t.slot_index, t.kind.clone()))
            .collect::<Vec<_>>(),
        vec![
            (0, TeamCheckKind::Servant),
            (0, TeamCheckKind::CraftEssence),
            (4, TeamCheckKind::Servant)
        ]
    );
    project.grand_servants[0].member_id = None;
    project.grand_servants[0].slot_index = 4;
    assert_eq!(
        build_team_check_targets(&project, None, None, Server::Jp)
            .unwrap()
            .formation
            .len(),
        3
    );
    project.advanced_mode = false;
    assert_eq!(
        build_team_check_targets(&project, None, None, Server::Jp)
            .unwrap()
            .formation
            .len(),
        4
    );
}

#[test]
fn owned_grand_mode_verifies_only_servant_identity_with_three_configured_ces() {
    let mut project = project();
    project.slots[0].servant_id = Some(1);
    project.slots[0].craft_essence_id = Some(1);
    project.slots[0].owned_grand_mode = true;
    project.slots[0].owned_grand_bond_craft_essence_id = Some(2);
    project.slots[0].owned_grand_craft_essence_id = Some(3);

    let plan = build_team_check_targets(&project, None, None, Server::Jp).unwrap();
    assert!(plan.owned_grand.is_empty());
    assert_eq!(plan.formation.len(), 1);
    assert_eq!(plan.formation[0].slot_index, 0);
    assert_eq!(plan.formation[0].kind, TeamCheckKind::Servant);

    project.slots[0].owned_grand_mode = false;
    let targets = build_team_check_targets(&project, None, None, Server::Jp)
        .unwrap()
        .formation;
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[1].kind, TeamCheckKind::CraftEssence);
}

#[test]
fn cn_owned_grand_preserves_the_positions_of_configured_ces() {
    let mut project = project();
    let slot = &mut project.slots[3];
    slot.servant_id = Some(1);
    slot.owned_grand_mode = true;
    slot.craft_essence_id = Some(1);
    slot.owned_grand_craft_essence_id = Some(3);
    let dir = tempfile::tempdir().unwrap();
    let ce_dir = dir.path().join("1");
    std::fs::create_dir(&ce_dir).unwrap();
    let card = ce_dir.join("card_ce.png");
    std::fs::write(&card, []).unwrap();

    let plan = build_team_check_targets(&project, None, Some(dir.path()), Server::Cn).unwrap();
    assert_eq!(plan.formation.len(), 1);
    assert_eq!(plan.formation[0].kind, TeamCheckKind::Servant);
    let [member] = plan.owned_grand.as_slice() else {
        panic!("expected one owned grand slot");
    };
    assert_eq!(member.servant.slot_index, 3);
    assert_eq!(
        member.servant.expected_name,
        plan.formation[0].expected_name
    );
    assert_eq!(
        member.servant.template_paths,
        plan.formation[0].template_paths
    );
    assert_eq!(
        member.slots.each_ref().map(|slot| slot.id),
        [Some(1), None, Some(3)]
    );
    assert_eq!(member.slots[0].template_path.as_ref(), Some(&card));
    assert_eq!(member.slots[1].name, "空位");
    assert!(member.slots[2].template_path.is_none());
}

#[test]
fn cn_owned_grand_skips_popup_when_all_ce_slots_are_unconfigured() {
    let mut project = project();
    project.slots[3].servant_id = Some(1);
    project.slots[3].owned_grand_mode = true;

    let plan = build_team_check_targets(&project, None, None, Server::Cn).unwrap();
    assert!(plan.owned_grand.is_empty());
    assert_eq!(plan.formation.len(), 1);
    assert_eq!(plan.formation[0].slot_index, 3);
    assert_eq!(plan.formation[0].kind, TeamCheckKind::Servant);
}

#[test]
fn accepts_all_ascensions_and_costumes_and_resolves_configured_ce() {
    let dir = tempfile::tempdir().unwrap();
    let servant_dir = dir.path().join("1");
    std::fs::create_dir(&servant_dir).unwrap();
    for name in [
        "narrow_servant_1.png",
        "narrow_servant_2.png",
        "narrow_servant_800150.png",
        "face_servant_1.png",
        "card_ce.png",
    ] {
        std::fs::write(servant_dir.join(name), []).unwrap();
    }
    let mut project = project();
    project.slots[0].servant_id = Some(1);
    project.slots[0].craft_essence_id = Some(1);
    let targets =
        build_team_check_targets(&project, Some(dir.path()), Some(dir.path()), Server::Jp)
            .unwrap()
            .formation;
    assert_eq!(targets[0].template_paths.len(), 3);
    assert_eq!(
        targets[1].template_paths,
        vec![servant_dir.join("card_ce.png")]
    );
}

#[test]
fn decisions_are_scoped_to_run_and_check_and_consumed_once() {
    let mut control = TeamVerificationControl::default();
    let report = control.block(vec![issue(), issue()]);
    assert_eq!(report.issues.len(), 2);
    assert!(control
        .resolve("old-run", report.check_id, TeamVerificationDecision::Skip)
        .is_err());
    assert!(control
        .resolve(
            &report.run_id,
            report.check_id + 1,
            TeamVerificationDecision::Retry
        )
        .is_err());
    control
        .resolve(
            &report.run_id,
            report.check_id,
            TeamVerificationDecision::Retry,
        )
        .unwrap();
    assert!(control
        .resolve(
            &report.run_id,
            report.check_id,
            TeamVerificationDecision::Skip
        )
        .is_err());
    assert!(matches!(
        control.take_decision(),
        Some(TeamVerificationDecision::Retry)
    ));
    assert!(!control.skipped);
    assert!(control.report.is_none());
    assert!(control.take_decision().is_none());
    let next = control.block(vec![issue()]);
    assert!(control
        .resolve(
            &report.run_id,
            report.check_id,
            TeamVerificationDecision::Skip
        )
        .is_err());
    control
        .resolve(&next.run_id, next.check_id, TeamVerificationDecision::Skip)
        .unwrap();
    control.take_decision();
    assert!(control.skipped); // The same control survives repeated quests.
    assert!(!TeamVerificationControl::default().skipped);
}

#[test]
fn team_decision_supersedes_a_pending_pause_and_is_never_replayed_after_stop() {
    use crate::automation_protocol::{ControlPublisher, ErrorCode, Phase};
    use crate::device_operation::AutomationKind;

    for decision in [
        TeamVerificationDecision::Retry,
        TeamVerificationDecision::Skip,
    ] {
        for stop in [false, true] {
            let id = uuid::Uuid::new_v4();
            let run = BattleRunHandle::for_test(id, RunnerState::Running, None);
            let publisher = ControlPublisher::default();
            let _guard = publisher.register(AutomationKind::Battle, id, &run.control);
            let target = publisher.snapshot().active.unwrap();
            let mut changes = publisher.take_receiver().unwrap();
            let sample = |paused| {
                let state = run.state.lock().unwrap();
                let lifecycle = state.control_lifecycle();
                publisher
                    .sample(&target, id, lifecycle, &run.control, paused)
                    .map(|snapshot| snapshot.active.unwrap().phase)
            };
            run.set_paused(true).unwrap();
            assert_eq!(sample(None), Ok(Phase::Pausing));
            changes.try_recv().unwrap(); // Consume the pending pause refresh.
            let report = run.block_for_team_check(vec![issue()]).unwrap();
            assert_eq!(changes.try_recv(), Ok(()));
            assert_eq!(report.run_id, target.run_id);
            assert_eq!(sample(None), Ok(Phase::AwaitingDecision));
            changes.try_recv().unwrap(); // Consume the new snapshot before resolving it.
            assert_eq!(sample(Some(false)), Err(ErrorCode::DecisionRequired));
            assert_eq!(sample(Some(true)), Err(ErrorCode::DecisionRequired));
            assert!(!run.control.snapshot().manual_pause);
            assert!(run.set_paused(false).is_err());
            assert!(run.set_paused(true).is_err());
            {
                let mut check = run.team_verification.lock().unwrap();
                assert!(check.resolve("old", report.check_id, decision).is_err());
                check
                    .resolve(&report.run_id, report.check_id, decision)
                    .unwrap();
                assert!(check
                    .resolve(&report.run_id, report.check_id, decision)
                    .is_err());
            }
            if stop {
                run.request_stop();
                assert_eq!(changes.try_recv(), Ok(()));
                assert_eq!(sample(None), Ok(Phase::Stopping));
                assert!(run.take_team_decision().is_none());
                run.team_verification.lock().unwrap().clear();
                assert!(run.finish_cancelled());
                assert!(run.block_for_team_check(vec![issue()]).is_none());
            } else {
                assert_eq!(run.take_team_decision(), Some(decision));
                assert_eq!(changes.try_recv(), Ok(()));
                assert_eq!(sample(None), Ok(Phase::Running));
                assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
            }
            let mut check = run.team_verification.lock().unwrap();
            assert!(check.report.is_none());
            assert_eq!(
                check.skipped,
                !stop && decision == TeamVerificationDecision::Skip
            );
            assert!(check
                .resolve(&report.run_id, report.check_id, decision)
                .is_err());
        }
    }
}

#[test]
fn formation_retry_and_skip_wait_for_the_device_before_the_next_frame() {
    for decision in [
        TeamVerificationDecision::Retry,
        TeamVerificationDecision::Skip,
    ] {
        check_next_frame_after_decision(Confirmation::Formation, decision);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::runner) enum Confirmation {
    Formation,
    FormationWithPopup,
    GrandPopup,
}

struct ConfirmationWorker {
    run: Arc<BattleRunHandle>,
    client: SidecarClient,
    stats: RunStatistics,
    events: std::sync::mpsc::Sender<String>,
}

impl TeamConfirmationIo for ConfirmationWorker {
    fn team_run(&self) -> &BattleRunHandle {
        &self.run
    }

    fn team_client(&mut self) -> &mut SidecarClient {
        &mut self.client
    }

    fn show_report(&self, report: &TeamVerificationReport) {
        self.events
            .send(format!("report {}", report.check_id))
            .unwrap();
    }

    fn close_report(&mut self, decision: Option<TeamVerificationDecision>) {
        self.events.send(format!("closed {decision:?}")).unwrap();
    }

    fn poll_decision(&mut self) {
        let _ = self.run.control.wait_for_stop(Duration::from_millis(5));
    }

    fn team_boundary(&mut self) -> AutomationResult<()> {
        self.run
            .wait_at_boundary(Duration::ZERO, &mut self.stats, |message| {
                self.events.send(message.to_owned()).unwrap();
            })
            .map(drop)
    }
}

pub(in crate::runner) fn check_next_frame_after_decision(
    path: Confirmation,
    decision: TeamVerificationDecision,
) {
    use crate::automation_control::DeviceState;
    use crate::commands::automation::availability::bind;
    use crate::device::availability::TestSource;
    use serde_json::json;
    use std::sync::mpsc;

    const LIMIT: Duration = Duration::from_secs(5);
    for (stop, interruption) in [
        (false, None),
        (false, Some(true)),
        (false, Some(false)),
        (true, Some(false)),
    ] {
        let run = Arc::new(BattleRunHandle::for_test(
            uuid::Uuid::new_v4(),
            RunnerState::Running,
            None,
        ));
        let source = TestSource::new(Some(true));
        let _binding = bind(source.availability(), &run.control);
        let (send, events) = mpsc::channel();
        let worker = run.clone();
        let thread = thread::spawn(move || {
            // The popup loop first observes the open dialog. It must not probe
            // again or publish a second report until the held retry is released.
            let frame = || json!({"ok":true, "pngB64":"Zm9ybWF0aW9u"});
            let popup = |present: bool| {
                [
                    frame(),
                    json!({"screen":"TeamConfirm"}),
                    json!({"popupPresent":present}),
                ]
            };
            let mut client = match path {
                Confirmation::Formation => SidecarClient::scripted([frame()]),
                Confirmation::FormationWithPopup => SidecarClient::scripted(
                    [true, false].into_iter().flat_map(popup).chain([frame()]),
                ),
                Confirmation::GrandPopup => {
                    SidecarClient::scripted([true, true, false].into_iter().flat_map(popup))
                }
            };
            let probe = send.clone();
            let first_retry = if path == Confirmation::GrandPopup {
                4
            } else {
                1
            };
            client.before_nth_reply(first_retry, move || probe.send("frame".into()).unwrap());
            let mut io = ConfirmationWorker {
                run: worker.clone(),
                client,
                stats: RunStatistics::new(None),
                events: send.clone(),
            };
            let result = match path {
                Confirmation::Formation | Confirmation::FormationWithPopup => {
                    prebattle::next_team_frame(
                        &mut io,
                        Some(prebattle::FormationRetry {
                            issues: vec![issue()],
                            recover_slot: (path == Confirmation::FormationWithPopup).then_some(2),
                        }),
                    )
                    .map(drop)
                }
                Confirmation::GrandPopup => {
                    team_verification_grand::wait_for_grand_ce_confirmation(&mut io, Some(2))
                }
            };
            if stop {
                assert!(result.unwrap_err().is_cancelled());
                assert!(worker.finish_cancelled());
            } else {
                result.unwrap();
            }
            let frames = io
                .client
                .scripted_requests()
                .iter()
                .filter(|r| r["cmd"] == "get_frame")
                .count();
            let expected = match (path, stop) {
                (Confirmation::GrandPopup, true) => 1,
                (_, true) => 0,
                (Confirmation::Formation, false) => 1,
                (_, false) => 3,
            };
            assert_eq!(frames, expected);
            send.send("done".into()).unwrap();
        });
        let next = || events.recv_timeout(LIMIT).unwrap();
        let resolve = |check_id| {
            run.team_verification
                .lock()
                .unwrap()
                .resolve(&run.run_id.to_string(), check_id, decision)
                .unwrap();
        };
        assert_eq!(next(), "report 1");
        if let Some(recovered) = interruption {
            source.report(Some(false));
            if recovered {
                source.report(Some(true));
            }
        }
        assert!(run.set_paused(false).is_err());
        assert!(run.state.lock().unwrap().awaiting_decision());
        resolve(1);
        assert_eq!(next(), format!("closed {:?}", Some(decision)));
        if let Some(recovered) = interruption {
            assert_eq!(next(), "已暂停，进度已保留");
            {
                let mut check = run.team_verification.lock().unwrap();
                assert!(check.report.is_none());
                assert_eq!(check.skipped, decision == TeamVerificationDecision::Skip);
                assert!(check.resolve(&run.run_id.to_string(), 1, decision).is_err());
            }
            if !recovered {
                assert!(run.set_paused(false).is_err());
                source.report(Some(true));
            }
            assert_eq!(run.control.snapshot().device, DeviceState::AwaitingResume);
            assert!(events.try_recv().is_err());
            if stop {
                run.request_stop();
                source.report(Some(true));
            } else {
                run.set_paused(false).unwrap();
                assert_eq!(next(), "继续运行");
            }
        }
        if !stop {
            assert_eq!(next(), "frame");
            if path != Confirmation::Formation {
                assert_eq!(next(), "report 2");
                resolve(2);
                assert_eq!(next(), "closed Some(Retry)");
            }
        }
        assert_eq!(next(), "done");
        thread.join().unwrap();
        assert!(run.team_verification.lock().unwrap().report.is_none());
    }
}

#[test]
fn pause_retains_live_state_until_retry_skip_or_stop() {
    let paused = runner_lifecycle_transition(
        RunnerState::Running,
        RunnerLifecycleEvent::VerificationBlocked,
    );
    assert!(paused.next.awaiting_decision());
    assert_eq!(paused.next.status(), "paused");
    assert_eq!(
        runner_lifecycle_transition(
            paused.next.clone(),
            RunnerLifecycleEvent::VerificationResolved
        )
        .next,
        RunnerState::Running
    );
    assert_eq!(
        runner_lifecycle_transition(paused.next, RunnerLifecycleEvent::StopRequested).next,
        RunnerState::Idle
    );
}

#[test]
fn resume_resets_load_wait_without_resetting_start_attempts() {
    let start = Instant::ZERO;
    let mut battle = BattleState::new();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at: start,
    });
    battle.observe_battle_load(Screen::Unknown, start, 3);
    battle.observe_battle_load(Screen::Unknown, start, 3);
    let resumed = start + Duration::from_secs(100);
    battle.resume_after_team_verification(resumed);
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, resumed, 3),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, resumed + Duration::from_secs(3), 10),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, resumed + Duration::from_secs(4), 10),
        BattleLoadGate::RetryStart { attempt: 2 }
    );
}

#[test]
fn camel_case_report_aligns_frontend_and_sidecar() {
    let mut control = TeamVerificationControl::default();
    let report = control.block(vec![TeamCheckIssue {
        slot_index: None,
        kind: TeamCheckKind::MysticCode,
        grand_ce_slot: None,
        expected_name: "迦勒底战斗服".into(),
        reason: "未匹配到预期御主礼装".into(),
    }]);
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["runId"], report.run_id);
    assert_eq!(json["checkId"], 1);
    assert_eq!(json["issues"][0]["slotIndex"], serde_json::Value::Null);
    assert_eq!(json["issues"][0]["kind"], "mysticCode");
    assert_eq!(json["issues"][0]["expectedName"], "迦勒底战斗服");
    let issue: TeamCheckIssue = serde_json::from_value(serde_json::json!({
        "slotIndex": 4, "kind": "craftEssence", "expectedName": "宝石翁", "reason": "未匹配到预期对象"
    })).unwrap();
    assert_eq!(issue.kind, TeamCheckKind::CraftEssence);
    assert_eq!(issue.slot_index, Some(4));
    assert!(matches!(
        serde_json::from_str::<TeamVerificationDecision>("\"skip\"").unwrap(),
        TeamVerificationDecision::Skip
    ));
}

#[test]
fn failure_evidence_keeps_exact_checked_frame_and_overwrites_previous_record() {
    let directory = tempfile::tempdir().unwrap();
    let frame = directory.path().join("checked.png");
    let output = directory.path().join("evidence");
    std::fs::write(&frame, b"the frame before the dialog").unwrap();
    let evidence = serde_json::json!({"recognition": {"checks": [{"score": 0.74, "threshold": 0.8, "bestTemplate": "narrow_servant_1.png"}]}});
    save_team_check_evidence(&output, &frame, &evidence).unwrap();
    assert_eq!(
        std::fs::read(output.join("last.png")).unwrap(),
        b"the frame before the dialog"
    );
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(output.join("last.json")).unwrap()).unwrap();
    assert_eq!(saved, evidence);
    std::fs::write(&frame, b"the next failed check").unwrap();
    save_team_check_evidence(&output, &frame, &serde_json::json!({"issues": []})).unwrap();
    assert_eq!(
        std::fs::read(output.join("last.png")).unwrap(),
        b"the next failed check"
    );
    assert_eq!(std::fs::read_dir(output).unwrap().count(), 2);
}

#[test]
fn unloaded_artwork_gets_fresh_attempts_and_continues_as_soon_as_ready() {
    let start = Instant::ZERO;
    let mut wait = TeamArtworkLoadWait::default();
    assert_eq!(wait.observe(true, start), TeamArtworkLoadGate::Waiting);
    assert_eq!(
        wait.observe(true, start + Duration::from_millis(300)),
        TeamArtworkLoadGate::Waiting
    );
    assert_eq!(
        wait.observe(false, start + Duration::from_millis(600)),
        TeamArtworkLoadGate::Ready
    );
    // A successful check resets the grace window for the next entry.
    assert_eq!(
        wait.observe(true, start + Duration::from_secs(20)),
        TeamArtworkLoadGate::Waiting
    );
}

#[test]
fn persistent_mismatch_pauses_after_a_bounded_wait_without_lowering_thresholds() {
    let start = Instant::ZERO;
    let mut wait = TeamArtworkLoadWait::default();
    assert_eq!(wait.observe(true, start), TeamArtworkLoadGate::Waiting);
    assert_eq!(
        wait.observe(true, start + Duration::from_millis(2999)),
        TeamArtworkLoadGate::Waiting
    );
    assert_eq!(
        wait.observe(true, start + Duration::from_secs(3)),
        TeamArtworkLoadGate::Blocked
    );
    assert_eq!(
        wait.observe(true, start + Duration::from_secs(30)),
        TeamArtworkLoadGate::Blocked
    );
    // Matching at the deadline still passes; the timeout never overrides evidence.
    assert_eq!(
        wait.observe(false, start + Duration::from_secs(30)),
        TeamArtworkLoadGate::Ready
    );
    // The user's Retry gets a new bounded waiting window.
    let mut retried = TeamArtworkLoadWait::default();
    assert_eq!(
        retried.observe(true, start + Duration::from_secs(60)),
        TeamArtworkLoadGate::Waiting
    );
}

#[test]
fn tw_report_uses_the_picker_name_and_keeps_all_owned_costumes() {
    let mut project = project();
    project.slots[0].servant_id = Some(1);
    project.slots[0].servant_variant_key = Some("1:3".into());
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("1");
    std::fs::create_dir(&root).unwrap();
    for stage in [1, 800210] {
        std::fs::write(root.join(format!("narrow_servant_{stage}.png")), b"portrait").unwrap();
    }
    let plan = build_team_check_targets(&project, Some(dir.path()), None, Server::Tw).unwrap();
    assert_eq!(plan.formation[0].expected_name, "瑪修．基利艾拉特");
    assert_eq!(plan.formation[0].template_paths.len(), 2);
}
