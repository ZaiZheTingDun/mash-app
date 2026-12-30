use super::*;
use crate::automation_control::test_support::{drive, element, tap, Rig};
use crate::device_operation::AutomationKind;
use serde_json::{json, Value};
use std::sync::Mutex;

fn setup<'a>(
    touch: &'a mut dyn TouchBackend,
    client: &'a mut SidecarClient,
    rig: &Rig,
) -> FriendPointSummonRunner<'a> {
    FriendPointSummonRunner::new(
        touch,
        client,
        rig.control.clone(),
        (1920, 1080),
        Default::default(),
        SummonOptions::default(),
        &|_, _, _| {},
    )
}

fn frame() -> Value {
    json!({"ok":true, "width":1920, "height":1080, "jpegB64":"AA=="})
}

fn home(compare: bool) -> Vec<Value> {
    let mut replies = vec![frame(), element(false), element(false), element(true)];
    if compare {
        replies.extend([element(true), element(true)]);
    }
    replies
}

fn through_first_decision() -> Vec<Value> {
    let mut replies = home(false);
    replies.extend(home(true));
    replies.extend(home(true));
    replies.push(element(true));
    for _ in 0..2 {
        replies.extend([frame(), element(true), element(false), element(true)]);
    }
    replies
}

fn live(screen: ObservedScreen) -> [Value; 4] {
    use ObservedScreen::*;
    [Confirmation, ResultContinue100, Main, SummonShell].map(|key| element(key == screen))
}

fn poll(rig: &mut Rig) {
    rig.wait(400);
    rig.advance(400);
}

fn observe_result(runner: &mut FriendPointSummonRunner<'_>, state: ResultState) -> ResultState {
    let WorkflowState::AwaitResult(next) = runner.handle_await_result(state).unwrap() else {
        panic!("expected to keep observing this batch")
    };
    next
}

#[test]
fn first_pause_can_stop_without_capturing_a_frame() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut client = SidecarClient::scripted([]);
    let mut runner = setup(&mut touch, &mut client, &rig);
    rig.control.request_pause().unwrap();
    let result = drive(
        &mut rig,
        || runner.run(),
        |rig| {
            rig.wait_paused();
            rig.devices.begin_close();
        },
    );
    assert!(result.unwrap_err().is_cancelled());
    assert!(client.scripted_requests().is_empty());
    assert!(rig.actions().is_empty());
}

#[test]
fn each_home_request_can_stop_before_the_next_without_holding_the_reference_lock() {
    // Capture, three same-frame probes, then the title and banner comparisons.
    for request in 1..=5 {
        let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
        let mut client = SidecarClient::scripted(home(false).into_iter().chain(home(true)));
        let mut runner = setup(&mut touch, &mut client, &rig);
        assert_eq!(
            runner.observe_start(true).unwrap(),
            ObservedScreen::SummonShell
        );
        let slot = runner.home_reference.clone();
        let original = slot.lock().unwrap().clone().unwrap();
        let control = rig.control.clone();
        runner
            .sidecar
            .before_nth_reply(request, move || control.request_pause().unwrap());
        let result = drive(
            &mut rig,
            || runner.observe_start(false),
            |rig| {
                rig.wait_paused();
                let retained = slot.try_lock().expect("home slot locked during pause");
                assert!(Arc::ptr_eq(retained.as_ref().unwrap(), &original));
                rig.control.request_stop();
            },
        );
        assert!(result.unwrap_err().is_cancelled());
        let calls = client.scripted_requests();
        assert_eq!(calls.len(), 4 + request);
        assert!(calls[5..]
            .iter()
            .all(|probe| probe["imagePath"] == calls[5]["imagePath"]));
        assert!(rig.actions().is_empty());
    }
}

#[test]
fn a_new_resolution_or_missing_button_template_cannot_fall_back_to_a_tap() {
    let mut resized = frame();
    resized["width"] = json!(1280);
    let missing = json!({"errorCode":"template_load_failed","error":"missing button"});
    for (replies, expected) in [
        (vec![resized], "分辨率发生变化"),
        (
            home(true).into_iter().chain([missing]).collect(),
            "模板加载失败",
        ),
    ] {
        let (mut touch, rig) = Rig::new(AutomationKind::FriendPointSummon);
        let expected_count = 4 + replies.len();
        let mut client = SidecarClient::scripted(home(false).into_iter().chain(replies));
        let mut runner = setup(&mut touch, &mut client, &rig);
        runner.observe_start(true).unwrap();
        let error = runner.handle_verify_start(2, 1).unwrap_err();
        assert!(error.to_string().contains(expected));
        assert_eq!(client.scripted_requests().len(), expected_count);
        assert!(rig.actions().is_empty());
    }
}

#[test]
fn home_and_confirmation_each_need_two_matches_and_limit_skips_button_lookup() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut replies = through_first_decision();
    replies.extend(live(ObservedScreen::ResultContinue100));
    replies.extend(live(ObservedScreen::ResultContinue100));
    let count = replies.len();
    let mut client = SidecarClient::scripted(replies);
    let messages = Mutex::new(Vec::new());
    let progress = |_: &str, message: &str, batches| {
        messages.lock().unwrap().push((message.to_owned(), batches))
    };
    let mut runner = setup(&mut touch, &mut client, &rig);
    runner.options = serde_json::from_value(json!({"batchLimit":1})).unwrap();
    runner.progress = &progress;
    let summon = tap(Point::new(0.3, 0.5));
    let result = drive(
        &mut rig,
        || runner.run(),
        |rig| {
            poll(rig); // Record the candidate. It cannot count as a match.
            rig.wait(400);
            rig.advance(100);
            rig.wait(300);
            rig.pause();
            assert!(rig.actions().is_empty());
            rig.advance(30_000);
            rig.resume();
            rig.wait(300);
            rig.advance(300);
            poll(rig);
            rig.wait(400);
            rig.pause();
            assert_eq!(rig.actions(), [summon]);
            rig.resume();
            poll(rig);
            poll(rig);
            poll(rig);
        },
    )
    .unwrap();
    assert_eq!(result.0, "FriendPointSummonResult");
    assert!(result.1.contains("已达到设定批次"));
    assert_eq!(runner.completed_batches(), 1);
    assert_eq!(client.scripted_requests().len(), count);
    assert_eq!(rig.actions(), [summon, tap(CONFIRM_BUTTON)]);
    assert_eq!(
        messages
            .into_inner()
            .unwrap()
            .iter()
            .filter(|(_, n)| *n == 1)
            .count(),
        1
    );
}

#[test]
fn decision_retry_waits_for_active_time_without_restarting_the_result_deadline() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut replies = through_first_decision();
    for _ in 0..3 {
        replies.extend(live(ObservedScreen::Confirmation));
    }
    let count = replies.len();
    let mut client = SidecarClient::scripted(replies);
    let mut runner = setup(&mut touch, &mut client, &rig);
    let error = drive(
        &mut rig,
        || runner.run(),
        |rig| {
            for _ in 0..6 {
                poll(rig);
            }
            rig.wait(400); // 800 active milliseconds since the first decision.
            rig.pause();
            rig.advance(2_000_000);
            rig.resume();
            rig.wait(400);
            rig.advance(399);
            rig.wait(1);
            assert_eq!(rig.actions().len(), 2);
            rig.advance(1);
            rig.wait(400);
            assert_eq!(rig.actions().len(), 3);
            rig.advance(998_800);
        },
    )
    .unwrap_err();
    assert_eq!(error.screen(), "FriendPointSummonAnimation");
    assert!(error.to_string().contains("1000秒"));
    assert_eq!(client.scripted_requests().len(), count);
    assert_eq!(rig.actions()[1..], [tap(CONFIRM_BUTTON); 2]);
}

#[test]
fn interrupted_result_probes_cannot_restart_after_the_batch_deadline() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut client = SidecarClient::scripted(
        [element(false)]
            .into_iter()
            .chain(live(ObservedScreen::Unknown)),
    );
    let control = rig.control.clone();
    client.before_next_reply(move || {
        // The in-flight probe consumes the last 10 ms before the pause is acknowledged.
        control.set_test_time(ANIMATION_TIMEOUT);
        control.request_pause().unwrap();
    });
    let mut runner = setup(&mut touch, &mut client, &rig);
    let state = ResultState::new(ConfirmationOrigin::Initial, Duration::ZERO);
    rig.advance(999_990);
    let result = drive(
        &mut rig,
        || runner.handle_await_result(state),
        |rig| {
            rig.wait_paused();
            rig.resume();
        },
    );
    assert_eq!(client.scripted_requests().len(), 1);
    assert!(rig.actions().is_empty());
    let error = result.unwrap_err();
    assert_eq!(error.screen(), "FriendPointSummonAnimation");
    assert!(error.to_string().contains("1000秒"));
}

#[test]
fn skip_is_immediately_eligible_then_throttled_across_a_pause() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut client = SidecarClient::scripted((0..3).flat_map(|_| live(ObservedScreen::Unknown)));
    let mut runner = setup(&mut touch, &mut client, &rig);
    let state = ResultState::new(ConfirmationOrigin::Initial, Duration::ZERO);
    let state = observe_result(&mut runner, state);
    assert_eq!(rig.actions(), [tap(SKIP_ANIMATION_BUTTON)]);
    rig.advance(999);
    rig.control.request_pause().unwrap();
    let state = drive(
        &mut rig,
        || observe_result(&mut runner, state),
        |rig| {
            rig.wait_paused();
            rig.advance(60_000);
            rig.resume();
        },
    );
    assert_eq!(rig.actions(), [tap(SKIP_ANIMATION_BUTTON)]);
    rig.advance(1);
    observe_result(&mut runner, state);
    assert_eq!(rig.actions(), [tap(SKIP_ANIMATION_BUTTON); 2]);
}

#[test]
fn resume_discards_an_incomplete_set_of_live_probes_but_keeps_complete_evidence() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut client = SidecarClient::scripted(
        [element(true)]
            .into_iter()
            .chain(live(ObservedScreen::ResultContinue100)),
    );
    let control = rig.control.clone();
    client.before_next_reply(move || control.request_pause().unwrap());
    let mut runner = setup(&mut touch, &mut client, &rig);
    runner.options = serde_json::from_value(json!({"batchLimit":1})).unwrap();
    let mut state = ResultState::new(ConfirmationOrigin::Initial, Duration::ZERO);
    state.progress.observe(ObservedScreen::ResultContinue100);
    let step = drive(
        &mut rig,
        || runner.handle_await_result(state),
        |rig| {
            rig.wait_paused();
            rig.resume();
        },
    )
    .unwrap();
    assert!(matches!(step, WorkflowState::Finished(_)));
    assert_eq!(runner.completed_batches(), 1);
    let requests = client.scripted_requests();
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[0]["element"], requests[1]["element"]);
    assert!(rig.actions().is_empty());
}

#[test]
fn a_pause_before_skipping_or_retrying_does_not_spend_a_tap() {
    for old in [ObservedScreen::Unknown, ObservedScreen::Confirmation] {
        let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
        let mut client = SidecarClient::scripted(
            live(old)
                .into_iter()
                .chain(live(ObservedScreen::ResultContinue100)),
        );
        let control = rig.control.clone();
        client.before_nth_reply(4, move || control.request_pause().unwrap());
        let mut runner = setup(&mut touch, &mut client, &rig);
        let state = ResultState::new(ConfirmationOrigin::Initial, Duration::ZERO);
        rig.advance(1200);
        let state = drive(
            &mut rig,
            || observe_result(&mut runner, state),
            |rig| {
                rig.wait_paused();
                rig.resume();
            },
        );
        assert_eq!(state.decision_taps, 1);
        assert_eq!(state.last_skip_tap, None);
        let state = observe_result(&mut runner, state);
        assert_eq!(state.progress.result_matches, 1);
        assert!(rig.actions().is_empty());
    }
}

#[test]
fn a_missing_then_stale_continue_button_never_counts_twice_or_uses_old_coordinates() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut replies = vec![];
    for button in [
        element(false),
        element(true),
        json!({"found":true,"x":0.65,"y":0.6}),
    ] {
        replies.extend(live(ObservedScreen::ResultContinue100));
        replies.push(button);
    }
    let mut client = SidecarClient::scripted(replies);
    let mut runner = setup(&mut touch, &mut client, &rig);
    let mut state = ResultState::new(ConfirmationOrigin::Initial, Duration::ZERO);
    state.progress.observe(ObservedScreen::ResultContinue100);
    let state = observe_result(&mut runner, state);
    assert!(state.batch_counted);
    assert_eq!(runner.completed_batches(), 1);
    let control = rig.control.clone();
    runner
        .sidecar
        .before_nth_reply(5, move || control.request_pause().unwrap());
    let state = drive(
        &mut rig,
        || observe_result(&mut runner, state),
        |rig| {
            rig.wait_paused();
            rig.resume();
        },
    );
    assert!(rig.actions().is_empty());
    let next = runner.handle_await_result(state).unwrap();
    assert!(matches!(
        next,
        WorkflowState::AwaitConfirmation(ConfirmationState {
            origin: ConfirmationOrigin::Repeat,
            action_taps: 1,
            ..
        })
    ));
    assert_eq!(runner.completed_batches(), 1);
    assert_eq!(rig.actions(), [tap(Point::new(0.65, 0.6))]);
}

#[test]
fn failed_input_survives_a_late_stop_and_preserves_its_screen() {
    let (mut touch, rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut client = SidecarClient::scripted(live(ObservedScreen::Unknown));
    let mut runner = setup(&mut touch, &mut client, &rig);
    let state = ResultState::new(ConfirmationOrigin::Initial, Duration::ZERO);
    rig.fail_next();
    let error = runner.handle_await_result(state).unwrap_err();
    rig.control.request_stop();
    assert!(!error.is_cancelled());
    assert_eq!(error.screen(), "FriendPointSummonAnimation");
    assert!(error.to_string().contains("touch failed"));
    assert_eq!(rig.actions(), [tap(SKIP_ANIMATION_BUTTON)]);
}

#[test]
fn a_pause_inside_a_capacity_check_invalidates_the_pending_skip() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut replies = live(ObservedScreen::Unknown).to_vec();
    replies.extend([json!({"fullText":"概念礼装已满"}), json!({})]);
    let mut client = SidecarClient::scripted(replies);
    let mut runner = setup(&mut touch, &mut client, &rig);
    runner.options = serde_json::from_value(json!({"craftMode":"fast"})).unwrap();
    let state = ResultState::new(ConfirmationOrigin::Initial, Duration::ZERO);
    rig.advance(800);
    let state = drive(
        &mut rig,
        || observe_result(&mut runner, state),
        |rig| {
            rig.wait(400);
            rig.pause();
            rig.resume();
            poll(rig);
        },
    );
    assert_eq!(client.scripted_requests().len(), 6);
    assert_eq!(state.last_skip_tap, None);
    assert!(rig.actions().is_empty());
}

#[test]
fn repeat_retry_preserves_observations_and_only_charges_successful_taps() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut replies = vec![];
    for _ in 0..3 {
        replies.extend(live(ObservedScreen::ResultContinue100));
        replies.push(element(true));
    }
    replies.extend(live(ObservedScreen::ResultContinue100));
    let mut client = SidecarClient::scripted(replies);
    let control = rig.control.clone();
    client.before_nth_reply(5, move || control.request_pause().unwrap());
    let mut runner = setup(&mut touch, &mut client, &rig);
    let state = ConfirmationState::new(ConfirmationOrigin::Repeat, Duration::ZERO);
    rig.advance(1200);
    let WorkflowState::AwaitConfirmation(mut state) = drive(
        &mut rig,
        || runner.handle_await_confirmation(state),
        |rig| {
            rig.wait_paused();
            rig.resume();
        },
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!((state.checks, state.action_taps), (1, 1));
    assert!(rig.actions().is_empty());
    for expected in [2, 3, 3] {
        rig.advance(1200);
        let WorkflowState::AwaitConfirmation(next) =
            runner.handle_await_confirmation(state).unwrap()
        else {
            panic!()
        };
        assert_eq!(next.action_taps, expected);
        state = next;
    }
    assert_eq!(rig.actions(), [tap(Point::new(0.3, 0.5)); 2]);
    assert_eq!(client.scripted_requests().len(), 19);
}
