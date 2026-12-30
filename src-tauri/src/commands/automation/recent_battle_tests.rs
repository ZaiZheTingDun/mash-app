use super::*;
use crate::commands::projects::{
    new_project, read_app_ui_settings_from_path, record_recent_battle_project_at,
    write_projects_to_path,
};
use crate::models::{GrandClass, GrandServantConfig};
use crate::paths::AppUiSettings;
use crate::runner::RankUpQuestMode;

fn starting() -> BattleRunHandle {
    BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Starting, None)
}

/// Observe the same sequence as the live worker, including a real SQLite
/// transition. Only the Tauri event sink and profile paths are substituted.
fn start_and_record(
    run: &BattleRunHandle,
    config: &RunConfig,
    path: &Path,
    settings: &Mutex<AppUiSettings>,
    on_accept: impl FnOnce(),
) {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("battle.sqlite");
    let id = uuid::Uuid::parse_str(run.team_verification.lock().unwrap().run_id()).unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let updated = events.clone();
    let recorder =
        BattleRunRecorder::start_at(database.clone(), config.max_mission_runs, id, move || {
            updated.lock().unwrap().push("statistics");
        })
        .unwrap();
    // Discard the notification for creating the initial "starting" row.
    events.lock().unwrap().clear();

    assert!(run.begin_battle_worker(
        config,
        Some(&recorder),
        |project_id| {
            assert_eq!(project_id, config.project_id);
            assert_eq!(*run.state.try_lock().unwrap(), RunnerState::Running);
            on_accept();
            record_recent_battle_project_at(path, settings, project_id);
            events.lock().unwrap().push("recent");
        },
        || {
            let status: String = rusqlite::Connection::open(&database)
                .unwrap()
                .query_row(
                    "SELECT status FROM battle_runs WHERE run_id = ?1",
                    [id.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(status, "running");
            assert_eq!(run.progress.lock().unwrap().completed_runs, 0);
            events.lock().unwrap().push("progress");
        },
        |message| {
            assert_eq!(message, "自动化已启动");
            events.lock().unwrap().push("started");
        },
    ));
    assert_eq!(
        *events.lock().unwrap(),
        ["recent", "statistics", "progress", "started"]
    );
}

fn assert_no_worker_start(run: &BattleRunHandle, config: &RunConfig) {
    assert!(!run.begin_battle_worker(
        config,
        None,
        |_| panic!("unexpected recent team"),
        || panic!("unexpected progress"),
        |_| panic!("unexpected startup announcement"),
    ));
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
    start_and_record(&run, &config, &path, &settings, || run.request_stop());
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
    let saved = read_app_ui_settings_from_path(&path).unwrap();
    assert_eq!(saved.recent_battle_project_ids, [project.id]);
    assert_eq!(saved.active_project_id.as_deref(), Some("selected"));

    run.transition_lifecycle(RunnerLifecycleEvent::StopRequested);
    assert_no_worker_start(&run, &config);
    assert_eq!(
        read_app_ui_settings_from_path(&path)
            .unwrap()
            .recent_battle_project_ids,
        saved.recent_battle_project_ids
    );
}

#[test]
fn recent_battle_worker_only_starts_once_even_after_resume() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app_ui_settings.json");
    let settings = Mutex::new(AppUiSettings::default());
    let project = new_project("多轮".into(), false, GrandClass::Saber);
    let mut config = RunConfig::from_project(&project);
    config.repeat_mission = true;
    let run = starting();
    run.set_paused(true).unwrap();
    start_and_record(&run, &config, &path, &settings, || {});
    assert!(run.control.snapshot().manual_pause);
    run.set_paused(false).unwrap();
    run.transition_lifecycle(RunnerLifecycleEvent::VerificationBlocked);
    assert_no_worker_start(&run, &config);
    run.transition_lifecycle(RunnerLifecycleEvent::VerificationResolved);
    assert_no_worker_start(&run, &config);
    for completed in 1..=3 {
        assert_eq!(run.count_settled_round(), completed);
        run.advance_after_settlement(true, |repeat| {
            assert!(repeat);
            true
        });
        assert_no_worker_start(&run, &config);
    }
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
}

#[test]
fn closing_before_publication_prevents_the_worker_from_recording_a_team() {
    let devices = DeviceOperationCoordinator::default();
    let owner = AutomationRun::new(
        devices
            .reserve(DeviceOperation::Automation(AutomationKind::Battle))
            .unwrap(),
    );
    assert!(devices.begin_close());
    let run = BattleRunHandle::new(
        uuid::Uuid::new_v4(),
        RunnerState::Starting,
        None,
        owner.control(),
    );
    let config = RunConfig::from_project(&new_project("战斗".into(), false, GrandClass::Saber));
    assert_no_worker_start(&run, &config);
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Idle);
    assert!(!devices.is_drained());
    drop(owner);
    assert!(devices.is_drained());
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
    assert!(prepare_battle_start(
        root.path(),
        BattleStart::Mcp {
            project_id: config.project_id.clone()
        },
        Default::default()
    )
    .is_err());
    let failed = starting();
    fail_automation_start(&failed, "设备未连接".into(), |_| {});
    assert_no_worker_start(&failed, &config);
    assert!(matches!(
        *failed.state.lock().unwrap(),
        RunnerState::Error { .. }
    ));
    let cancelled = starting();
    cancelled.request_stop();
    assert_no_worker_start(&cancelled, &config);
    assert_eq!(*cancelled.state.lock().unwrap(), RunnerState::Idle);
    assert!(!path.exists());
    assert!(settings
        .lock()
        .unwrap()
        .recent_battle_project_ids
        .is_empty());

    let run = starting();
    // A directory cannot be replaced by the recent history settings file.
    start_and_record(&run, &config, root.path(), &settings, || {});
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
        let run = starting();
        start_and_record(&run, &config, &path, &settings, || {});
        assert_no_worker_start(&run, &config);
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
