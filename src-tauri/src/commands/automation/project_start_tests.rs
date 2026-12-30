use super::*;
use crate::commands::projects::{new_project, write_projects_to_path};
use crate::models::{GrandClass, ProjectRepeatMode, SupportClassFilterMode};
use crate::runner::ApRecoveryItem::{Bronze, Copper, Gold, Rainbow, Silver};
use serde_json::json;

#[test]
fn np_detection_follows_the_active_account_and_migrates_only_on_save() {
    use crate::commands::settings::{
        load_recognition_settings, save_recognition_settings,
        NoblePhantasmDetectionMode::{Card, GaugeBeforeAttack},
    };

    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let mut project = new_project("主队".into(), false, GrandClass::Saber);
    project.recognition_settings = Some(ProjectRecognitionSettings {
        support_ce_threshold: Some(0.66),
        ..Default::default()
    });
    for root in [first.path(), second.path()] {
        write_projects_to_path(&root.join("projects.json"), std::slice::from_ref(&project))
            .unwrap();
    }
    let check_start = |root: &Path, mode| {
        let account = load_recognition_settings(root).unwrap();
        for start in [
            BattleStart::Desktop {
                project_id: project.id.clone(),
                overrides: Default::default(),
                workflow: DesktopWorkflow::Battle,
            },
            BattleStart::Mcp {
                project_id: project.id.clone(),
            },
        ] {
            let (run, _) = prepare_battle_start(root, start, account).unwrap();
            assert_eq!(run.noble_phantasm_detection_mode, mode);
            assert_eq!(run.support_ce_threshold, 0.66);
        }
        account
    };
    check_start(first.path(), GaugeBeforeAttack);

    let first_path = first.path().join("recognition_settings.json");
    let second_path = second.path().join("recognition_settings.json");
    let card = r#"{"noblePhantasmDetectionMode":"card"}"#;
    let legacy = r#"{"noblePhantasmDetectionMode":"gauge","supportCeThreshold":0.73}"#;
    std::fs::write(&first_path, card).unwrap();
    std::fs::write(&second_path, legacy).unwrap();
    check_start(first.path(), Card);
    let mut account = check_start(second.path(), GaugeBeforeAttack);
    assert_eq!(std::fs::read_to_string(&second_path).unwrap(), legacy);

    account.verify_skill_activation = true;
    save_recognition_settings(second.path(), &account).unwrap();
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&second_path).unwrap()).unwrap();
    assert_eq!(saved["noblePhantasmDetectionMode"], "gaugeBeforeAttack");
    assert_eq!(saved["supportCeThreshold"], 0.73);
    assert_eq!(saved["verifySkillActivation"], true);
    check_start(second.path(), GaugeBeforeAttack);

    account.noble_phantasm_detection_mode = Card;
    save_recognition_settings(second.path(), &account).unwrap();
    check_start(second.path(), Card);
    check_start(first.path(), Card);
    assert_eq!(std::fs::read_to_string(first_path).unwrap(), card);
}

#[test]
fn desktop_uses_pending_fields_then_matches_the_saved_run_while_mcp_uses_only_saved_settings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut project = new_project("主队".into(), false, GrandClass::Saber);
    project.repeat_mode = Some(ProjectRepeatMode::Count);
    project.repeat_count = Some(2);
    project.ap_recovery_items = vec![Silver];
    project.ap_recovery_limits.gold = Some(4);
    project.ap_recovery_limits.silver = Some(3);
    let path = root.join("projects.json");
    write_projects_to_path(&path, std::slice::from_ref(&project)).unwrap();
    let edits = || {
        serde_json::from_value::<RunSettingsPatch>(json!({
            "repeatMode": "count", "repeatCount": 3,
            "apRecoveryItems": ["rainbow", "copper", "gold", "gold", "bronze"],
            "apRecoveryOrder": ["bronze", "gold", "copper", "rainbow", "silver"],
            "apRecoveryLimits": {"gold": 1, "copper": 1, "rainbow": 2}
        }))
        .unwrap()
    };
    let desktop = |overrides| BattleStart::Desktop {
        project_id: project.id.clone(),
        overrides,
        workflow: DesktopWorkflow::Battle,
    };
    let mcp = || BattleStart::Mcp {
        project_id: project.id.clone(),
    };
    let prepare = |start| {
        prepare_battle_start(root, start, Default::default())
            .unwrap()
            .0
    };
    let pending = prepare(desktop(edits()));
    assert_eq!(pending.max_mission_runs, Some(3));
    assert!(!pending.repeat_mission);
    assert_eq!(pending.ap_recovery_items, [Bronze, Gold, Copper, Rainbow]);
    assert_eq!(pending.ap_recovery_limits.gold, Some(1));
    assert_eq!(pending.ap_recovery_limits.copper, Some(1));
    assert_eq!(pending.ap_recovery_limits.silver, Some(3));
    assert_eq!(pending.ap_recovery_limits.rainbow, Some(2));
    let saved = prepare(mcp());
    assert_eq!(saved.max_mission_runs, Some(2));
    assert_eq!(saved.ap_recovery_items, [Silver]);
    assert_eq!(saved.ap_recovery_limits.gold, Some(4));

    let mut updated = project.clone();
    edits().apply_to(&mut updated);
    write_projects_to_path(&path, &[updated]).unwrap();
    for after in [prepare(desktop(Default::default())), prepare(mcp())] {
        assert_eq!(after.max_mission_runs, pending.max_mission_runs);
        assert_eq!(after.ap_recovery_items, pending.ap_recovery_items);
        assert_eq!(after.ap_recovery_limits, pending.ap_recovery_limits);
    }
    for (mode, infinite) in [("single", false), ("infinite", true)] {
        let run = prepare(desktop(
            serde_json::from_value(json!({
                "repeatMode": mode, "repeatCount": null,
                "apRecoveryLimits": {"gold": null}
            }))
            .unwrap(),
        ));
        assert_eq!(run.repeat_mission, infinite);
        assert_eq!(run.max_mission_runs, None);
        assert_eq!(run.ap_recovery_limits.gold, None);
        assert_eq!(run.ap_recovery_limits.silver, Some(3));
    }
}

#[test]
fn desktop_and_mcp_build_support_and_drop_settings_from_the_same_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = new_project("助战".into(), false, GrandClass::Saber);
    project.support_servant_id = Some(444);
    project.support_servant_variant_key = Some("444:1".into());
    project.support_noble_phantasm_level_min = Some(2);
    project.support_star_map_score_min = Some(62);
    project.support_grand_star_map_score_min = Some(16);
    project.support_skill_level_mins = [Some(10), None, Some(9)];
    project.support_append_skill_level_mins = [None, Some(10), None, None, Some(6)];
    project.support_grand_mode = true;
    project.support_grand_craft_essence_ids = [Some(1001), None, Some(1003)];
    project.support_grand_craft_essence_id_lists = [vec![1001, 1002], vec![], vec![1003]];
    project.slots[2].craft_essence_id = Some(1485);
    project.prefer_higher_critical_chance = true;
    for mode in [
        SupportClassFilterMode::CorrespondingClass,
        SupportClassFilterMode::AllClasses,
        SupportClassFilterMode::Both,
    ] {
        for stop in [false, true] {
            project.recognition_settings = Some(ProjectRecognitionSettings {
                support_class_filter_mode: Some(mode),
                stop_on_five_star_ce_drop: Some(stop),
                five_star_ce_drop_target_count: Some(3),
                ..Default::default()
            });
            write_projects_to_path(
                &dir.path().join("projects.json"),
                std::slice::from_ref(&project),
            )
            .unwrap();
            for start in [
                BattleStart::Desktop {
                    project_id: project.id.clone(),
                    overrides: Default::default(),
                    workflow: DesktopWorkflow::Battle,
                },
                BattleStart::Mcp {
                    project_id: project.id.clone(),
                },
            ] {
                let (run, _) = prepare_battle_start(dir.path(), start, Default::default()).unwrap();
                assert_eq!(run.support_servant_id, Some(444));
                assert_eq!(run.support_servant_variant_key.as_deref(), Some("444:1"));
                assert_eq!(run.support_noble_phantasm_level_min, Some(2));
                assert_eq!(run.support_star_map_score_min, Some(62));
                assert_eq!(run.support_grand_star_map_score_min, Some(16));
                assert_eq!(
                    run.support_skill_level_mins,
                    project.support_skill_level_mins
                );
                assert_eq!(
                    run.support_append_skill_level_mins,
                    project.support_append_skill_level_mins
                );
                assert!(run.support_grand_mode);
                assert_eq!(
                    run.support_grand_craft_essence_ids,
                    project.support_grand_craft_essence_ids
                );
                assert_eq!(
                    run.support_grand_craft_essence_id_lists,
                    project.support_grand_craft_essence_id_lists
                );
                assert_eq!(run.support_craft_essence_ids, [1485]);
                assert_eq!(run.support_class_filter_mode, mode);
                assert!(run.prefer_higher_critical_chance);
                assert_eq!(run.stop_on_five_star_ce_drop, stop);
                assert_eq!(run.five_star_ce_drop_target_count, if stop { 3 } else { 1 });
            }
        }
    }
}

#[test]
fn rank_and_interlude_use_their_own_workflows_without_inheriting_repeats() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = new_project("幕间".into(), false, GrandClass::Saber);
    project.repeat_mode = Some(ProjectRepeatMode::Count);
    project.repeat_count = Some(99);
    project.ap_recovery_items = vec![Gold];
    project.ap_recovery_limits.gold = Some(2);
    write_projects_to_path(
        &dir.path().join("projects.json"),
        std::slice::from_ref(&project),
    )
    .unwrap();
    for (workflow, rank) in [
        (
            DesktopWorkflow::RankUpQuest(RankUpQuestWorkflowConfig::all()),
            true,
        ),
        (
            DesktopWorkflow::Interlude(InterludeWorkflowConfig::All),
            false,
        ),
    ] {
        let start = BattleStart::Desktop {
            project_id: project.id.clone(),
            overrides: serde_json::from_value(json!({"apRecoveryLimits": {"gold": 1}})).unwrap(),
            workflow,
        };
        let (run, _) = prepare_battle_start(dir.path(), start, Default::default()).unwrap();
        assert_eq!(run.rank_up_quest.is_some(), rank);
        assert_eq!(run.interlude.is_some(), !rank);
        assert!(!run.repeat_mission);
        assert_eq!(run.max_mission_runs, None);
        assert_eq!(run.ap_recovery_items, [Gold]);
        assert_eq!(run.ap_recovery_limits.gold, Some(1));
    }
}

#[test]
fn pinned_desktop_and_mcp_use_the_launched_project_without_rewriting_combat_members() {
    use crate::commands::projects::write_battle_scenes_to_root;
    use crate::pinned_support::{test_target, PinnedSupports};
    use crate::runner::build_party_members;
    let dir = tempfile::tempdir().unwrap();
    let profile = uuid::Uuid::new_v4();
    let pins = PinnedSupports::default();
    let other = new_project("同名队伍".into(), false, GrandClass::Saber);
    for (configured, grand) in [(None, false), (Some(316), false), (Some(2), true)] {
        let mut project = new_project(other.name.clone(), grand, GrandClass::Saber);
        project.support_servant_id = configured;
        project.slots[0].servant_id = Some(150);
        project.slots[1].servant_id = configured;
        let member = &project.slots[2].id;
        if grand {
            project.grand_servants.push(
                serde_json::from_value(json!({
                    "slotIndex":2,"memberId":member,"servantId":configured,"isSupport":true,"role":"main"
                }))
                .unwrap(),
            );
        }
        write_projects_to_path(
            &dir.path().join("projects.json"),
            &[other.clone(), project.clone()],
        )
        .unwrap();
        if !grand && configured.is_some() {
            let scenes = serde_json::from_value::<Vec<crate::BattleScene>>(json!([
                {"id":"scene","turns":[{"id":"turn","preparationActions":[{
                    "id":"a","type":"servant","servant":"3","skill":"1",
                    "servantMemberId":member,"servantId":316,"servantIsSupport":true
                }]}]}
            ]))
            .unwrap();
            write_battle_scenes_to_root(dir.path(), &project.id, &scenes).unwrap();
        }
        let target = test_target();
        pins.replace(profile, project.id.clone(), target.clone());
        let make_plan = |start, server| {
            let (config, snapshot) =
                prepare_battle_start(dir.path(), start, Default::default()).unwrap();
            battle_plan(
                config,
                snapshot,
                server,
                #[cfg(dev)]
                uuid::Uuid::new_v4(),
                |id, server| pins.get(profile, id, server),
            )
        };
        let mcp = |project_id: &str| BattleStart::Mcp {
            project_id: project_id.into(),
        };
        assert!(make_plan(mcp(&other.id), Server::Cn)
            .pinned_support
            .is_none());
        assert!(make_plan(mcp(&project.id), Server::Jp)
            .pinned_support
            .is_none());
        for start in [
            BattleStart::Desktop {
                project_id: project.id.clone(),
                overrides: Default::default(),
                workflow: DesktopWorkflow::Battle,
            },
            mcp(&project.id),
        ] {
            let plan = make_plan(start, Server::Cn);
            assert!(Arc::ptr_eq(plan.pinned_support.as_ref().unwrap(), &target));
            assert_eq!(plan.config.support_servant_id, configured);
            let party = build_party_members(&plan.config);
            let owned = party[0].as_ref().unwrap();
            assert_eq!(owned.servant_id, Some(150));
            assert!(!owned.is_support);
            let support = party[2].as_ref().unwrap();
            assert_eq!(support.member_id.as_ref(), Some(member));
            assert_eq!(support.servant_id, configured);
            assert!(support.is_support);
            if grand {
                let role = &plan.config.grand_servants[0];
                assert_eq!(role.servant_id, configured);
                assert!(role.is_support);
                assert_eq!(role.member_id.as_ref(), Some(member));
                assert_eq!(role.role.as_deref(), Some("main"));
            } else if configured.is_some() {
                let action = &plan.scenes[0].turns[0].preparation_actions[0];
                assert!(matches!(
                    action,
                    crate::Action::Servant {
                        servant_member_id: Some(id),
                        servant_id: Some(316),
                        servant_is_support: true,
                        ..
                    } if id == member
                ));
            }
        }
    }
}

#[test]
fn desktop_and_mcp_share_the_registered_battle_identity_and_effective_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = new_project("主队".into(), false, GrandClass::Saber);
    project.repeat_mode = Some(ProjectRepeatMode::Count);
    project.repeat_count = Some(3);
    write_projects_to_path(
        &dir.path().join("projects.json"),
        std::slice::from_ref(&project),
    )
    .unwrap();
    let desktop = |workflow| BattleStart::Desktop {
        project_id: project.id.clone(),
        overrides: Default::default(),
        workflow,
    };
    let handles = Mutex::new(RunnerHandle::new_idle());
    let controls = ControlPublisher::default();
    let devices = DeviceOperationCoordinator::default();
    let operation = DeviceOperation::Automation(AutomationKind::Battle);
    let read = || serde_json::to_value(handles.lock().unwrap().battle_status()).unwrap();
    for (start, source, mode) in [
        (desktop(DesktopWorkflow::Battle), "battle", None),
        (
            desktop(DesktopWorkflow::RankUpQuest(
                RankUpQuestWorkflowConfig::all(),
            )),
            "rankUpQuest",
            Some("all"),
        ),
        (
            desktop(DesktopWorkflow::Interlude(InterludeWorkflowConfig::Single(
                screen::InterludeIdentity {
                    portrait: [1; 4],
                    title: [2; 4],
                },
            ))),
            "interlude",
            Some("single"),
        ),
        (
            BattleStart::Mcp {
                project_id: project.id.clone(),
            },
            "mcp",
            None,
        ),
    ] {
        let origin = start.source();
        let (config, _) = prepare_battle_start(dir.path(), start, Default::default()).unwrap();
        let owner = AutomationRun::new(devices.reserve(operation).unwrap());
        let id = uuid::Uuid::new_v4();
        let run = Arc::new(BattleRunHandle::new(
            id,
            RunnerState::Starting,
            config.max_mission_runs,
            owner.control(),
        ));
        let (startup, started) =
            BattleStartup::register(&handles, &controls, origin, run, owner, None);
        let started = serde_json::to_value(started).unwrap();
        assert_eq!(started, read());
        assert_eq!(started["runId"], id.to_string());
        assert_eq!(started["status"], "starting");
        assert_eq!(started["source"], source);
        assert_eq!(started.get("mode"), mode.map(|m| json!(m)).as_ref());
        assert_eq!(
            started["maxRuns"],
            if mode.is_some() {
                json!(null)
            } else {
                json!(3)
            }
        );
        assert_eq!(controls.snapshot().active.unwrap().run_id, id.to_string());
        assert!(devices.reserve(operation).is_err());
        assert_eq!(read(), started);

        // A worker can even finish before the command acknowledges the spawn.
        let response = startup
            .spawn(
                |worker| {
                    assert!(worker.run.worker_started());
                    worker
                        .run
                        .transition_lifecycle(RunnerLifecycleEvent::Finished);
                    Ok(())
                },
                |_| panic!("unexpected failure"),
            )
            .unwrap();
        assert_eq!(response, id.to_string());
        assert!(devices.is_drained());
        assert!(controls.snapshot().active.is_none());
        let finished = read();
        assert_eq!(finished["runId"], response);
        assert_eq!(finished["status"], "finished");
        assert!(finished["endedAtMs"].is_number());
        assert!(prepare_battle_start(
            dir.path(),
            BattleStart::Mcp {
                project_id: "missing".into()
            },
            Default::default()
        )
        .is_err());
        assert_eq!(read(), finished);
    }
}
