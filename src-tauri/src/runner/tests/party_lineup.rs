use super::*;

#[test]
fn normal_current_party_ids_apply_executed_order_change_before_attack() {
    let scene = normal_scene(
        "scene_1",
        vec![normal_turn(
            vec![Action::Equipment {
                id: "eq_1".into(),
                skill: Some("skill_3".into()),
                target: None,
                target_member_id: None,
                target_servant_id: None,
                target_is_support: false,
                order_change: Some(crate::OrderChangeSelection {
                    front: Some("servant_1".into()),
                    front_member_id: None,
                    front_servant_id: None,
                    front_is_support: false,
                    back: Some("servant_4".into()),
                    back_member_id: None,
                    back_servant_id: None,
                    back_is_support: false,
                }),
            }],
            vec![],
        )],
    );

    let party_ids = normal_current_party_ids_from(
        [Some(10), Some(20), Some(30), Some(40), None, None],
        &[scene],
        0,
        0,
        Some((0, 0)),
    );

    assert_eq!(party_ids, [Some(40), Some(20), Some(30)]);
}

fn arash_then_waver() -> ([Option<PartyMemberRuntime>; 6], Vec<BattleScene>) {
    let original = [
        frontline_member("arash", 0, 16, false),
        frontline_member("ally", 1, 150, false),
        frontline_member("support", 2, 1, true),
        frontline_member("waver", 3, 37, false),
        None,
        None,
    ];
    let scenes: Vec<BattleScene> = serde_json::from_value(serde_json::json!([{
        "id":"wave", "turns":[
            {"id":"before","attackPriority":[{"id":"retire","card":"servant_1_np"}]},
            {"id":"after","preparationActions":[{"id":"buff","type":"servant",
                "servant":"servant_1","servantMemberId":"waver","servantId":37,"skill":"skill_1"}]}
        ]
    }]))
    .unwrap();
    (original, scenes)
}

#[test]
fn ordinary_card_substitution_keeps_arash_and_skips_the_reserves_next_skill() {
    let (original, scenes) = arash_then_waver();
    let mut battle = BattleState::new();
    battle.last_screen_scene = Some(1);
    battle.executed_turn_key = Some((0, 0));
    battle.record_normal_submission(&scenes, &[], Some(vec![]));
    battle.record_normal_submission(&scenes, &[], Some(vec![0])); // duplicate report must not overwrite
    battle.update_normal_turn(false, true);
    let members = normal_current_party_members_from(original.clone(), &scenes, &battle);
    assert_eq!(members, original);
    let action = &scenes[0].turns[1].preparation_actions[0];
    assert!(resolve_available_member_action(&members, &original, action).is_none());
}

#[test]
fn only_submitted_nps_count_toward_second_use_even_beyond_configured_turns() {
    let original = [
        frontline_member("snake", 0, 463, false),
        frontline_member("ally", 1, 150, false),
        frontline_member("support", 2, 1, true),
        frontline_member("reserve", 3, 37, false),
        None,
        None,
    ];
    let np = serde_json::from_value(serde_json::json!({"id":"np","card":"servant_1_np"})).unwrap();
    let scenes = [
        normal_scene("wave_1", vec![normal_turn(vec![], vec![np])]),
        normal_scene("wave_2", vec![normal_turn(vec![], vec![])]),
    ];
    let mut battle = BattleState::new();
    battle.last_screen_scene = Some(1);
    for slots in [vec![], vec![0]] {
        battle.record_normal_submission(&scenes, &[], Some(slots));
        battle.update_normal_turn(false, true);
        let full = normal_current_party_members_from(original.clone(), &scenes, &battle);
        assert_eq!(full, original);
    }
    battle.record_normal_submission(&scenes, &[], Some(vec![0]));
    battle.current_scene_index = 1;
    battle.update_normal_turn(true, true);
    let full = normal_current_party_members_from(original.clone(), &scenes, &battle);
    assert_eq!(full[0], original[3]);
}

#[test]
fn takeover_does_not_swap_in_waver_before_his_next_skill() {
    let original = [
        frontline_member("arash", 0, 16, false),
        frontline_member("ally", 1, 150, false),
        frontline_member("support", 2, 1, true),
        frontline_member("waver", 3, 37, false),
        None,
        None,
    ];
    let scenes: Vec<BattleScene> = serde_json::from_value(serde_json::json!([
        {"id":"wave1","turns":[{"id":"one"}]},
        {"id":"wave2","turns":[
            {"id":"swap","preparationActions":[{"id":"order","type":"equipment","skill":"skill_3",
                "orderChange":{"front":"servant_1","frontMemberId":"arash","back":"servant_4","backMemberId":"waver"}}]},
            {"id":"next","preparationActions":[{"id":"buff","type":"servant","servant":"servant_1",
                "servantMemberId":"waver","servantId":37,"skill":"skill_2"}]}
        ]}
    ])).unwrap();
    for (prepared, slots) in [(false, Some(vec![])), (true, Some(vec![])), (false, None)] {
        let mut battle = BattleState::new();
        battle.align_takeover_scene(Some((2, 3)));
        if prepared {
            battle.executed_turn_key = Some((1, 0));
            battle
                .applied_actions
                .insert(0, scenes[1].turns[0].preparation_actions[0].clone());
        }
        battle.record_normal_submission(&scenes, &[], slots);
        battle.update_normal_turn(false, true);
        let full = normal_current_party_members_from(original.clone(), &scenes, &battle);
        let skill = &scenes[1].turns[1].preparation_actions[0];
        let resolved = resolve_available_member_action(&full, &original, skill);
        assert_eq!(
            resolved.is_some(),
            prepared,
            "cannot cast Waver's skill on Arash"
        );
        assert_eq!(full[0], original[if prepared { 3 } else { 0 }]);
    }
}

#[test]
fn takeover_skips_unused_end_of_turn_skills_but_replays_observed_nps() {
    let original = [
        frontline_member("arash", 0, 16, false),
        frontline_member("habetrot", 1, 315, false),
        frontline_member("support", 2, 1, true),
        frontline_member("waver", 3, 37, false),
        frontline_member("merlin", 4, 150, false),
        None,
    ];
    let scenes: Vec<BattleScene> = serde_json::from_value(serde_json::json!([
        {"id":"wave1","turns":[{"id":"skill","preparationActions":[{
            "id":"retire","type":"servant","servant":"servant_2","servantMemberId":"habetrot",
            "servantId":315,"skill":"skill_3","target":"servant_3","targetMemberId":"support","targetIsSupport":true
        }]}]},
        {"id":"wave2","turns":[{"id":"next"}]}
    ])).unwrap();
    let mut battle = BattleState::new();
    battle.align_takeover_scene(Some((1, 2)));
    battle.record_normal_submission(&scenes, &[], Some(vec![0]));
    battle.current_scene_index = 1;
    battle.update_normal_turn(true, true);
    let full = normal_current_party_members_from(original.clone(), &scenes, &battle);
    assert_eq!(full[0], original[3], "Arash's submitted NP counts");
    assert_eq!(full[1], original[1], "Habetrot did not use skill 3");
}

#[test]
fn a_replacement_with_the_same_id_does_not_inherit_the_casters_retirement() {
    // Chen Gong sacrifices our Habetrot. The support copy filling her slot
    // must not receive the end-of-turn effect of the removed member.
    let original = [
        frontline_member("own", 0, 315, false),
        frontline_member("gong", 1, 258, false),
        frontline_member("ally", 2, 150, false),
        frontline_member("support", 3, 315, true),
        frontline_member("reserve", 4, 37, false),
        None,
    ];
    let scenes = [normal_scene("wave", vec![normal_turn(vec![], vec![])])];
    let mut battle = BattleState::new();
    battle.align_takeover_scene(Some((1, 1)));
    battle.executed_turn_key = Some((0, 0));
    battle.applied_actions.insert(0,serde_json::from_value(serde_json::json!({
        "id":"retire","type":"servant","servant":"servant_1","servantMemberId":"own","skill":"skill_3",
        "target":"servant_3"
    })).unwrap());
    battle.record_normal_submission(&scenes, &[], Some(vec![1]));
    battle.update_normal_turn(false, true);
    let members = normal_current_party_members_from(original.clone(), &scenes, &battle);
    assert_eq!(members[0], original[3]);
    assert_eq!(members[3], original[4]);
}

#[test]
fn taking_over_wave_two_never_replaces_wave_one_with_the_manual_hand() {
    let original = [
        frontline_member("arash", 0, 16, false),
        frontline_member("ally", 1, 150, false),
        frontline_member("support", 2, 1, true),
        frontline_member("reserve", 3, 37, false),
        None,
        None,
    ];
    let scenes: Vec<BattleScene> = serde_json::from_value(serde_json::json!([
        {"id":"wave1", "turns":[{"id":"one"}, {"id":"two",
            "attackPriority":[{"id":"retire","card":"servant_1_np"}]}]},
        {"id":"wave2", "turns":[{"id":"three"}]},
        {"id":"wave3", "turns":[{"id":"four"}]}
    ]))
    .unwrap();
    for scene in [Some((2, 3)), None, Some((0, 3)), Some((4, 3))] {
        let mut battle = BattleState::new();
        battle.align_takeover_scene(scene);
        assert!(battle.executed_turn_key.is_none());
        battle.record_normal_submission(&scenes, &[], Some(vec![]));
        if scene == Some((2, 3)) {
            assert_eq!(battle.current_scene_index, 1);
            assert_eq!(battle.normal_submissions[&(1, 0)].np_slots, Some(vec![]));
            battle.align_takeover_scene(Some((1, 3)));
            assert_eq!(battle.last_screen_scene, Some(2));
        } else {
            assert!(battle.normal_submissions.is_empty());
            assert!(battle.last_screen_scene.is_none());
        }
        let tick = tick_scene_state(
            battle.last_screen_scene,
            battle.current_scene_index,
            None,
            Some(3),
        );
        battle.current_scene_index = tick.current_scene_index;
        battle.last_screen_scene = tick.last_screen_scene;
        battle.update_normal_turn(true, true);
        assert!(battle.pending_takeover.is_none());
        assert!(!battle.normal_submissions.contains_key(&(0, 0)));
        let full = normal_current_party_members_from(original.clone(), &scenes, &battle);
        assert_eq!(
            full[0], original[3],
            "wave one's second turn still retires Arash"
        );
    }
}

#[test]
fn unlocated_hand_is_saved_if_the_following_hud_proves_wave_one() {
    let (original, scenes) = arash_then_waver();
    for used_np in [false, true] {
        let mut battle = BattleState::new();
        battle.align_takeover_scene(None);
        let slots = if used_np { vec![0] } else { vec![] };
        battle.record_normal_submission(&scenes, &[], Some(slots.clone()));
        assert!(battle.normal_submissions.is_empty());
        assert!(battle.pending_takeover.is_some());
        // A missing HUD still leaves the hand pending. BATTLE 1/2 later
        // proves this hand did not clear the first wave.
        assert!(matches!(
            battle.initial_hud_read_gate(true, None, Instant::now()),
            HudReadGate::Waiting { .. }
        ));
        assert_eq!(
            battle.initial_hud_read_gate(true, Some((1, 2)), Instant::now()),
            HudReadGate::Ready
        );
        let tick = tick_scene_state(None, 0, None, Some(1));
        battle.last_screen_scene = tick.last_screen_scene;
        battle.update_normal_turn(false, true);
        let full = normal_current_party_members_from(original.clone(), &scenes, &battle);
        let skill = &scenes[0].turns[1].preparation_actions[0];
        let resolved = resolve_available_member_action(&full, &original, skill);
        assert_eq!(
            resolved.is_some(),
            used_np,
            "only an observed NP brings in Waver"
        );
        assert!(battle.pending_takeover.is_none());
        assert_eq!(battle.normal_submissions[&(0, 0)].np_slots, Some(slots));
        assert_eq!(battle.current_turn_index, 1);
    }
}

#[test]
fn manual_np_slots_follow_configured_order_only_until_tap_order_is_known() {
    let scenes: Vec<BattleScene> = serde_json::from_value(serde_json::json!([{
        "id":"wave", "turns":[{"id":"a","attackPriority":[
            {"id":"first","card":"servant_2_np"}, {"id":"second","card":"servant_1_np"}
        ]}]
    }]))
    .unwrap();
    let mut battle = BattleState::new();
    battle.last_screen_scene = Some(1);
    battle.record_normal_submission(&scenes, &[], Some(vec![0, 1]));
    assert_eq!(
        battle.normal_submissions[&(0, 0)].np_slots,
        Some(vec![1, 0])
    );
    let pick = |slot| Pick::Np {
        slot,
        point: Point::new(0.5, 0.5),
        from_priority: String::new(),
    };
    battle.update_normal_turn(false, true);
    battle.record_normal_submission(&scenes, &[pick(0), pick(1)], Some(vec![0, 1, 2]));
    assert_eq!(
        battle.normal_submissions[&(0, 1)].np_slots,
        Some(vec![2, 0, 1])
    );
    battle.update_normal_turn(false, true);
    battle.record_normal_submission(&scenes, &[pick(0), pick(1), pick(0)], Some(vec![0, 1]));
    assert_eq!(
        battle.normal_submissions[&(0, 2)].np_slots,
        Some(vec![1, 0])
    );
}

#[test]
fn normal_current_party_ids_apply_previous_scene_np_retreat_before_attack() {
    let scene_1 = normal_scene(
        "scene_1",
        vec![normal_turn(
            vec![],
            vec![AttackCard {
                command_code_id: None,
                id: "atk_1".into(),
                card: Some("servant_2_np".into()),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        )],
    );
    let scene_2 = normal_scene("scene_2", vec![normal_turn(vec![], vec![])]);

    let party_ids = normal_current_party_ids_from(
        [Some(284), Some(16), Some(315), Some(211), None, None],
        &[scene_1, scene_2],
        1,
        0,
        Some((1, 0)),
    );

    assert_eq!(party_ids, [Some(284), Some(211), Some(315)]);
}

#[test]
fn normal_current_party_ids_replace_matsunaga_after_his_np() {
    let scene = normal_scene(
        "scene_1",
        vec![
            normal_turn(
                vec![],
                vec![AttackCard {
                    command_code_id: None,
                    id: "matsunaga_np".into(),
                    card: Some("servant_2_np".into()),
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            ),
            normal_turn(vec![], vec![]),
        ],
    );
    let initial = [Some(284), Some(486), Some(315), Some(211), None, None];

    assert_eq!(
        normal_current_party_ids_from(initial, std::slice::from_ref(&scene), 0, 0, Some((0, 0))),
        [Some(284), Some(486), Some(315)]
    );
    assert_eq!(
        normal_current_party_ids_from(initial, &[scene], 0, 1, Some((0, 1))),
        [Some(284), Some(211), Some(315)]
    );
}

#[test]
fn normal_current_party_ids_do_not_apply_current_scene_np_before_attack() {
    let scene = normal_scene(
        "scene_1",
        vec![normal_turn(
            vec![],
            vec![AttackCard {
                command_code_id: None,
                id: "atk_1".into(),
                card: Some("servant_2_np".into()),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        )],
    );

    let party_ids = normal_current_party_ids_from(
        [Some(284), Some(16), Some(315), Some(211), None, None],
        &[scene],
        0,
        0,
        Some((0, 0)),
    );

    assert_eq!(party_ids, [Some(284), Some(16), Some(315)]);
}

#[test]
fn normal_current_party_ids_do_not_repeat_last_turn_prep_after_configured_turns() {
    let scene = normal_scene(
        "scene_1",
        vec![
            normal_turn(vec![], vec![]),
            normal_turn(
                vec![Action::Equipment {
                    id: "eq_1".into(),
                    skill: Some("skill_3".into()),
                    target: None,
                    target_member_id: None,
                    target_servant_id: None,
                    target_is_support: false,
                    order_change: Some(crate::OrderChangeSelection {
                        front: Some("servant_1".into()),
                        front_member_id: None,
                        front_servant_id: None,
                        front_is_support: false,
                        back: Some("servant_4".into()),
                        back_member_id: None,
                        back_servant_id: None,
                        back_is_support: false,
                    }),
                }],
                vec![],
            ),
        ],
    );

    let party_ids = normal_current_party_ids_from(
        [Some(10), Some(20), Some(30), Some(40), None, None],
        &[scene],
        0,
        2,
        None,
    );

    assert_eq!(party_ids, [Some(40), Some(20), Some(30)]);
}

#[test]
fn normal_current_party_ids_apply_previous_scene_end_of_turn_skill_exit() {
    let scene_1 = normal_scene(
        "scene_1",
        vec![normal_turn(
            vec![Action::Servant {
                id: "sa_1".into(),
                servant: Some("servant_1".into()),
                servant_member_id: None,
                servant_id: None,
                servant_is_support: false,
                skill: Some("skill_3".into()),
                skill_form_id: None,
                skill_selection: None,
                target: None,
                target_member_id: None,
                target_servant_id: None,
                target_is_support: false,
            }],
            vec![],
        )],
    );
    let scene_2 = normal_scene("scene_2", vec![normal_turn(vec![], vec![])]);

    let party_ids = normal_current_party_ids_from(
        [Some(315), Some(434), Some(384), Some(11), Some(22), None],
        &[scene_1, scene_2],
        1,
        0,
        Some((1, 0)),
    );

    assert_eq!(party_ids, [Some(11), Some(434), Some(384)]);
}

#[test]
fn party_lineup_change_swaps_support_from_configured_back_slot() {
    let mut ids = [Some(8), Some(434), Some(384), Some(11), Some(22), Some(999)];
    let action = Action::Equipment {
        id: "a1".into(),
        skill: Some("skill_3".into()),
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
        order_change: Some(crate::OrderChangeSelection {
            front: Some("servant_2".into()),
            front_member_id: None,
            front_servant_id: None,
            front_is_support: false,
            back: Some("servant_6".into()),
            back_member_id: None,
            back_servant_id: None,
            back_is_support: false,
        }),
    };

    apply_party_lineup_change(&mut ids, &action);

    assert_eq!(
        ids,
        [Some(8), Some(999), Some(384), Some(11), Some(22), Some(434)]
    );
}

#[test]
fn party_lineup_change_does_not_apply_end_of_turn_skill_by_default() {
    let mut ids = [Some(388), Some(434), Some(384), Some(11), Some(22), None];
    let action = Action::Servant {
        id: "a1".into(),
        servant: Some("servant_1".into()),
        servant_member_id: None,
        servant_id: None,
        servant_is_support: false,
        skill: Some("skill_2".into()),
        skill_form_id: None,
        skill_selection: None,
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };

    apply_party_lineup_change(&mut ids, &action);

    assert_eq!(
        ids,
        [Some(388), Some(434), Some(384), Some(11), Some(22), None]
    );
}

#[test]
fn party_lineup_change_applies_end_of_turn_servant_skill_withdraw_rule() {
    let mut ids = [Some(388), Some(434), Some(384), Some(11), Some(22), None];
    let action = Action::Servant {
        id: "a1".into(),
        servant: Some("servant_1".into()),
        servant_member_id: None,
        servant_id: None,
        servant_is_support: false,
        skill: Some("skill_2".into()),
        skill_form_id: None,
        skill_selection: None,
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };

    apply_party_lineup_change_at(&mut ids, &action, ChangeOrderTiming::EndOfTurn);

    assert_eq!(
        ids,
        [Some(11), Some(434), Some(384), Some(22), Some(388), None]
    );
}

#[test]
fn miss_crane_np_moves_to_reserve_tail_and_preserves_member_identity() {
    let original = [
        frontline_member("merlin", 0, 150, false),
        frontline_member("crane-support", 1, 307, true),
        frontline_member("waver", 2, 37, false),
        frontline_member("crane-owned", 3, 307, false),
        frontline_member("mash", 4, 1, false),
        frontline_member("altria", 5, 2, false),
    ];
    let mut members = original.clone();
    let mut counts = HashMap::new();
    let card: AttackCard = serde_json::from_value(serde_json::json!({
        "id": "crane-np", "card": "servant_2_np"
    }))
    .unwrap();
    apply_attack_card_member_lineup_change(&mut members, &card, &mut counts);
    assert_eq!(
        members,
        [
            original[0].clone(),
            original[3].clone(),
            original[2].clone(),
            original[4].clone(),
            original[5].clone(),
            original[1].clone(),
        ]
    );
    assert_eq!(counts.get(original[1].as_ref().unwrap()), Some(&1));
    assert!(!counts.contains_key(original[3].as_ref().unwrap()));
}

#[test]
fn miss_crane_np_retreat_handles_partial_reserves_and_frontline_restrictions() {
    for (initial, expected) in [
        (
            [Some(307), Some(150), Some(37), None, Some(1), Some(2)],
            [Some(1), Some(150), Some(37), Some(2), Some(307), None],
        ),
        (
            [Some(307), Some(150), Some(37), None, None, Some(1)],
            [Some(1), Some(150), Some(37), Some(307), None, None],
        ),
        (
            [Some(307), Some(150), Some(37), None, None, None],
            [Some(307), Some(150), Some(37), None, None, None],
        ),
        (
            [Some(307), None, None, Some(1), Some(2), None],
            [Some(307), None, None, Some(1), Some(2), None],
        ),
    ] {
        let mut members = std::array::from_fn(|i| {
            initial[i].map(|id| runtime_member(&format!("slot-{i}"), i, id, false))
        });
        let card: AttackCard = serde_json::from_value(serde_json::json!({
            "id": "crane-np", "card": "servant_1_np"
        }))
        .unwrap();
        apply_attack_card_member_lineup_change(&mut members, &card, &mut HashMap::new());
        assert_eq!(party_member_ids(&members), expected);
    }
}

#[test]
fn party_lineup_change_removes_habetrot_at_end_of_turn_after_third_skill() {
    let mut ids = [Some(315), Some(434), Some(384), Some(11), Some(22), None];
    let action = Action::Servant {
        id: "a1".into(),
        servant: Some("servant_1".into()),
        servant_member_id: None,
        servant_id: None,
        servant_is_support: false,
        skill: Some("skill_3".into()),
        skill_form_id: None,
        skill_selection: None,
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };

    apply_party_lineup_change_at(&mut ids, &action, ChangeOrderTiming::EndOfTurn);

    assert_eq!(ids, [Some(11), Some(434), Some(384), Some(22), None, None]);
}

#[test]
fn party_lineup_change_removes_ultimate_elisabeth_at_end_of_turn_after_third_skill() {
    let mut ids = [Some(8), Some(458), Some(384), Some(11), Some(22), None];
    let action = Action::Servant {
        id: "a1".into(),
        servant: Some("servant_2".into()),
        servant_member_id: None,
        servant_id: None,
        servant_is_support: false,
        skill: Some("skill_3".into()),
        skill_form_id: None,
        skill_selection: None,
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };

    apply_party_lineup_change_at(&mut ids, &action, ChangeOrderTiming::EndOfTurn);

    assert_eq!(ids, [Some(8), Some(11), Some(384), Some(22), None, None]);
}
