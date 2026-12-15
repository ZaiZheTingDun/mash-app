use super::*;
use crate::runner::tests::{command_card, minimal_run_config_json, np_slot, pick_labels};

struct Replay {
    battle: BattleState,
    now: Instant,
    battle_ready_at: Instant,
    reopened: usize,
    gauge_at_reopen: Option<Vec<NoblePhantasmMatch>>,
    missing_gauge: bool,
}

impl Replay {
    fn stuck(return_delay: Duration) -> Self {
        let mut battle = BattleState::new();
        battle.last_screen_scene = Some(1);
        battle.executed_turn_key = Some((0, 0));
        assert!(
            battle
                .transition(BattleFlowEvent::BattleActionable)
                .accepted
        );
        Self::from_prepared(battle, return_delay)
    }

    fn from_prepared(mut battle: BattleState, return_delay: Duration) -> Self {
        let at = Instant::now();
        for event in [
            BattleFlowEvent::AttackButtonTapped { at },
            BattleFlowEvent::AttackScreenDetected,
        ] {
            assert!(battle.transition(event).accepted);
        }
        let now = at + Duration::from_secs(5);
        assert_eq!(
            attack_submission_wait_gate(
                battle.attack_submission_started_at(),
                now,
                ATTACK_SUBMISSION_STUCK_TIMEOUT,
            ),
            AttackSubmissionWaitGate::NotWaiting
        );
        Self {
            battle,
            now,
            battle_ready_at: now + return_delay,
            reopened: 0,
            gauge_at_reopen: None,
            missing_gauge: false,
        }
    }

    fn observe_same_wave(&mut self) {
        let submitted = self.battle.awaiting_attack_resolution();
        assert_eq!(
            post_attack_hud_read_gate(
                false,
                submitted,
                Some((1, 3)),
                self.battle.post_attack_hud_wait_started_at(),
                self.now,
                BATTLE_HUD_READ_TIMEOUT,
            ),
            HudReadGate::Ready
        );
        if submitted {
            self.transition(BattleFlowEvent::PostAttackHudResolved);
        }
        self.battle.update_normal_turn(false, submitted);
    }
}

impl RetryIo for Replay {
    fn return_to_battle(&mut self, timeout: Duration) -> AutomationResult<bool> {
        self.now += ACTION_DELAY;
        self.now = self.battle_ready_at.min(self.now + timeout);
        Ok(self.now == self.battle_ready_at)
    }

    fn reopen_attack(&mut self) -> AutomationResult<bool> {
        self.reopened += 1;
        self.battle.pre_attack_nps = self.gauge_at_reopen.take();
        self.transition(BattleFlowEvent::AttackButtonTapped { at: self.now });
        self.now += SKILL_POLL_INTERVAL;
        Ok(true)
    }

    fn transition(&mut self, event: BattleFlowEvent) {
        assert!(self.battle.transition(event).accepted, "{event:?}");
    }

    fn read_live_nps(&mut self) -> AutomationResult<Option<Vec<NoblePhantasmMatch>>> {
        Ok(Some((0..3).map(|slot| np_slot(slot, false)).collect()))
    }

    fn battle(&self) -> &BattleState {
        &self.battle
    }

    fn fail_missing_gauge(&mut self) {
        self.missing_gauge = true;
    }

    #[cfg(dev)]
    fn decision_span(&self) -> tracing::Span {
        tracing::Span::none()
    }
}

fn plan(mut picks: Vec<Pick>) -> AttackPlan {
    let cards: Vec<_> = (0..5)
        .map(|slot| command_card(slot, Some(10), Some("b"), None))
        .collect();
    fill_remaining(&mut picks, &cards, &mut HashSet::new(), false);
    AttackPlan {
        scene_index: 0,
        picks,
        cards,
        party_ids: [Some(10), Some(20), Some(30)],
    }
}

#[test]
fn returning_in_time_replays_the_hand_and_advances_only_after_resubmission() {
    let mut io = Replay::stuck(Duration::from_millis(4_800));
    let cached = plan(vec![Pick::Np {
        slot: 0,
        point: rect_center(&np_slot(0, true).card_region),
        from_priority: "servant_1_np".into(),
    }]);
    assert_eq!(pick_labels(&cached.picks), ["NP0", "C0", "C1"]);
    let retry = prepare_retry(&mut io, &cached, NoblePhantasmDetectionMode::Card, false)
        .unwrap()
        .unwrap();
    assert_eq!(io.reopened, 1);
    assert_eq!(io.battle.current_turn_index, 0);
    assert_eq!(io.battle.executed_turn_key, Some((0, 0)));
    assert_eq!(pick_labels(&retry), ["C2", "C0", "C1"]);
    io.transition(BattleFlowEvent::AttackCardsSubmitted { at: io.now });
    io.now += Duration::from_secs(8);
    io.observe_same_wave();
    assert_eq!(io.battle.current_turn_index, 1);
}

#[test]
fn retry_can_use_the_gauge_sampled_when_reopening_attack() {
    let mut io = Replay::stuck(Duration::from_millis(600));
    io.gauge_at_reopen = Some((0..3).map(|slot| np_slot(slot, slot == 1)).collect());
    let cached = plan(vec![Pick::Np {
        slot: 1,
        point: rect_center(&np_slot(1, true).card_region),
        from_priority: "servant_2_np".into(),
    }]);
    let retry = prepare_retry(
        &mut io,
        &cached,
        NoblePhantasmDetectionMode::GaugeBeforeAttack,
        false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(pick_labels(&retry), ["NP1", "C0", "C1"]);
    assert!(!io.missing_gauge);
    assert_eq!(io.battle.current_turn_index, 0);
}

#[test]
fn late_return_to_battle_does_not_consume_a_turn() {
    let mut io = Replay::stuck(Duration::from_millis(5_500));
    let cached = plan(vec![]);
    let retry = prepare_retry(&mut io, &cached, NoblePhantasmDetectionMode::Card, false).unwrap();
    assert_eq!(
        pick_labels(&retry.expect("late return must reopen the hand")),
        pick_labels(&cached.picks)
    );
    assert_eq!(io.reopened, 1);
    assert_eq!(
        io.battle.current_turn_index, 0,
        "returning did not play the hand"
    );
}

#[test]
fn command_only_retry_does_not_require_a_pre_attack_gauge() {
    let mut io = Replay::stuck(Duration::from_millis(600));
    let cached = plan(vec![]);
    let mut config: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    config.noble_phantasm_detection_mode = NoblePhantasmDetectionMode::GaugeBeforeAttack;
    let scenes: Vec<BattleScene> = serde_json::from_value(serde_json::json!([{
        "id": "wave", "turns": [{"id": "turn", "attackPriority": []}]
    }]))
    .unwrap();
    assert!(!decision::AttackDecision::resolve(&config, &io.battle, &scenes, None).requires_np());
    assert!(io.battle.pre_attack_nps.is_none());
    let retry = prepare_retry(
        &mut io,
        &cached,
        config.noble_phantasm_detection_mode,
        config.prefer_higher_critical_chance,
    )
    .unwrap();
    assert_eq!(io.reopened, 1);
    assert!(
        !io.missing_gauge,
        "ordinary cards have no NP cache to refresh"
    );
    assert_eq!(pick_labels(&retry.unwrap()), pick_labels(&cached.picks));
}
use super::super::controls::ready_hand;
use PickAction::*;
use Slot::{Card, Np};

#[test]
fn late_takeover_wave_belongs_to_the_editable_pair_before_the_last_tap() {
    let pair = Frame {
        scene: Some((2, 3)),
        ..ready_hand(15, &[Card(1), Card(2)])
    };
    assert!(pair.editable());
    for following in [2, 3] {
        let mut battle = BattleState::new();
        battle.align_takeover_scene(None);
        battle.align_takeover_scene(pair.scene);
        battle.record_normal_submission(&[], &[], pair.nps_after_last_pick(Card(0)));
        let tick = tick_scene_state(
            battle.last_screen_scene,
            battle.current_scene_index,
            None,
            Some(following),
        );
        let changed = tick.current_scene_index != battle.current_scene_index;
        battle.current_scene_index = tick.current_scene_index;
        battle.last_screen_scene = tick.last_screen_scene;
        battle.update_normal_turn(changed, true);
        assert_eq!(battle.normal_submissions.len(), 1);
        assert_eq!(battle.normal_submissions[&(1, 0)].np_slots, Some(vec![]));
        assert_eq!(battle.current_turn_index, usize::from(following == 2));
        assert_eq!(battle.current_scene_index, following as usize - 1);
    }
}

#[test]
fn submitted_nps_use_final_badges_or_the_last_confirmed_pair_on_a_missed_chain() {
    // A selected NP from a discarded hand does not survive re-entry.
    let before = ready_hand(1, &[Np(1), Card(0)]);
    let cleared = ready_hand(2, &[Card(1), Card(0)]);
    let all_cards = ready_hand(3, &[Card(1), Card(0), Card(2)]);
    let takeover = ready_hand(4, &[Card(1), Np(2), Np(0)]);
    assert_eq!(all_cards.submitted_nps(), Some(vec![]));
    assert_eq!(takeover.submitted_nps(), Some(vec![0, 2]));
    assert_eq!(before.nps_after_last_pick(Card(3)), Some(vec![1]));
    assert_eq!(cleared.nps_after_last_pick(Card(2)), Some(vec![]));
    assert_eq!(cleared.nps_after_last_pick(Np(2)), Some(vec![2]));
    assert_eq!(ready_hand(5, &[Card(0)]).nps_after_last_pick(Np(1)), None);
}

#[test]
fn takeover_repeats_neither_a_selected_card_nor_a_selected_np() {
    let hand = plan(vec![Pick::Np {
        slot: 2,
        point: rect_center(&np_slot(2, true).card_region),
        from_priority: "servant_3_np".into(),
    }]);
    for (selected, expected) in [
        (vec![], Np(2)),
        (vec![Np(2)], Card(0)),
        (vec![Np(2), Card(0)], Card(1)),
        (vec![Card(0), Np(2)], Card(1)),
        (vec![Card(1), Card(4)], Np(2)),
    ] {
        let frame = ready_hand(1, &selected);
        let pick = next_pick(&hand, &frame, &HashSet::new(), false).unwrap();
        assert_eq!(Slot::from(&pick), expected);
    }
}

#[test]
fn changed_slots_or_undo_restart_from_the_observed_selection_after_two_frames() {
    let before = ready_hand(1, &[Card(1), Card(2)]);
    for selected in [vec![Card(1)], vec![Card(2), Np(1)], vec![]] {
        let mut feedback = PickFeedback::new(&before, Card(3));
        assert_eq!(
            feedback.observe(Some(&ready_hand(2, &selected)), POLL),
            Wait
        );
        assert_eq!(
            feedback.observe(Some(&ready_hand(3, &selected)), ATTACK_SCREEN_WAIT_TIMEOUT),
            Observe
        );
        assert!(!feedback.retry.retried());
    }
}

#[test]
fn no_replay_after_selection_progress_missing_frames_or_inconsistent_artwork() {
    let before = ready_hand(1, &[Card(0)]);
    let mut feedback = PickFeedback::new(&before, Card(1));
    let mut growing = ready_hand(2, &[Card(0), Card(1)]);
    growing.badges[1].expanding = true;
    assert_eq!(feedback.observe(Some(&growing), POLL), Wait);
    assert_eq!(feedback.observe(None, ATTACK_SCREEN_WAIT_TIMEOUT), Wait);
    assert_eq!(
        feedback.observe(
            Some(&ready_hand(3, &[Card(0), Card(1)])),
            ATTACK_SUBMISSION_STUCK_TIMEOUT
        ),
        Observe
    );
    assert!(!feedback.retry.retried());

    let mut feedback = PickFeedback::new(&before, Np(1));
    for id in 2..6 {
        let mut altered = ready_hand(id, &[Card(0)]);
        altered.np_faces[6..12].fill(200);
        assert_eq!(
            feedback.observe(Some(&altered), ATTACK_SUBMISSION_STUCK_TIMEOUT),
            Wait
        );
    }
    assert!(!feedback.retry.retried());
}

#[test]
fn missed_card_retries_only_the_current_pick_then_waits_before_recovery() {
    let before = ready_hand(1, &[Card(0)]);
    let mut feedback = PickFeedback::new(&before, Card(1));
    for (id, ms, expected) in [
        (2, 2900, Wait),
        (3, 3000, Retry),
        (4, 4500, Wait),
        (5, 5000, Recover),
    ] {
        assert_eq!(
            feedback.observe(Some(&ready_hand(id, &[Card(0)])), Duration::from_millis(ms)),
            expected
        );
    }
    assert!(feedback.retry.retried());
    let mut feedback = PickFeedback::new(&before, Card(1));
    for (id, expected) in [(2, Wait), (3, Retry), (4, Wait)] {
        assert_eq!(
            feedback.observe(
                Some(&ready_hand(id, &[Card(0)])),
                ATTACK_SUBMISSION_STUCK_TIMEOUT
            ),
            expected
        );
    }
    assert_eq!(
        feedback.observe(
            Some(&ready_hand(5, &[Card(0), Card(1)])),
            ATTACK_SUBMISSION_STUCK_TIMEOUT
        ),
        Observe
    );
}

#[test]
fn only_specific_np_notice_is_closed_once_then_replaced_with_an_unselected_card() {
    let before = ready_hand(1, &[Card(0)]);
    let mut feedback = PickFeedback::new(&before, Np(2));
    let dialog = Frame {
        dialog: Some(true),
        ..ready_hand(2, &[])
    };
    assert_eq!(feedback.observe(Some(&dialog), POLL), Wait);
    assert!(!feedback.closing);
    let unavailable = Frame {
        dialog: Some(true),
        np_unavailable: true,
        ..ready_hand(3, &[])
    };
    assert_eq!(feedback.observe(Some(&unavailable), POLL * 2), CloseNotice);
    assert_eq!(
        feedback.observe(Some(&unavailable), ATTACK_SCREEN_WAIT_TIMEOUT),
        Wait
    );
    let selected = ready_hand(5, &[Card(0), Card(1)]);
    assert_eq!(
        feedback.observe(Some(&selected), ATTACK_SUBMISSION_STUCK_TIMEOUT),
        Substitute
    );
    let hand = plan(vec![]);
    let replacement = next_pick(&hand, &selected, &HashSet::from([Np(2)]), false).unwrap();
    assert_eq!(Slot::from(&replacement), Card(2));
    let mut card = PickFeedback::new(&before, Card(1));
    assert_eq!(card.observe(Some(&unavailable), POLL), Wait);
}

#[test]
fn unknown_or_missing_return_does_not_confirm_a_turn_but_a_chain_does() {
    let before = ready_hand(1, &[Card(0), Card(1)]);
    let mut feedback = PickFeedback::new(&before, Card(2));
    for f in [
        Frame::default(),
        Frame {
            return_visible: false,
            ..ready_hand(2, &[])
        },
        Frame {
            attack: Some(true),
            menu: Some(true),
            ..Frame::default()
        },
    ] {
        assert_eq!(
            feedback.observe(Some(&f), ATTACK_SUBMISSION_STUCK_TIMEOUT),
            Wait
        );
    }
    let playing = Frame {
        played_cards: true,
        ..Frame::default()
    };
    assert_eq!(
        feedback.observe(Some(&playing), ATTACK_SUBMISSION_STUCK_TIMEOUT),
        Submitted
    );
    assert!(!feedback.retry.retried());
}

#[test]
fn confirmed_submission_never_returns_or_advances_twice() {
    let mut io = Replay::stuck(Duration::from_millis(100));
    io.transition(BattleFlowEvent::AttackCardsSubmitted { at: io.now });
    io.now += Duration::from_secs(8);
    assert!(prepare_retry(
        &mut io,
        &plan(vec![]),
        NoblePhantasmDetectionMode::Card,
        false
    )
    .unwrap()
    .is_none());
    assert_eq!(io.reopened, 0);
    io.observe_same_wave();
    io.observe_same_wave();
    assert_eq!(io.battle.current_turn_index, 1);
}

#[test]
fn pending_ap_and_spell_resolve_once_before_reopening_and_playing_the_same_turn() {
    use crate::runner::{actions, ap_recovery};
    let run = BattleRunHandle::new(uuid::Uuid::new_v4(), RunnerState::Running, None);
    ap_recovery::replay::enter_after_pending_recovery(&run);
    let mut battle = BattleState::new();
    battle.last_screen_scene = Some(1);
    assert!(
        battle
            .transition(BattleFlowEvent::BattleActionable)
            .accepted
    );
    actions::battle_simulation::prepare_interrupted_turn(&mut battle);
    let mut io = Replay::from_prepared(battle, Duration::from_millis(5500));
    let hand = plan(vec![]);
    let picks = prepare_retry(&mut io, &hand, NoblePhantasmDetectionMode::Card, false)
        .unwrap()
        .unwrap();
    assert_eq!(io.reopened, 1);
    assert_eq!(io.battle.executed_turn_key, Some((0, 0)));
    assert_eq!(io.battle.current_turn_index, 0);
    let slots: Vec<_> = picks.iter().map(Slot::from).collect();
    let before = ready_hand(1, &slots[..2]);
    let mut feedback = PickFeedback::new(&before, slots[2]);
    assert_eq!(
        feedback.observe(Some(&ready_hand(2, &slots)), POLL),
        Submitted
    );
    io.transition(BattleFlowEvent::AttackCardsSubmitted { at: io.now });
    io.observe_same_wave();
    io.observe_same_wave();
    assert_eq!(io.battle.current_turn_index, 1);
    assert_eq!(run.progress_snapshot().ap_recovery_usage.copper, 2);
}

#[test]
fn slot_scan_order_is_not_the_action_order_and_does_not_cancel_the_hand() {
    let before = ready_hand(1, &[Np(2), Card(0)]);
    let scanned = ready_hand(2, &[Card(0), Np(2)]);
    assert!(scanned.same_selection(&before));
    assert!(scanned.editable() && !scanned.submitted());
    let mut feedback = PickFeedback::new(&before, Card(1));
    assert_eq!(feedback.observe(Some(&scanned), POLL), Wait);
    let mut last = ready_hand(3, &[Card(0), Card(1), Np(2)]);
    last.badges[1].expanding = true;
    assert_eq!(feedback.observe(Some(&last), POLL * 2), Submitted);
    assert!(!feedback.retry.retried());
}

#[test]
fn third_ring_cannot_trigger_a_fourth_tap_if_an_earlier_ring_disappears() {
    let before = ready_hand(1, &[Np(0), Card(0)]);
    let mut feedback = PickFeedback::new(&before, Card(1));
    for id in 2..6 {
        let partial = ready_hand(id, &[Card(0), Card(1)]);
        assert_eq!(feedback.observe(Some(&partial), POLL * id as u32), Wait);
    }
    // The old two marks may be the only ones readable again. That is
    // not proof that the third tap failed either.
    for id in 6..9 {
        let partial = ready_hand(id, &[Np(0), Card(0)]);
        assert_eq!(feedback.observe(Some(&partial), POLL * id as u32), Wait);
    }
    let chain = Frame {
        played_cards: true,
        ..Frame::default()
    };
    assert_eq!(feedback.observe(Some(&chain), POLL * 9), Submitted);
    assert!(!feedback.retry.retried());
}

#[test]
fn only_three_distinct_slots_or_playback_confirm_submission() {
    for slots in [
        vec![Card(1), Np(1)],
        vec![Card(1), Card(1), Np(1)],
        vec![Card(5), Card(1), Np(1)],
    ] {
        let hand = ready_hand(10, &slots);
        assert!(!hand.submitted());
        assert_eq!(hand.editable(), slots.len() == 2);
    }
    for slots in [[Card(1), Np(1), Card(0)], [Np(2), Np(0), Np(1)]] {
        assert!(ready_hand(11, &slots).submitted());
    }
}

#[test]
fn a_confirmed_undo_can_continue_a_mixed_hand_without_returning() {
    let before = ready_hand(1, &[Np(0), Card(0)]);
    let mut feedback = PickFeedback::new(&before, Card(1));
    for (id, expected) in [(2, Wait), (3, Observe)] {
        let mut current = ready_hand(id, &[Card(0), Card(1)]);
        current.np_faces[..6].fill(200);
        assert_eq!(
            feedback.observe(Some(&current), ACTION_DELAY * id as u32),
            expected
        );
    }
    assert!(!feedback.retry.retried());
}

fn after_gap(id: u64, wave: u32, turn: u32) -> Frame {
    Frame {
        frame: ready_hand(id, &[]).frame,
        exit_screen: Some("Battle".into()),
        scene: Some((wave, 2)),
        turn: Some(turn),
        attack: Some(true),
        menu: Some(true),
        dialog: Some(false),
        battle_dialog: Some(false),
        ..Frame::default()
    }
}

#[test]
fn right_np_hiding_turn_uses_the_entry_hud_only_after_two_fresh_next_turn_frames() {
    let hud = |id, turn| Frame {
        scene: Some((1, 1)),
        ..after_gap(id, 1, turn)
    };
    let entry = Frame {
        exit_screen: None,
        ..hud(1, 1)
    };
    let mut battle = Replay::stuck(Duration::ZERO).battle;
    let dealt = ready_hand(2, &[]);
    battle.attack_turn = AttackTurn::from_tap(&entry).and_then(|t| t.bind(&dealt));
    let turn = battle.take_attack_turn(&dealt).unwrap();
    assert!(battle.take_attack_turn(&dealt).is_none());
    let pair = Frame {
        scene: entry.scene,
        ..ready_hand(4, &[Card(0), Np(2)])
    };
    let mut feedback = PickFeedback::new(&pair, Card(1));
    feedback.entry = Some(&turn);
    // The entire chain and queue were missed. Only the animation and two
    // actionable frames from the next turn survive the gap.
    let animation = Frame {
        frame: ready_hand(5, &[]).frame,
        dialog: Some(false),
        ..Frame::default()
    };
    assert_eq!(
        feedback.observe(Some(&animation), Duration::from_secs(2)),
        Wait
    );
    assert_eq!(feedback.timeout(), Duration::from_secs(45));
    let late = Duration::from_secs(25);
    assert_eq!(feedback.observe(Some(&hud(6, 2)), late), Wait);
    assert_eq!(feedback.observe(Some(&hud(7, 2)), late + POLL), Submitted);
    assert!(!feedback.retry.retried());
}

#[test]
fn entry_turn_cannot_override_direct_evidence_or_cross_hands_streams_or_waves() {
    let mut battle = Replay::stuck(Duration::ZERO).battle;
    let entry = after_gap(1, 1, 3);
    let dealt = ready_hand(2, &[]);
    let baseline = || AttackTurn::from_tap(&entry).unwrap().bind(&dealt);
    assert!(battle.take_attack_turn(&dealt).is_none());
    assert!(baseline().unwrap().bind(&ready_hand(3, &[])).is_none());
    battle.attack_turn = baseline();
    let mut changed = ready_hand(3, &[]);
    changed.hand.fill(40);
    assert!(battle.take_attack_turn(&changed).is_none());
    battle.attack_turn = baseline();
    let turn = battle.take_attack_turn(&dealt);
    let mut pair = ready_hand(4, &[Card(0), Np(2)]);
    for scene in [None, Some((1, 3)), Some((2, 2))] {
        pair.scene = scene;
        let exit = Frame {
            scene,
            ..after_gap(5, 1, 4)
        };
        assert!(confirmed_destination(&pair, &exit, turn.as_ref()).is_none());
    }
    pair.scene = entry.scene;
    pair.turn = Some(4);
    let exit = after_gap(5, 1, 4);
    assert!(confirmed_destination(&pair, &exit, turn.as_ref()).is_none());
    pair.turn = None;
    assert!(confirmed_destination(&pair, &exit, None).is_none());
    assert!(confirmed_destination(&pair, &exit, turn.as_ref()).is_some());
    let mut feedback = PickFeedback::new(&pair, Card(1));
    feedback.entry = turn.as_ref();
    for id in 5..=8 {
        let mut current = after_gap(id, 1, if id <= 6 { 3 } else { 4 });
        if id > 6 {
            current.frame.as_mut().unwrap().stream_id = "reconnected".into();
        }
        assert_eq!(feedback.observe(Some(&current), ACTION_DELAY), Wait);
    }
    pair.frame.as_mut().unwrap().stream_id = "other".into();
    assert!(confirmed_destination(&pair, &exit, turn.as_ref()).is_none());
    battle.attack_turn = baseline();
    battle.transition(BattleFlowEvent::AttackCardsSubmitted { at: Instant::now() });
    assert!(battle.attack_turn.is_none());
}

#[test]
fn third_pick_can_miss_all_badges_and_still_reach_the_next_wave_turn_or_result() {
    // CN recording: two slots at 78.786s, all chain evidence gone at 80.253s,
    // wave 2/2 actionable at 90.154s. Do not deadlock inside the tap wait.
    let before = Frame {
        scene: Some((1, 2)),
        turn: Some(1),
        ..ready_hand(2342, &[Card(0), Card(1)])
    };
    for (wave, turn, result) in [(2, 1, false), (1, 2, false), (1, 1, true)] {
        let mut feedback = PickFeedback::new(&before, Card(2));
        let animation = Frame {
            attack: Some(false),
            menu: Some(false),
            ..after_gap(2387, 1, 1)
        };
        assert_eq!(
            feedback.observe(Some(&animation), Duration::from_millis(1500)),
            Wait
        );
        assert_eq!(feedback.timeout(), Duration::from_secs(45));
        for (id, expected) in [(2642, Wait), (2646, Submitted)] {
            let mut f = after_gap(id, wave, turn);
            if result {
                f.exit_screen = Some("BattleResultBondLevelUp".into());
                f.scene = None;
                f.menu = Some(false);
                f.attack = Some(false);
            }
            assert_eq!(
                feedback.observe(
                    Some(&f),
                    Duration::from_millis(if result { 35000 } else { 11400 })
                ),
                expected
            );
        }
        assert!(!feedback.retry.retried());
    }
}

#[test]
fn final_pick_rejects_plain_return_stale_or_conflicting_exit_evidence() {
    let before = Frame {
        scene: Some((1, 2)),
        turn: Some(1),
        ..ready_hand(1, &[Card(0), Np(2)])
    };
    let mut feedback = PickFeedback::new(&before, Card(2));
    let mut other = after_gap(8, 2, 2);
    other.frame.as_mut().unwrap().stream_id = "other".into();
    for frame in [
        Some(after_gap(2, 1, 1)),
        Some(after_gap(3, 1, 1)),
        Some(after_gap(4, 2, 2)),
        Some(after_gap(4, 2, 2)),
        None,
        Some(after_gap(5, 2, 2)),
        Some(Frame {
            battle_dialog: Some(true),
            ..after_gap(6, 2, 2)
        }),
        Some(after_gap(7, 2, 2)),
        Some(other),
        Some(Frame {
            scene: Some((2, 3)),
            ..after_gap(9, 2, 2)
        }),
        Some(after_gap(10, 1, 3)),
        Some(after_gap(11, 1, 3)),
    ] {
        assert_eq!(
            feedback.observe(frame.as_ref(), ATTACK_SUBMISSION_STUCK_TIMEOUT),
            Wait
        );
    }
    let one = Frame {
        scene: before.scene,
        turn: before.turn,
        ..ready_hand(1, &[Card(0)])
    };
    assert!(confirmed_destination(&one, &after_gap(2, 2, 2), None).is_none());
}

#[test]
fn late_hud_requires_an_unchanged_pair_on_a_fresh_frame() {
    let pair = ready_hand(1, &[Card(1), Card(2)]);
    let observed = Frame {
        scene: Some((1, 2)),
        turn: Some(1),
        ..ready_hand(2, &[Card(1), Card(2)])
    };
    let mut other_stream = observed.clone();
    other_stream.frame.as_mut().unwrap().stream_id = "new".into();
    let mut changed = observed.clone();
    changed.hand.fill(255);
    let stale = Frame {
        frame: pair.frame.clone(),
        ..observed.clone()
    };
    for frame in [other_stream, changed, stale, after_gap(2, 2, 2)] {
        let mut feedback = PickFeedback::new(&pair, Card(0));
        feedback.observe(Some(&frame), POLL);
        assert!(feedback.late_pair.is_none());
    }
    let mut feedback = PickFeedback::new(&pair, Card(0));
    assert_eq!(feedback.observe(Some(&observed), POLL), Wait);
    assert_eq!(
        feedback.observe(Some(&after_gap(3, 1, 2)), ACTION_DELAY),
        Wait
    );
    assert_eq!(
        feedback.observe(Some(&after_gap(4, 1, 2)), ACTION_DELAY + POLL),
        Submitted
    );
}

#[test]
fn refreshed_pair_never_mixes_conflicting_waves_or_turns() {
    let pair = Frame {
        scene: Some((1, 2)),
        turn: Some(4),
        ..ready_hand(1, &[Card(0), Np(1)])
    };
    let mut current = ready_hand(2, &[Card(0), Np(1)]);
    current.scene = Some((2, 2));
    retain_pair_hud(&mut current, &pair);
    assert_eq!((current.scene, current.turn), (Some((2, 2)), None));
    current.scene = None;
    current.turn = Some(5);
    retain_pair_hud(&mut current, &pair);
    assert_eq!((current.scene, current.turn), (None, Some(5)));
}
