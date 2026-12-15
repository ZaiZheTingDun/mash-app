//! Replay snapshots against the same state and per-input counters owned
//! by RunStatistics. Time represents the response, not the user's dwell.
use super::*;
use ApAction::*;
use ApRecoveryItem::*;
use ApRecoveryPage::*;

struct Replay {
    start: Instant,
    flow: ApRecovery,
    stream: &'static str,
}

impl Replay {
    fn new(items: &[ApRecoveryItem]) -> Self {
        let start = Instant::now();
        Self {
            start,
            stream: "active",
            flow: ApRecovery::new(
                items.to_vec(),
                Default::default(),
                Default::default(),
                Duration::from_secs(1),
                start,
            ),
        }
    }

    fn send(&mut self, ms: u64, id: u64, view: ApView) -> ApAction {
        self.flow.observe(
            self.start + Duration::from_millis(ms),
            Some(ApFrame {
                frame: SkillCursor {
                    stream_id: self.stream.into(),
                    frame_id: id,
                    decoded_at_ms: None,
                },
                view,
            }),
        )
    }

    fn missing(&mut self, ms: u64) -> ApAction {
        self.flow
            .observe(self.start + Duration::from_millis(ms), None)
    }

    fn start_copper(&mut self, remaining: u32) {
        self.flow.usage.copper = 3;
        self.flow.limits.copper = Some(3 + remaining);
        assert!(matches!(
            self.send(0, 1, page(Bottom, &[Copper])),
            Select(Copper, _)
        ));
    }
}

fn page(page: ApRecoveryPage, enabled: &[ApRecoveryItem]) -> ApView {
    let order = match page {
        Top => [Rainbow, Gold, Silver],
        Bottom => [Silver, Bronze, Copper],
    };
    ApView::List {
        page,
        rows: order
            .into_iter()
            .enumerate()
            .map(|(i, item)| ApRow {
                item,
                enabled: enabled.contains(&item),
                point: Point::new(0.29, 0.24 + i as f64 * 0.20),
            })
            .collect(),
    }
}

fn dialog(item: ApRecoveryItem, quantity: u32) -> ApView {
    ApView::Dialog {
        item,
        quantity: (quantity > 0).then_some(quantity),
        ready: true,
    }
}

fn screen(name: &str) -> ApView {
    ApView::Unknown {
        screen: Some(name.into()),
    }
}

#[test]
fn single_snapshot_contract_carries_current_templates_and_has_no_candidate_on_unreadable_frames() {
    let flow = Replay::new(&[Copper]).flow;
    let cmd = flow.request(Server::Cn);
    assert_eq!(cmd["items"]["copper"], "items/item_apple_bronze");
    assert_eq!(cmd["labelProbes"][1][0], "items/label_item_new");
    assert_eq!(cmd["labelProbes"][1][1], 1920.0);
    assert_eq!(cmd["checkExit"], false);
    let sample: ApFrame = serde_json::from_value(serde_json::json!({
        "frame":{"streamId":"s","frameId":1}, "view":"list","page":"top",
        "rows":[{"item":"gold","x":0.292,"y":0.445,"enabled":false}]
    }))
    .unwrap();
    assert!(matches!(sample.view,ApView::List{page:Top,rows} if rows.len()==1&&!rows[0].enabled));
}

#[test]
fn top_has_priority_and_quartz_requires_explicit_selection() {
    let mut r = Replay::new(&[Rainbow, Bronze, Silver, Gold]);
    assert!(matches!(
        r.send(0, 1, page(Top, &[Gold, Silver, Rainbow])),
        Select(Gold, _)
    ));
    let mut r = Replay::new(&[Gold]);
    assert!(matches!(r.send(0, 1, page(Top, &[Rainbow])), Wait));
    assert!(matches!(r.send(500, 2, page(Top, &[Rainbow])), Unavailable));
    let mut r = Replay::new(&[Rainbow]);
    assert!(matches!(
        r.send(0, 1, page(Top, &[Rainbow])),
        Select(Rainbow, _)
    ));
    assert!(matches!(r.send(1500, 2, dialog(Gold, 1)), Wait));
    assert!(matches!(r.send(2000, 3, dialog(Rainbow, 2)), Wait));
    assert!(matches!(
        r.send(2500, 4, dialog(Rainbow, 1)),
        Decide(Rainbow, 1)
    ));
}

#[test]
fn scroll_once_and_wait_for_the_real_bottom_page() {
    for ((w, h), xy) in [
        ((1920, 1080), (1520, 820)),
        ((2560, 1440), (2026, 1093)),
        ((1280, 720), (1013, 546)),
    ] {
        assert_eq!(AP_RECOVERY_SCROLLBAR_BOTTOM.to_physical(w, h), xy);
    }
    let mut r = Replay::new(&[Gold, Bronze, Copper]);
    assert!(matches!(r.send(0, 10, page(Top, &[Silver])), Wait));
    assert!(matches!(r.send(500, 11, page(Top, &[Silver])), Scroll));
    assert!(matches!(r.send(900, 10, page(Bottom, &[])), Wait));
    assert!(matches!(r.send(1500, 12, page(Top, &[Silver])), Wait));
    assert!(matches!(r.send(2500, 13, ApView::Obscured), Wait));
    assert!(matches!(
        r.send(3000, 14, page(Bottom, &[Bronze, Copper])),
        Select(Bronze, _)
    ));
}

#[test]
fn stale_frames_and_gaps_do_not_authorize_an_input_and_retry_relocates_the_row() {
    let mut r = Replay::new(&[Gold]);
    assert!(matches!(r.send(0, 1, page(Top, &[Gold])), Select(Gold, _)));
    assert!(matches!(r.send(2840, 2, page(Top, &[Gold])), Wait));
    assert!(matches!(r.send(3000, 2, page(Top, &[Gold])), Wait));
    assert!(matches!(r.send(3200, 3, page(Top, &[Gold])), Wait));
    assert!(matches!(r.missing(3400), Wait));
    assert!(matches!(r.send(3600, 4, page(Top, &[Gold])), Wait));
    let mut updated = page(Top, &[Gold]);
    if let ApView::List { rows, .. } = &mut updated {
        rows[1].point.x = 0.295;
    }
    assert!(matches!(r.send(3800,5,updated),Reselect(Gold,p) if p.x==0.295));
    assert!(matches!(r.send(7500, 6, page(Top, &[Gold])), Wait));
    assert!(matches!(r.send(8000, 7, page(Top, &[Gold])), Wait));
    assert!(matches!(r.send(8500, 8, dialog(Gold, 1)), Decide(Gold, 1)));
}

#[test]
fn progress_wrong_page_and_reconnection_retire_original_row() {
    for v in [
        dialog(Silver, 0),
        page(Bottom, &[Silver]),
        ApView::Obscured,
        page(Top, &[]),
    ] {
        let mut r = Replay::new(&[Silver]);
        assert!(matches!(
            r.send(0, 1, page(Top, &[Silver])),
            Select(Silver, _)
        ));
        assert!(matches!(r.send(300, 2, v), Wait));
        for id in 3..6 {
            assert!(matches!(r.send(id * 1500, id, page(Top, &[Silver])), Wait));
        }
    }
    let mut r = Replay::new(&[Gold]);
    assert!(matches!(r.send(0, 10, page(Top, &[Gold])), Select(Gold, _)));
    r.stream = "new";
    for id in 1..4 {
        assert!(matches!(r.send(id * 3500, id, page(Top, &[Gold])), Wait));
    }
}

#[test]
fn earlier_or_unreadable_quantity_never_defaults_to_one() {
    let mut r = Replay::new(&[Copper]);
    r.flow.wait = Duration::from_secs(4);
    r.start_copper(2);
    assert!(matches!(r.send(3000, 2, dialog(Copper, 2)), Wait));
    assert!(matches!(r.send(4100, 3, dialog(Copper, 0)), Wait));
    assert!(matches!(
        r.send(
            4500,
            4,
            ApView::Dialog {
                item: Copper,
                quantity: Some(2),
                ready: false
            }
        ),
        Wait
    ));
    assert!(matches!(
        r.send(5000, 5, dialog(Copper, 2)),
        Decide(Copper, 2)
    ));
}

#[test]
fn over_limit_cancels_then_resumes_only_after_list_returns() {
    let mut r = Replay::new(&[Copper, Bronze]);
    r.start_copper(1);
    assert!(matches!(r.send(1100, 2, dialog(Copper, 2)), Cancel(Copper)));
    assert!(matches!(r.send(1600, 3, dialog(Copper, 2)), Wait));
    assert!(matches!(
        r.send(2200, 4, page(Bottom, &[Copper, Bronze])),
        Select(Bronze, _)
    ));
    assert!(matches!(
        r.send(3300, 5, dialog(Bronze, 1)),
        Decide(Bronze, 1)
    ));
    assert!(matches!(
        r.send(4000, 6, screen("SupportSelect")),
        Confirmed(Bronze, 1)
    ));
}

#[test]
fn pending_consumption_survives_unknown_ap_again_background_battle_and_restart() {
    let mut r = Replay::new(&[Copper, Silver]);
    r.start_copper(2);
    assert!(matches!(
        r.send(1100, 2, dialog(Copper, 2)),
        Decide(Copper, 2)
    ));
    assert_eq!(r.flow.request(Server::Cn)["checkExit"], true);
    assert!(matches!(r.send(1250, 3, screen("TeamConfirm")), Wait));
    for (n, v) in [
        dialog(Copper, 2),
        screen("Unknown"),
        screen("Battle"),
        page(Top, &[Silver]),
        screen("APRecovery"),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(matches!(
            r.send(2000 + n as u64 * 500, 4 + n as u64, v),
            Wait
        ));
    }
    r.stream = "other";
    let mut stats = RunStatistics::new(None);
    stats.ap_recovery = Some(r.flow);
    r.flow = stats.ap_recovery.take().unwrap();
    assert!(matches!(r.send(6500, 1, dialog(Copper, 2)), Wait));
    let Confirmed(item, quantity) = r.send(7500, 2, screen("TeamConfirm")) else {
        panic!("expected success")
    };
    let run = BattleRunHandle::new(uuid::Uuid::new_v4(), RunnerState::Running, None);
    run.record_recovery(Copper, 3);
    run.record_recovery(item, quantity);
    assert!(matches!(r.send(8500, 3, screen("TeamConfirm")), Wait));
    let usage = run.progress_snapshot().ap_recovery_usage;
    assert_eq!(usage.copper, 5);
    let remaining = available_ap_recovery_items(&[Copper, Silver], r.flow.limits, &usage);
    assert_eq!(remaining, vec![Silver]);

    // The next visit shares this run's cap, not the previous decision.
    let mut next = Replay::new(&remaining);
    next.flow.usage = usage;
    next.flow.limits = r.flow.limits;
    assert!(matches!(
        next.send(0, 11, page(Top, &[Silver])),
        Select(Silver, _)
    ));
    assert!(matches!(
        next.send(1100, 12, dialog(Silver, 1)),
        Decide(Silver, 1)
    ));
    let other = BattleRunHandle::new(uuid::Uuid::new_v4(), RunnerState::Running, None);
    assert_eq!(other.progress_snapshot().ap_recovery_usage.copper, 0);
}

#[test]
fn unresolved_consumption_is_reported_without_repeating_the_input() {
    let mut r = Replay::new(&[Copper]);
    r.start_copper(2);
    assert!(matches!(
        r.send(1100, 2, dialog(Copper, 2)),
        Decide(Copper, 2)
    ));
    assert!(
        matches!(r.missing(20000),Unresolved(message) if message.contains('2')&&message.contains("待核实"))
    );
    assert!(matches!(r.send(21000, 3, page(Bottom, &[Copper])), Wait));
}

#[test]
fn no_evidence_after_retry_does_not_invent_depletion_or_authorize_more_taps() {
    let mut r = Replay::new(&[Gold]);
    assert!(matches!(r.send(0, 1, page(Top, &[Gold])), Select(Gold, _)));
    assert!(matches!(r.send(2500, 2, page(Top, &[Gold])), Wait));
    assert!(matches!(
        r.send(3100, 3, page(Top, &[Gold])),
        Reselect(Gold, _)
    ));
    assert!(matches!(
        r.send(5000, 4, ApView::Unknown { screen: None }),
        Wait
    ));
    let Unresolved(message) = r.missing(23000) else {
        panic!("expected unresolved")
    };
    assert!(message.contains("已补选一次") && message.contains("列表上半页"));
}

/// Feed a misleading background battle before the confirmed quest departure.
pub(in crate::runner) fn enter_after_pending_recovery(run: &BattleRunHandle) {
    let mut r = Replay::new(&[Copper]);
    r.start_copper(2);
    assert!(matches!(
        r.send(1100, 2, dialog(Copper, 2)),
        Decide(Copper, 2)
    ));
    let mut stats = RunStatistics::new(None);
    stats.ap_recovery = Some(r.flow);
    let other = RunStatistics::new(None);
    assert_eq!(other.pending_screen(), None);
    assert_eq!(stats.pending_screen(), Some(Screen::APRecovery));
    r.flow = stats.ap_recovery.take().unwrap();
    assert!(matches!(r.send(1900, 3, screen("Battle")), Wait));
    assert!(matches!(r.send(2500, 4, dialog(Copper, 2)), Wait));
    assert_eq!(run.progress_snapshot().ap_recovery_usage.copper, 0);
    let Confirmed(item, quantity) = r.send(3100, 5, screen("SupportSelect")) else {
        panic!("expected confirmed AP recovery")
    };
    run.record_recovery(item, quantity);
    assert!(matches!(r.send(3500, 6, screen("SupportSelect")), Wait));
}
