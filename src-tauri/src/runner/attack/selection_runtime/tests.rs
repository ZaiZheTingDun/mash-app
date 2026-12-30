use super::*;
use RetryStatus::*;

fn retry(at: Instant) -> (BattleState, RetryConfirmation) {
    let mut battle = BattleState::new();
    battle.transition(BattleFlowEvent::AttackScreenDetected);
    battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
    (battle, RetryConfirmation::new(at))
}

#[test]
fn exit_needs_two_successful_non_attack_polls_and_clears_the_interval() {
    let at = Instant::now();
    let (mut battle, mut confirmation) = retry(at);
    for (ms, screen, expected) in [
        (0, Some(Screen::Attack), Waiting),
        (300, Some(Screen::Battle), Waiting),
        (600, None, Waiting),
        (900, Some(Screen::Unknown), Waiting),
        (1200, Some(Screen::Attack), Waiting),
        (1500, Some(Screen::Unknown), Waiting),
        (1800, Some(Screen::Battle), Confirmed),
    ] {
        let now = at + Duration::from_millis(ms);
        assert_eq!(confirmation.observe(&mut battle, screen, now), expected);
    }
    let later = at + Duration::from_secs(20);
    battle.observe_attack_submission(Some(Screen::Attack), later);
    assert!(!battle.take_stuck_attack(later));
    assert!(battle.awaiting_attack_resolution());
}

#[test]
fn confirmation_timeout_preserves_only_the_last_uninterrupted_interval() {
    let at = Instant::now();
    for interruption in [Some(Screen::Unknown), Some(Screen::Battle), None] {
        let (mut battle, mut confirmation) = retry(at);
        for (seconds, screen, expected) in [
            (0, Some(Screen::Attack), Waiting),
            (1, interruption, Waiting),
            (2, Some(Screen::Attack), Waiting),
            (5, Some(Screen::Attack), TimedOut),
        ] {
            let now = at + Duration::from_secs(seconds);
            assert_eq!(confirmation.observe(&mut battle, screen, now), expected);
        }
        for (seconds, recover) in [(6, false), (7, true)] {
            let now = at + Duration::from_secs(seconds);
            battle.observe_attack_submission(Some(Screen::Attack), now);
            assert_eq!(battle.take_stuck_attack(now), recover);
        }
    }
}

#[test]
fn main_loop_rechecks_before_recovering_after_an_entire_window_on_attack() {
    let at = Instant::now();
    for screen in [Screen::Attack, Screen::Battle, Screen::Unknown] {
        let (mut battle, mut confirmation) = retry(at);
        let deadline = at + ATTACK_RETRY_CONFIRMATION_TIMEOUT;
        let attack = Some(Screen::Attack);
        assert_eq!(confirmation.observe(&mut battle, attack, at), Waiting);
        assert_eq!(
            confirmation.observe(&mut battle, attack, deadline),
            TimedOut
        );
        let next = deadline + POLL_INTERVAL;
        battle.observe_attack_submission(Some(screen), next);
        assert_eq!(battle.take_stuck_attack(next), screen == Screen::Attack);
    }
}
