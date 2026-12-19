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
fn command_card_owner_detection_degrades_after_full_party_retries() {
    // Frontline candidates still have their own retry budget and never
    // degrade on their own.
    assert!(!should_degrade_command_card_owner_detection(false, 3));
    assert!(!should_degrade_command_card_owner_detection(true, 0));
    assert!(!should_degrade_command_card_owner_detection(true, 2));
    // A replaced-but-unconfigured servant (or a missing face template) can
    // never resolve, so the full-team pass gives up and continues.
    assert!(should_degrade_command_card_owner_detection(true, 3));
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
