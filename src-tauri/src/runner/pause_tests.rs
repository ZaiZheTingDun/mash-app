use super::*;

fn run(state: RunnerState) -> BattleRunHandle {
    BattleRunHandle::new(uuid::Uuid::new_v4(), state, None)
}

#[test]
fn pause_keeps_the_run_until_stopped() {
    let run = run(RunnerState::Running);
    run.set_paused(true).unwrap();
    let paused = run.transition_lifecycle(RunnerLifecycleEvent::PauseEntered);
    assert_eq!(paused.next, RunnerState::Paused);
    // Repeating a request is harmless, and a paused run can still be stopped.
    assert_eq!(run.set_paused(true), Ok(()));
    assert_eq!(run.set_paused(false), Ok(()));
    let resumed = run.transition_lifecycle(RunnerLifecycleEvent::PauseEnded);
    assert_eq!(resumed.next, RunnerState::Running);
    run.set_paused(true).unwrap();
    run.transition_lifecycle(RunnerLifecycleEvent::PauseEntered);
    let stopped = run.transition_lifecycle(RunnerLifecycleEvent::StopRequested);
    assert_eq!(stopped.next, RunnerState::Idle);
}

#[test]
fn pause_needs_an_active_run() {
    for state in [RunnerState::Idle, RunnerState::Finished] {
        let run = run(state);
        assert!(run.set_paused(true).is_err());
        assert_eq!(run.set_paused(false), Ok(()));
    }
    let stopping = run(RunnerState::Running);
    stopping.request_stop();
    assert!(stopping.set_paused(true).is_err());
}

#[test]
fn a_check_waiting_for_a_decision_is_not_a_manual_pause() {
    let run = run(RunnerState::Running);
    run.transition_lifecycle(RunnerLifecycleEvent::VerificationBlocked);
    assert!(run.set_paused(true).is_err());
    assert!(run.set_paused(false).is_err());
    assert_eq!(*run.state.lock().unwrap(), RunnerState::Paused);
}

#[test]
fn time_on_hold_does_not_count_as_waiting() {
    let start = Instant::now();
    let mut battle = BattleState::new();
    battle.transition(BattleFlowEvent::BattleActionable);
    battle.transition(BattleFlowEvent::AttackButtonTapped { at: start });
    clock::hold(|| thread::sleep(Duration::from_millis(300)));
    let waited = Instant::now().duration_since(battle.attack_screen_wait_started_at().unwrap());
    assert!(waited < Duration::from_millis(200), "{waited:?}");
    assert!(start.elapsed() < Duration::from_millis(200));
}
