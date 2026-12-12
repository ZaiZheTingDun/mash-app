use super::*;
use crate::commands::projects::{
    new_project, read_app_ui_settings_from_path, record_recent_battle_project_at,
    write_projects_to_path,
};
use crate::models::{GrandClass, GrandServantConfig};
use crate::paths::AppUiSettings;
use crate::runner::RankUpQuestMode;

fn starting() -> BattleRunHandle {
    BattleRunHandle::new(uuid::Uuid::new_v4(), RunnerState::Starting, None)
}

#[test]
fn recent_battle_records_the_running_team_even_if_stopped_before_saving() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("app_ui_settings.json");
    let settings = Mutex::new(AppUiSettings {
        active_project_id: Some("selected".into()),
        ..Default::default()
    });
    let project = new_project("出战".into(), false, GrandClass::Saber);
    let mut config = RunConfig::from_project(&project);
    config.repeat_mission = true;
    let run = starting();
    assert!(run.worker_started());
    run.request_stop();
    record_recent_battle_project_at(&path, &settings, &config.project_id);
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
    let saved = read_app_ui_settings_from_path(&path).unwrap();
    assert_eq!(saved.recent_battle_project_ids, [project.id]);
    assert_eq!(saved.active_project_id.as_deref(), Some("selected"));

    run.transition_lifecycle(RunnerLifecycleEvent::StopRequested);
    assert!(!run.worker_started());
    assert_eq!(
        read_app_ui_settings_from_path(&path)
            .unwrap()
            .recent_battle_project_ids,
        saved.recent_battle_project_ids
    );
}

#[test]
fn recent_battle_worker_only_starts_once_even_after_resume() {
    let run = starting();
    assert!(run.worker_started());
    run.transition_lifecycle(RunnerLifecycleEvent::VerificationBlocked);
    assert!(!run.worker_started());
    run.transition_lifecycle(RunnerLifecycleEvent::VerificationResolved);
    assert!(!run.worker_started());
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
}

#[test]
fn recent_battle_skips_rejected_failed_and_cancelled_starts_and_tolerates_io_failure() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("app_ui_settings.json");
    let settings = Mutex::new(AppUiSettings::default());
    let project = new_project("战斗".into(), false, GrandClass::Saber);
    let config = RunConfig::from_project(&project);
    assert!(prepare_battle_start(
        root.path(),
        BattleStart::Desktop {
            project_id: config.project_id.clone(),
            overrides: Default::default(),
            workflow: DesktopWorkflow::Battle,
        },
        Default::default()
    )
    .is_err());
    let failed = starting();
    fail_automation_start(&failed, "设备未连接".into(), |_| {});
    assert!(!failed.worker_started());
    assert!(matches!(
        *failed.state.lock().unwrap(),
        RunnerState::Error { .. }
    ));
    let cancelled = starting();
    cancelled.request_stop();
    assert!(!cancelled.worker_started());
    assert_eq!(*cancelled.state.lock().unwrap(), RunnerState::Idle);
    assert!(!path.exists());
    assert!(settings
        .lock()
        .unwrap()
        .recent_battle_project_ids
        .is_empty());

    let run = starting();
    assert!(run.worker_started());
    record_recent_battle_project_at(root.path(), &settings, &config.project_id);
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
    assert!(settings
        .lock()
        .unwrap()
        .recent_battle_project_ids
        .is_empty());
}

#[test]
fn recent_battle_shares_one_account_history_across_all_battle_entries() {
    let profile = tempfile::tempdir().unwrap();
    let root = profile.path();
    let path = root.join("app_ui_settings.json");
    let mut projects = ["普通", "戴冠", "强化", "幕间", "MCP"]
        .map(|name| new_project(name.into(), name == "戴冠", GrandClass::Saber));
    let settings = Mutex::new(AppUiSettings::default());
    let all = || RankUpQuestStartRequest {
        mode: RankUpQuestMode::All,
        capture_id: None,
        candidate_id: None,
    };
    projects[1].slots[0].servant_id = Some(1);
    projects[1].grand_servants.push(GrandServantConfig {
        member_id: None,
        slot_index: 0,
        servant_id: Some(1),
        is_support: false,
        np_card: "auto".into(),
        priority: "damage".into(),
        role: Some("main".into()),
        lancer_role: None,
    });
    write_projects_to_path(&root.join("projects.json"), &projects).unwrap();
    let rank = resolve_rank_up_quest_workflow(all(), &Default::default(), Server::Cn).unwrap();
    let interlude = crate::commands::interlude::resolve_interlude_workflow(
        all(),
        &Default::default(),
        Server::Jp,
    )
    .unwrap();
    let desktop = |index: usize, workflow| BattleStart::Desktop {
        project_id: projects[index].id.clone(),
        overrides: Default::default(),
        workflow,
    };
    for start in [
        desktop(0, DesktopWorkflow::Battle),
        desktop(1, DesktopWorkflow::Battle),
        desktop(2, DesktopWorkflow::RankUpQuest(rank)),
        desktop(3, DesktopWorkflow::Interlude(interlude)),
        BattleStart::Mcp {
            project_id: projects[4].id.clone(),
        },
    ] {
        let (config, _) = prepare_battle_start(root, start, Default::default()).unwrap();
        assert!(starting().worker_started());
        record_recent_battle_project_at(&path, &settings, &config.project_id);
    }
    assert_eq!(
        read_app_ui_settings_from_path(&path)
            .unwrap()
            .recent_battle_project_ids,
        projects
            .iter()
            .rev()
            .map(|p| p.id.clone())
            .collect::<Vec<_>>()
    );
}
