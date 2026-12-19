use super::*;

struct Clock<F> {
    scene: F,
    start: Instant,
    ms: u64,
    latency: u64,
    cancel_at: u64,
    taps: Vec<u64>,
}

fn clock(scene: impl Fn(u64) -> Option<Frame>) -> Clock<impl Fn(u64) -> Option<Frame>> {
    Clock {
        scene,
        start: Instant::now(),
        ms: 0,
        latency: 0,
        cancel_at: u64::MAX,
        taps: vec![],
    }
}

impl<F: Fn(u64) -> Option<Frame>> PanelIo for Clock<F> {
    fn now(&self) -> Instant {
        self.start + Duration::from_millis(self.ms)
    }
    fn cancelled(&self) -> bool {
        self.ms >= self.cancel_at
    }
    fn wait(&mut self, delay: Duration) {
        self.ms += delay.as_millis() as u64;
    }
    fn read_panel(&mut self, remaining: Duration) -> AutomationResult<Frame> {
        let f = (self.scene)(self.ms);
        let budget = remaining.as_millis() as u64;
        if self.latency >= budget {
            self.ms += budget;
            return Err("sidecar response timeout".into());
        }
        self.ms += self.latency;
        f.ok_or_else(|| "no frame available".into())
    }
    fn toggle(&mut self) {
        assert!(!self.cancelled());
        self.taps.push(self.ms);
    }
}

pub(in super::super) fn hud(ms: u64, open: bool) -> Frame {
    Frame {
        stream_id: Some("session".into()),
        frame_id: Some(ms),
        master_panel: Some(open),
        menu: Some(true),
        attack: Some(true),
        target: Some(false),
        order_change: Some(false),
        dialog: Some(SkillUseDialogProbe {
            found: false,
            score: 0.,
            mean_luma: 0.,
            region: None,
            error: None,
        }),
    }
}

const TARGET: SkillPostTapExpectation = SkillPostTapExpectation::TargetPicker;

#[test]
fn ready_or_slow_panel_never_gets_toggled_closed() {
    for delay in [0, 900, 4200] {
        let mut game = clock(|ms| {
            let mut f = hud(ms, ms >= delay);
            if ms > 0 && ms < delay {
                f.master_panel = None;
            }
            Some(f)
        });
        assert!(matches!(
            prepare(&mut game, None, TARGET).unwrap(),
            Panel::Ready(_)
        ));
        assert_eq!(game.ms, delay);
        assert_eq!(game.taps.len(), usize::from(delay > 0));
    }
}

#[test]
fn late_closed_result_cannot_reverse_a_panel_which_opened_during_the_probe() {
    let mut game = clock(|ms| Some(hud(ms, ms >= 4000)));
    game.latency = 600;
    let panel = match prepare(&mut game, None, TARGET).unwrap() {
        Panel::MissedToggle(frame) => {
            prepare(&mut game, Some((Check::AfterToggle, frame)), TARGET).unwrap()
        }
        other => other,
    };
    assert!(matches!(panel, Panel::Ready(_)));
    assert_eq!(game.taps.len(), 1);
}

#[test]
fn a_slow_probe_still_recovers_a_lost_toggle_once() {
    for delay in [299, 300, 350, 600] {
        let mut game = clock(|ms| Some(hud(ms, false)));
        game.latency = delay;
        let Panel::MissedToggle(frame) = prepare(&mut game, None, TARGET).unwrap() else {
            panic!("lost toggle was not retried at {delay}ms");
        };
        assert!(game.ms >= game.taps[0] + 3000);
        assert!(matches!(
            prepare(&mut game, Some((Check::AfterToggle, frame)), TARGET).unwrap(),
            Panel::Unavailable(_)
        ));
        assert_eq!(game.taps.len(), 2);
    }
}

#[test]
fn cancellation_during_probe_and_expired_response_never_authorize_an_input() {
    for (delay, cancel) in [(350, 2400), (15_100, u64::MAX)] {
        let mut game = clock(|ms| Some(hud(ms, false)));
        game.latency = delay;
        game.cancel_at = cancel;
        let result = prepare(&mut game, None, TARGET).unwrap();
        assert!(matches!(result, Panel::Unavailable(_)));
        assert_eq!(game.taps.len(), usize::from(delay < 15000));
    }
}

#[test]
fn no_retry_with_unavailable_frozen_or_disconnected_evidence() {
    for condition in [
        "missing",
        "frozen",
        "reconnect",
        "sliding",
        "unknown",
        "obscured",
    ] {
        let mut game = clock(|ms| {
            let mut f = hud(ms, false);
            match condition {
                "missing" => return None,
                "frozen" => f.frame_id = Some(0),
                "reconnect" => f.stream_id = Some("other".to_string()),
                "sliding" => f.master_panel = None,
                "unknown" => f.order_change = None,
                "obscured" => f.order_change = Some(true),
                _ => unreachable!(),
            }
            Some(f)
        });
        let result = prepare(&mut game, Some((Check::AfterIcon, hud(0, true))), TARGET).unwrap();
        assert!(matches!(result, Panel::Unavailable(_)), "{condition}");
        assert!(game.taps.is_empty());
    }
}

#[test]
fn missing_and_duplicate_frames_interrupt_the_pair_required_for_a_retry() {
    for missing in [true, false] {
        let mut game = clock(|ms| match ms {
            600 if missing => None,
            600 => Some(hud(300, true)),
            _ => Some(hud(ms, true)),
        });
        assert!(matches!(
            prepare(&mut game, Some((Check::AfterIcon, hud(0, true))), TARGET).unwrap(),
            Panel::Ready(_)
        ));
        assert_eq!(game.ms, 1200);
    }
}

#[test]
fn late_picker_before_the_retry_must_not_receive_an_icon_tap() {
    let mut game = clock(|ms| {
        let mut f = hud(ms, ms < 2750);
        f.target = Some(ms >= 2750);
        Some(f)
    });
    game.ms = 2600;
    game.latency = 350;
    let result = prepare(&mut game, Some((Check::AfterIcon, hud(0, true))), TARGET).unwrap();
    assert!(matches!(result, Panel::Observed));
    assert!(game.taps.is_empty());
}

#[test]
fn missed_switch_cannot_be_mistaken_for_a_started_skill() {
    let mut game = clock(|ms| {
        let mut f = hud(ms, false);
        f.menu = Some(false);
        Some(f)
    });
    let outcome = prepare(
        &mut game,
        Some((Check::AfterToggle, hud(0, false))),
        SkillPostTapExpectation::ActivationStart,
    )
    .unwrap();
    assert!(matches!(outcome, Panel::Unavailable(_)));
    assert!(game.taps.is_empty());
}

#[test]
fn new_stream_cannot_supply_a_late_target_from_the_old_skill() {
    let mut game = clock(|ms| {
        let mut f = hud(ms, false);
        f.stream_id = Some("other".into());
        f.target = Some(true);
        Some(f)
    });
    let outcome = prepare(&mut game, Some((Check::AfterIcon, hud(0, true))), TARGET).unwrap();
    assert!(matches!(outcome, Panel::Unavailable(_)));
}

#[test]
fn panel_reads_and_sleeps_share_one_deadline_and_preserve_the_last_error() {
    let mut game = clock(|_| None);
    game.latency = 10_000;
    let Panel::Unavailable(Some(reason)) = prepare(&mut game, None, TARGET).unwrap() else {
        panic!("lost timeout diagnostic");
    };
    assert_eq!(reason, "sidecar response timeout");
    assert_eq!(game.ms, 15_000);
    assert!(game.taps.is_empty());

    let mut game = clock(|ms| (ms > 0).then(|| hud(ms, true)));
    assert!(matches!(
        prepare(&mut game, None, TARGET).unwrap(),
        Panel::Ready(_)
    ));
    assert_eq!(game.ms, 300);
}

#[test]
fn a_frozen_confirmation_does_not_hide_a_later_picker_or_authorize_a_tap() {
    let mut game = clock(|ms| {
        let mut f = hud(if ms < 900 { 1 } else { 2 }, false);
        f.dialog.as_mut().unwrap().found = ms < 900;
        f.target = Some(ms >= 900);
        Some(f)
    });
    let outcome = prepare(
        &mut game,
        Some((Check::AfterConfirmation, hud(0, true))),
        TARGET,
    )
    .unwrap();
    assert!(matches!(outcome, Panel::Observed));
    assert_eq!(game.ms, 900);
    assert!(game.taps.is_empty());
}
