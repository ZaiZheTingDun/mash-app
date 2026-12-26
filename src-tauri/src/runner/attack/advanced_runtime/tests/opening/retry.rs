use super::*;
use crate::runner::attack::decision::AttackDecision;
use crate::runner::tests::minimal_run_config_json;

fn selection(io: &mut Opening, scene: &AdvancedBattleScene) -> AttackRetryPlan {
    let (ids, supports) = io.frontline();
    let (cards, nps) = io.read_hand(&ids).unwrap().unwrap();
    let picks = GrandFollowup {
        scene,
        attack: &GrandAttack::resolve(scene, 1, &GrandCardStrategy::default()),
        servants: &[grand_config(ids[0].unwrap(), "buster", "damage")],
        class: GrandClass::Saber,
        prefer_crit: false,
        code_mode: CommandCodeMode::Strict,
        allow_np: true,
    }
    .choose(io, &cards, &nps, &ids, &supports);
    AttackRetryPlan {
        picks,
        cards,
        party_ids: ids,
    }
}

fn submit(battle: &mut BattleState, picks: &[Pick]) {
    let at = Instant::now();
    let entry = if battle.awaiting_attack_resolution() {
        BattleFlowEvent::AttackReturnTapped { at }
    } else {
        BattleFlowEvent::BattleActionable
    };
    for event in [
        entry,
        BattleFlowEvent::AttackButtonTapped { at },
        BattleFlowEvent::AttackScreenDetected,
        BattleFlowEvent::AttackCardsSubmitted { at },
    ] {
        assert!(battle.transition(event).accepted);
    }
    battle.observed_party.as_mut().unwrap().submit_picks(picks);
}

#[test]
fn command_only_retry_does_not_require_a_pre_attack_gauge_sample() {
    let mut scene = opening_scene();
    scene.turns[0].attack_mode = crate::GrandAttackMode::Normal;
    scene.turns[0].attack_priority = serde_json::from_value(json!([
        {"id":"a","card":"servant_1_quick"}
    ]))
    .unwrap();
    let config: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    assert_eq!(
        config.noble_phantasm_detection_mode,
        NoblePhantasmDetectionMode::GaugeBeforeAttack
    );
    let mut battle = BattleState::new();
    battle.grand_progress_mut().startup_controls = Some(0);
    battle.grand_progress_mut().prepared_turns = 1;
    let scenes = [scene];
    assert!(!AttackDecision::resolve(&config, &battle, &[], Some(&scenes)).requires_np());
    let mut io = Opening::new();
    let plan = selection(&mut io, &scenes[0]);
    battle.observed_party = Some(ObservedPartyState::new(io.members));
    submit(&mut battle, &plan.picks);
    assert!(!AttackDecision::resolve(&config, &battle, &[], Some(&scenes)).requires_np());
    assert!(battle.pre_attack_nps.is_none());
    let nps = plan
        .retry_nps(|| panic!("command-only retries must skip NP recognition"))
        .unwrap()
        .unwrap();
    let retry = refresh_retry_picks_for_np_state(&plan.picks, &plan.cards, &nps, false);
    assert_eq!(retry.len(), 3);
    assert_eq!(pick_labels(&retry), pick_labels(&plan.picks));
    submit(&mut battle, &retry);
    assert_eq!(battle.grand_progress().next_turn(&scenes[0]).unwrap().0, 2);
    assert!(
        battle
            .transition(BattleFlowEvent::PostAttackHudResolved)
            .accepted
    );
}

#[test]
fn retry_uses_fresh_gauge_digits_and_keeps_the_other_np_and_command_card() {
    let mut scene = opening_scene();
    scene.turns[0].attack_mode = crate::GrandAttackMode::Normal;
    scene.turns[0].attack_priority = serde_json::from_value(json!([
        {"id":"a","card":"servant_1_np","memberId":"own"},
        {"id":"b","card":"servant_2_np","memberId":"support","isSupport":true}
    ]))
    .unwrap();
    let mut io = Opening::new();
    let plan = selection(&mut io, &scene);
    assert_eq!(pick_labels(&plan.picks), ["NP0", "NP1", "C0"]);
    let mut battle = BattleState::new();
    battle.observed_party = Some(ObservedPartyState::new(io.members));
    submit(&mut battle, &plan.picks);

    // On returning to Battle, NP0 has lost charge but still looks bright.
    let frame = [90, 100, 0]
        .into_iter()
        .enumerate()
        .map(|(slot, percent)| NoblePhantasmMatch {
            gauge_sequence_value: Some(percent.to_string()),
            gauge_sequence_accepted: Some(true),
            gauge_hundreds_visible: Some(percent >= 100),
            np_glow_ready: Some(slot == 0),
            ..np_slot(slot as u32, slot == 0)
        })
        .collect();
    battle.pre_attack_nps = Some(aggregate_np_gauge_digit_samples(&vec![frame; 3]));
    let nps = plan
        .retry_nps(|| Ok(battle.pre_attack_nps.take()))
        .unwrap()
        .unwrap();
    let retry = refresh_retry_picks_for_np_state(&plan.picks, &plan.cards, &nps, false);
    assert_eq!(pick_labels(&retry), ["C1", "NP1", "C0"]);
}

#[test]
fn only_the_final_lilith_np_submission_can_bring_drake_to_the_front() {
    for (mode, still_ready, expected) in [
        (crate::GrandAttackMode::Normal, false, 478),
        (crate::GrandAttackMode::Grand, true, 65),
    ] {
        let mut io = Opening::new();
        io.members[0] = frontline_member("own", 0, 478, false);
        io.members[3] = frontline_member("drake", 3, 65, false);
        let mut scene = opening_scene();
        scene.turns[0].attack_mode = mode;
        scene.turns[0].grand_card_strategy = Some(opening_strategy(478));
        scene.turns[0].attack_priority = serde_json::from_value(json!([
            {"id":"np","card":"servant_1_np","memberId":"own"}
        ]))
        .unwrap();
        scene.turns[1].actions = serde_json::from_value(json!([{
            "type":"servant","id":"drake-s3","servant":"servant_1","servantId":65,
            "servantMemberId":"drake","skill":"skill_3"
        }]))
        .unwrap();
        let mut party = ObservedPartyState::new(io.members.clone());
        assert!(party.apply_action(&serde_json::from_value(json!({
            "type":"servant","id":"lilith-s3","servant":"servant_1","servantId":478,
            "servantMemberId":"own","skill":"skill_3",
            "skillSelection":{"type":"SelectAddInfo","index":1,"optionCount":2,"label":"付与する"}
        })).unwrap()));
        let mut battle = BattleState::new();
        battle.observed_party = Some(party);
        battle.grand_progress_mut().startup_controls = Some(0);
        battle.grand_progress_mut().prepared_turns = 1;
        let plan = selection(&mut io, &scene);
        assert!(matches!(plan.picks[0], Pick::Np { slot: 0, .. }));
        submit(&mut battle, &plan.picks);
        let nps = plan
            .retry_nps(|| Ok(Some(vec![np_slot(0, still_ready)])))
            .unwrap()
            .unwrap();
        let retry = refresh_retry_picks_for_np_state(&plan.picks, &plan.cards, &nps, false);
        assert_eq!(retry.len(), 3);
        assert_eq!(matches!(retry[0], Pick::Np { slot: 0, .. }), still_ready);
        submit(&mut battle, &retry);
        assert_eq!(battle.grand_members(&scene, &io.members), io.members);
        assert_eq!(battle.grand_progress().prepared_turns, 1);
        assert!(
            battle
                .transition(BattleFlowEvent::PostAttackHudResolved)
                .accepted
        );
        assert!(
            !battle
                .transition(BattleFlowEvent::PostAttackHudResolved)
                .accepted
        );
        let members = battle.grand_members(&scene, &io.members);
        assert_eq!(members[0].as_ref().unwrap().servant_id, Some(expected));
        assert_eq!(members[3].is_none(), still_ready);
        let (_, actions) = battle.grand_progress().next_turn(&scene).unwrap();
        let drake = resolve_available_member_action(&members, &io.members, &actions[0]);
        assert_eq!(drake.is_some(), still_ready);
    }
}
