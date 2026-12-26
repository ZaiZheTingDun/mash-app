use super::*;

#[test]
fn network_retry_targets_the_right_button_at_most_once_every_three_seconds() {
    let mut retry = super::engine::NetworkRetryState::default();
    let now = Instant::now();
    let point = retry.target(now, None).unwrap().unwrap();
    let (tap_x, tap_y) = point.to_physical(1920, 1080);
    assert!((1060..1456).contains(&tap_x) && (800..890).contains(&tap_y));
    retry.record_tap(now);
    assert!(retry
        .target(now + Duration::from_millis(2999), None)
        .unwrap()
        .is_none());
    assert!(retry
        .target(now + Duration::from_secs(3), None)
        .unwrap()
        .is_some());
}

#[test]
fn network_retry_counts_taps_not_polls_and_waits_for_the_last_result() {
    let mut retry = super::engine::NetworkRetryState::default();
    let limit = std::num::NonZeroU32::new(2);
    let now = Instant::now();
    let interval = Duration::from_secs(3);
    for tap_time in [now, now + interval] {
        for _ in 0..5 {
            assert!(retry.target(tap_time, limit).unwrap().is_some());
        }
        retry.record_tap(tap_time);
        retry.observe_screen(Screen::Unknown);
        assert!(retry
            .target(tap_time + Duration::from_secs(2), limit)
            .unwrap()
            .is_none());
    }
    let next = now + interval * 2;
    assert!(retry.target(next, limit).unwrap_err().contains("2 次"));
    assert!(retry.target(next, None).unwrap().is_some());
    retry.observe_screen(Screen::Battle);
    assert!(retry.target(next, limit).unwrap().is_some());
}

#[test]
fn network_retry_recovery_resets_limit_without_bypassing_cooldown() {
    let mut retry = super::engine::NetworkRetryState::default();
    let limit = std::num::NonZeroU32::new(1);
    let now = Instant::now();
    retry.record_tap(now);
    retry.observe_screen(Screen::SupportSelect);
    assert!(retry.target(now, limit).unwrap().is_none());
    assert!(retry
        .target(now + Duration::from_secs(3), limit)
        .unwrap()
        .is_some());
}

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
    let started_at = Instant::now();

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
        BattleFlowState::AwaitingAttackResolution { started_at }
    );
    assert!(battle.awaiting_attack_resolution());
    assert_eq!(battle.attack_submission_started_at(), Some(started_at));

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
    let at = Instant::now();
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
    let at = Instant::now();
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
    let at = Instant::now();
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
    let at = Instant::now();
    let mut battle = BattleState::new();
    battle.transition(BattleFlowEvent::AttackScreenDetected);
    battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
    assert!(!battle.attack_animation_skip_due(Screen::Attack, false, at + Duration::from_secs(1)));
    assert_eq!(battle.attack_submission_started_at(), Some(at));
    assert!(battle.attack_animation_skip_due(Screen::Battle, false, at + Duration::from_secs(2)));
    battle.transition(BattleFlowEvent::BattleActionable);
    assert!(!battle.attack_animation_skip_due(Screen::Unknown, false, at + Duration::from_secs(3)));
}

#[test]
fn battle_flow_rejects_attack_submission_outside_attack_screen() {
    let mut battle = BattleState::new();

    let rejected = battle.transition(BattleFlowEvent::AttackCardsSubmitted { at: Instant::now() });

    assert!(!rejected.accepted);
    assert_eq!(rejected.previous, BattleFlowState::PreBattle);
    assert_eq!(rejected.next, BattleFlowState::PreBattle);
    assert_eq!(battle.flow, BattleFlowState::PreBattle);
}

#[test]
fn battle_flow_attack_wait_timeout_returns_to_battle_ready() {
    let mut battle = BattleState::new();
    let started_at = Instant::now();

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
    let now = Instant::now();
    let gate = attack_screen_wait_gate(None, now, ATTACK_SCREEN_WAIT_TIMEOUT);

    assert_eq!(gate, AttackScreenWaitGate::NotWaiting);
}

#[test]
fn attack_screen_wait_gate_suppresses_duplicate_attack_tap_before_timeout() {
    let started_at = Instant::now();
    let now = started_at + ATTACK_SCREEN_WAIT_TIMEOUT - Duration::from_millis(1);
    let gate = attack_screen_wait_gate(Some(started_at), now, ATTACK_SCREEN_WAIT_TIMEOUT);

    assert_eq!(gate, AttackScreenWaitGate::Waiting);
}

#[test]
fn attack_screen_wait_gate_recovers_after_timeout() {
    let started_at = Instant::now();
    let now = started_at + ATTACK_SCREEN_WAIT_TIMEOUT;
    let gate = attack_screen_wait_gate(Some(started_at), now, ATTACK_SCREEN_WAIT_TIMEOUT);

    assert_eq!(gate, AttackScreenWaitGate::TimedOut);
}

#[test]
fn attack_submission_wait_gate_ignores_non_submission_states() {
    let now = Instant::now();
    let gate = attack_submission_wait_gate(None, now, ATTACK_SUBMISSION_STUCK_TIMEOUT);

    assert_eq!(gate, AttackSubmissionWaitGate::NotWaiting);
}

#[test]
fn attack_submission_wait_gate_keeps_waiting_before_stuck_timeout() {
    let started_at = Instant::now();
    let now = started_at + ATTACK_SUBMISSION_STUCK_TIMEOUT - Duration::from_millis(1);
    let gate = attack_submission_wait_gate(Some(started_at), now, ATTACK_SUBMISSION_STUCK_TIMEOUT);

    assert_eq!(gate, AttackSubmissionWaitGate::Waiting);
}

#[test]
fn attack_submission_wait_gate_recovers_when_attack_screen_stays_visible() {
    let started_at = Instant::now();
    let now = started_at + ATTACK_SUBMISSION_STUCK_TIMEOUT;
    let gate = attack_submission_wait_gate(Some(started_at), now, ATTACK_SUBMISSION_STUCK_TIMEOUT);

    assert_eq!(gate, AttackSubmissionWaitGate::TimedOut);
}
