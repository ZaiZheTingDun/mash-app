use super::*;

fn run_icon(
    scene: impl Fn(u64) -> Option<Frame>,
    expected: SkillPostTapExpectation,
) -> (Response, Vec<u64>) {
    let mut game = replay(scene);
    let skill = EQUIPMENT_SKILLS[1];
    let outcome = press_icon(&mut game, &hud(0, true), skill, expected).unwrap();
    let times = game
        .taps
        .iter()
        .map(|(ms, p)| {
            assert_eq!((p.x, p.y), (skill.x, skill.y));
            *ms
        })
        .collect();
    (outcome, times)
}

#[test]
fn missed_arctic_second_skill_retries_only_the_icon_and_waits_for_a_late_picker() {
    use SkillPostTapExpectation::*;
    for expected in [TargetPicker, OrderChange, ActivationStart] {
        let result = run_icon(
            |ms| {
                let mut f = hud(ms, ms < 2400);
                if ms >= 5100 {
                    match expected {
                        TargetPicker => f.target = Some(true),
                        OrderChange => f.order_change = Some(true),
                        _ => f.menu = Some(false),
                    }
                }
                Some(f)
            },
            expected,
        );
        assert_eq!(result, (Response::Observed, vec![0, 2100]));
    }
}

#[test]
fn closing_or_reopening_the_panel_retires_the_icon_even_if_the_target_is_late() {
    for reopen in [true, false] {
        let result = run_icon(
            |ms| {
                let mut f = hud(ms, reopen && ms > 600);
                f.target = Some(ms >= 3900);
                Some(f)
            },
            SkillPostTapExpectation::TargetPicker,
        );
        assert_eq!(result, (Response::Observed, vec![0]));
    }
}

#[test]
fn a_late_confirmation_wins_over_the_fading_menu() {
    for (luma, state) in [
        (240., SkillUseDialogState::Confirm),
        (110., SkillUseDialogState::AlreadyUsed),
    ] {
        let result = run_icon(
            |ms| {
                let mut f = hud(ms, false);
                f.menu = Some(false);
                if ms >= 600 {
                    let d = f.dialog.as_mut().unwrap();
                    d.found = true;
                    d.mean_luma = luma;
                }
                Some(f)
            },
            SkillPostTapExpectation::ActivationStart,
        );
        assert_eq!(result, (Response::Dialog(state), vec![0]));
    }
}

#[test]
fn a_dim_confirmation_gains_brightness_without_skipping_or_replaying_the_icon() {
    let result = run_icon(
        |ms| {
            let mut f = hud(ms, false);
            let d = f.dialog.as_mut().unwrap();
            d.found = true;
            d.mean_luma = if ms == 300 { 194. } else { 243. };
            Some(f)
        },
        SkillPostTapExpectation::TargetPicker,
    );
    assert_eq!(
        result,
        (Response::Dialog(SkillUseDialogState::Confirm), vec![0])
    );
}

#[test]
fn slow_windows_probe_does_not_disable_evidence_for_an_open_panel() {
    let mut game = replay(|ms| {
        let mut f = hud(ms, ms < 3000);
        f.target = Some(ms >= 3000);
        Some(f)
    });
    game.latency = 350;
    let response = press_icon(
        &mut game,
        &hud(0, true),
        EQUIPMENT_SKILLS[1],
        SkillPostTapExpectation::TargetPicker,
    )
    .unwrap();
    assert_eq!(response, Response::Observed);
    assert_eq!(game.taps.len(), 2);
    assert!(game.taps[1].0 >= 2000);
}

#[test]
fn a_short_activation_is_not_lost_when_the_menu_returns() {
    let result = run_icon(
        |ms| {
            let mut f = hud(ms, false);
            f.menu = Some(ms != 300);
            Some(f)
        },
        SkillPostTapExpectation::ActivationStart,
    );
    assert_eq!(result, (Response::Observed, vec![0]));
}

/// A virtual stream. Record the time and coordinate of every physical input.
struct Replay<F> {
    start: Instant,
    ms: u64,
    scene: F,
    taps: Vec<(u64, Point)>,
    labels: Vec<&'static str>,
    latency: u64,
    cancel_at: u64,
}

fn replay<F: Fn(u64) -> Option<Frame>>(scene: F) -> Replay<F> {
    Replay {
        start: Instant::now(),
        ms: 0,
        scene,
        taps: vec![],
        labels: vec![],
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
    fn read(&mut self, _: bool) -> AutomationResult<Option<Frame>> {
        let frame = (self.scene)(self.ms);
        self.ms += self.latency;
        Ok(frame)
    }
    fn send(&mut self, point: Point, label: &'static str) -> bool {
        self.labels.push(label);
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
fn arctic_uniform_recovers_both_missed_taps_before_selecting_the_ally_once() {
    for verify in [false, true] {
        let mut game = replay(|ms| {
            let mut f = hud(ms, (3300..5700).contains(&ms));
            f.target = Some((6000..6300).contains(&ms));
            Some(f)
        });
        let skill = EQUIPMENT_SKILLS[1];
        let response =
            press_master(&mut game, skill, SkillPostTapExpectation::TargetPicker).unwrap();
        assert_eq!(response, Response::Observed);
        let target = SKILL_TARGETS[1];
        let action = OrdinarySkill {
            start: SkillStart::Master(SkillPostTapOutcome::ProceedWithoutDialog),
            label: "御主技能 2",
            target: Some(target),
            selection: None,
        };
        assert!(action.play(&mut game, verify).unwrap());
        let points: Vec<_> = game.taps.iter().map(|(_, p)| (p.x, p.y)).collect();
        assert_eq!(
            points,
            [EQUIPMENT_BUTTON, EQUIPMENT_BUTTON, skill, skill, target].map(|p| (p.x, p.y))
        );
        assert_eq!(game.labels.iter().filter(|l| l.contains("补点")).count(), 2);
    }
}

// Exercise the normal target-handling path after the real master input loop.
impl<F: Fn(u64) -> Option<Frame>> ordinary::SkillIo for Replay<F> {
    fn press(&mut self, _: Point, _: bool) -> bool {
        panic!("unexpected skill replay")
    }
    fn confirm(
        &mut self,
        _: &str,
        _: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>> {
        unreachable!()
    }
    fn choose(&mut self, _: &crate::SkillSelection, _: &str) -> bool {
        unreachable!()
    }
    fn wait_target(&mut self, visible: bool) -> AutomationResult<bool> {
        Ok(self.read(true)?.unwrap().target == Some(visible))
    }
    fn target(&mut self, point: Point) -> bool {
        self.send(point, "选人");
        self.wait(SKILL_POLL_INTERVAL);
        true
    }
    fn wait_activation(&mut self) -> AutomationResult<bool> {
        unreachable!()
    }
    fn finish(&mut self, _: bool) -> AutomationResult<bool> {
        Ok(self.read(true)?.unwrap().clear_hud())
    }
    fn fail(&mut self, _: &str, reason: &str) -> bool {
        panic!("{reason}")
    }
}

#[test]
fn no_further_input_after_reconnection_frozen_frames_or_an_overlay() {
    for open in [true, false] {
        for condition in ["frozen", "reconnect", "overlay", "sliding", "missing"] {
            let mut game = replay(|ms| {
                let mut f = hud(ms, open);
                match condition {
                    "frozen" => f.frame_id = Some(0),
                    "reconnect" if ms >= 900 => f.stream_id = Some("new".into()),
                    "overlay" if ms == 900 => f.order_change = Some(true),
                    "sliding" if ms == 900 => f.master_panel = None,
                    "missing" if ms > 0 => return None,
                    _ => {}
                }
                Some(f)
            });
            let r = press_master(
                &mut game,
                EQUIPMENT_SKILLS[1],
                SkillPostTapExpectation::TargetPicker,
            )
            .unwrap();
            let Response::Unconfirmed(reason) = r else {
                panic!("{r:?}")
            };
            assert_eq!(reason.contains("未点击技能图标"), !open);
            assert_eq!(game.taps.len(), 1, "{condition}");
        }
    }
}

#[test]
fn gaps_and_duplicate_frames_require_two_new_samples() {
    for gap in [true, false] {
        let (response, times) = run_icon(
            |ms| {
                if gap && ms == 2100 {
                    return None;
                }
                let mut f = hud(ms, true);
                if ms == 2100 {
                    f.frame_id = Some(1800);
                }
                Some(f)
            },
            SkillPostTapExpectation::TargetPicker,
        );
        assert!(matches!(response,Response::Unconfirmed(s) if s.contains("仍展开")));
        assert_eq!(times, [0, 2700]);
    }
}

#[test]
fn cancellation_during_probe_and_expired_response_never_authorize_an_input() {
    for (delay, cancel) in [(350, 2400), (15_100, u64::MAX)] {
        let mut game = replay(|ms| Some(hud(ms, true)));
        game.latency = delay;
        game.cancel_at = cancel;
        let r = press_icon(
            &mut game,
            &hud(0, true),
            EQUIPMENT_SKILLS[1],
            SkillPostTapExpectation::TargetPicker,
        )
        .unwrap();
        if cancel != u64::MAX {
            assert_eq!(r, Response::Cancelled);
        }
        assert_eq!(game.taps.len(), 1);
    }
}

#[test]
fn late_closed_result_cannot_reverse_a_panel_which_opened_during_the_probe() {
    let mut game = replay(|ms| Some(hud(ms, ms >= 4000)));
    game.latency = 600;
    assert!(open_panel(&mut game).unwrap().is_some());
    assert_eq!(game.taps.len(), 1);
}
