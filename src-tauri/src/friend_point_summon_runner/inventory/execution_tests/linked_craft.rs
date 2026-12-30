use super::*;
use crate::automation_control::{ControlPhase, DeviceState};
use crate::automation_protocol::{ControlPublisher, Lifecycle, Phase};
use crate::commands::automation::availability;
use crate::craft_essence_enhancement_runner::tests::screen_elements;
use crate::device::availability::TestSource;

const MAIN: &[&str] = &["icon_enhancement_result", "element_enhancement_ce_stripe"];

// Run the same CE workflow as a standalone task. Only the inventory page and
// the optional return to the original summon pool belong to the parent.
fn fast_craft(consumed: bool) -> (Vec<Value>, Vec<u64>) {
    let list = [
        "button_enhancement_ce_select_ce_mark",
        "button_enhancement_ce_select_ce_desc",
    ];
    let filter = [
        list[0],
        "dialog_enhancement_ce_filter",
        "button_enhancement_ce_filter_init",
    ];
    let order = [list[0], "dialog_enhancement_ce_order"];
    let recommend = ["dialog_enhancement_ce_recommend_material"];
    let luma = |value| json!({"ok":true,"meanLuma":value});
    let mut replies = vec![json!({"page":"ce"})];
    replies.extend(screen_elements(MAIN));
    replies.extend(screen_elements(&list));
    replies.push(element(true)); // maximum grid density
    replies.extend(screen_elements(&filter));
    replies.extend([json!({"found":true,"x":0.95,"y":0.12}), element(true)]);
    replies.extend(screen_elements(&filter));
    replies.extend([0, 0, 0, 0, 255].map(luma));
    replies.extend(screen_elements(&list));
    replies.extend(screen_elements(&order));
    replies.extend(screen_elements(&order));
    replies.extend([element(true), element(false)]);
    replies.extend(screen_elements(&list));
    replies.push(json!({
        "found":true, "diagnostics":{"visibleCellCount":1,"gridCellCount":24},
        "cells":[{"row":0,"col":0,"region":{"x":0.2,"y":0.25,"w":0.1,"h":0.15},
            "level":10,"levelCap":50,"rarity":1,"limitBreaks":4,"locked":true,
            "lockScore":0.99,"artFingerprint":"aabbccdd","valid":true}]
    }));
    replies.extend(screen_elements(MAIN));
    replies.extend(screen_elements(&recommend));
    replies.extend(screen_elements(&recommend));
    replies.extend([255, 255, 0, 0, 0, 255, 0].map(luma));
    replies.push(json!({"ok":true,"meanLuma":200.0,"meanSaturation":200.0,"meanValue":200.0}));
    let mut waits = vec![850, 800, 600, 800, 800, 450, 800, 900, 800, 600, 900];
    if consumed {
        replies.extend(screen_elements(&[
            MAIN[0],
            MAIN[1],
            "button_enhancement_ready",
        ]));
        replies.push(element(true));
        replies.extend(screen_elements(&["dialog_enhancement_ce_confirm"]));
        replies.extend(screen_elements(&["element_enhancement_ce_success"]));
        replies.extend(screen_elements(MAIN));
        replies.extend(screen_elements(MAIN));
        replies.push(json!({"found":true,"level":20,"levelCap":50}));
        waits.extend([800, 900, 700, 700, 700]);
    }
    replies.extend(screen_elements(&["dialog_enhancement_ce_recommend_empty"]));
    replies.extend(screen_elements(MAIN));
    waits.push(800);
    (replies, waits)
}

#[test]
fn parent_pause_and_close_reach_both_strategies_without_releasing_the_session() {
    for mode in ["fast", "qpEfficient"] {
        let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
        let mut client = SidecarClient::scripted(
            [json!({"page":"ce"})]
                .into_iter()
                .chain(screen_elements(MAIN)),
        );
        let events = Mutex::new(Vec::new());
        let progress = |screen: &str, _: &str, batches| {
            events.lock().unwrap().push((screen.to_owned(), batches))
        };
        let mut runner = setup(&mut touch, &mut client, &rig, json!({"craftMode":mode}));
        runner.progress = &progress;
        runner.completed_batches = 2;
        let error = drive(
            &mut rig,
            || runner.cleanup(Some(Capacity::CraftEssences)),
            |rig| {
                rig.wait(850);
                rig.pause();
                rig.advance(10_000);
                assert!(rig.devices.begin_close());
            },
        )
        .unwrap_err();
        assert!(error.is_cancelled());
        assert_eq!(
            events.into_inner().unwrap(),
            [
                ("Inventory".to_owned(), 2),
                ("Crafting".to_owned(), 2),
                ("Crafting".to_owned(), 2),
            ]
        );
        assert_eq!(
            client.scripted_requests().len(),
            1 + screen_elements(MAIN).len()
        );
        assert_eq!(rig.actions().len(), 1);
    }
}

#[test]
fn linked_craft_reports_the_strategy_once_even_when_the_first_probe_fails() {
    for (mode, message) in [
        ("fast", "丸子制作自动化已启动（快速策略）"),
        ("qpEfficient", "丸子制作自动化已启动（节省 QP 策略）"),
    ] {
        for cleanup_only in [true, false] {
            let (mut touch, rig) = Rig::new(AutomationKind::FriendPointSummon);
            let mut client = SidecarClient::scripted([
                json!({"page":"ce"}),
                json!({"errorCode":"template_load_failed","templateKey":"broken","error":"missing CE template"}),
            ]);
            let events = Mutex::new(Vec::new());
            let progress = |screen: &str, message: &str, batches| {
                if screen == "Crafting" {
                    events.lock().unwrap().push((message.to_owned(), batches));
                }
            };
            let mut runner = setup(
                &mut touch,
                &mut client,
                &rig,
                json!({"cleanupOnly":cleanup_only,"craftMode":mode}),
            );
            runner.progress = &progress;
            let batches = if cleanup_only { 0 } else { 2 };
            runner.completed_batches = batches;
            let failure = runner
                .cleanup((!cleanup_only).then_some(Capacity::CraftEssences))
                .unwrap_err();
            assert!(failure.to_string().contains("missing CE template"));
            assert_eq!(
                events.into_inner().unwrap(),
                [(message.to_owned(), batches)]
            );
        }
    }
}

#[test]
fn failed_craft_propagates_the_original_failure_without_returning_to_the_pool() {
    let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
    let mut client = SidecarClient::scripted([
        full_ce(),
        full_ce(),
        json!({"page":"ce"}),
        json!({"errorCode":"template_load_failed","templateKey":"broken","error":"missing CE template"}),
    ]);
    let mut runner = setup(&mut touch, &mut client, &rig, json!({"craftMode":"fast"}));
    let failure = drive(
        &mut rig,
        || runner.handle_capacity(),
        |rig| {
            pass(rig, 400);
            pass(rig, 1100);
        },
    )
    .unwrap_err();
    assert!(failure.to_string().contains("missing CE template"));
    assert_eq!(client.scripted_requests().len(), 4);
    assert_eq!(rig.actions().len(), 1);
}

fn interrupt_craft(rig: &mut Rig, source: &TestSource, first_wait: u64) {
    rig.wait(first_wait);
    source.report(Some(false));
    rig.wait_paused();
    assert_eq!(rig.control.snapshot().device, DeviceState::Unavailable);
    rig.advance(10_000);
    source.report(Some(true));
    let held = rig.control.snapshot();
    assert_eq!(held.phase, ControlPhase::Paused);
    assert_eq!(held.device, DeviceState::AwaitingResume);
    assert!(!held.manual_pause);
    assert_eq!(source.counts(), (1, 0));
}

#[test]
fn standalone_cleanup_finishes_without_summoning_even_when_nothing_was_consumed() {
    for consumed in [true, false] {
        let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
        let source = TestSource::new(Some(true));
        let watch = availability::bind(source.availability(), &rig.control);
        let publisher = ControlPublisher::default();
        let binding = publisher.bind(AutomationKind::FriendPointSummon, rig.control.clone());
        let summon = publisher.snapshot().active.unwrap();
        let (replies, waits) = fast_craft(consumed);
        let count = replies.len();
        let mut client = SidecarClient::scripted(replies);
        let mut runner = setup(
            &mut touch,
            &mut client,
            &rig,
            json!({"cleanupOnly":true,"craftMode":"fast"}),
        );
        let (screen, _) = drive(
            &mut rig,
            || runner.run(),
            |rig| {
                if consumed {
                    interrupt_craft(rig, &source, waits[0]);
                    let resumed = publisher
                        .sample(
                            &summon,
                            binding.id(),
                            Lifecycle::Running,
                            &binding,
                            Some(false),
                        )
                        .unwrap()
                        .active
                        .unwrap();
                    assert_eq!(resumed.kind, AutomationKind::FriendPointSummon);
                    assert_eq!(resumed.run_id, summon.run_id);
                    assert_eq!(resumed.phase, Phase::Running);
                }
                for ms in waits {
                    pass(rig, ms);
                }
            },
        )
        .unwrap();
        assert_eq!(screen, "Inventory");
        assert_eq!(runner.completed_batches(), 0);
        assert_eq!(client.scripted_requests().len(), count);
        drop(watch);
        assert_eq!(source.counts(), (1, 1));
    }
}

#[test]
fn only_successful_uninterrupted_capacity_cleanup_can_return_to_the_same_pool() {
    enum Pause {
        Manual,
        Device,
    }

    for (consumed, stop, pause) in [
        (false, false, None),
        (true, true, None),
        (true, false, None),
        (true, false, Some(Pause::Manual)),
        (true, false, Some(Pause::Device)),
        (true, true, Some(Pause::Device)),
    ] {
        let (mut touch, mut rig) = Rig::new(AutomationKind::FriendPointSummon);
        let source = TestSource::new(Some(true));
        let watch = availability::bind(source.availability(), &rig.control);
        let publisher = ControlPublisher::default();
        let binding = publisher.bind(AutomationKind::FriendPointSummon, rig.control.clone());
        let summon = publisher.snapshot().active.unwrap();
        let sample = |paused| {
            publisher
                .sample(&summon, binding.id(), Lifecycle::Running, &binding, paused)
                .unwrap()
                .active
                .unwrap()
        };
        let (craft, waits) = fast_craft(consumed);
        let mut replies = vec![full_ce(), full_ce()];
        replies.extend(craft);
        let craft_requests = replies.len();
        replies.extend(pool(0.05, true));
        replies.extend([full_ce(), full_ce()]);
        let mut client = SidecarClient::scripted(replies);
        let control = rig.control.clone();
        let progress = |screen: &str, message: &str, batches| {
            assert_eq!(batches, 2);
            if stop && screen == "Crafting" && message.contains("丸子制作结束") {
                control.request_stop();
            }
        };
        let mut runner = setup(&mut touch, &mut client, &rig, json!({"craftMode":"fast"}));
        runner.progress = &progress;
        runner.completed_batches = 2;
        *runner.home_reference.lock().unwrap() = Some(Arc::new(HomeReference {
            frame: tempfile::NamedTempFile::new().unwrap(),
            size: (1920, 1080),
        }));
        let result = drive(
            &mut rig,
            || runner.handle_capacity(),
            |rig| {
                pass(rig, 400);
                pass(rig, 1100);
                if let Some(reason) = pause {
                    // The first wait inside the child still belongs to the summon run.
                    match reason {
                        Pause::Manual => {
                            rig.wait(waits[0]);
                            sample(Some(true));
                            rig.wait_paused();
                            rig.advance(10_000);
                        }
                        Pause::Device => interrupt_craft(rig, &source, waits[0]),
                    }
                    let paused = sample(None);
                    assert_eq!(paused.kind, AutomationKind::FriendPointSummon);
                    assert_eq!(paused.run_id, summon.run_id);
                    assert_eq!(paused.phase, Phase::Paused);
                    assert_eq!(paused.manual_pause, matches!(reason, Pause::Manual));
                    assert_eq!(sample(Some(false)).phase, Phase::Running);
                }
                for ms in waits {
                    pass(rig, ms);
                }
            },
        );
        assert_eq!(runner.completed_batches(), 2);
        if consumed && !stop {
            assert_eq!(sample(None).run_id, summon.run_id);
            assert!(matches!(
                result.unwrap(),
                Some(WorkflowState::VerifyStart {
                    checks: 0,
                    stable_matches: 0
                })
            ));
            let repeated = drive(&mut rig, || runner.handle_capacity(), |rig| pass(rig, 400));
            assert!(repeated.unwrap_err().to_string().contains("同一仓库"));
            assert_eq!(runner.cleaned, [Capacity::CraftEssences]);
            runner.progress = &|_, _, _| {};
            runner.complete_batch();
            assert!(runner.cleaned.is_empty());
        } else {
            let error = result.unwrap_err();
            if stop {
                assert!(error.is_cancelled());
            } else {
                assert!(error.to_string().contains("未能消耗礼装"));
            }
            assert_eq!(client.scripted_requests().len(), craft_requests);
        }
        drop(watch);
        assert_eq!(source.counts(), (1, 1));
    }
}
