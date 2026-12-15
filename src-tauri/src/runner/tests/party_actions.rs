use super::*;

#[test]
fn grand_auto_order_change_targets_front_servant_with_most_cards() {
    let cards = vec![
        command_card(0, Some(20), Some("a"), None),
        command_card(1, Some(10), Some("q"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(30), Some("a"), None),
        command_card(4, Some(10), Some("b"), None),
    ];
    for grand_class in [GrandClass::Saber, GrandClass::Caster] {
        let action = grand_auto_order_change_action(
            &cards,
            &[Some(10), Some(20), Some(30)],
            &[false, false, false],
            &[grand_config_at(4, 99, "buster", "damage")],
            grand_class,
        )
        .unwrap()
        .unwrap();

        match action {
            Action::Equipment {
                skill,
                order_change: Some(order_change),
                ..
            } => {
                assert_eq!(skill.as_deref(), Some("skill_3"));
                assert_eq!(order_change.front.as_deref(), Some("servant_1"));
                assert_eq!(order_change.back.as_deref(), Some("servant_5"));
            }
            _ => panic!("expected auto Order Change action"),
        }
    }
}

#[test]
fn grand_auto_order_change_skips_when_main_grand_is_frontline() {
    let cards = vec![command_card(0, Some(99), Some("a"), None)];
    assert!(grand_auto_order_change_action(
        &cards,
        &[Some(99), Some(20), Some(30)],
        &[false, false, false],
        &[grand_config_at(0, 99, "buster", "damage")],
        GrandClass::Saber,
    )
    .unwrap()
    .is_none());
}

#[test]
fn lancer_auto_order_change_brings_aoe_forward_without_removing_front_single() {
    let cards = vec![
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(10), Some("q"), None),
        command_card(2, Some(10), Some("b"), None),
        command_card(3, Some(30), Some("a"), None),
        command_card(4, Some(40), Some("a"), None),
    ];
    let action = grand_auto_order_change_action(
        &cards,
        &[Some(10), Some(30), Some(40)],
        &[false, false, false],
        &[
            GrandServantRuntimeConfig {
                role: "single".into(),
                ..grand_config_at(0, 10, "buster", "damage")
            },
            GrandServantRuntimeConfig {
                role: "aoe".into(),
                ..grand_config_at(4, 20, "arts", "damage")
            },
        ],
        GrandClass::Lancer,
    )
    .unwrap()
    .unwrap();

    match action {
        Action::Equipment {
            order_change: Some(order_change),
            ..
        } => {
            assert_eq!(order_change.front.as_deref(), Some("servant_2"));
            assert_eq!(order_change.back.as_deref(), Some("servant_5"));
        }
        _ => panic!("expected Lancer auto Order Change action"),
    }
}

#[test]
fn grand_auto_order_change_uses_support_ownership_when_counting_cards() {
    let cards = vec![
        command_card_with_support(0, Some(20), false, Some("a"), None),
        command_card_with_support(1, Some(10), true, Some("b"), None),
        command_card_with_support(2, Some(10), true, Some("q"), None),
    ];

    let action = grand_auto_order_change_action(
        &cards,
        &[Some(20), Some(10), Some(30)],
        &[false, true, false],
        &[grand_config_at(4, 99, "buster", "damage")],
        GrandClass::Saber,
    )
    .unwrap()
    .unwrap();

    match action {
        Action::Equipment {
            order_change: Some(order_change),
            ..
        } => {
            assert_eq!(order_change.front.as_deref(), Some("servant_2"));
            assert!(order_change.front_is_support);
        }
        _ => panic!("expected auto Order Change action"),
    }
}

#[test]
fn startup_action_selected_slot_resolves_to_current_position_after_auto_order_change() {
    let original_ids = [Some(10), Some(20), Some(30), Some(99), None, None];
    let changed_ids = [Some(99), Some(20), Some(30), Some(10), None, None];
    let swapped_out_source = Action::Servant {
        id: "a1".into(),
        servant: Some("servant_1".into()),
        servant_member_id: None,
        servant_id: None,
        servant_is_support: false,
        skill: Some("skill_1".into()),
        skill_form_id: None,
        skill_selection: None,
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };
    let main_grand_source = Action::Servant {
        id: "a4".into(),
        servant: Some("servant_4".into()),
        servant_member_id: None,
        servant_id: None,
        servant_is_support: false,
        skill: Some("skill_1".into()),
        skill_form_id: None,
        skill_selection: None,
        target: Some("servant_2".into()),
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };
    let unchanged_source = Action::Servant {
        id: "a2".into(),
        servant: Some("servant_2".into()),
        servant_member_id: None,
        servant_id: None,
        servant_is_support: false,
        skill: Some("skill_1".into()),
        skill_form_id: None,
        skill_selection: None,
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };
    let swapped_target = Action::Equipment {
        id: "a3".into(),
        skill: Some("skill_1".into()),
        target: Some("servant_1".into()),
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
        order_change: None,
    };

    assert!(
        resolve_action_to_current_positions(&changed_ids, &original_ids, &swapped_out_source)
            .is_none()
    );
    let resolved =
        resolve_action_to_current_positions(&changed_ids, &original_ids, &main_grand_source)
            .unwrap();
    match resolved {
        Action::Servant {
            servant, target, ..
        } => {
            assert_eq!(servant.as_deref(), Some("servant_1"));
            assert_eq!(target.as_deref(), Some("servant_2"));
        }
        _ => panic!("expected servant action"),
    }
    assert!(
        resolve_action_to_current_positions(&changed_ids, &original_ids, &unchanged_source)
            .is_some()
    );
    assert!(
        resolve_action_to_current_positions(&changed_ids, &original_ids, &swapped_target).is_none()
    );
}

#[test]
fn startup_action_member_id_resolves_after_team_reorder() {
    let original_members = [
        Some(PartyMemberRuntime {
            member_id: Some("slot-a".into()),
            slot_index: 0,
            servant_id: Some(10),
            is_support: false,
        }),
        Some(PartyMemberRuntime {
            member_id: Some("slot-b".into()),
            slot_index: 1,
            servant_id: Some(20),
            is_support: false,
        }),
        None,
        None,
        None,
        None,
    ];
    let changed_members = [
        Some(PartyMemberRuntime {
            member_id: Some("slot-b".into()),
            slot_index: 1,
            servant_id: Some(20),
            is_support: false,
        }),
        Some(PartyMemberRuntime {
            member_id: Some("slot-a".into()),
            slot_index: 0,
            servant_id: Some(10),
            is_support: false,
        }),
        None,
        None,
        None,
        None,
    ];
    let action = Action::Servant {
        id: "startup_member".into(),
        servant: Some("servant_2".into()),
        servant_member_id: Some("slot-b".into()),
        servant_id: Some(20),
        servant_is_support: false,
        skill: Some("skill_1".into()),
        skill_form_id: None,
        skill_selection: Some(crate::SkillSelection {
            selection_type: "SelectAddInfo".into(),
            index: 1,
            option_count: Some(2),
            label: Some("测试选项".into()),
        }),
        target: Some("servant_1".into()),
        target_member_id: Some("slot-a".into()),
        target_servant_id: Some(10),
        target_is_support: false,
    };

    let resolved =
        resolve_action_to_current_member_positions(&changed_members, &original_members, &action)
            .unwrap();

    match resolved {
        Action::Servant {
            servant,
            target,
            skill_selection,
            ..
        } => {
            assert_eq!(servant.as_deref(), Some("servant_1"));
            assert_eq!(target.as_deref(), Some("servant_2"));
            assert_eq!(
                skill_selection
                    .as_ref()
                    .and_then(|selection| selection.label.as_deref()),
                Some("测试选项")
            );
        }
        _ => panic!("expected servant action"),
    }
}

#[test]
fn normal_battle_order_change_keeps_waver_actions_on_waver_member() {
    const TYPHON: u32 = 441;
    const MERLIN: u32 = 150;
    const PHANTASMOON: u32 = 431;
    const WAVER: u32 = 37;

    let original_members = [
        Some(runtime_member("slot-typhon", 0, TYPHON, true)),
        Some(runtime_member("slot-merlin", 1, MERLIN, false)),
        Some(runtime_member("slot-phantasmoon", 2, PHANTASMOON, false)),
        Some(runtime_member("slot-waver", 3, WAVER, false)),
        None,
        None,
    ];
    let mut current_members = original_members.clone();
    let order_change = Action::Equipment {
        id: "order_change_waver_merlin".into(),
        skill: Some("skill_3".into()),
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
        order_change: Some(crate::OrderChangeSelection {
            front: Some("servant_2".into()),
            front_member_id: Some("slot-merlin".into()),
            front_servant_id: Some(MERLIN),
            front_is_support: false,
            back: Some("servant_4".into()),
            back_member_id: Some("slot-waver".into()),
            back_servant_id: Some(WAVER),
            back_is_support: false,
        }),
    };
    let waver_skill_1 = Action::Servant {
        id: "waver_skill_1".into(),
        servant: Some("servant_2".into()),
        servant_member_id: Some("slot-waver".into()),
        servant_id: Some(WAVER),
        servant_is_support: false,
        skill: Some("skill_1".into()),
        skill_form_id: None,
        skill_selection: None,
        target: Some("servant_1".into()),
        target_member_id: Some("slot-typhon".into()),
        target_servant_id: Some(TYPHON),
        target_is_support: true,
    };
    let waver_skill_2 = Action::Servant {
        id: "waver_skill_2".into(),
        servant: Some("servant_2".into()),
        servant_member_id: Some("slot-waver".into()),
        servant_id: Some(WAVER),
        servant_is_support: false,
        skill: Some("skill_2".into()),
        skill_form_id: None,
        skill_selection: None,
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };
    let waver_skill_3 = Action::Servant {
        id: "waver_skill_3".into(),
        servant: Some("servant_2".into()),
        servant_member_id: Some("slot-waver".into()),
        servant_id: Some(WAVER),
        servant_is_support: false,
        skill: Some("skill_3".into()),
        skill_form_id: None,
        skill_selection: None,
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };

    let resolved_order_change =
        resolve_available_member_action(&current_members, &original_members, &order_change)
            .expect("Order Change should be executable");
    apply_party_member_lineup_change(&mut current_members, &resolved_order_change);

    assert_eq!(
        party_member_ids(&current_members),
        [
            Some(TYPHON),
            Some(WAVER),
            Some(PHANTASMOON),
            Some(MERLIN),
            None,
            None
        ]
    );

    let resolved_skill_1 =
        resolve_available_member_action(&current_members, &original_members, &waver_skill_1)
            .expect("Waver skill 1 should resolve after Order Change");
    let resolved_skill_2 =
        resolve_available_member_action(&current_members, &original_members, &waver_skill_2)
            .expect("Waver skill 2 should resolve after Order Change");
    let resolved_skill_3 =
        resolve_available_member_action(&current_members, &original_members, &waver_skill_3)
            .expect("Waver skill 3 should resolve after Order Change");

    match resolved_skill_1 {
        Action::Servant {
            servant, target, ..
        } => {
            assert_eq!(servant.as_deref(), Some("servant_2"));
            assert_eq!(target.as_deref(), Some("servant_1"));
        }
        _ => panic!("expected servant action"),
    }
    for resolved in [resolved_skill_2, resolved_skill_3] {
        match resolved {
            Action::Servant {
                servant, target, ..
            } => {
                assert_eq!(servant.as_deref(), Some("servant_2"));
                assert_eq!(target, None);
            }
            _ => panic!("expected servant action"),
        }
    }
}

#[test]
fn member_action_does_not_fall_back_to_same_position_when_member_is_backline() {
    const TYPHON: u32 = 441;
    const MERLIN: u32 = 150;
    const PHANTASMOON: u32 = 431;
    const WAVER: u32 = 37;

    let members = [
        Some(runtime_member("slot-typhon", 0, TYPHON, true)),
        Some(runtime_member("slot-merlin", 1, MERLIN, false)),
        Some(runtime_member("slot-phantasmoon", 2, PHANTASMOON, false)),
        Some(runtime_member("slot-waver", 3, WAVER, false)),
        None,
        None,
    ];
    let action = Action::Servant {
        id: "waver_backline_skill".into(),
        servant: Some("servant_2".into()),
        servant_member_id: Some("slot-waver".into()),
        servant_id: Some(WAVER),
        servant_is_support: false,
        skill: Some("skill_1".into()),
        skill_form_id: None,
        skill_selection: None,
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };

    assert!(
        resolve_available_member_action(&members, &members, &action).is_none(),
        "Waver is in the back line, so this must not execute as Merlin in servant_2"
    );
}

#[test]
fn action_frontline_available_rejects_source_out_of_frontline() {
    let ids = [Some(8), Some(434), Some(384), Some(11), Some(22), None];
    let action = Action::Servant {
        id: "a1".into(),
        servant: Some("servant_4".into()),
        servant_member_id: None,
        servant_id: None,
        servant_is_support: false,
        skill: Some("skill_1".into()),
        skill_form_id: None,
        skill_selection: None,
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };

    assert!(!action_frontline_available(&ids, &action));
}

#[test]
fn action_frontline_available_rejects_missing_frontline_target() {
    let ids = [Some(8), None, Some(384), Some(11), Some(22), None];
    let action = Action::Servant {
        id: "a1".into(),
        servant: Some("servant_1".into()),
        servant_member_id: None,
        servant_id: None,
        servant_is_support: false,
        skill: Some("skill_1".into()),
        skill_form_id: None,
        skill_selection: None,
        target: Some("servant_2".into()),
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
    };

    assert!(!action_frontline_available(&ids, &action));
}

#[test]
fn grand_auto_order_change_waits_only_if_unknown_cards_can_change_the_winner() {
    // The first two allies have the same ID. Only the second is a support.
    let choose = |owners: [Option<usize>; 5]| {
        let ids = [Some(10), Some(10), Some(30)];
        let supports = [false, true, false];
        let cards: Vec<_> = owners
            .into_iter()
            .enumerate()
            .map(|(slot, owner)| {
                command_card_with_support(
                    slot as u32,
                    owner.and_then(|i| ids[i]),
                    owner.is_some_and(|i| supports[i]),
                    Some("a"),
                    None,
                )
            })
            .collect();
        grand_auto_order_change_action(
            &cards,
            &ids,
            &supports,
            &[grand_config_at(4, 99, "buster", "damage")],
            GrandClass::Saber,
        )
        .map(|result| {
            let Some(Action::Equipment {
                order_change: Some(swap),
                ..
            }) = result
            else {
                panic!("expected an available backline target");
            };
            (swap.front.unwrap(), swap.front_is_support)
        })
    };
    let (own, support, other) = (Some(0), Some(1), Some(2));
    assert!(choose([None; 5]).is_err());
    // The unknown can move the lead away from the support by tying on the left.
    assert!(choose([support, support, own, other, None]).is_err());
    assert_eq!(
        choose([own, own, support, other, None]).unwrap(),
        ("servant_1".into(), false)
    );
    assert_eq!(
        choose([support, support, support, None, None]).unwrap(),
        ("servant_2".into(), true)
    );
    assert_eq!(
        choose([support, support, support, own, other]).unwrap(),
        ("servant_2".into(), true)
    );
}
