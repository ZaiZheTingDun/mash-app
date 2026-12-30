use super::*;

fn party() -> ObservedPartyState {
    party_with_frontline([1, 9, 478])
}

fn party_with_frontline([first, second, third]: [u32; 3]) -> ObservedPartyState {
    let ids = [first, second, third, 5, 15, 14];
    ObservedPartyState::new(std::array::from_fn(|index| {
        Some(PartyMemberRuntime {
            member_id: Some(format!("slot-{index}")),
            slot_index: index,
            servant_id: Some(ids[index]),
            is_support: index == 2,
        })
    }))
}

fn use_targeted_skill(party: &mut ObservedPartyState, caster: usize, skill: &str, target: usize) {
    let source = party.members[caster].as_ref().unwrap();
    let ally = party.members[target].as_ref().unwrap();
    let action = serde_json::from_value(serde_json::json!({
        "type": "servant", "id": format!("{caster}-{skill}"), "skill": skill,
        "servant": format!("servant_{}", caster + 1), "servantMemberId": source.member_id,
        "servantId": source.servant_id, "servantIsSupport": source.is_support,
        "target": format!("servant_{}", target + 1), "targetMemberId": ally.member_id,
        "targetServantId": ally.servant_id, "targetIsSupport": ally.is_support
    }))
    .unwrap();
    party.apply_action(&action);
}

fn skill() -> Action {
    serde_json::from_value(serde_json::json!({
        "type": "servant", "id": "lilith-s3", "servant": "servant_3",
        "servantId": 478, "servantMemberId": "slot-2", "servantIsSupport": true,
        "skill": "skill_3", "skillSelection": { "type": "SelectAddInfo", "index": 1, "optionCount": 2, "label": "付与する" }
    })).unwrap()
}

fn submitted_battle(party: ObservedPartyState) -> BattleState {
    let mut battle = BattleState::new();
    battle.observed_party = Some(party);
    battle.transition(BattleFlowEvent::BattleActionable);
    battle.transition(BattleFlowEvent::AttackScreenDetected);
    assert!(
        battle
            .transition(BattleFlowEvent::AttackCardsSubmitted { at: Instant::ZERO })
            .accepted
    );
    battle
}

#[test]
fn runtime_resolution_commits_the_support_retreat_once_after_hud_returns() {
    let mut party = party();
    let before = party.members.clone();
    assert!(party.apply_action(&skill()));
    party.submit_attack([2].into_iter());
    assert_eq!(party.members, before);
    let mut battle = submitted_battle(party);
    let at = Instant::ZERO;
    for (i, screen) in [
        Screen::Attack,
        Screen::Unknown,
        Screen::Attack,
        Screen::Battle,
    ]
    .into_iter()
    .enumerate()
    {
        let now = at + Duration::from_secs(i as u64 * 3);
        battle.observe_attack_submission(Some(screen), now);
        assert!(!battle.take_stuck_attack(now));
    }
    battle.transition(BattleFlowEvent::PostAttackHudWaitStarted {
        at: at + Duration::from_secs(9),
    });
    assert_eq!(battle.observed_party.as_ref().unwrap().members, before);
    assert!(
        battle
            .transition(BattleFlowEvent::PostAttackHudResolved)
            .accepted
    );
    let expected = [Some(1), Some(9), Some(5), Some(15), Some(14), None];
    assert_eq!(
        party_member_ids(&battle.observed_party.as_ref().unwrap().members),
        expected
    );
    assert!(
        !battle
            .transition(BattleFlowEvent::PostAttackHudResolved)
            .accepted
    );
    assert_eq!(
        party_member_ids(&battle.observed_party.as_ref().unwrap().members),
        expected
    );
}

#[test]
fn rejected_or_unselected_np_does_not_trigger_a_configured_retreat() {
    let mut party = party();
    assert!(party.apply_action(&skill()));
    let before = party.members.clone();
    // A configured NP was rejected, so only ordinary cards were submitted.
    party.submit_attack(std::iter::empty());
    party.resolve_attack();
    assert_eq!(party.members, before);
    party.submit_attack([2].into_iter());
    party.resolve_attack();
    assert_eq!(
        party_member_ids(&party.members),
        [Some(1), Some(9), Some(5), Some(15), Some(14), None]
    );
}

#[test]
fn unconfigured_runtime_turns_expire_the_buff_and_selection_retry_does_not_age_it() {
    let mut party = party();
    party.apply_action(&skill());
    let before = party.members.clone();
    for _ in 0..3 {
        party.submit_attack(std::iter::empty());
        party.submit_attack(std::iter::empty()); // stuck-selection recovery
        party.resolve_attack();
    }
    party.submit_attack([2].into_iter());
    party.resolve_attack();
    assert_eq!(party.members, before);
}

#[test]
fn np_sources_are_bound_before_the_chain_so_a_substitute_is_not_mistaken_for_the_source() {
    let mut party = party();
    party.members[0].as_mut().unwrap().servant_id = Some(258);
    party.members.swap(1, 2);
    party.members[3].as_mut().unwrap().servant_id = Some(16);
    let mut action = skill();
    if let Action::Servant { servant, .. } = &mut action {
        *servant = Some("servant_2".into());
    }
    party.apply_action(&action);
    // Chen Gong sacrifices Lilith; her queued NP must not be reassigned to the replacement.
    party.submit_attack([0, 1].into_iter());
    party.resolve_attack();
    assert_eq!(
        party_member_ids(&party.members),
        [Some(258), Some(16), Some(9), Some(15), Some(14), None]
    );
}

fn np(slot: u32) -> Pick {
    Pick::Np {
        slot,
        point: Point::new(0.5, 0.5),
        from_priority: format!("servant_{}_np", slot + 1),
    }
}

#[test]
fn grand_turn_two_resolves_the_substitute_even_with_an_identical_support() {
    let mut party = party();
    for (index, id) in [(1, 16), (2, 450), (3, 450)] {
        party.members[index].as_mut().unwrap().servant_id = Some(id);
    }
    let original = party.members.clone();
    let scene: AdvancedBattleScene = serde_json::from_value(serde_json::json!({
        "id": "archer", "turns": [
            {"id": "first"},
            {"id": "second", "actions": [{
                "type": "servant", "id": "sub", "skill": "skill_1",
                "servant": "servant_2", "servantId": 450, "servantMemberId": "slot-3"
            }]}
        ]
    }))
    .unwrap();
    let mut battle = submitted_battle(party);
    let progress = battle.grand_progress_mut();
    progress.startup_controls = Some(0);
    progress.prepared_turns = 1;
    battle
        .observed_party
        .as_mut()
        .unwrap()
        .submit_picks(&[np(1)]);
    assert_eq!(battle.grand_members(&scene, &original), original);
    assert!(
        battle
            .transition(BattleFlowEvent::PostAttackHudResolved)
            .accepted
    );
    let current = battle.grand_members(&scene, &original);
    assert_eq!(current[1], original[3]);
    assert_eq!(current[2], original[2]);
    let (turn, actions) = battle.grand_progress().next_turn(&scene).unwrap();
    assert_eq!(turn, 2);
    let resolved = resolve_available_member_action(&current, &original, &actions[0]).unwrap();
    assert!(
        matches!(resolved, Action::Servant { servant, servant_member_id, servant_is_support: false, .. }
        if servant.as_deref() == Some("servant_2") && servant_member_id.as_deref() == Some("slot-3"))
    );
    battle.current_scene_index = 1;
    assert_eq!(battle.grand_members(&scene, &original), current);
    assert_eq!(
        BattleState::new().grand_members(&scene, &original),
        original
    );
}

#[test]
fn matsunaga_np_and_elisabeth_skill_fill_the_leftmost_vacancy_first() {
    let mut party = party_with_frontline([458, 486, 478]);
    let original = party.members.clone();
    use_targeted_skill(&mut party, 0, "skill_3", 1);
    party.submit_picks(&[np(1)]);
    let mut battle = submitted_battle(party);
    assert_eq!(battle.observed_party.as_ref().unwrap().members, original);
    battle.transition(BattleFlowEvent::PostAttackHudResolved);
    let members = battle.observed_party.unwrap().members;
    assert_eq!(
        members,
        [
            original[3].clone(),
            original[4].clone(),
            original[2].clone(),
            original[5].clone(),
            None,
            None,
        ]
    );
    let skill = serde_json::from_value(serde_json::json!({
        "type":"servant", "id":"first-reserve", "servant":"servant_1",
        "servantMemberId":"slot-3", "skill":"skill_1"
    }))
    .unwrap();
    assert!(matches!(
        resolve_available_member_action(&members, &original, &skill),
        Some(Action::Servant { servant, .. }) if servant.as_deref() == Some("servant_1")
    ));
}

#[test]
fn a_single_reserve_fills_the_leftmost_of_two_np_vacancies() {
    let mut party = party();
    party.members[1].as_mut().unwrap().servant_id = Some(16);
    party.members[3] = None;
    party.members[5] = None;
    party.apply_action(&skill());
    party.submit_picks(&[np(2), np(1)]);
    party.resolve_attack();
    assert_eq!(
        party_member_ids(&party.members),
        [Some(1), Some(15), None, None, None, None]
    );
}

#[test]
fn chloe_reenters_after_the_only_reserve_fills_her_slot() {
    let mut party = party_with_frontline([388, 486, 478]);
    party.members[4] = None;
    party.members[5] = None;
    use_targeted_skill(&mut party, 0, "skill_2", 0);
    party.submit_picks(&[np(1)]);
    party.resolve_attack();
    assert_eq!(
        party_member_ids(&party.members),
        [Some(5), Some(388), Some(478), None, None, None]
    );
}

#[test]
fn chloe_stays_when_nobukatsu_and_arash_leave_her_alone() {
    let mut party = party_with_frontline([388, 294, 16]);
    use_targeted_skill(&mut party, 0, "skill_2", 0);
    party.submit_picks(&[np(1), np(2)]);
    party.resolve_attack();
    assert_eq!(
        party_member_ids(&party.members),
        [Some(388), Some(5), Some(15), Some(14), None, None]
    );
}

#[test]
fn crane_stays_when_nobukatsu_and_arash_leave_her_alone() {
    let mut party = party_with_frontline([307, 294, 16]);
    // At selection time Crane had at least 20 stars and all three NPs were available.
    party.submit_picks(&[np(1), np(2), np(0)]);
    party.resolve_attack();
    assert_eq!(
        party_member_ids(&party.members),
        [Some(307), Some(5), Some(15), Some(14), None, None]
    );
}

#[test]
fn crane_keeps_her_slot_when_the_previous_np_claims_the_only_reserve() {
    let mut party = party_with_frontline([307, 486, 478]);
    party.members[4..].fill(None);
    // Both NPs were selected, but Matsunaga may have already cleared the wave.
    party.submit_picks(&[np(1), np(0)]);
    party.resolve_attack();
    assert_eq!(
        party_member_ids(&party.members),
        [Some(307), Some(5), Some(478), None, None, None]
    );
}

#[test]
fn only_the_leftmost_chloe_withdraws_even_when_the_support_cast_first() {
    let mut party = party_with_frontline([388, 486, 388]);
    let original = party.members.clone();
    use_targeted_skill(&mut party, 2, "skill_2", 2);
    use_targeted_skill(&mut party, 0, "skill_2", 0);
    party.submit_picks(&[np(1)]);
    party.resolve_attack();
    assert_eq!(
        party.members,
        [
            original[3].clone(),
            original[4].clone(),
            original[2].clone(),
            original[5].clone(),
            original[0].clone(),
            None,
        ]
    );
}

#[test]
fn two_chloes_join_the_reserve_tail_in_field_order() {
    let mut party = party_with_frontline([388, 486, 388]);
    let original = party.members.clone();
    use_targeted_skill(&mut party, 2, "skill_2", 2);
    use_targeted_skill(&mut party, 0, "skill_2", 0);
    party.submit_picks(&[]);
    party.resolve_attack();
    assert_eq!(
        party.members,
        [3, 1, 4, 5, 0, 2].map(|index| original[index].clone())
    );
}

#[test]
fn chloe_can_withdraw_before_elisabeth_leaves_at_turn_end() {
    let mut party = party_with_frontline([458, 388, 486]);
    use_targeted_skill(&mut party, 0, "skill_3", 2);
    use_targeted_skill(&mut party, 1, "skill_2", 1);
    party.submit_picks(&[np(2)]);
    party.resolve_attack();
    assert_eq!(
        party_member_ids(&party.members),
        [Some(5), Some(15), Some(14), Some(388), None, None]
    );
}

#[test]
fn a_later_sacrifice_targets_a_surviving_ally_before_reserves_enter() {
    let mut party = party();
    party.members[0].as_mut().unwrap().servant_id = Some(16);
    party.members[1].as_mut().unwrap().servant_id = Some(258);
    party.submit_picks(&[np(0), np(1)]);
    party.resolve_attack();
    assert_eq!(
        party_member_ids(&party.members),
        [Some(5), Some(258), Some(15), Some(14), None, None]
    );
}

#[test]
fn grand_end_of_turn_skill_retires_its_caster_after_np_retreat() {
    let mut party = party();
    party.members[0].as_mut().unwrap().servant_id = Some(16);
    party.members[1].as_mut().unwrap().servant_id = Some(315);
    let original = party.members.clone();
    party.apply_action(
        &serde_json::from_value(serde_json::json!({
            "type":"servant", "id":"habetrot", "servant":"servant_2", "skill":"skill_3"
        }))
        .unwrap(),
    );
    party.submit_picks(&[np(0)]);
    assert_eq!(party.members, original);
    let mut battle = submitted_battle(party);
    battle.transition(BattleFlowEvent::PostAttackHudResolved);
    let scene = serde_json::from_value(serde_json::json!({"id":"next"})).unwrap();
    let members = battle.grand_members(&scene, &original);
    assert_eq!(members[0], original[3]);
    assert_eq!(members[1], original[4]);
    assert_eq!(members[3], original[5]);
}

#[test]
fn retry_replaces_the_np_before_post_attack_resolution() {
    let mut party = party();
    party.members[0].as_mut().unwrap().servant_id = Some(16);
    let original = party.members.clone();
    party.submit_picks(&[np(0)]);
    let mut battle = submitted_battle(party);
    for event in [
        BattleFlowEvent::BattleActionable,
        BattleFlowEvent::AttackScreenDetected,
        BattleFlowEvent::AttackCardsSubmitted { at: Instant::ZERO },
    ] {
        assert!(battle.transition(event).accepted);
    }
    battle.observed_party.as_mut().unwrap().submit_picks(&[]);
    assert!(
        battle
            .transition(BattleFlowEvent::PostAttackHudResolved)
            .accepted
    );
    assert_eq!(battle.observed_party.unwrap().members, original);
}
