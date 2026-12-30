use super::*;

#[test]
fn unknown_screen_wait_message_includes_localized_server() {
    assert_eq!(
        super::engine::unknown_screen_wait_message(Server::Cn, 1, 75),
        "等待识别画面[国服]... (1/75)"
    );
    assert_eq!(
        super::engine::unknown_screen_wait_message(Server::Jp, 2, 75),
        "等待识别画面[日服]... (2/75)"
    );
}

#[test]
fn stuck_selection_test_only_consumes_at_third_attack_pick() {
    use fault_injection::should_consume_stuck_selection_test as should_consume;

    assert!(!should_consume("Attack", 0));
    assert!(!should_consume("Attack", 1));
    assert!(should_consume("Attack", 2));
    assert!(!should_consume("Battle", 2));
}

#[test]
fn battle_flow_runs_full_attack_cycle_through_explicit_states() {
    let mut battle = BattleState::new();
    let started_at = Instant::ZERO;

    let loading = battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at: started_at,
    });
    assert!(loading.accepted);
    assert_eq!(
        battle.flow,
        BattleFlowState::AwaitingBattleLoad {
            source: BattleLoadSource::TeamConfirm,
            wait: BattleLoadWait::new(started_at),
        }
    );

    let ready = battle.transition(BattleFlowEvent::BattleActionable);
    assert!(ready.accepted);
    assert_eq!(battle.flow, BattleFlowState::BattleReady);

    let waiting = battle.transition(BattleFlowEvent::AttackButtonTapped { at: started_at });
    assert!(waiting.accepted);
    assert_eq!(
        battle.flow,
        BattleFlowState::AwaitingAttackScreen { started_at }
    );
    assert_eq!(battle.attack_screen_wait_started_at(), Some(started_at));

    let attack = battle.transition(BattleFlowEvent::AttackScreenDetected);
    assert!(attack.accepted);
    assert_eq!(battle.flow, BattleFlowState::AttackScreen);

    let submitted = battle.transition(BattleFlowEvent::AttackCardsSubmitted { at: started_at });
    assert!(submitted.accepted);
    assert_eq!(
        battle.flow,
        BattleFlowState::AwaitingAttackResolution {
            attack_visible_since: None
        }
    );
    assert!(battle.awaiting_attack_resolution());

    let hud_wait_started_at = started_at + Duration::from_secs(1);
    let hud_wait = battle.transition(BattleFlowEvent::PostAttackHudWaitStarted {
        at: hud_wait_started_at,
    });
    assert!(hud_wait.accepted);
    assert_eq!(
        battle.flow,
        BattleFlowState::AwaitingPostAttackHud {
            started_at: hud_wait_started_at
        }
    );
    assert!(battle.awaiting_attack_resolution());

    let resolved = battle.transition(BattleFlowEvent::PostAttackHudResolved);
    assert!(resolved.accepted);
    assert_eq!(battle.flow, BattleFlowState::BattleReady);
    assert!(!battle.awaiting_attack_resolution());
}

#[test]
fn attack_animation_skip_requires_a_successful_submission_and_one_second_between_taps() {
    let mut battle = BattleState::new();
    let at = Instant::ZERO;
    assert!(!battle.attack_animation_skip_due(Screen::Unknown, false, at));
    assert!(
        !battle
            .transition(BattleFlowEvent::AttackCardsSubmitted { at })
            .accepted
    );
    assert!(!battle.attack_animation_skip_due(Screen::Battle, false, at + Duration::from_secs(2)));

    battle.transition(BattleFlowEvent::AttackScreenDetected);
    battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
    for (millis, screen, due) in [
        (999, Screen::Battle, false),
        (1000, Screen::Battle, true),
        (1500, Screen::Unknown, false),
        (2000, Screen::Unknown, true),
        (5000, Screen::Battle, true),
        (5000, Screen::Battle, false),
        (5999, Screen::Unknown, false),
        (6000, Screen::Unknown, true),
    ] {
        assert_eq!(
            battle.attack_animation_skip_due(screen, false, at + Duration::from_millis(millis)),
            due,
            "at {millis} ms on {screen:?}"
        );
    }
}

#[test]
fn attack_animation_skip_stops_when_actionable_even_before_hud_is_readable() {
    let at = Instant::ZERO;
    let mut battle = BattleState::new();
    battle.transition(BattleFlowEvent::AttackScreenDetected);
    battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
    assert!(!battle.attack_animation_skip_due(Screen::Battle, true, at + Duration::from_secs(1)));
    // Turn progression still waits for the HUD; skips must already be disabled.
    assert!(battle.awaiting_attack_resolution());
    assert!(!battle.attack_animation_skip_due(Screen::Unknown, false, at + Duration::from_secs(2)));
    battle.transition(BattleFlowEvent::PostAttackHudWaitStarted { at });
    assert!(!battle.attack_animation_skip_due(Screen::Battle, false, at + Duration::from_secs(3)));
}

#[test]
fn attack_animation_skip_stays_disabled_after_another_page_until_next_submission() {
    let at = Instant::ZERO;
    for screen in [
        Screen::BattleResultBond,
        Screen::BattleResultExp,
        Screen::BattleResultLoot,
        Screen::BattleResultFriendRequest,
        Screen::BattleResultContinue,
        Screen::SupportSelect,
        Screen::TeamConfirm,
        Screen::TeamChange,
        Screen::ServantSelect,
        Screen::RankUpQuest,
        Screen::APRecovery,
    ] {
        let mut battle = BattleState::new();
        battle.transition(BattleFlowEvent::AttackScreenDetected);
        battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
        assert!(!battle.attack_animation_skip_due(screen, false, at + Duration::from_secs(1)));
        assert!(!battle.attack_animation_skip_due(
            Screen::Unknown,
            false,
            at + Duration::from_secs(2)
        ));
        assert!(!battle.attack_animation_skip_due(
            Screen::Battle,
            false,
            at + Duration::from_secs(3)
        ));

        battle.transition(BattleFlowEvent::PostAttackHudResolved);
        battle.transition(BattleFlowEvent::AttackScreenDetected);
        let next_at = at + Duration::from_secs(4);
        battle.transition(BattleFlowEvent::AttackCardsSubmitted { at: next_at });
        assert!(!battle.attack_animation_skip_due(Screen::Battle, false, next_at));
        assert!(battle.attack_animation_skip_due(
            Screen::Unknown,
            false,
            next_at + Duration::from_secs(1)
        ));
    }
}

#[test]
fn attack_animation_skip_preserves_lingering_card_screen_recovery() {
    let at = Instant::ZERO;
    let mut battle = BattleState::new();
    battle.transition(BattleFlowEvent::AttackScreenDetected);
    battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
    assert!(!battle.attack_animation_skip_due(Screen::Attack, false, at + Duration::from_secs(1)));
    assert!(battle.awaiting_attack_resolution());
    assert!(battle.attack_animation_skip_due(Screen::Battle, false, at + Duration::from_secs(2)));
    battle.transition(BattleFlowEvent::BattleActionable);
    assert!(!battle.attack_animation_skip_due(Screen::Unknown, false, at + Duration::from_secs(3)));
}

#[test]
fn battle_flow_rejects_attack_submission_outside_attack_screen() {
    let mut battle = BattleState::new();

    let rejected = battle.transition(BattleFlowEvent::AttackCardsSubmitted { at: Instant::ZERO });

    assert!(!rejected.accepted);
    assert_eq!(rejected.previous, BattleFlowState::PreBattle);
    assert_eq!(rejected.next, BattleFlowState::PreBattle);
    assert_eq!(battle.flow, BattleFlowState::PreBattle);
}

#[test]
fn battle_flow_attack_wait_timeout_returns_to_battle_ready() {
    let mut battle = BattleState::new();
    let started_at = Instant::ZERO;

    battle.transition(BattleFlowEvent::BattleActionable);
    battle.transition(BattleFlowEvent::AttackButtonTapped { at: started_at });
    let timed_out = battle.transition(BattleFlowEvent::AttackScreenWaitTimedOut);

    assert!(timed_out.accepted);
    assert_eq!(battle.flow, BattleFlowState::BattleReady);
}

#[test]
fn battle_flow_accepts_mid_quest_attack_screen_start() {
    let mut battle = BattleState::new();

    let detected = battle.transition(BattleFlowEvent::AttackScreenDetected);

    assert!(detected.accepted);
    assert_eq!(battle.flow, BattleFlowState::AttackScreen);
}

#[test]
fn runner_lifecycle_accepts_normal_start_finish_path() {
    let started =
        runner_lifecycle_transition(RunnerState::Starting, RunnerLifecycleEvent::WorkerStarted);
    assert!(started.accepted);
    assert_eq!(started.next, RunnerState::Running);

    let finished = runner_lifecycle_transition(started.next, RunnerLifecycleEvent::Finished);
    assert!(finished.accepted);
    assert_eq!(finished.next, RunnerState::Finished);
}

#[test]
fn runner_lifecycle_rejects_finish_before_running() {
    let transition =
        runner_lifecycle_transition(RunnerState::Starting, RunnerLifecycleEvent::Finished);

    assert!(!transition.accepted);
    assert_eq!(transition.next, RunnerState::Starting);
}

#[test]
fn runner_lifecycle_allows_failure_from_any_state() {
    let transition = runner_lifecycle_transition(
        RunnerState::Idle,
        RunnerLifecycleEvent::Failed {
            message: "boom".into(),
        },
    );

    assert!(transition.accepted);
    assert_eq!(
        transition.next,
        RunnerState::Error {
            message: "boom".into()
        }
    );
}

#[test]
fn attack_screen_wait_gate_allows_normal_battle_when_not_waiting() {
    let now = Instant::ZERO;
    let gate = attack_screen_wait_gate(None, now, ATTACK_SCREEN_WAIT_TIMEOUT);

    assert_eq!(gate, AttackScreenWaitGate::NotWaiting);
}

#[test]
fn attack_screen_wait_gate_suppresses_duplicate_attack_tap_before_timeout() {
    let started_at = Instant::ZERO;
    let now = started_at + ATTACK_SCREEN_WAIT_TIMEOUT - Duration::from_millis(1);
    let gate = attack_screen_wait_gate(Some(started_at), now, ATTACK_SCREEN_WAIT_TIMEOUT);

    assert_eq!(gate, AttackScreenWaitGate::Waiting);
}

#[test]
fn attack_screen_wait_gate_recovers_after_timeout() {
    let started_at = Instant::ZERO;
    let now = started_at + ATTACK_SCREEN_WAIT_TIMEOUT;
    let gate = attack_screen_wait_gate(Some(started_at), now, ATTACK_SCREEN_WAIT_TIMEOUT);

    assert_eq!(gate, AttackScreenWaitGate::TimedOut);
}

fn submitted_attack(at: Instant) -> BattleState {
    let mut battle = BattleState::new();
    assert!(
        battle
            .transition(BattleFlowEvent::AttackScreenDetected)
            .accepted
    );
    assert!(
        battle
            .transition(BattleFlowEvent::AttackCardsSubmitted { at })
            .accepted
    );
    battle
}

#[test]
fn delayed_first_attack_observation_starts_a_full_five_second_wait() {
    let at = Instant::ZERO;
    let mut battle = submitted_attack(at);
    let first = at + Duration::from_secs(20);
    for (millis, recover) in [(0, false), (4999, false), (5000, true)] {
        let now = first + Duration::from_millis(millis);
        battle.observe_attack_submission(Some(Screen::Attack), now);
        assert_eq!(battle.take_stuck_attack(now), recover);
    }
}

#[test]
fn paused_time_does_not_count_toward_stuck_card_recovery() {
    use crate::automation_control::WaitEvent;

    let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, None);
    run.control.set_test_time(Duration::ZERO);
    let mut battle = submitted_attack(run.now());
    battle.observe_attack_submission(Some(Screen::Attack), run.now());

    run.control.set_test_time(Duration::from_secs(4));
    run.control.request_pause().unwrap();
    let paused = run.control.wait_observed(Duration::ZERO, |event| {
        if event == WaitEvent::Paused {
            run.control.set_test_time(Duration::from_secs(24));
            run.control.request_resume().unwrap();
        }
        None
    });
    assert_eq!(paused, Ok(true));
    battle.observe_attack_submission(Some(Screen::Attack), run.now());
    assert!(!battle.take_stuck_attack(run.now()));
    run.control.set_test_time(Duration::from_secs(25));
    battle.observe_attack_submission(Some(Screen::Attack), run.now());
    assert!(battle.take_stuck_attack(run.now()));
}

#[test]
fn isolated_card_screen_after_animation_keeps_the_submitted_turn() {
    let at = Instant::ZERO;
    let mut battle = submitted_attack(at);
    battle.last_screen_scene = Some(1);
    battle.executed_turn_key = Some((0, 0));

    // The attack button is absent during Battle observations in this sequence.
    let mut poll = |screen, ms| {
        let now = at + Duration::from_millis(ms);
        battle.observe_attack_submission(Some(screen), now);
        let skip = battle.attack_animation_skip_due(screen, false, now);
        assert!(!battle.take_stuck_attack(now));
        assert!(battle.awaiting_attack_resolution());
        skip
    };
    assert!(poll(Screen::Battle, 1500));
    for i in 0..27 {
        poll(Screen::Unknown, 2000 + i * 550);
    }
    assert!(poll(Screen::Battle, 19800));
    assert!(!poll(Screen::Attack, 20400));
    assert!(poll(Screen::Battle, 21000));
    assert_eq!(battle.current_turn_index, 0);

    let submitted = battle.awaiting_attack_resolution();
    assert!(
        battle
            .transition(BattleFlowEvent::PostAttackHudResolved)
            .accepted
    );
    battle.update_scene_after_hud(Some(1), false, submitted);
    assert_eq!(battle.current_turn_index, 1);
    assert_eq!(battle.executed_turn_key, Some((0, 0)));
    battle.update_scene_after_hud(Some(1), false, battle.awaiting_attack_resolution());
    assert_eq!(battle.current_turn_index, 1);
}

#[test]
fn attack_observations_are_local_to_each_submission_and_battle() {
    let at = Instant::ZERO;
    let mut first = submitted_attack(at);
    first.observe_attack_submission(Some(Screen::Attack), at);
    let now = at + ATTACK_SUBMISSION_STUCK_TIMEOUT;
    let mut other = submitted_attack(now);
    other.observe_attack_submission(Some(Screen::Attack), now);
    assert!(!other.take_stuck_attack(now));
    first.observe_attack_submission(Some(Screen::Attack), now);
    assert!(first.take_stuck_attack(now));

    other.transition(BattleFlowEvent::PostAttackHudWaitStarted { at: now });
    for t in [now, now + ATTACK_SUBMISSION_STUCK_TIMEOUT] {
        other.observe_attack_submission(Some(Screen::Attack), t);
        assert!(other.awaiting_attack_resolution());
        assert!(!other.take_stuck_attack(t));
    }
    other.transition(BattleFlowEvent::PostAttackHudResolved);
    other.transition(BattleFlowEvent::AttackScreenDetected);
    let next = now + Duration::from_secs(10);
    other.transition(BattleFlowEvent::AttackCardsSubmitted { at: next });
    other.observe_attack_submission(Some(Screen::Attack), next);
    assert!(other.awaiting_attack_resolution());
    assert!(!other.take_stuck_attack(next));
}

#[test]
fn interrupted_card_screen_can_recover_only_after_another_full_interval() {
    let at = Instant::ZERO;
    for interruption in [Screen::Battle, Screen::Unknown, Screen::BattleResultBond] {
        let mut battle = submitted_attack(at);
        for (seconds, screen, recover) in [
            (1, Screen::Attack, false),
            (5, Screen::Attack, false),
            (6, interruption, false),
            (7, Screen::Attack, false),
            (8, Screen::Attack, false),
            (12, Screen::Attack, true),
        ] {
            let now = at + Duration::from_secs(seconds);
            battle.observe_attack_submission(Some(screen), now);
            assert_eq!(
                battle.take_stuck_attack(now),
                recover,
                "{interruption:?}, t={seconds}"
            );
            assert!(battle.awaiting_attack_resolution());
        }
    }
}
