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
