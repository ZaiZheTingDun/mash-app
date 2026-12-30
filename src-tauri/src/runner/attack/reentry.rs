//! Return to Battle for a missing startup sample or a stuck selection.
//! Keep either route out of turn preparation until the hand opens again.

use super::*;
use selection_runtime::should_sample_np_gauge;

#[derive(Debug, PartialEq, Eq)]
pub(in crate::runner) enum AttackReentryAction {
    ReturnToBattle,
    ReopenAttack(AttackReentry),
    ReplayPicks,
    Wait,
}

use AttackReentryAction::*;

impl BattleState {
    fn attack_reentry_action(
        &self,
        screen: Screen,
        now: Instant,
        mode: NoblePhantasmDetectionMode,
        requires_np: impl FnOnce() -> bool,
    ) -> Option<AttackReentryAction> {
        use BattleFlowState::*;
        match (self.flow, screen) {
            (PreBattle, Screen::Attack) => (self.pre_attack_nps.is_none()
                && should_sample_np_gauge(mode, None, requires_np))
            .then_some(ReturnToBattle),
            (ReturningToBattle { started_at, .. }, Screen::Attack) => {
                if now.duration_since(started_at) < ATTACK_RETRY_NAVIGATION_TIMEOUT {
                    Some(Wait)
                } else {
                    Some(ReturnToBattle)
                }
            }
            (ReturningToBattle { purpose, .. }, Screen::Battle) => Some(ReopenAttack(purpose)),
            (
                ReopeningAttack {
                    started_at,
                    purpose,
                },
                Screen::Battle,
            ) => {
                if now.duration_since(started_at) < ATTACK_SCREEN_WAIT_TIMEOUT {
                    Some(Wait)
                } else {
                    Some(ReopenAttack(purpose))
                }
            }
            (
                ReopeningAttack {
                    purpose: AttackReentry::Retry,
                    ..
                },
                Screen::Attack,
            ) => Some(ReplayPicks),
            _ => None,
        }
    }
}

impl Runner {
    pub(in crate::runner) fn attack_reentry_action(
        &self,
        screen: Screen,
    ) -> Option<AttackReentryAction> {
        self.battle.attack_reentry_action(
            screen,
            Instant::now(),
            self.config.noble_phantasm_detection_mode,
            || self.current_attack_requires_np_recognition(),
        )
    }

    pub(in crate::runner) fn handle_attack_reentry(
        &mut self,
        action: AttackReentryAction,
    ) -> AutomationResult<()> {
        let purpose = match action {
            Wait => return Ok(()),
            ReplayPicks => return self.resume_attack_retry(Screen::Attack),
            ReopenAttack(purpose) => purpose,
            ReturnToBattle => {
                if !matches!(
                    self.sidecar().detect(None).recoverable()?,
                    Ok(Screen::Attack)
                ) || self.is_cancelled()
                {
                    return Ok(());
                }
                if self.battle.flow == BattleFlowState::PreBattle {
                    self.emit("Attack", "从选卡画面接管，返回战斗画面读取宝具条");
                }
                if !self.tap_at("Attack", ATTACK_SCREEN_RETURN) {
                    return Ok(());
                }
                let transition = self.transition_battle_flow(BattleFlowEvent::AttackReturnTapped {
                    at: Instant::now(),
                });
                let BattleFlowState::ReturningToBattle { purpose, .. } = transition.next else {
                    return Ok(());
                };
                battle_step!(self, "battle.poll_wait", thread::sleep(ACTION_DELAY));
                purpose
            }
        };

        if !self.wait_for_attack_button("Battle", ATTACK_RETRY_NAVIGATION_TIMEOUT)? {
            return Ok(());
        }
        match purpose {
            AttackReentry::Takeover => {
                self.tap_attack_button()?;
                Ok(())
            }
            AttackReentry::Retry => self.resume_attack_retry(Screen::Battle),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::tests::{command_card, minimal_run_config_json, np_slot, pick_labels};
    use decision::AttackDecision;
    use serde_json::json;

    #[test]
    fn takeover_samples_before_reopening_the_hand_without_preparing_the_turn() {
        let scenes: Vec<BattleScene> = serde_json::from_value(json!([{
            "id": "wave", "turns": [{
                "id": "turn",
                "preparationActions": [{"type":"servant","id":"skill","servant":"servant_1","skill":"skill_1"}],
                "attackPriority": [{"id":"np","card":"servant_1_np"}]
            }]
        }])).unwrap();
        let turn = &scenes[0].turns[0];
        assert_eq!(turn.preparation_actions.len(), 1);
        for stored in [None, Some("gauge")] {
            let mut input = minimal_run_config_json();
            if let Some(value) = stored {
                input["noblePhantasmDetectionMode"] = json!(value);
            }
            let config: RunConfig = serde_json::from_value(input).unwrap();
            let mode = config.noble_phantasm_detection_mode;
            let mut battle = BattleState::new();
            let at = Instant::now();
            let route = |battle: &BattleState, screen| {
                battle.attack_reentry_action(screen, at, mode, || {
                    AttackDecision::resolve(&config, battle, &scenes, None).requires_np()
                })
            };
            battle.observe_attack_submission(Some(Screen::Attack), at);
            assert!(!battle.take_stuck_attack(at));
            assert_eq!(route(&battle, Screen::Attack), Some(ReturnToBattle));
            assert!(
                battle
                    .transition(BattleFlowEvent::AttackReturnTapped { at })
                    .accepted
            );
            assert_eq!(
                route(&battle, Screen::Battle),
                Some(ReopenAttack(AttackReentry::Takeover))
            );
            let decision = AttackDecision::resolve(&config, &battle, &scenes, None);
            assert!(should_sample_np_gauge(mode, None, || decision.requires_np()));
            battle.pre_attack_nps = Some((0..3).map(|i| np_slot(i, i == 0)).collect());
            assert!(
                battle
                    .transition(BattleFlowEvent::AttackButtonTapped { at })
                    .accepted
            );
            assert_eq!(route(&battle, Screen::Attack), None);
            assert!(
                battle
                    .transition(BattleFlowEvent::AttackScreenDetected)
                    .accepted
            );

            let cards = (0..5)
                .map(|i| command_card(i, Some(42), Some("a"), None))
                .collect::<Vec<_>>();
            let picks = NormalAttackHand {
                cards: &cards,
                nps: &battle.pre_attack_nps.take().unwrap(),
                party_ids: &[Some(42), None, None],
                party_supports: &[false; 3],
                preferences: decision.preferences,
            }
            .choose(&turn.attack_priority, &mut |_| {});
            assert_eq!(pick_labels(&picks), ["NP0", "C0", "C1"]);
            assert!(
                battle
                    .transition(BattleFlowEvent::AttackCardsSubmitted { at })
                    .accepted
            );
            assert_eq!(battle.current_turn_index, 0);
            assert_eq!(battle.executed_turn_key, None);
            assert_eq!(route(&battle, Screen::Attack), None);
        }
    }

    #[test]
    fn takeover_keeps_the_open_hand_when_it_does_not_need_a_gauge_sample() {
        let mut battle = BattleState::new();
        let now = Instant::now();
        let gauge = NoblePhantasmDetectionMode::GaugeBeforeAttack;
        let card = NoblePhantasmDetectionMode::Card;
        assert_eq!(
            battle.attack_reentry_action(Screen::Attack, now, card, || true),
            None
        );
        assert_eq!(
            battle.attack_reentry_action(Screen::Attack, now, gauge, || false),
            None
        );
        assert_eq!(
            battle.attack_reentry_action(Screen::Battle, now, gauge, || true),
            None
        );
        battle.transition(BattleFlowEvent::BattleActionable);
        battle.pre_attack_nps = Some((0..3).map(|i| np_slot(i, true)).collect());
        battle.transition(BattleFlowEvent::AttackButtonTapped { at: now });
        assert_eq!(
            battle.attack_reentry_action(Screen::Attack, now, gauge, || true),
            None
        );
    }

    #[test]
    fn missed_navigation_taps_keep_the_same_hand_and_do_not_restart_skills() {
        let mut battle = BattleState::new();
        let mut at = Instant::now();
        let route = |battle: &BattleState, screen, now| {
            battle.attack_reentry_action(screen, now, Default::default(), || true)
        };
        let reopen = Some(ReopenAttack(AttackReentry::Takeover));
        battle.transition(BattleFlowEvent::AttackReturnTapped { at });
        assert_eq!(route(&battle, Screen::Attack, at), Some(Wait));
        at += ATTACK_RETRY_NAVIGATION_TIMEOUT;
        assert_eq!(route(&battle, Screen::Attack, at), Some(ReturnToBattle));
        battle.transition(BattleFlowEvent::AttackReturnTapped { at });
        assert_eq!(route(&battle, Screen::Battle, at), reopen);
        battle.transition(BattleFlowEvent::AttackButtonTapped { at });
        assert_eq!(route(&battle, Screen::Battle, at), Some(Wait));
        at += ATTACK_SCREEN_WAIT_TIMEOUT;
        assert_eq!(route(&battle, Screen::Battle, at), reopen);
        battle.transition(BattleFlowEvent::AttackButtonTapped { at });
        assert_eq!(route(&battle, Screen::Battle, at), Some(Wait));
        assert_eq!(route(&battle, Screen::Attack, at), None);
    }

    #[test]
    fn failed_return_recheck_needs_a_new_streak_before_another_recovery() {
        let mut battle = BattleState::new();
        let mut at = Instant::now();
        battle.transition(BattleFlowEvent::AttackScreenDetected);
        battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
        battle.observe_attack_submission(Some(Screen::Attack), at);
        at += ATTACK_SUBMISSION_STUCK_TIMEOUT;
        battle.observe_attack_submission(Some(Screen::Attack), at);
        assert!(battle.take_stuck_attack(at));

        // The pre-tap recheck did not confirm Attack, so no return was sent.
        at += Duration::from_secs(1);
        battle.observe_attack_submission(Some(Screen::Attack), at);
        assert!(!battle.take_stuck_attack(at));
        at += ATTACK_SUBMISSION_STUCK_TIMEOUT;
        battle.observe_attack_submission(Some(Screen::Attack), at);
        assert!(battle.take_stuck_attack(at));
    }

    #[test]
    fn slow_retry_preserves_command_only_picks_after_the_stability_timeout() {
        let mut battle = BattleState::new();
        let mode = NoblePhantasmDetectionMode::GaugeBeforeAttack;
        let mut at = Instant::now();
        let route = |battle: &BattleState, screen, now| {
            battle
                .attack_reentry_action(screen, now, mode, || panic!("must keep the submitted plan"))
        };
        let cards = (0..5)
            .map(|slot| command_card(slot, Some(42), Some("a"), None))
            .collect::<Vec<_>>();
        let plan = AttackRetryPlan {
            picks: replacement_command_card_picks(&[], &cards)
                .into_iter()
                .take(3)
                .collect(),
            cards,
            party_ids: [Some(42), None, None],
        };
        battle.transition(BattleFlowEvent::BattleActionable);
        battle.executed_turn_key = Some((0, 0));
        for event in [
            BattleFlowEvent::AttackButtonTapped { at },
            BattleFlowEvent::AttackScreenDetected,
            BattleFlowEvent::AttackCardsSubmitted { at },
        ] {
            assert!(battle.transition(event).accepted);
        }
        // The third tap missed. The same hand remains on screen after submission.
        for elapsed in 0..=5 {
            at += Duration::from_secs(1);
            battle.observe_attack_submission(Some(Screen::Attack), at);
            assert_eq!(battle.take_stuck_attack(at), elapsed == 5);
        }
        battle.transition(BattleFlowEvent::AttackReturnTapped { at });
        battle.observe_attack_submission(Some(Screen::Attack), at);
        assert_eq!(route(&battle, Screen::Attack, at), Some(Wait));
        at += ATTACK_RETRY_NAVIGATION_TIMEOUT;
        battle.observe_attack_submission(Some(Screen::Attack), at);
        assert!(!battle.take_stuck_attack(at));
        assert_eq!(route(&battle, Screen::Attack, at), Some(ReturnToBattle));
        battle.transition(BattleFlowEvent::AttackReturnTapped { at });
        let reopen = Some(ReopenAttack(AttackReentry::Retry));
        assert_eq!(route(&battle, Screen::Battle, at), reopen);
        battle.transition(BattleFlowEvent::AttackButtonTapped { at });
        at += ATTACK_RETRY_NAVIGATION_TIMEOUT;
        // The retry navigation wait expired. The next frame may still be Battle,
        // or it may finally show Attack. Neither may start a fresh turn.
        assert_eq!(route(&battle, Screen::Battle, at), reopen);
        assert!(!should_sample_np_gauge(mode, Some(&plan), || true));
        assert_eq!(route(&battle, Screen::Unknown, at), None);
        assert_eq!(route(&battle, Screen::Attack, at), Some(ReplayPicks));
        assert!(battle.pre_attack_nps.is_none());
        let nps = plan
            .retry_nps(|| panic!("unexpected NP read"))
            .unwrap()
            .unwrap();
        let picks = refresh_retry_picks_for_np_state(&plan.picks, &plan.cards, &nps, false);
        assert_eq!(pick_labels(&picks), ["C0", "C1", "C2"]);
        battle.transition(BattleFlowEvent::AttackScreenDetected);
        battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
        assert!(battle.awaiting_attack_resolution());
        assert_eq!(battle.current_turn_index, 0);
        assert_eq!(battle.executed_turn_key, Some((0, 0)));
        assert_eq!(route(&battle, Screen::Battle, at), None);
    }
}
