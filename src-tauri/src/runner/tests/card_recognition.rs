use super::*;

#[test]
fn critical_chance_log_lists_all_cards_in_slot_order() {
    let cards = vec![
        command_card(4, Some(30), Some("b"), Some(100)),
        command_card(0, Some(10), Some("q"), Some(70)),
        command_card(2, Some(20), Some("a"), None),
        command_card(1, Some(10), Some("b"), Some(80)),
        command_card(3, Some(30), Some("q"), Some(90)),
    ];

    assert_eq!(
        format_command_card_crit_chances(&cards),
        "C1=70% C2=80% C3=未识别 C4=90% C5=100%"
    );
    assert!(should_log_command_card_crit_chances(true, false));
    assert!(should_log_command_card_crit_chances(false, true));
    assert!(!should_log_command_card_crit_chances(false, false));
}

#[test]
fn critical_chance_capture_requires_enabled_critical_mode_and_a_missing_value() {
    let complete = vec![command_card(0, Some(10), Some("q"), Some(70))];
    let incomplete = vec![command_card(0, Some(10), Some("q"), None)];

    assert!(!should_capture_unrecognized_critical_chance(
        false,
        true,
        &incomplete
    ));
    assert!(!should_capture_unrecognized_critical_chance(
        true,
        false,
        &incomplete
    ));
    assert!(!should_capture_unrecognized_critical_chance(
        true, true, &complete
    ));
    assert!(should_capture_unrecognized_critical_chance(
        true,
        true,
        &incomplete
    ));
}

#[test]
fn critical_mode_waits_one_second_before_command_card_recognition() {
    assert_eq!(
        command_card_recognition_settle_delay(true),
        Duration::from_secs(1)
    );
    assert_eq!(command_card_recognition_settle_delay(false), Duration::ZERO);
}

#[test]
fn critical_chance_capture_path_uses_its_own_debug_directory() {
    let root = PathBuf::from("/tmp/mash-app-data");
    let timestamp = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_781_234_567_890);

    assert_eq!(
        unrecognized_critical_chance_screenshot_dir_in_root(&root),
        root.join("debug").join("unrecognized-critical-chances")
    );
    assert_eq!(
        unrecognized_critical_chance_screenshot_filename(timestamp, 2),
        "critical-chance-1781234567890-run0003.jpg"
    );
}

#[test]
fn battle_before_attack_capture_path_records_context_as_png() {
    let root = PathBuf::from("/tmp/mash-app-data");
    let timestamp = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_781_234_567_890);

    assert_eq!(
        diagnostics::battle_before_attack_screenshot_dir_in_root(&root, Server::Cn),
        root.join("debug").join("battle-before-attack").join("cn")
    );
    assert_eq!(
        diagnostics::battle_before_attack_screenshot_dir_in_root(&root, Server::Jp),
        root.join("debug").join("battle-before-attack").join("jp")
    );
    assert_eq!(
        diagnostics::battle_before_attack_screenshot_filename(timestamp, Server::Cn, 2, 1, 3),
        "battle-before-attack-cn-1781234567890-run0003-scene02-turn04.png"
    );
}

#[test]
fn attack_log_command_cards_keep_slot_suit_and_servant_id() {
    let mut cards = vec![
        command_card(0, Some(309), Some("q"), None),
        command_card(1, None, Some("b"), None),
        command_card(2, Some(16), None, None),
    ];
    cards[1].is_stunned = true;

    assert_eq!(
        command_cards_log_meta(&cards),
        vec![
            AttackLogCommandCard {
                slot: 0,
                suit: Some("q".into()),
                servant_id: Some(309),
                is_support: false,
                is_stunned: false,
            },
            AttackLogCommandCard {
                slot: 1,
                suit: Some("b".into()),
                servant_id: None,
                is_support: false,
                is_stunned: true,
            },
            AttackLogCommandCard {
                slot: 2,
                suit: None,
                servant_id: Some(16),
                is_support: false,
                is_stunned: false,
            },
        ]
    );
}

#[test]
fn attack_log_meta_serializes_selected_pick_in_camel_case() {
    let meta = AttackLogMeta {
        command_code: None,
        front_servant_ids: [Some(284), Some(16), Some(309)],
        candidate_servant_ids: Some(vec![284, 16, 309]),
        command_cards: None,
        ready_np_slots: Some(vec![2]),
        selected_pick: Some(AttackLogSelectedPick {
            step: 1,
            total: 3,
            from_priority: Some("servant_3_np".into()),
            kind: AttackLogPickKind::Np,
            slot: 2,
            suit: None,
            servant_id: Some(309),
        }),
    };

    let json = serde_json::to_value(meta).unwrap();

    assert_eq!(
        json,
        serde_json::json!({
            "frontServantIds": [284, 16, 309],
            "candidateServantIds": [284, 16, 309],
            "readyNpSlots": [2],
            "selectedPick": {
                "step": 1,
                "total": 3,
                "fromPriority": "servant_3_np",
                "kind": "np",
                "slot": 2,
                "servantId": 309
            }
        })
    );
}

#[test]
fn command_card_owner_detection_retries_until_all_five_cards_have_owners() {
    let cards = vec![
        command_card(0, None, Some("a"), None),
        command_card(1, None, Some("q"), None),
    ];
    assert!(should_retry_command_card_owner_detection(
        &cards,
        &[10, 20],
        3
    ));

    let partial_owner = vec![
        command_card(0, None, Some("a"), None),
        command_card(1, Some(10), Some("q"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(10), Some("a"), None),
        command_card(4, Some(20), Some("q"), None),
    ];
    assert!(should_retry_command_card_owner_detection(
        &partial_owner,
        &[10, 20],
        3
    ));

    let complete = vec![
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(10), Some("q"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(10), Some("a"), None),
        command_card(4, Some(20), Some("q"), None),
    ];
    assert!(!should_retry_command_card_owner_detection(
        &complete,
        &[10, 20],
        3
    ));

    let stunned_without_owner = vec![
        command_card_with_state(0, None, false, true, Some("a"), None),
        command_card(1, Some(10), Some("q"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(10), Some("a"), None),
        command_card(4, Some(20), Some("q"), None),
    ];
    assert!(!should_retry_command_card_owner_detection(
        &stunned_without_owner,
        &[10, 20],
        3
    ));

    assert!(!should_retry_command_card_owner_detection(&cards, &[], 3));
    assert!(should_retry_command_card_owner_detection(&[], &[10], 3));
}

#[test]
fn command_card_owner_detection_allows_unknown_owners_with_fewer_than_three_configured_servants() {
    let partial_owner = vec![
        command_card(0, None, Some("a"), None),
        command_card(1, Some(10), Some("q"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(10), Some("a"), None),
        command_card(4, Some(20), Some("q"), None),
    ];

    assert!(!should_retry_command_card_owner_detection(
        &partial_owner,
        &[10, 20],
        2
    ));
}

#[test]
fn command_card_candidates_expand_from_frontline_to_all_six_members() {
    let front = [Some(10), Some(20), Some(30)];
    let full = [Some(10), Some(20), Some(30), Some(40), Some(20), Some(50)];

    assert_eq!(command_card_candidate_ids(&front), vec![10, 20, 30]);
    assert_eq!(command_card_candidate_ids(&full), vec![10, 20, 30, 40, 50]);
}

#[test]
fn battle_state_starts_with_frontline_owner_detection_only() {
    let battle = BattleState::new();

    assert_eq!(battle.flow, BattleFlowState::PreBattle);
    assert_eq!(battle.command_card_owner_failure_count, 0);
    assert!(!battle.command_card_owner_fallback_to_full_party);
}

#[test]
fn command_card_visibility_waits_for_all_five_suits_without_requiring_owner() {
    let partial = vec![
        command_card(0, None, Some("a"), None),
        command_card(1, None, Some("q"), None),
    ];
    assert!(!command_cards_visible(&partial));

    let mut missing_suit = vec![
        command_card(0, None, Some("a"), None),
        command_card(1, None, Some("q"), None),
        command_card(2, None, Some("b"), None),
        command_card(3, None, Some("a"), None),
        command_card(4, None, None, None),
    ];
    for card in &mut missing_suit {
        card.icon_region = Some(rect());
    }
    assert!(!command_cards_visible(&missing_suit));

    let mut visible_without_owners = vec![
        command_card(0, None, Some("a"), None),
        command_card(1, None, Some("q"), None),
        command_card(2, None, Some("b"), None),
        command_card(3, None, Some("a"), None),
        command_card(4, None, Some("q"), None),
    ];
    for card in &mut visible_without_owners {
        card.icon_region = Some(rect());
    }
    assert!(command_cards_visible(&visible_without_owners));
    assert!(should_retry_command_card_owner_detection(
        &visible_without_owners,
        &[10, 20],
        3
    ));
}

fn dealt_command_cards(owner: Option<u32>) -> Vec<CommandCardMatch> {
    (0..5)
        .map(|slot| {
            let mut card = command_card(slot, owner, Some("a"), Some(80));
            card.card_region = NormRect {
                x: slot as f64 * 0.2,
                y: 0.46,
                w: 0.2,
                h: 0.4,
            };
            card.x = card.card_region.x + 0.1;
            card.y = 0.66;
            card.icon_region = Some(rect());
            card
        })
        .collect()
}

#[test]
fn owner_retries_expand_once_then_all_modes_can_use_the_confirmed_hand() {
    use CommandCardStatus::*;
    for faster in [false, true] {
        let mut battle = BattleState::new();
        let mut recovery = CommandCardRecovery::default();
        let mut cards = dealt_command_cards(None);
        let mut read = || recovery.observe(&mut cards, &mut battle, true, faster);
        assert_eq!([read(), read(), read()], [Retry, Retry, ExpandCandidates]);
        if !faster {
            assert_eq!([read(), read()], [Retry, Retry]);
        }
        assert_eq!(read(), Partial);
        assert!(battle.command_card_owner_fallback_to_full_party);
        assert!(cards
            .iter()
            .all(|c| c.servant_id.is_none() && c.suit.as_deref() == Some("a")));

        // A later hand gets a fresh budget but keeps the broader candidates.
        let mut next = CommandCardRecovery::default();
        assert_eq!(next.observe(&mut cards, &mut battle, true, false), Retry);
        assert_eq!(
            next.observe(
                &mut dealt_command_cards(Some(10)),
                &mut battle,
                false,
                false
            ),
            Complete
        );
    }
}

#[test]
fn incomplete_slots_and_invalid_tap_points_never_become_positional_fallbacks() {
    let mut battle = BattleState::new();
    let mut recovery = CommandCardRecovery::default();
    let cards = dealt_command_cards(Some(10));
    let mut duplicate = cards.clone();
    duplicate[2] = duplicate[1].clone();
    let mut wrong_slot = cards.clone();
    wrong_slot[3].x = cards[1].x;
    let mut offscreen = cards.clone();
    offscreen[1].y = 1.1;
    for mut bad in [
        vec![],
        cards[..4].to_vec(),
        duplicate,
        wrong_slot,
        offscreen,
    ] {
        for _ in 0..7 {
            assert_eq!(
                recovery.observe(&mut bad, &mut battle, true, false),
                CommandCardStatus::Retry
            );
        }
    }
    assert_eq!(battle.command_card_owner_failure_count, 0);
    assert!(!battle.command_card_owner_fallback_to_full_party);
}

#[test]
fn missing_color_or_icon_recovers_before_fallback_and_never_matches_startup() {
    use CommandCardStatus::*;
    let mut battle = BattleState::new();
    let mut cards = dealt_command_cards(Some(20));
    cards[0].suit = Some("b".into());
    cards[0].servant_id = Some(10);
    cards[0].icon_region = None;
    cards[1].suit = None;
    let mut recovery = CommandCardRecovery::default();
    for _ in 0..2 {
        assert_eq!(
            recovery.observe(&mut cards, &mut battle, false, false),
            Retry
        );
    }
    assert_eq!(
        recovery.observe(&mut cards, &mut battle, false, false),
        Partial
    );
    for card in &cards[..2] {
        assert!(card.suit.is_none() && card.servant_id.is_none() && card.crit_chance.is_none());
    }
    assert_eq!(cards[2].servant_id, Some(20));
    assert_eq!(cards[2].suit.as_deref(), Some("a"));

    let party = [Some(10), Some(20), Some(30)];
    let mut scene = empty_advanced_scene();
    for (servant, suit) in [("servant_1", "any"), ("any", "buster")] {
        let condition: AdvancedCommandCardCondition = serde_json::from_value(serde_json::json!({
            "slot": 0, "servant": servant, "suit": suit
        }))
        .unwrap();
        assert!(!command_condition_matches(
            &condition,
            &cards,
            &party,
            &[false; 3]
        ));
        scene.command_conditions = vec![condition];
        assert!(!advanced_startup_conditions_match(
            &scene,
            &cards,
            &party,
            &[false; 3]
        ));
    }
    assert_eq!(
        recovery.observe(
            &mut dealt_command_cards(Some(10)),
            &mut battle,
            false,
            false
        ),
        Complete
    );
}

#[test]
fn unknown_owners_can_fill_three_slots_but_never_match_a_member_priority() {
    let mut cards = dealt_command_cards(None);
    cards[0].is_stunned = true;
    let party = [Some(10), Some(20), Some(30)];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];
    let priority: Vec<AttackCard> = serde_json::from_value(serde_json::json!([
        {"id":"one","card":"servant_1_arts"},
        {"id":"two","card":"servant_2_all"},
        {"id":"three","card":"servant_3_arts"}
    ]))
    .unwrap();
    let normal = pick_by_priority(
        &priority,
        &cards,
        &[],
        &party,
        &[false; 3],
        &mut HashSet::new(),
        &mut HashSet::new(),
    );
    assert_eq!(pick_labels(&normal), ["C1", "C2", "C3"]);
    assert!(normal.iter().all(|pick| matches!(
        pick,
        Pick::Card {
            from_priority: None,
            ..
        }
    )));

    let strategy: AdvancedCardStrategy = serde_json::from_value(serde_json::json!({
        "customRules": [{"id":"r","name":"指定成员","slots":[
            {"servantId":10,"kind":"command","color":"arts"},
            {"servantId":10,"kind":"command","color":"arts"},
            {"servantId":10,"kind":"command","color":"arts"}
        ]}]
    }))
    .unwrap();
    let (advanced, rule) = choose_ordinary_advanced_picks(&cards, &[], &members, &strategy);
    assert_eq!(rule, None);
    assert_eq!(pick_labels(&advanced), ["C1", "C2", "C3"]);
    let grand = choose_advanced_auto_picks(
        &empty_advanced_scene(),
        &cards,
        &[],
        &party,
        &[false; 3],
        &[grand_config(10, "arts", "damage")],
        &GrandCardStrategy::default(),
    );
    let (critical, _) = choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());
    for picks in [grand, critical] {
        assert_eq!(
            pick_labels(&picks)
                .into_iter()
                .collect::<HashSet<_>>()
                .len(),
            3
        );
        assert!(picks.iter().all(|pick| matches!(
            pick,
            Pick::Card {
                slot: 1..=4,
                servant_id: None,
                ..
            }
        )));
    }
}

#[test]
fn recovery_needs_fresh_editable_frames_for_the_same_hand_and_selection() {
    use crate::screen::{AttackObservation, SkillCursor};
    let frame = |id| AttackObservation {
        frame: Some(SkillCursor {
            stream_id: "one".into(),
            frame_id: id,
            decoded_at_ms: None,
        }),
        return_visible: true,
        upright: true,
        dialog: Some(false),
        hand: vec![93; 60],
        ..Default::default()
    };
    let before = frame(3);
    assert!(same_editable_command_hand(&before, &frame(4)));
    assert!(!same_editable_command_hand(&before, &frame(3)));
    let mut reconnect = frame(4);
    reconnect.frame.as_mut().unwrap().stream_id = "two".into();
    let mut changed = frame(4);
    changed.badges.push(crate::screen::AttackBadge {
        kind: crate::screen::AttackSlotKind::Card,
        slot: 1,
        expanding: false,
    });
    for after in [
        reconnect,
        changed,
        AttackObservation {
            upright: false,
            ..frame(4)
        },
        AttackObservation {
            dialog: None,
            ..frame(4)
        },
        AttackObservation {
            dialog: Some(true),
            ..frame(4)
        },
        AttackObservation {
            played_cards: true,
            ..frame(4)
        },
        AttackObservation {
            hand: vec![120; 60],
            ..frame(4)
        },
    ] {
        assert!(!same_editable_command_hand(&before, &after));
    }
}
