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
        let at = Instant::now();
        for event in [
            BattleFlowEvent::BattleActionable,
            BattleFlowEvent::AttackButtonTapped { at },
            BattleFlowEvent::AttackScreenDetected,
            // All three taps were issued, but the game missed the last one.
            BattleFlowEvent::AttackCardsSubmitted { at },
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
            AttackSubmissionWaitGate::TimedOut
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

    fn reopen_attack(&mut self, _: Duration) -> AutomationResult<bool> {
        self.reopened += 1;
        self.battle.pre_attack_nps = self.gauge_at_reopen.take();
        self.transition(BattleFlowEvent::AttackButtonTapped { at: self.now });
        self.now += SKILL_POLL_INTERVAL;
        Ok(true)
    }

    fn transition(&mut self, event: BattleFlowEvent) {
        assert!(self.battle.transition(event).accepted, "{event:?}");
    }

    fn settle(&mut self, delay: Duration) {
        self.now += delay;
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

fn plan(mut picks: Vec<Pick>) -> AttackRetryPlan {
    let cards: Vec<_> = (0..5)
        .map(|slot| command_card(slot, Some(10), Some("b"), None))
        .collect();
    fill_remaining(&mut picks, &cards, &mut HashSet::new(), false);
    AttackRetryPlan {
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
#[ignore = "known issue: late return to Battle is counted as a completed attack"]
fn late_return_to_battle_does_not_consume_a_turn() {
    let mut io = Replay::stuck(Duration::from_millis(5_500));
    let cached = plan(vec![]);
    let retry = prepare_retry(&mut io, &cached, NoblePhantasmDetectionMode::Card, false).unwrap();
    if let Some(picks) = retry {
        assert_eq!(pick_labels(&picks), pick_labels(&cached.picks));
    } else {
        // The wait ended before Battle appeared. The next outer-loop poll
        // sees a valid, unchanged HUD, even though no attack has played.
        io.now = io.battle_ready_at;
        io.observe_same_wave();
    }
    assert_eq!(
        io.battle.current_turn_index, 0,
        "returning did not play the hand"
    );
}

#[test]
#[ignore = "known issue: command-only retry requires a pre-attack NP cache"]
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
