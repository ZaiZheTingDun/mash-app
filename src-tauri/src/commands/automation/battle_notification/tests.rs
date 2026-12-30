use super::*;
use crate::automation_control::run::AutomationRun;
use crate::device_operation::{AutomationKind, DeviceOperation, DeviceOperationCoordinator};
use crate::runner::{BattleSource, RunnerHandle, RunnerLifecycleEvent};
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use uuid::Uuid;

fn running(max: Option<u32>) -> Arc<BattleRunHandle> {
    let run = Arc::new(BattleRunHandle::for_test(
        Uuid::new_v4(),
        RunnerState::Starting,
        max,
    ));
    assert!(
        run.transition_lifecycle(RunnerLifecycleEvent::WorkerStarted)
            .accepted
    );
    run
}

#[test]
fn task_names_belong_to_the_starting_project() {
    let first = task_name("冬木", None, None);
    let rank = task_name("迦勒底", Some(&RankUpQuestWorkflowConfig::all()), None);
    let interlude = task_name("苹果", None, Some(InterludeWorkflowConfig::All));
    assert_eq!(
        [first.as_str(), &rank, &interlude],
        ["冬木", "强化任务 · 迦勒底", "幕间物语 · 苹果"]
    );
}

#[test]
fn missing_pinned_support_notifies_during_search_even_if_delivery_fails() {
    let run = running(Some(1));
    let sent = RefCell::new(Vec::new());
    let finish = BattleFinish {
        run: run.clone(),
        recorder: None,
        notify: |body| {
            sent.borrow_mut().push(body);
            Ok(())
        },
    };
    let warning = missing_pinned_support("测试御主☆", "梅林", |title, body| {
        assert_eq!(title, "固定助战");
        sent.borrow_mut().push(body);
        Err(std::io::Error::other("notifications disabled").into())
    });
    assert_eq!(
        warning,
        "未找到固定助战（测试御主☆ · 梅林），等待刷新列表后继续查找"
    );
    assert_eq!(sent.borrow().as_slice(), [warning.as_str()]);
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
    assert!(!run.control.is_cancelled());
    run.count_settled_round();
    run.advance_after_settlement(false, |_| true);
    drop(finish);
    assert_eq!(sent.into_inner(), [warning, "战斗已完成".into()]);
}

#[test]
fn missing_pinned_support_keeps_available_names_when_ocr_is_incomplete() {
    for (master, servant, expected) in [
        ("  ", "梅林", "未识别 · 梅林"),
        ("测试御主", "", "测试御主 · 未识别"),
        ("", "", "未识别 · 未识别"),
    ] {
        let mut sent = None;
        let warning = missing_pinned_support(master, servant, |_, body| {
            sent = Some(body);
            Ok(())
        });
        assert!(warning.contains(expected));
        assert_eq!(sent, Some(warning));
    }
}

#[test]
fn automatic_stops_do_not_claim_the_battle_goal_was_completed() {
    for (max, rounds, reason, expected) in [
        (
            Some(20),
            0,
            BattleStopReason::ApUnavailable,
            "行动力不足，战斗已结束，已完成 0/20 轮",
        ),
        (
            Some(20),
            3,
            BattleStopReason::ApUnavailable,
            "行动力不足，战斗已结束，已完成 3/20 轮",
        ),
        (
            None,
            0,
            BattleStopReason::ApUnavailable,
            "行动力不足，战斗已结束，已完成 0 轮",
        ),
        (
            Some(20),
            3,
            BattleStopReason::ServantInventoryFull,
            "从者数已超上限，战斗已自动停止，已完成 3/20 轮。请至少留出 1 个从者空位。",
        ),
        (
            Some(20),
            0,
            BattleStopReason::BondLevel,
            "羁绊等级提升，战斗已自动停止",
        ),
        (
            Some(20),
            0,
            BattleStopReason::CraftEssenceDrop,
            "五星礼装掉落达到目标，战斗已自动停止",
        ),
    ] {
        let run = running(max);
        let sent = RefCell::new(Vec::new());
        let finish = BattleFinish {
            run: run.clone(),
            recorder: None,
            notify: |body| {
                sent.borrow_mut().push(body);
                Ok(())
            },
        };
        for _ in 0..rounds {
            run.count_settled_round();
            run.advance_after_settlement(true, |repeat| {
                assert!(repeat);
                true
            });
        }
        if reason == BattleStopReason::ApUnavailable {
            let available =
                run.prepare_ap_recovery(&[], Default::default(), &Default::default(), |_| {});
            assert!(available.is_empty());
        } else {
            run.finish_with_reason(reason);
        }
        assert_eq!(*run.state.lock().unwrap(), RunnerState::Finished);
        drop(finish);
        assert_eq!(sent.into_inner(), [expected]);
    }
}

#[test]
fn deferred_stop_uses_settled_rounds_and_notifies_only_at_worker_exit() {
    for max in [Some(20), None] {
        let run = running(max);
        let sent = RefCell::new(Vec::new());
        let finish = BattleFinish {
            run: run.clone(),
            recorder: None,
            notify: |body| {
                sent.borrow_mut().push(body);
                Ok(())
            },
        };
        for _ in 0..2 {
            run.count_settled_round();
            run.advance_after_settlement(true, |repeat| {
                assert!(repeat);
                true
            });
        }
        run.stop_after_current.store(true, Ordering::Relaxed);
        assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
        assert_eq!(run.count_settled_round(), 3);
        run.advance_after_settlement(true, |repeat| {
            assert!(!repeat);
            assert!(sent.borrow().is_empty());
            true
        });
        assert!(
            !run.transition_lifecycle(RunnerLifecycleEvent::Finished)
                .accepted
        );
        assert!(sent.borrow().is_empty());
        drop(finish);
        let count = if max.is_some() { "3/20" } else { "3" };
        assert_eq!(
            sent.into_inner(),
            [format!("已按要求停止，已完成 {count} 轮")]
        );
    }
}

#[test]
fn a_failed_exit_tap_overrides_the_pending_stop() {
    let run = running(Some(20));
    let sent = RefCell::new(Vec::new());
    let finish = BattleFinish {
        run: run.clone(),
        recorder: None,
        notify: |body| {
            sent.borrow_mut().push(body);
            Ok(())
        },
    };
    run.stop_after_current.store(true, Ordering::Relaxed);
    run.count_settled_round();
    run.advance_after_settlement(true, |repeat| {
        assert!(!repeat);
        run.transition_lifecycle(RunnerLifecycleEvent::Failed {
            message: "设备断开\n设备详情".into(),
        });
        false
    });
    drop(finish);
    assert_eq!(sent.into_inner(), ["战斗失败：设备断开"]);
    assert_eq!(failure_body("  "), "战斗失败");
}

#[test]
fn immediate_stop_during_the_final_tap_suppresses_the_pending_notification() {
    let run = running(Some(20));
    let _finish = BattleFinish {
        run: run.clone(),
        recorder: None,
        notify: |_| panic!("unexpected notification"),
    };
    run.stop_after_current.store(true, Ordering::Relaxed);
    run.count_settled_round();
    run.advance_after_settlement(true, |repeat| {
        assert!(!repeat);
        run.request_stop();
        true
    });
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Finished);
}

#[test]
fn closing_while_recording_the_result_keeps_history_and_suppresses_notification() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("battle.sqlite3");
    let devices = DeviceOperationCoordinator::default();
    let owner = AutomationRun::new(
        devices
            .reserve(DeviceOperation::Automation(AutomationKind::Battle))
            .unwrap(),
    );
    let id = Uuid::new_v4();
    let run = Arc::new(BattleRunHandle::new(
        id,
        RunnerState::Starting,
        None,
        owner.control(),
    ));
    let observed = run.clone();
    let recorder = BattleRunRecorder::start_at(path.clone(), None, id, move || {
        if *observed.state.lock().unwrap() == RunnerState::Finished {
            assert!(devices.begin_close());
        }
    })
    .unwrap();
    assert!(run.worker_started());
    recorder.mark_running();
    run.count_settled_round();
    recorder.checkpoint(1, &Default::default());
    run.advance_after_settlement(false, |_| true);
    drop(BattleFinish {
        run: run.clone(),
        recorder: Some(recorder),
        notify: |_| panic!("unexpected notification during shutdown"),
    });
    assert!(run.control.is_cancelled());
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Finished);
    let result: (String, u32) = rusqlite::Connection::open(path)
        .unwrap()
        .query_row(
            "SELECT status, completed_runs FROM battle_runs WHERE run_id = ?1",
            [id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(result, ("finished".into(), 1));
}

#[test]
fn immediate_stop_and_pause_are_silent() {
    for event in [
        RunnerLifecycleEvent::StopRequested,
        RunnerLifecycleEvent::VerificationBlocked,
    ] {
        let run = running(None);
        let _finish = BattleFinish {
            run: run.clone(),
            recorder: None,
            notify: |_| panic!("unexpected notification"),
        };
        run.stop_after_current.store(true, Ordering::Relaxed);
        if event == RunnerLifecycleEvent::StopRequested {
            run.request_stop();
        }
        assert!(run.transition_lifecycle(event).accepted);
    }
}

#[test]
fn delivery_failure_preserves_history_and_the_next_run_can_notify() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("battle.sqlite3");
    let coordinator = DeviceOperationCoordinator::default();
    let mut handle = RunnerHandle::new_idle();
    let sent = RefCell::new(Vec::new());
    for first in [true, false] {
        let lease = coordinator
            .reserve(DeviceOperation::Automation(AutomationKind::Battle))
            .unwrap();
        let id = Uuid::new_v4();
        let owner = AutomationRun::new(lease);
        let run = Arc::new(BattleRunHandle::new(
            id,
            RunnerState::Starting,
            Some(1),
            owner.control(),
        ));
        handle.replace_current(run.clone(), BattleSource::Battle);
        let recorder = BattleRunRecorder::start_at(path.clone(), Some(1), id, || {}).unwrap();
        let finish = BattleFinish {
            run: run.clone(),
            recorder: Some(recorder.clone()),
            notify: |body| {
                sent.borrow_mut().push(body);
                assert!(!coordinator.is_drained());
                if first {
                    return Err(std::io::Error::other("notifications disabled").into());
                }
                Ok(())
            },
        };
        run.transition_lifecycle(RunnerLifecycleEvent::WorkerStarted);
        recorder.mark_running();
        let count = run.count_settled_round();
        recorder.checkpoint(count, &Default::default());
        run.advance_after_settlement(false, |repeat| {
            assert!(!repeat);
            true
        });
        drop(finish);
        assert_eq!(
            *handle.current.as_ref().unwrap().state.lock().unwrap(),
            RunnerState::Finished
        );
        drop(owner);
        assert!(coordinator.is_drained());
        let record = rusqlite::Connection::open(&path).unwrap().query_row(
            "SELECT status, completed_runs, ended_at_ms IS NOT NULL FROM battle_runs WHERE run_id = ?1",
            [id.to_string()],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, u32>(1)?, row.get::<_, bool>(2)?))
        ).unwrap();
        assert_eq!(record, ("finished".into(), 1, true));
    }
    assert_eq!(sent.into_inner(), ["战斗已完成", "战斗已完成"]);
}
