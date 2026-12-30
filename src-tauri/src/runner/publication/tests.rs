use super::*;
use serde_json::{json, to_value};

fn starting() -> Arc<BattleRunHandle> {
    Arc::new(BattleRunHandle::for_test(
        uuid::Uuid::new_v4(),
        RunnerState::Starting,
        None,
    ))
}

#[test]
fn replacing_a_battle_retires_its_publication_even_for_a_retained_mcp_handle() {
    let mut profile = RunnerHandle::new_idle();
    let first = starting();
    profile.replace_current(first.clone(), BattleSource::Mcp);
    first.request_stop();
    assert!(first.finish_cancelled());
    let delayed = first
        .status_event("", "自动化已停止", LogLevel::Info, None, None)
        .unwrap();
    let stopped = to_value(profile.battle_status()).unwrap();
    assert_eq!(stopped["status"], "idle");
    assert_eq!(stopped["runId"], first.run_id.to_string());
    assert!(stopped["endedAtMs"].is_number());
    assert_eq!(stopped["lastCompletedAtMs"], json!(null));
    let second = starting();
    let started = profile.replace_current(second.clone(), BattleSource::Battle);
    assert!(started.publication.battle_revision > delayed.snapshot.publication.battle_revision);
    assert_eq!(delayed.snapshot.run_id, first.run_id.to_string());
    assert!(first
        .status_event("", "旧战斗", LogLevel::Info, None, None)
        .is_none());
    assert!(first.progress_event().is_none());
    assert_eq!(
        to_value(profile.battle_status()).unwrap(),
        to_value(started).unwrap()
    );
}

#[test]
fn missing_events_can_be_reread_and_log_payloads_are_distinct_from_the_snapshot() {
    let mut profile = RunnerHandle::new_idle();
    let run = starting();
    let started = profile.replace_current(run.clone(), BattleSource::Battle);
    let status = |screen: &str| {
        run.status_event(
            screen,
            "准备中",
            LogLevel::Warn,
            None,
            Some(ActionLogMeta::EquipmentSkill {
                skill_index: 2,
                target_servant_id: None,
            }),
        )
        .unwrap()
    };
    // Simulate failed delivery after the descriptor has been captured.
    let dropped = status("ADB");
    let reread = to_value(profile.battle_status()).unwrap();
    assert_eq!(reread, to_value(&dropped.snapshot).unwrap());
    assert_eq!(reread["status"], "starting");
    assert_eq!(reread["currentScreen"], "ADB");
    assert!(reread.get("message").is_none());
    assert!(dropped.snapshot.publication.battle_revision > started.publication.battle_revision);
    let another = status("ADB");
    assert!(
        another.snapshot.publication.battle_revision > dropped.snapshot.publication.battle_revision
    );
    let event = to_value(another).unwrap();
    assert_eq!(event["level"], "warn");
    assert_eq!(event["message"], "准备中");
    assert_eq!(event["state"], "Starting");
    assert_eq!(event["action"]["kind"], "equipmentSkill");
    assert!(event.get("attack").is_none());
    let mut revision = event["battleRevision"].as_u64().unwrap();
    use RunnerLifecycleEvent::*;
    for (change, phase) in [
        (WorkerStarted, "running"),
        (PauseEntered, "paused"),
        (PauseEnded, "running"),
        (VerificationBlocked, "paused"),
        (VerificationResolved, "running"),
        (
            Failed {
                message: "设备断开".into(),
            },
            "error",
        ),
    ] {
        assert!(run.transition_lifecycle(change).accepted);
        let read = to_value(profile.battle_status()).unwrap();
        assert_eq!(read["status"], phase);
        assert!(read["battleRevision"].as_u64().unwrap() > revision);
        revision = read["battleRevision"].as_u64().unwrap();
        assert_eq!(read, to_value(profile.battle_status()).unwrap());
    }
    let failure = to_value(status("CV")).unwrap();
    assert_eq!(failure["errorMessage"], "设备断开");
    assert_eq!(failure["message"], "准备中");
    let read = to_value(profile.battle_status()).unwrap();
    assert_eq!(read["message"], "设备断开");
    assert_eq!(read["battleRevision"], failure["battleRevision"]);
    assert_eq!(read["endedAtMs"], failure["endedAtMs"]);
}

#[test]
fn wall_times_follow_rounds_including_pauses_and_are_independent_of_history() {
    let mut profile = RunnerHandle::new_idle();
    let run = starting();
    let started = profile.register_at(run.clone(), BattleSource::Battle, 1_000);
    assert_eq!(started.publication.last_completed_at_ms, None);
    assert!(run.worker_started());
    run.count_settled_round_at(81_000);
    assert!(
        run.transition_lifecycle(RunnerLifecycleEvent::PauseEntered)
            .accepted
    );
    assert_eq!(
        run.snapshot().unwrap().publication.last_completed_at_ms,
        Some(81_000)
    );
    assert!(
        run.transition_lifecycle(RunnerLifecycleEvent::PauseEnded)
            .accepted
    );
    run.count_settled_round_at(181_000);
    let second = run.progress_event().unwrap();
    run.record_recovery(ApRecoveryItem::Gold);
    let read = to_value(profile.battle_status()).unwrap();
    assert!(read["battleRevision"].as_u64().unwrap() > second.publication.battle_revision);
    assert_eq!(read["startedAtMs"], 1_000);
    assert_eq!(read["lastCompletedAtMs"], 181_000);
    assert_eq!(read["completedRuns"], 2);
    assert_eq!(read["apRecoveryUsage"]["gold"], 1);
    assert!(read["endedAtMs"].is_null());
    assert!(
        run.transition_lifecycle(RunnerLifecycleEvent::Finished)
            .accepted
    );
    let completed = to_value(profile.battle_status()).unwrap();
    let later = to_value(run.progress_event().unwrap()).unwrap();
    assert!(completed["endedAtMs"].is_number());
    assert_eq!(later["endedAtMs"], completed["endedAtMs"]);
    assert_eq!(later["lastCompletedAtMs"], 181_000);
    assert_eq!(later["status"], "finished");
    assert_eq!(later, to_value(profile.battle_status()).unwrap());
}
