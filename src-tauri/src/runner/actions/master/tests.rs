use super::*;

/// A virtual stream. Record the time and coordinate of every physical input.
struct Replay<F> {
    start: Instant,
    ms: u64,
    scene: F,
    taps: Vec<(u64, Point)>,
    latency: u64,
    cancel_at: u64,
}

fn replay<F: Fn(u64) -> Option<Frame>>(scene: F) -> Replay<F> {
    Replay {
        start: Instant::now(),
        ms: 0,
        scene,
        taps: vec![],
        latency: 0,
        cancel_at: u64::MAX,
    }
}

impl<F: Fn(u64) -> Option<Frame>> MasterIo for Replay<F> {
    fn now(&self) -> Instant {
        self.start + Duration::from_millis(self.ms)
    }
    fn cancelled(&self) -> bool {
        self.ms >= self.cancel_at
    }
    fn wait(&mut self, delay: Duration) {
        self.ms += delay.as_millis() as u64;
    }
    fn read(&mut self) -> AutomationResult<Option<Frame>> {
        let frame = (self.scene)(self.ms);
        self.ms += self.latency;
        Ok(frame)
    }
    fn send(&mut self, point: Point, _: &'static str) -> bool {
        assert!(!self.cancelled());
        self.taps.push((self.ms, point));
        true
    }
}

fn hud(ms: u64, open: bool) -> Frame {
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
        ..Default::default()
    }
}

#[test]
fn ready_or_slow_panel_never_gets_toggled_closed() {
    for delay in [0, 900, 4200] {
        let mut game = replay(|ms| {
            let mut f = hud(ms, ms >= delay);
            if ms > 0 && ms < delay {
                f.master_panel = None;
            }
            Some(f)
        });
        assert!(open_panel(&mut game).unwrap().is_some());
        assert_eq!(game.ms, delay);
        assert_eq!(game.taps.len(), usize::from(delay > 0));
    }
}

#[test]
fn retry_one_lost_toggle_and_never_tap_into_a_closed_panel() {
    for delay in [3300, u64::MAX] {
        let mut game = replay(|ms| Some(hud(ms, ms >= delay)));
        assert_eq!(open_panel(&mut game).unwrap().is_some(), delay == 3300);
        assert_eq!(
            game.taps.iter().map(|(ms, _)| *ms).collect::<Vec<_>>(),
            [0, 3000]
        );
        assert!(game.taps.iter().all(|(_, p)| p.x == EQUIPMENT_BUTTON.x));
    }
}

#[test]
fn missing_probe_support_keeps_the_legacy_first_input_without_retry_evidence() {
    let mut game = replay(|_| None);
    let frame = open_panel(&mut game).unwrap().unwrap();
    assert!(frame.stream_id.is_none());
    assert_eq!(game.taps.len(), 1);
    assert_eq!(game.ms - game.taps[0].0, 300);
}

#[test]
fn late_closed_result_cannot_reverse_a_panel_which_opened_during_the_probe() {
    let mut game = replay(|ms| Some(hud(ms, ms >= 4000)));
    game.latency = 600;
    assert!(open_panel(&mut game).unwrap().is_some());
    assert_eq!(game.taps.len(), 1);
}
