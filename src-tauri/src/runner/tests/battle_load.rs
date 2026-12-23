use super::*;

#[test]
fn battle_load_ignores_setup_frames_during_start_grace_period() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    for (index, screen) in [
        Screen::TeamConfirm,
        Screen::TeamConfirm,
        Screen::TeamChange,
        Screen::ServantSelect,
        Screen::SupportSelect,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            battle.observe_battle_load(screen, at + Duration::from_millis(500 * index as u64), 100),
            BattleLoadGate::Waiting
        );
        assert!(matches!(
            battle.flow,
            BattleFlowState::AwaitingBattleLoad { .. }
        ));
    }
}

#[test]
fn battle_load_retries_only_after_delay_and_consecutive_team_confirm_polls() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_millis(2999), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(3), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_millis(3500), 100),
        BattleLoadGate::RetryStart { attempt: 2 }
    );
    let retry_at = at + Duration::from_millis(3500);
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at: retry_at,
    });
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, retry_at + Duration::from_secs(2), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, retry_at + Duration::from_secs(3), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(
            Screen::TeamConfirm,
            retry_at + Duration::from_millis(3500),
            100
        ),
        BattleLoadGate::RetryStart { attempt: 3 }
    );
}

#[test]
fn battle_load_unknown_and_other_screens_break_retry_confirmation() {
    for screen in [
        Screen::Unknown,
        Screen::SupportSelect,
        Screen::TeamChange,
        Screen::ServantSelect,
    ] {
        let mut battle = BattleState::new();
        let at = Instant::now();
        battle.transition(BattleFlowEvent::QuestStartTapped {
            source: BattleLoadSource::TeamConfirm,
            at,
        });
        assert_eq!(
            battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(4), 100),
            BattleLoadGate::Waiting
        );
        assert_eq!(
            battle.observe_battle_load(screen, at + Duration::from_secs(5), 100),
            if screen == Screen::Unknown {
                BattleLoadGate::SkipAnimation
            } else {
                BattleLoadGate::Waiting
            }
        );
        assert_eq!(
            battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(6), 100),
            BattleLoadGate::Waiting
        );
        assert_eq!(
            battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(7), 100),
            BattleLoadGate::RetryStart { attempt: 2 }
        );
    }
}

#[test]
fn battle_load_changed_retry_snapshot_requires_fresh_stability() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(4), 100);
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(5), 100),
        BattleLoadGate::RetryStart { attempt: 2 }
    );
    assert!(
        battle
            .transition(BattleFlowEvent::BattleLoadRetryDeferred)
            .accepted
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(6), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(7), 100),
        BattleLoadGate::RetryStart { attempt: 2 }
    );
}

#[test]
fn battle_load_limits_successful_taps_to_initial_plus_two_retries() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    for attempt in 2..=3 {
        let poll_at = at + Duration::from_secs(4 * (attempt - 1) as u64);
        assert_eq!(
            battle.observe_battle_load(Screen::TeamConfirm, poll_at, 100),
            BattleLoadGate::Waiting
        );
        assert_eq!(
            battle.observe_battle_load(
                Screen::TeamConfirm,
                poll_at + Duration::from_millis(500),
                100
            ),
            BattleLoadGate::RetryStart { attempt }
        );
        battle.transition(BattleFlowEvent::QuestStartTapped {
            source: BattleLoadSource::TeamConfirm,
            at: poll_at + Duration::from_millis(500),
        });
    }
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(12), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(13), 100),
        BattleLoadGate::StartRetriesExhausted
    );
}

#[test]
fn battle_load_timeout_counts_mixed_frames_and_survives_a_retry() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    assert_eq!(
        battle.observe_battle_load(Screen::Unknown, at + Duration::from_secs(1), 5),
        BattleLoadGate::SkipAnimation
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(4), 5),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(5), 5),
        BattleLoadGate::RetryStart { attempt: 2 }
    );
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at: at + Duration::from_secs(5),
    });
    assert_eq!(
        battle.observe_battle_load(Screen::Unknown, at + Duration::from_millis(5500), 5),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(7), 5),
        BattleLoadGate::TimedOut
    );
}

#[test]
fn battle_load_waits_through_unknown_until_battle_or_attack_arrives() {
    for (screen, flow) in [
        (Screen::Battle, BattleFlowState::BattleReady),
        (Screen::Attack, BattleFlowState::AttackScreen),
    ] {
        let mut battle = BattleState::new();
        let at = Instant::now();
        battle.transition(BattleFlowEvent::QuestStartTapped {
            source: BattleLoadSource::TeamConfirm,
            at,
        });
        for seconds in 1..4 {
            assert_eq!(
                battle.observe_battle_load(Screen::Unknown, at + Duration::from_secs(seconds), 4),
                BattleLoadGate::SkipAnimation
            );
        }
        // A destination arriving on the final allowed poll is still success.
        assert_eq!(
            battle.observe_battle_load(screen, at + Duration::from_secs(4), 4),
            BattleLoadGate::NotWaiting
        );
        assert_eq!(battle.flow, flow);
        assert_eq!(
            battle.observe_battle_load(Screen::Unknown, at + Duration::from_secs(5), 4),
            BattleLoadGate::NotWaiting
        );
    }
}

#[test]
fn battle_load_ap_recovery_releases_guard_and_allows_a_fresh_start() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    assert_eq!(
        battle.observe_battle_load(Screen::APRecovery, at + Duration::from_secs(1), 100),
        BattleLoadGate::NotWaiting
    );
    assert_eq!(battle.flow, BattleFlowState::PreBattle);
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(2), 100),
        BattleLoadGate::NotWaiting
    );
    let restarted_at = at + Duration::from_secs(3);
    assert!(
        battle
            .transition(BattleFlowEvent::QuestStartTapped {
                source: BattleLoadSource::TeamConfirm,
                at: restarted_at
            })
            .accepted
    );
    assert_eq!(
        battle.flow,
        BattleFlowState::AwaitingBattleLoad {
            source: BattleLoadSource::TeamConfirm,
            wait: BattleLoadWait::new(restarted_at)
        }
    );
}

#[test]
fn battle_load_without_intro_never_taps_skip() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    assert_eq!(
        battle.observe_battle_load(Screen::Unknown, at, 100),
        BattleLoadGate::NotWaiting
    );
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    assert_eq!(
        battle.observe_battle_load(Screen::Battle, at + Duration::from_secs(1), 100),
        BattleLoadGate::NotWaiting
    );
    assert_eq!(battle.flow, BattleFlowState::BattleReady);
    assert!(!battle.attack_animation_skip_due(Screen::Battle, false, at + Duration::from_secs(2)));
}

#[test]
fn battle_load_skips_only_unknown_frames_once_per_second_until_timeout() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    for (millis, screen, expected) in [
        (999, Screen::Unknown, BattleLoadGate::Waiting),
        (1000, Screen::TeamConfirm, BattleLoadGate::Waiting),
        (1100, Screen::Unknown, BattleLoadGate::SkipAnimation),
        (2099, Screen::Unknown, BattleLoadGate::Waiting),
        (2100, Screen::Unknown, BattleLoadGate::SkipAnimation),
        (3100, Screen::Unknown, BattleLoadGate::TimedOut),
    ] {
        assert_eq!(
            battle.observe_battle_load(screen, at + Duration::from_millis(millis), 6),
            expected
        );
    }
}

#[test]
fn battle_load_guard_is_not_active_without_a_successful_start_tap() {
    let mut battle = BattleState::new();
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, Instant::now(), 100),
        BattleLoadGate::NotWaiting
    );
    assert_eq!(battle.flow, BattleFlowState::PreBattle);
    battle.transition(BattleFlowEvent::BattleActionable);
    assert!(
        !battle
            .transition(BattleFlowEvent::QuestStartTapped {
                source: BattleLoadSource::TeamConfirm,
                at: Instant::now()
            })
            .accepted
    );
    // Settlement replaces BattleState, so the next quest starts unverified.
    battle = BattleState::new();
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, Instant::now(), 100),
        BattleLoadGate::NotWaiting
    );
}

fn repeated_battle() -> BattleState {
    let run = BattleRunHandle::new(uuid::Uuid::new_v4(), RunnerState::Running, Some(2));
    run.count_settled_round();
    run.next_battle_after_settlement(Screen::BattleResultContinue, false, |repeat| {
        assert!(repeat);
        true
    })
    .unwrap()
}

fn support_tapped(at: Instant) -> BattleFlowEvent {
    BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::SupportSelect,
        at,
    }
}

#[test]
fn repeat_skips_intro_every_second_only_after_support_selection() {
    let at = Instant::now();
    for destination in [Screen::Battle, Screen::Attack] {
        let mut battle = repeated_battle();
        for screen in [Screen::APRecovery, Screen::SupportSelect, Screen::Unknown] {
            assert_eq!(
                battle.observe_battle_load(screen, at, 10),
                BattleLoadGate::NotWaiting
            );
        }
        assert!(battle.transition(support_tapped(at)).accepted);
        for (millis, expected) in [
            (999, BattleLoadGate::Waiting),
            (1000, BattleLoadGate::SkipAnimation),
            (1999, BattleLoadGate::Waiting),
            (2000, BattleLoadGate::SkipAnimation),
        ] {
            assert_eq!(
                battle.observe_battle_load(Screen::Unknown, at + Duration::from_millis(millis), 10),
                expected
            );
        }
        for screen in [destination, Screen::Unknown] {
            assert_eq!(
                battle.observe_battle_load(screen, at + Duration::from_secs(3), 10),
                BattleLoadGate::NotWaiting
            );
        }
    }
}

#[test]
fn support_selection_releases_setup_screens_without_spending_start_retries() {
    let at = Instant::now();
    for screen in [
        Screen::SupportSelect,
        Screen::APRecovery,
        Screen::TeamConfirm,
    ] {
        let mut battle = BattleState::new();
        assert!(battle.transition(support_tapped(at)).accepted);
        let next = at + Duration::from_secs(3);
        assert_eq!(
            battle.observe_battle_load(screen, next, 10),
            BattleLoadGate::NotWaiting
        );
        assert_eq!(
            battle.observe_battle_load(Screen::Unknown, next, 10),
            BattleLoadGate::NotWaiting
        );
        if screen == Screen::TeamConfirm {
            assert_eq!(battle.flow, BattleFlowState::PreBattle);
            battle.transition(BattleFlowEvent::QuestStartTapped {
                source: BattleLoadSource::TeamConfirm,
                at: next,
            });
            assert_eq!(
                battle.flow,
                BattleFlowState::AwaitingBattleLoad {
                    source: BattleLoadSource::TeamConfirm,
                    wait: BattleLoadWait::new(next),
                }
            );
        } else {
            assert!(battle.transition(support_tapped(next)).accepted);
            assert_eq!(
                battle.observe_battle_load(Screen::Unknown, next, 10),
                BattleLoadGate::Waiting
            );
            assert_eq!(
                battle.observe_battle_load(Screen::Unknown, next + Duration::from_secs(1), 2),
                BattleLoadGate::TimedOut
            );
        }
    }
}

#[test]
fn first_run_and_manual_return_skip_intros_after_support_selection() {
    let at = Instant::now();
    let run = BattleRunHandle::new(uuid::Uuid::new_v4(), RunnerState::Running, None);
    run.count_settled_round();
    let manual = run
        .next_battle_after_settlement(Screen::SupportSelect, true, |_| unreachable!())
        .unwrap();
    for mut battle in [BattleState::new(), manual] {
        assert!(battle.transition(support_tapped(at)).accepted);
        assert_eq!(
            battle.observe_battle_load(Screen::Unknown, at + Duration::from_secs(1), 10),
            BattleLoadGate::SkipAnimation
        );
        assert_eq!(
            battle.observe_battle_load(Screen::Battle, at + Duration::from_secs(2), 10),
            BattleLoadGate::NotWaiting
        );
        assert_eq!(
            battle.observe_battle_load(Screen::Unknown, at + Duration::from_secs(2), 10),
            BattleLoadGate::NotWaiting
        );
    }
}
