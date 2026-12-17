use super::*;
use crate::commands::projects::{new_project, write_projects_to_path};
use crate::models::{GrandClass, ProjectRepeatMode, SupportClassFilterMode};
use crate::runner::ApRecoveryItem::{Copper, Gold, Rainbow, Silver};
use serde_json::json;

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
            "apRecoveryItems": ["rainbow", "copper", "gold", "gold"],
            "apRecoveryLimits": {"gold": 1, "rainbow": 2}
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
    assert_eq!(pending.ap_recovery_items, [Gold, Copper, Rainbow]);
    assert_eq!(pending.ap_recovery_limits.gold, Some(1));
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
fn desktop_and_mcp_read_auto_battle_settings_from_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut project = new_project("自动战斗".into(), false, GrandClass::Saber);
    project.auto_battle_takeover = true;
    project.auto_battle_profile_id = Some("profile-a".into());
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
        assert!(run.auto_battle_takeover);
        assert_eq!(run.auto_battle_profile_id.as_deref(), Some("profile-a"));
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
    let start = BattleStart::Desktop {
        project_id: project.id.clone(),
        overrides: serde_json::from_value(json!({"apRecoveryLimits": {"gold": 1}})).unwrap(),
        workflow: DesktopWorkflow::RankUpQuest(RankUpQuestWorkflowConfig::all()),
    };
    let (rank_run, _) = prepare_battle_start(dir.path(), start, Default::default()).unwrap();
    assert!(rank_run.rank_up_quest.is_some());
    assert!(rank_run.interlude_quest.is_none());
    assert!(!rank_run.repeat_mission);
    assert_eq!(rank_run.max_mission_runs, None);
    assert_eq!(rank_run.ap_recovery_items, [Gold]);
    assert_eq!(rank_run.ap_recovery_limits.gold, Some(1));

    // The standalone interlude workflow carries its own task settings and
    // never inherits the project's repeat configuration.
    let mut config: RunConfig = serde_json::from_value(json!({
        "projectId": "interlude",
        "partyOrder": null,
        "supportClassFilter": null,
        "supportServantName": null,
        "servantSelections": [],
        "maxSupportScrolls": 3,
        "apRecoveryItems": ["gold"],
        "apRecoveryLimits": {"gold": 1}
    }))
    .unwrap();
    config.interlude_quest = Some(crate::runner::InterludeWorkflowConfig {
        task: Default::default(),
        target: None,
    });
    let (run, _) = prepare_battle_start(
        dir.path(),
        BattleStart::Interlude {
            config,
            project: new_project("幕间任务".into(), false, GrandClass::Saber),
        },
        Default::default(),
    )
    .unwrap();
    assert!(run.rank_up_quest.is_none());
    assert!(run.interlude_quest.is_some());
    assert!(!run.repeat_mission);
    assert_eq!(run.max_mission_runs, None);
    assert_eq!(run.ap_recovery_items, [Gold]);
    assert_eq!(run.ap_recovery_limits.gold, Some(1));
    assert!(run.auto_battle_takeover);
    assert!(run.skip_team_verification);
}
