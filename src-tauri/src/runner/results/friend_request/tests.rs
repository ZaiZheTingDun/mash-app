use super::*;

fn page(request_available: bool) -> Observation {
    Observation::Page { request_available }
}

#[test]
fn reconnecting_renews_the_wait_without_sending_another_friend_request() {
    let mut progress = FriendRequestProgress::default();
    let now = Instant::now();
    assert_eq!(progress.next_action(page(true), now), NextAction::Request);
    progress.observe_screen(Screen::NetworkRetry);
    progress.observe_screen(Screen::Unknown);
    let resumed = now + BATTLE_RESULT_TAP_TIMEOUT;
    assert_eq!(progress.next_action(page(true), resumed), NextAction::Wait);
    assert_eq!(
        progress.next_action(page(true), resumed + BATTLE_RESULT_TAP_TIMEOUT),
        NextAction::TimedOut
    );
}

#[test]
fn friend_limit_dialog_is_closed_then_skipped_without_requesting_again() {
    let mut progress = FriendRequestProgress::default();
    let now = Instant::now();
    let close = Point::new(0.5, 0.78);
    assert_eq!(progress.next_action(page(true), now), NextAction::Request);
    let dialog = Observation::LimitDialog { close: Some(close) };
    assert_eq!(
        progress.next_action(dialog, now),
        NextAction::Close(close.x, close.y)
    );
    // A missed close tap retries only the dialog button, never the obscured page.
    assert_eq!(
        progress.next_action(dialog, now),
        NextAction::Close(close.x, close.y)
    );
    assert_eq!(progress.next_action(page(true), now), NextAction::Skip);
    assert_eq!(progress.next_action(page(true), now), NextAction::Skip);
    progress.observe_screen(Screen::BattleResultContinue);
    // A later quest can request a different player.
    assert_eq!(progress.next_action(page(true), now), NextAction::Request);
}

#[test]
fn existing_limit_dialog_is_handled_even_before_a_request_is_sent() {
    let mut progress = FriendRequestProgress::default();
    let now = Instant::now();
    assert_eq!(
        progress.next_action(Observation::LimitDialog { close: None }, now),
        NextAction::Wait
    );
    assert_eq!(progress.next_action(page(false), now), NextAction::Skip);
}

#[test]
fn successful_request_waits_for_departure_without_duplicate_requests() {
    let mut progress = FriendRequestProgress::default();
    let now = Instant::now();
    assert_eq!(progress.next_action(page(true), now), NextAction::Request);
    assert_eq!(progress.next_action(page(true), now), NextAction::Wait);
    progress.observe_screen(Screen::Unknown);
    assert_eq!(progress.next_action(page(true), now), NextAction::Wait);
    progress.observe_screen(Screen::BattleResultContinue);
    assert_eq!(progress.next_action(page(false), now), NextAction::Skip);
}

#[test]
fn disabled_or_unavailable_request_retries_skip_until_departure() {
    let mut progress = FriendRequestProgress::default();
    let now = Instant::now();
    assert_eq!(progress.next_action(page(false), now), NextAction::Skip);
    progress.observe_screen(Screen::Unknown);
    assert_eq!(progress.next_action(page(true), now), NextAction::Skip);
}

#[test]
fn recognition_errors_do_not_turn_into_skip_or_another_request() {
    let mut progress = FriendRequestProgress::default();
    let now = Instant::now();
    assert_eq!(
        progress.next_action(Observation::Uncertain, now),
        NextAction::Wait
    );
    assert_eq!(progress.next_action(page(true), now), NextAction::Request);
    let close = Point::new(0.5, 0.78);
    assert_eq!(
        progress.next_action(Observation::LimitDialog { close: Some(close) }, now),
        NextAction::Close(close.x, close.y)
    );
    assert_eq!(
        progress.next_action(Observation::Uncertain, now),
        NextAction::Wait
    );
    progress.observe_screen(Screen::Unknown);
    assert_eq!(progress.next_action(page(true), now), NextAction::Skip);
}

#[test]
fn waiting_closing_and_skipping_cannot_stall_indefinitely() {
    let now = Instant::now();
    for observation in [
        page(true),
        page(false),
        Observation::LimitDialog {
            close: Some(Point::new(0.5, 0.78)),
        },
        Observation::LimitDialog { close: None },
        Observation::Uncertain,
    ] {
        let mut progress = FriendRequestProgress::default();
        progress.next_action(observation, now);
        assert_eq!(
            progress.next_action(observation, now + BATTLE_RESULT_TAP_TIMEOUT),
            NextAction::TimedOut
        );
    }
}

#[test]
fn closing_and_skipping_have_time_to_recover_after_a_slow_response() {
    let mut progress = FriendRequestProgress::default();
    let now = Instant::now();
    progress.next_action(page(true), now);
    let later = now + BATTLE_RESULT_TAP_TIMEOUT;
    let close = Point::new(0.5, 0.78);
    assert_eq!(
        progress.next_action(Observation::LimitDialog { close: Some(close) }, later),
        NextAction::Close(close.x, close.y)
    );
    let closed = later + BATTLE_RESULT_TAP_TIMEOUT;
    assert_eq!(progress.next_action(page(true), closed), NextAction::Skip);
    assert_eq!(
        progress.next_action(page(true), closed + Duration::from_secs(9)),
        NextAction::Skip
    );
}
