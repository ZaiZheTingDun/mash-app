use super::*;

fn party() -> [Option<PartyMemberRuntime>; 6] {
    std::array::from_fn(|index| {
        Some(PartyMemberRuntime {
            member_id: Some(format!("slot-{index}")),
            slot_index: index,
            servant_id: Some([478, 150, 37, 478, 1, 2][index]),
            is_support: index == 3,
        })
    })
}

fn skill(selection: serde_json::Value) -> Action {
    serde_json::from_value(serde_json::json!({
        "type": "servant", "id": "lilith-s3", "servant": "servant_1", "skill": "skill_3", "skillSelection": selection
    })).unwrap()
}

fn chosen(index: u32) -> serde_json::Value {
    serde_json::json!({ "type": "SelectAddInfo", "index": index, "optionCount": 2 })
}

fn card(value: &str) -> AttackCard {
    serde_json::from_value(serde_json::json!({ "id": "attack", "card": value })).unwrap()
}

fn turn(actions: Vec<Action>, attacks: Vec<AttackCard>) -> BattleTurn {
    serde_json::from_value(serde_json::json!({
        "id": "turn", "preparationActions": actions, "attackPriority": attacks
    }))
    .unwrap()
}

fn scene(turns: Vec<BattleTurn>) -> BattleScene {
    serde_json::from_value(serde_json::json!({ "id": "wave", "turns": turns })).unwrap()
}

#[test]
fn only_the_explicit_self_destruct_choice_arms_retreat() {
    for selection in [
        serde_json::Value::Null,
        chosen(0),
        serde_json::json!({ "type": "SelectAddInfo", "index": 1 }),
        serde_json::json!({ "type": "selectTreasureDeviceInfo", "index": 1, "optionCount": 2 }),
    ] {
        let mut members = party();
        let mut state = ConditionalRetreatState::default();
        state.observe_skill(&members, &skill(selection));
        state.apply_np(&mut members, 0, &mut HashMap::new());
        assert_eq!(members, party());
    }
}

#[test]
fn own_np_consumes_once_without_killing_the_support_replacement() {
    let original = party();
    let mut members = original.clone();
    let mut state = ConditionalRetreatState::default();
    let mut counts = HashMap::new();
    state.observe_skill(&members, &skill(chosen(1)));
    state.observe_skill(&members, &skill(chosen(0)));
    state.apply_np(&mut members, 1, &mut counts);
    assert_eq!(members, original);
    state.apply_np(&mut members, 0, &mut counts);
    assert_eq!(
        members,
        [
            original[3].clone(),
            original[1].clone(),
            original[2].clone(),
            original[4].clone(),
            original[5].clone(),
            None
        ]
    );
    let after = members.clone();
    state.apply_np(&mut members, 0, &mut counts);
    assert_eq!(members, after);
}

#[test]
fn normal_replay_expires_after_three_turns_and_does_not_apply_current_attack_early() {
    for np_turn in 0..4 {
        let turns = (0..np_turn + 2)
            .map(|index| {
                turn(
                    if index == 0 {
                        vec![skill(chosen(1))]
                    } else {
                        vec![]
                    },
                    if index == np_turn {
                        vec![card("servant_1_np")]
                    } else {
                        vec![]
                    },
                )
            })
            .collect();
        let scenes = [scene(turns)];
        let before =
            normal_current_party_members_from(party(), &scenes, 0, np_turn, Some((0, np_turn)));
        assert_eq!(before[0], party()[0]);
        let after = normal_current_party_members_from(party(), &scenes, 0, np_turn + 1, None);
        assert_eq!(after[0], party()[if np_turn < 3 { 3 } else { 0 }]);
    }
}

#[test]
fn armed_effect_survives_wave_changes() {
    let scenes = [
        scene(vec![turn(vec![skill(chosen(1))], vec![])]),
        scene(vec![
            turn(vec![], vec![card("servant_1_np")]),
            turn(vec![], vec![]),
        ]),
    ];
    let after = normal_current_party_members_from(party(), &scenes, 1, 1, None);
    assert_eq!(after[0], party()[3]);
}

#[test]
fn reserve_turns_do_not_age_the_effect_and_swaps_preserve_its_owner() {
    let mut members = party();
    let mut state = ConditionalRetreatState::default();
    state.observe_skill(&members, &skill(chosen(1)));
    members.swap(0, 4);
    for _ in 0..4 {
        state.end_turn(&members);
    }
    members.swap(0, 4);
    state.apply_np(&mut members, 0, &mut HashMap::new());
    assert_eq!(members[0], party()[3]);
}

#[test]
fn saved_support_in_slot_three_retires_before_the_next_wave() {
    let original = std::array::from_fn(|index| {
        Some(PartyMemberRuntime {
            member_id: Some(format!("slot-{index}")),
            slot_index: index,
            servant_id: Some([1, 9, 478, 5, 15, 14][index]),
            is_support: index == 2,
        })
    });
    let scenes: Vec<BattleScene> = serde_json::from_value(serde_json::json!([
        { "id": "wave-1", "turns": [{
            "id": "turn-1", "attackMode": "normal",
            "preparationActions": [{
                "type": "servant", "id": "s3", "servant": "servant_3",
                "servantMemberId": "slot-2", "servantId": 478, "servantIsSupport": true,
                "skill": "skill_3", "skillSelection": {
                    "index": 1, "label": "付与する", "optionCount": 2, "type": "SelectAddInfo"
                }, "target": null, "targetMemberId": null, "targetServantId": null, "targetIsSupport": false
            }],
            "attackPriority": [{ "id": "np", "card": "servant_3_np", "isSupport": true, "memberId": "slot-2", "servantId": 478 }]
        }] },
        { "id": "wave-2", "turns": [{ "id": "turn-2", "preparationActions": [], "attackPriority": [] }] }
    ])).unwrap();
    let after = normal_current_party_members_from(original.clone(), &scenes, 1, 0, None);
    assert_eq!(
        after,
        [
            original[0].clone(),
            original[1].clone(),
            original[3].clone(),
            original[4].clone(),
            original[5].clone(),
            None
        ]
    );
}

#[test]
fn hidden_normal_np_does_not_consume_the_buff_or_skip_end_of_turn_skills() {
    for mode in [AttackMode::Critical, AttackMode::Advanced] {
        let mut original = party();
        original[1].as_mut().unwrap().servant_id = Some(315);
        let habetrot = serde_json::from_value(serde_json::json!({
            "type": "servant", "id": "withdraw", "servant": "servant_2", "skill": "skill_3"
        }))
        .unwrap();
        let mut first = turn(vec![skill(chosen(1)), habetrot], vec![card("servant_1_np")]);
        first.attack_mode = mode;
        let scenes = [scene(vec![first, turn(vec![], vec![card("servant_1_np")])])];
        let before = normal_current_party_members_from(original.clone(), &scenes, 0, 1, None);
        assert_eq!(before[0], original[0]);
        assert_eq!(before[1], original[3]);
        let after = normal_current_party_members_from(original.clone(), &scenes, 0, 2, None);
        assert_eq!(after[0], original[4]);
    }
}

#[test]
fn repeated_np_priorities_count_as_one_use_per_turn() {
    let mut original = party();
    original[0].as_mut().unwrap().servant_id = Some(463);
    let scenes = [scene(vec![
        turn(vec![], vec![card("servant_1_np"), card("servant_1_np")]),
        turn(vec![], vec![card("servant_1_np")]),
    ])];
    let before = normal_current_party_members_from(original.clone(), &scenes, 0, 1, None);
    assert_eq!(before[0], original[0]);
    let after = normal_current_party_members_from(original.clone(), &scenes, 0, 2, None);
    assert_eq!(after[0], original[3]);
}
