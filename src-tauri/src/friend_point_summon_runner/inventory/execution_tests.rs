use super::*;
use crate::automation_control::test_support::{drive, element, tap, Action, Rig};
use crate::device_operation::AutomationKind;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

mod linked_craft;

fn setup<'a>(
    touch: &'a mut dyn TouchBackend,
    client: &'a mut SidecarClient,
    rig: &Rig,
    options: Value,
) -> FriendPointSummonRunner<'a> {
    let options: SummonOptions = serde_json::from_value(options).unwrap();
    options.validate().unwrap();
    FriendPointSummonRunner::new(
        touch,
        client,
        rig.control.clone(),
        (1920, 1080),
        Default::default(),
        options,
        &|_, _, _| {},
    )
}

fn pass(rig: &mut Rig, ms: u64) {
    rig.wait(ms);
    rig.advance(ms);
}

fn full_ce() -> Value {
    json!({
        "fullText":"概念礼装已满",
        "fragments":[{"text":"概念礼装强化", "ocrConfidence":1.0,
                      "region":{"x":0.65,"y":0.65,"w":0.1,"h":0.1}}]
    })
}

#[test]
fn result_checks_capacity_from_800ms_and_throttles_for_three_active_seconds() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let shell = [
        element(false),
        element(false),
        element(false),
        element(true),
    ];
    let mut client = SidecarClient::scripted(
        shell
            .clone()
            .into_iter()
            .chain(shell)
            .chain([json!({}), json!({})]),
    );
    let mut runner = setup(&mut touch, &mut client, &rig, json!({"craftMode":"fast"}));
    let state = ResultState::new(ConfirmationOrigin::Initial, runner.now());
    rig.advance(799);
    let WorkflowState::AwaitResult(state) = runner.handle_await_result(state).unwrap() else {
        panic!()
    };
    assert_eq!(runner.sidecar().scripted_requests().len(), 4);
    rig.advance(1);
    runner.handle_await_result(state).unwrap();
    assert_eq!(runner.sidecar().scripted_requests().len(), 9);
    drive(
        &mut rig,
        || runner.wait(Duration::from_millis(2999)),
        |rig| {
            rig.wait(2999);
            rig.pause();
            rig.advance(10_000);
            rig.resume();
            pass(rig, 2999);
        },
    )
    .unwrap();
    assert!(runner.handle_capacity().unwrap().is_none());
    assert_eq!(runner.sidecar().scripted_requests().len(), 9);
    rig.advance(1);
    assert!(runner.handle_capacity().unwrap().is_none());
    assert_eq!(runner.sidecar().scripted_requests().len(), 10);
    assert!(rig.actions().is_empty());
}

#[test]
fn capacity_requires_both_frames_and_the_authorized_category_across_a_pause() {
    for (second, error) in [
        (full_ce(), None),
        (
            json!({"fullText":"从者已满"}),
            Some("本次未启用对应满仓类别的清理"),
        ),
    ] {
        let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
        let mut client = SidecarClient::scripted([json!({"fullText":"从者已满"}), second]);
        let mut runner = setup(&mut touch, &mut client, &rig, json!({"craftMode":"fast"}));
        let result = drive(
            &mut rig,
            || runner.handle_capacity(),
            |rig| {
                rig.wait(400);
                rig.advance(100);
                rig.wait(300);
                rig.pause();
                rig.advance(10_000);
                rig.resume();
                pass(rig, 300);
            },
        );
        if let Some(message) = error {
            assert!(result.unwrap_err().to_string().contains(message));
        } else {
            assert!(result.unwrap().is_none());
        }
        assert_eq!(client.scripted_requests().len(), 2);
        assert!(rig.actions().is_empty());
    }
}

#[test]
fn navigation_preserves_one_deadline_and_progress_across_pages_and_a_long_pause() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let unknown = json!({"page":"unknown"});
    let mut client = SidecarClient::scripted([
        unknown.clone(),
        unknown.clone(),
        json!({"page":"notice", "button":{"x":0.5,"y":0.7}}),
        unknown.clone(),
        unknown,
    ]);
    let messages = Mutex::new(Vec::new());
    let progress =
        |_: &str, message: &str, _: u32| messages.lock().unwrap().push(message.to_owned());
    let mut runner = setup(&mut touch, &mut client, &rig, json!({"craftMode":"fast"}));
    runner.progress = &progress;
    let result = drive(
        &mut rig,
        || runner.navigate("ce"),
        |rig| {
            rig.wait(300);
            rig.advance(10_000);
            rig.wait(300);
            rig.advance(300);
            rig.wait(1200);
            rig.advance(78_700);
            rig.wait(300);
            rig.pause();
            rig.advance(120_000);
            rig.resume();
            rig.wait(300);
            rig.advance(900);
            pass(rig, 100);
        },
    );
    assert!(result.unwrap_err().to_string().contains("前往概念礼装强化"));
    assert_eq!(
        messages
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.contains("仍在等待"))
            .count(),
        1
    );
    assert_eq!(client.scripted_requests().len(), 5);
    assert_eq!(rig.actions(), [tap(Point::new(0.5, 0.7))]);
}

fn pool(arrow: f64, original: bool) -> Vec<Value> {
    let mut replies = vec![
        json!({"page":"pool", "button":{"x":arrow,"y":0.5}}),
        json!({"ok":true,"width":1920,"height":1080,"jpegB64":"AA=="}),
        element(false),
        element(false),
        element(true),
        element(original),
    ];
    if original {
        replies.push(element(true));
    }
    replies
}

#[test]
fn interrupted_pool_observation_cannot_restart_after_the_navigation_deadline() {
    // Interrupt the capture, a same-frame probe, or the first home comparison.
    for in_flight in [2, 3, 6] {
        let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
        let mut client = SidecarClient::scripted(
            [json!({"page":"unknown"})]
                .into_iter()
                .chain(pool(0.03, true).into_iter().take(in_flight))
                .chain(pool(0.04, true).into_iter().skip(1)),
        );
        let control = rig.control.clone();
        client.before_nth_reply(1 + in_flight, move || {
            control.set_test_time(NAVIGATION_TIMEOUT);
            control.request_pause().unwrap();
        });
        let mut runner = setup(&mut touch, &mut client, &rig, json!({"craftMode":"fast"}));
        *runner.home_reference.lock().unwrap() = Some(Arc::new(HomeReference {
            frame: tempfile::NamedTempFile::new().unwrap(),
            size: (1920, 1080),
        }));
        let result = drive(
            &mut rig,
            || runner.navigate("pool"),
            |rig| {
                rig.wait(300);
                rig.advance(89_990);
                rig.wait_paused();
                rig.resume();
            },
        );
        assert_eq!(client.scripted_requests().len(), 1 + in_flight);
        assert!(rig.actions().is_empty());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("返回本次启动的友情池"));
    }
}

#[test]
fn paused_return_rechecks_the_banner_and_uses_only_the_new_arrow() {
    // Resume mid-comparison or just before the old arrow would be tapped.
    for first_region_matches in [true, false] {
        let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
        let mut client = SidecarClient::scripted(
            pool(0.03, first_region_matches)
                .into_iter()
                .take(6)
                .chain(pool(0.04, false))
                .chain(pool(0.05, true)),
        );
        let control = rig.control.clone();
        client.before_nth_reply(6, move || control.request_pause().unwrap());
        let mut runner = setup(&mut touch, &mut client, &rig, json!({"craftMode":"fast"}));
        *runner.home_reference.lock().unwrap() = Some(Arc::new(HomeReference {
            frame: tempfile::NamedTempFile::new().unwrap(),
            size: (1920, 1080),
        }));
        drive(
            &mut rig,
            || runner.navigate("pool"),
            |rig| {
                rig.wait_paused();
                assert!(rig.actions().is_empty());
                rig.advance(100_000);
                rig.resume();
                pass(rig, 1200);
            },
        )
        .unwrap();
        assert_eq!(rig.actions(), [tap(Point::new(0.04, 0.5))]);
        assert_eq!(client.scripted_requests().len(), 19);
    }
}

fn ember_sale() -> Vec<Value> {
    let stars = [false, true, false, false, false];
    let classes = [false; 15];
    vec![
        json!({"page":"sale"}),
        json!({"page":"sale","clear":true,"button":{"x":0.5,"y":0.8}}),
        json!({"page":"filter","stars":stars,"thumb":0.2}),
        json!({"page":"filter","stars":[false,false,false,false,false],"classes":classes}),
        json!({"page":"filter","stars":stars,"classes":classes,"thumb":0.2}),
        json!({"page":"filter","kinds":[false,false,false],"kindY":0.5}),
        json!({"page":"filter","kinds":[false,true,false]}),
        json!({"page":"sale","filtered":true,"clear":true}),
    ]
}

fn before_drag(rig: &mut Rig) {
    for ms in [550, 400, 160, 400, 400] {
        pass(rig, ms);
    }
    rig.wait(750);
}

#[test]
fn a_stop_during_drag_does_not_read_the_selection_or_press_decide() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut client = SidecarClient::scripted(ember_sale());
    let mut runner = setup(
        &mut touch,
        &mut client,
        &rig,
        json!({"cleanupOnly":true,"emberStars":[2]}),
    );
    let result = drive(
        &mut rig,
        || runner.run(),
        |rig| {
            before_drag(rig);
            let stop = rig.control.clone();
            rig.during_next(move || stop.request_stop());
            rig.advance(750);
        },
    );
    assert!(result.unwrap_err().is_cancelled());
    assert_eq!(rig.actions().last(), Some(&Action::Drag));
    assert_eq!(client.scripted_requests().len(), 8);
}

#[test]
fn paused_sale_rechecks_selection_and_warnings_and_never_resubmits_a_stuck_dialog() {
    for warning in [true, false] {
        let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
        let mut replies = ember_sale();
        let confirm = json!({"page":"confirm","warning":false,"gold":false});
        replies.extend([
            json!({"page":"sale","filtered":true,"selected":true,"decide":{"x":0.9,"y":0.8}}),
            confirm.clone(),
            json!({"page":"confirm","warning":warning,"gold":false}),
        ]);
        if !warning {
            replies.extend(vec![confirm; 40]);
        }
        let count = replies.len();
        let mut client = SidecarClient::scripted(replies);
        let mut runner = setup(
            &mut touch,
            &mut client,
            &rig,
            json!({"cleanupOnly":true,"emberStars":[2]}),
        );
        let final_button = tap(runner.centered(if warning { -300. } else { 300. }, 936.));
        let result = drive(
            &mut rig,
            || runner.run(),
            |rig| {
                before_drag(rig);
                let pause = rig.control.clone();
                rig.during_next(move || pause.request_pause().unwrap());
                rig.advance(750);
                rig.wait_paused();
                assert_eq!(rig.actions().last(), Some(&Action::Drag));
                rig.advance(5000);
                rig.resume();
                pass(rig, 550);
                pass(rig, 600);
                rig.wait(180);
                rig.pause();
                rig.advance(5000);
                rig.resume();
                pass(rig, 180);
                rig.wait(500);
                assert_eq!(rig.actions().last(), Some(&final_button));
                if !warning {
                    rig.pause();
                    rig.advance(5000);
                    rig.resume();
                    rig.wait(500);
                }
                rig.advance(500);
                if !warning {
                    for _ in 0..40 {
                        pass(rig, 400);
                    }
                }
            },
        );
        let message = if warning {
            "变还警告"
        } else {
            "已提交变还"
        };
        assert!(result.unwrap_err().to_string().contains(message));
        assert_eq!(client.scripted_requests().len(), count);
        let actions = rig.actions();
        let start = actions.iter().position(|a| *a == Action::Drag).unwrap();
        assert_eq!(
            &actions[start..],
            [Action::Drag, tap(Point::new(0.9, 0.8)), final_button]
        );
    }
}

#[test]
fn sale_checks_stop_at_fifteen_even_with_a_pause() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut client = SidecarClient::scripted(vec![json!({"page":"unknown"}); 15]);
    let mut runner = setup(
        &mut touch,
        &mut client,
        &rig,
        json!({"cleanupOnly":true,"sellServants":true}),
    );
    let result = drive(
        &mut rig,
        || runner.wait_inventory("从者变还列表", |v| v.page == "sale"),
        |rig| {
            for i in 0..15 {
                rig.wait(300);
                if i == 10 {
                    rig.pause();
                    rig.advance(8000);
                    rig.resume();
                    rig.wait(300);
                }
                rig.advance(300);
            }
        },
    );
    assert!(result.unwrap_err().to_string().contains("从者变还列表"));
    assert_eq!(client.scripted_requests().len(), 15);
    assert!(rig.actions().is_empty());
}
