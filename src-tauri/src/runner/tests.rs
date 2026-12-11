use super::engine::support_search_screen_exited;
use super::*;

#[test]
fn mystic_code_item_uses_one_size_relative_to_the_cv_frame() {
    use super::prebattle::mystic_code_item_template_size;

    assert_eq!(mystic_code_item_template_size(1920, 1080), (84, 84));
    assert_eq!(mystic_code_item_template_size(2560, 1440), (112, 112));
    assert_eq!(mystic_code_item_template_size(1280, 720), (56, 56));
}

#[test]
fn battle_run_progress_serializes_all_recovery_counts() {
    let mut usage = BattleRunApRecoveryUsage::default();
    for item in [
        ApRecoveryItem::Gold,
        ApRecoveryItem::Silver,
        ApRecoveryItem::Bronze,
        ApRecoveryItem::Copper,
        ApRecoveryItem::Rainbow,
    ] {
        usage.increment(item);
    }
    let value = serde_json::to_value(BattleRunProgressEvent {
        completed_runs: 15,
        max_runs: Some(30),
        ap_recovery_usage: usage,
    })
    .unwrap();

    assert_eq!(value["completedRuns"], 15);
    assert_eq!(value["maxRuns"], 30);
    for key in ["gold", "silver", "bronze", "copper", "rainbow"] {
        assert_eq!(value["apRecoveryUsage"][key], 1);
    }
}

#[test]
fn pending_ap_recovery_waits_for_a_recognized_closed_screen() {
    let item = ApRecoveryItem::Gold;
    assert_eq!(
        resolve_pending_ap_recovery_item(Some(item), Screen::Unknown),
        (Some(item), None)
    );
    assert_eq!(
        resolve_pending_ap_recovery_item(Some(item), Screen::TeamConfirm),
        (None, Some(item))
    );
}

#[test]
fn pending_ap_recovery_is_not_counted_when_the_dialog_remains_open() {
    assert_eq!(
        resolve_pending_ap_recovery_item(Some(ApRecoveryItem::Silver), Screen::APRecovery),
        (None, None)
    );
}

#[test]
fn unknown_screen_wait_message_includes_localized_server() {
    assert_eq!(
        super::engine::unknown_screen_wait_message(Server::Cn, 1, 75),
        "等待识别画面[国服]... (1/75)"
    );
    assert_eq!(
        super::engine::unknown_screen_wait_message(Server::Jp, 2, 75),
        "等待识别画面[日服]... (2/75)"
    );
}

/// Helper: assert two `f64` are approximately equal. The CE search
/// region math is just adds + multiplies on small constants, so the
/// epsilon is tight.
fn approx(a: f64, b: f64) {
    assert!(
        (a - b).abs() < 1e-9,
        "expected ≈{b}, got {a} (diff {})",
        (a - b).abs()
    );
}

fn rect() -> NormRect {
    NormRect {
        x: 0.0,
        y: 0.0,
        w: 0.1,
        h: 0.1,
    }
}

pub(super) fn command_card(
    slot: u32,
    servant_id: Option<u32>,
    suit: Option<&str>,
    crit: Option<u32>,
) -> CommandCardMatch {
    command_card_with_state(slot, servant_id, false, false, suit, crit)
}

fn command_card_with_support(
    slot: u32,
    servant_id: Option<u32>,
    is_support: bool,
    suit: Option<&str>,
    crit: Option<u32>,
) -> CommandCardMatch {
    command_card_with_state(slot, servant_id, is_support, false, suit, crit)
}

fn command_card_with_state(
    slot: u32,
    servant_id: Option<u32>,
    is_support: bool,
    is_stunned: bool,
    suit: Option<&str>,
    crit: Option<u32>,
) -> CommandCardMatch {
    CommandCardMatch {
        slot,
        x: 0.0,
        y: 0.0,
        card_region: rect(),
        face_region: rect(),
        crit_digit_regions: None,
        crit_digit_reads: None,
        suit: suit.map(str::to_string),
        icon_score: None,
        icon_region: None,
        servant_id,
        is_support,
        is_stunned,
        ascension: None,
        face_score: None,
        crit_chance: crit,
        support_icon_score: None,
        support_icon_region: None,
        command_code: None,
    }
}

fn np_slot(slot: u32, ready: bool) -> NoblePhantasmMatch {
    NoblePhantasmMatch {
        slot,
        card_region: rect(),
        ready,
        edge_frac: 0.0,
        std_bgr: 0.0,
        edge_threshold: 0.0,
        card_ready: None,
        ready_source: None,
        gauge_digit_count: None,
        gauge_hundreds_visible: None,
        gauge_digit_model_labels: None,
        turn_count_model_label: None,
        gauge_sequence_value: None,
        gauge_sequence_confidence: None,
        gauge_sequence_accepted: None,
        turn_sequence_value: None,
        turn_sequence_confidence: None,
        turn_sequence_accepted: None,
        gauge_region: None,
        np_glow_region: None,
        np_glow_score: None,
        np_glow_ready: None,
    }
}

fn np_slot_with_detectors(
    slot: u32,
    ready: bool,
    card_ready: Option<bool>,
    glow_ready: Option<bool>,
) -> NoblePhantasmMatch {
    NoblePhantasmMatch {
        ready_source: Some("glow".into()),
        card_ready,
        np_glow_score: glow_ready.map(|ready| if ready { 0.6 } else { 0.4 }),
        np_glow_ready: glow_ready,
        ..np_slot(slot, ready)
    }
}

fn np_slot_with_gauge_digits(slot: u32, hundreds_visible: Option<bool>) -> NoblePhantasmMatch {
    NoblePhantasmMatch {
        gauge_hundreds_visible: hundreds_visible,
        ..np_slot(slot, false)
    }
}

#[test]
fn shadow_battle_model_digit_log_orders_turn_and_all_gauge_positions() {
    let mut third = np_slot(2, false);
    third.gauge_digit_model_labels = Some(vec!["未识别".into(), "9".into(), "0".into()]);
    third.turn_count_model_label = Some("4".into());
    let mut first = np_slot(0, false);
    first.gauge_digit_model_labels = Some(vec!["1".into(), "0".into(), "0".into()]);
    first.turn_count_model_label = Some("4".into());
    let mut second = np_slot(1, false);
    second.gauge_digit_model_labels = Some(vec!["未识别".into(), "6".into(), "0".into()]);
    second.turn_count_model_label = Some("4".into());

    assert_eq!(
        diagnostics::format_shadow_battle_model_digits(&[third, first, second]).as_deref(),
        Some(
            "影子模式数字验证：回合=4；宝具1[百=1 十=0 个=0]；宝具2[百=未识别 十=6 个=0]；宝具3[百=未识别 十=9 个=0]"
        )
    );
}

#[test]
fn np_recognition_diagnostics_joins_digit_and_sequence_results() {
    let mut nps = [np_slot(0, false), np_slot(1, false), np_slot(2, false)];
    assert_eq!(diagnostics::format_shadow_battle_model_digits(&nps), None);

    nps[0].turn_count_model_label = Some("2".into());
    nps[0].turn_sequence_value = Some("2".into());
    for (np, (value, confidence, accepted)) in nps.iter_mut().zip([
        ("30", 0.945, true),
        ("143", 0.886, true),
        ("0", 0.580, false),
    ]) {
        np.gauge_digit_model_labels = Some(vec!["未识别".into(), "3".into(), "0".into()]);
        np.gauge_sequence_value = Some(value.into());
        np.gauge_sequence_confidence = Some(confidence);
        np.gauge_sequence_accepted = Some(accepted);
    }

    assert_eq!(
        diagnostics::format_shadow_battle_model_digits(&nps).as_deref(),
        Some(
            "影子模式数字验证：回合=2；宝具1[百=未识别 十=3 个=0]；宝具2[百=未识别 十=3 个=0]；宝具3[百=未识别 十=3 个=0]；CNN-CTC 数字验证：回合=2；宝具1=30(0.945)；宝具2=143(0.886)；宝具3=0(0.580 拒绝)"
        )
    );
}

#[test]
fn stuck_selection_test_only_consumes_at_third_attack_pick() {
    use fault_injection::should_consume_stuck_selection_test as should_consume;

    assert!(!should_consume("Attack", 0));
    assert!(!should_consume("Attack", 1));
    assert!(should_consume("Attack", 2));
    assert!(!should_consume("Battle", 2));
}

fn bond_level_read(level: Option<u32>) -> BondLevelUpReadResult {
    BondLevelUpReadResult {
        ok: level.is_some(),
        bond_level_after: level,
        servant_name: None,
        servant_name_matched: None,
        reason: None,
        servant_match_score: None,
        confidence: None,
        diagnostics: None,
    }
}

#[test]
fn bond_result_stop_action_ignores_normal_bond_page() {
    assert_eq!(
        bond_result_stop_action(true, None, false, false),
        BondResultStopAction::Continue
    );
    assert_eq!(
        bond_result_stop_action(false, None, true, true),
        BondResultStopAction::Continue
    );
}

#[test]
fn bond_result_stop_action_stops_on_any_level_up_when_enabled() {
    assert_eq!(
        bond_result_stop_action(true, None, true, false),
        BondResultStopAction::StopOnLevelUp
    );
}

#[test]
fn bond_result_stop_action_stops_on_max_level_threshold() {
    let below = bond_level_read(Some(9));
    let max = bond_level_read(Some(10));
    let above = bond_level_read(Some(11));

    assert_eq!(
        bond_result_stop_action(true, Some(&below), false, true),
        BondResultStopAction::Continue
    );
    assert_eq!(
        bond_result_stop_action(true, Some(&max), false, true),
        BondResultStopAction::StopOnMaxLevel
    );
    assert_eq!(
        bond_result_stop_action(true, Some(&above), false, true),
        BondResultStopAction::StopOnMaxLevel
    );
}

#[test]
fn bond_result_stop_action_continues_when_max_level_read_fails() {
    let failed = bond_level_read(None);

    assert_eq!(
        bond_result_stop_action(true, Some(&failed), false, true),
        BondResultStopAction::Continue
    );
    assert_eq!(
        bond_result_stop_action(true, None, false, true),
        BondResultStopAction::Continue
    );
}

#[test]
fn command_card_presentation_wait_is_skipped_for_card_np_detection() {
    use crate::commands::settings::NoblePhantasmDetectionMode::{Card, Gauge, GaugeBeforeAttack};

    assert!(!should_wait_for_command_card_presentation(Card));
    assert!(should_wait_for_command_card_presentation(Gauge));
    assert!(should_wait_for_command_card_presentation(GaugeBeforeAttack));
}

#[test]
fn card_np_detection_mode_uses_legacy_card_ready_signal() {
    let mut nps = vec![
        np_slot_with_detectors(0, false, Some(true), Some(false)),
        np_slot_with_detectors(1, true, Some(false), Some(true)),
    ];

    apply_np_detection_mode(
        &mut nps,
        crate::commands::settings::NoblePhantasmDetectionMode::Card,
    );

    assert!(nps[0].ready);
    assert!(!nps[1].ready);
    assert_eq!(nps[0].ready_source.as_deref(), Some("card"));
    assert_eq!(nps[1].ready_source.as_deref(), Some("card"));
}

#[test]
fn gauge_np_detection_mode_preserves_current_glow_signal() {
    let mut nps = vec![np_slot_with_detectors(0, false, Some(true), Some(false))];

    apply_np_detection_mode(
        &mut nps,
        crate::commands::settings::NoblePhantasmDetectionMode::Gauge,
    );

    assert!(!nps[0].ready);
    assert_eq!(nps[0].ready_source.as_deref(), Some("glow"));
}

#[test]
fn pre_attack_gauge_mode_is_distinct_from_post_attack_gauge_mode() {
    assert!(!reads_np_gauge_before_attack(
        crate::commands::settings::NoblePhantasmDetectionMode::Card
    ));
    assert!(!reads_np_gauge_before_attack(
        crate::commands::settings::NoblePhantasmDetectionMode::Gauge
    ));
    assert!(reads_np_gauge_before_attack(
        crate::commands::settings::NoblePhantasmDetectionMode::GaugeBeforeAttack
    ));
    assert_eq!(
        serde_json::to_value(
            crate::commands::settings::NoblePhantasmDetectionMode::GaugeBeforeAttack,
        )
        .unwrap(),
        serde_json::json!("gaugeBeforeAttack")
    );
}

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
fn normal_critical_and_ordinary_advanced_modes_only_read_configured_nps() {
    let mut turn = normal_turn(Vec::new(), Vec::new());
    assert!(!battle_turn_requires_np_recognition(&turn));

    turn.attack_priority.push(AttackCard {
        command_code_id: None,
        id: "np".into(),
        card: Some("servant_1_np".into()),
        member_id: None,
        servant_id: None,
        is_support: false,
    });
    assert!(battle_turn_requires_np_recognition(&turn));

    turn.attack_mode = AttackMode::Critical;
    assert!(!battle_turn_requires_np_recognition(&turn));

    turn.attack_mode = AttackMode::Advanced;
    turn.advanced_card_strategy.custom_rules = vec![GrandCardRuleConfig {
        id: "command-only".into(),
        name: "只出指令卡".into(),
        slots: vec![crate::GrandCardRuleSlotConfig {
            command_code_id: None,
            member_id: None,
            slot_index: None,
            servant_id: None,
            is_support: false,
            grand_servant: false,
            kind: "command".into(),
            color: "any".into(),
        }],
    }];
    assert!(!battle_turn_requires_np_recognition(&turn));
    turn.advanced_card_strategy.custom_rules[0].slots[0].kind = "np".into();
    assert!(battle_turn_requires_np_recognition(&turn));
}

#[test]
fn project_advanced_mode_only_reads_nps_when_its_active_strategy_uses_them() {
    let mut scene = empty_advanced_scene();
    assert!(!advanced_scene_requires_np_recognition(
        &scene,
        false,
        &GrandCardStrategy::default()
    ));

    scene.main_output = Some(crate::AdvancedMainOutput {
        member_id: None,
        servant: Some("servant_1".into()),
        servant_id: Some(10),
        is_support: false,
        output_type: Some(AdvancedOutputType::Critical),
        np_card: Some("buster".into()),
    });
    assert!(!advanced_scene_requires_np_recognition(
        &scene,
        false,
        &GrandCardStrategy::default()
    ));

    scene.main_output.as_mut().unwrap().output_type = Some(AdvancedOutputType::Np);
    assert!(advanced_scene_requires_np_recognition(
        &scene,
        false,
        &GrandCardStrategy::default()
    ));
    assert!(advanced_scene_requires_np_recognition(
        &empty_advanced_scene(),
        true,
        &GrandCardStrategy::default()
    ));

    let mut legacy_scene = empty_advanced_scene();
    legacy_scene.rules = vec![AdvancedRule {
        id: "legacy".into(),
        np_condition_groups: Vec::new(),
        command_condition_groups: Vec::new(),
        actions: vec![crate::AdvancedAction::Attack {
            id: "command".into(),
            card: Some("servant_1_buster".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        }],
    }];
    assert!(!advanced_scene_requires_np_recognition(
        &legacy_scene,
        false,
        &GrandCardStrategy::default()
    ));
    if let crate::AdvancedAction::Attack { card, .. } = &mut legacy_scene.rules[0].actions[0] {
        *card = Some("servant_1_np".into());
    }
    assert!(advanced_scene_requires_np_recognition(
        &legacy_scene,
        false,
        &GrandCardStrategy::default()
    ));
}

#[test]
fn np_gauge_samples_use_median_instead_of_a_bright_outlier() {
    let samples = [0.30, 0.31, 0.29, 0.95, 0.32]
        .into_iter()
        .map(|score| {
            let mut slot = np_slot_with_detectors(2, false, Some(false), Some(false));
            slot.np_glow_score = Some(score);
            vec![slot]
        })
        .collect::<Vec<_>>();

    let aggregated = aggregate_np_gauge_samples(&samples);

    assert_eq!(aggregated.len(), 1);
    assert_eq!(aggregated[0].np_glow_score, Some(0.31));
    assert!(!aggregated[0].ready);
    assert_eq!(aggregated[0].np_glow_ready, Some(false));
}

#[test]
fn np_gauge_samples_keep_stable_readiness_despite_one_dark_frame() {
    let samples = [0.80, 0.82, 0.79, 0.20, 0.81]
        .into_iter()
        .map(|score| {
            let mut slot = np_slot_with_detectors(2, false, Some(false), Some(false));
            slot.np_glow_score = Some(score);
            vec![slot]
        })
        .collect::<Vec<_>>();

    let aggregated = aggregate_np_gauge_samples(&samples);

    assert_eq!(aggregated[0].np_glow_score, Some(0.8));
    assert!(aggregated[0].ready);
    assert_eq!(aggregated[0].ready_source.as_deref(), Some("glow"));
}

#[test]
fn np_gauge_sample_window_waits_for_three_samples_on_slow_cv() {
    assert!(!np_gauge_sample_window_complete(Duration::from_secs(2), 2));
    assert!(!np_gauge_sample_window_complete(
        Duration::from_millis(999),
        3
    ));
    assert!(np_gauge_sample_window_complete(Duration::from_secs(2), 3));
}

#[test]
fn np_gauge_digit_samples_use_majority_of_hundreds_slot() {
    let samples = [Some(true), Some(true), Some(false), Some(true), None]
        .into_iter()
        .map(|hundreds_visible| vec![np_slot_with_gauge_digits(1, hundreds_visible)])
        .collect::<Vec<_>>();

    let aggregated = aggregate_np_gauge_digit_samples(&samples);

    assert_eq!(aggregated.len(), 1);
    assert!(aggregated[0].ready);
    assert_eq!(aggregated[0].ready_source.as_deref(), Some("gaugeDigits"));
    assert_eq!(aggregated[0].gauge_hundreds_visible, Some(true));
}

#[test]
fn np_gauge_digit_read_requires_three_slots_with_valid_hundreds_results() {
    let complete = vec![
        np_slot_with_gauge_digits(0, Some(true)),
        np_slot_with_gauge_digits(1, Some(false)),
        np_slot_with_gauge_digits(2, Some(true)),
    ];
    assert!(np_gauge_digit_read_complete(&complete));

    let mut obscured = complete.clone();
    obscured[1].gauge_hundreds_visible = None;
    assert!(!np_gauge_digit_read_complete(&obscured));
}

#[test]
fn retry_picks_replace_np_that_is_no_longer_ready() {
    let picks = vec![
        Pick::Np {
            slot: 2,
            point: Point::new(0.0, 0.0),
            from_priority: "servant_3_np".into(),
        },
        Pick::Card {
            code_match: None,
            slot: 0,
            point: Point::new(0.0, 0.0),
            servant_id: Some(10),
            suit: Some("a".into()),
            from_priority: None,
        },
        Pick::Card {
            code_match: None,
            slot: 1,
            point: Point::new(0.0, 0.0),
            servant_id: Some(20),
            suit: Some("b".into()),
            from_priority: None,
        },
    ];
    let cards = (0..5)
        .map(|slot| command_card(slot, Some(10 + slot), Some("a"), None))
        .collect::<Vec<_>>();
    let nps = vec![np_slot(2, false)];

    let refreshed = refresh_retry_picks_for_np_state(&picks, &cards, &nps, false);

    assert_eq!(refreshed.len(), 3);
    assert!(matches!(refreshed[0], Pick::Card { slot: 2, .. }));
    assert_eq!(pick_labels(&refreshed), vec!["C2", "C0", "C1"]);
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
fn action_log_meta_serializes_skill_icons_in_camel_case() {
    let meta = ActionLogMeta::ServantSkill {
        servant_id: Some(309),
        skill_index: 2,
        target_servant_id: Some(16),
    };

    assert_eq!(
        serde_json::to_value(meta).unwrap(),
        serde_json::json!({
            "kind": "servantSkill",
            "servantId": 309,
            "skillIndex": 2,
            "targetServantId": 16,
        })
    );
}

#[test]
fn skill_failure_labels_identify_actor_and_skill() {
    assert_eq!(
        servant_skill_failure_label(Some("servant_2"), Some(309), 0),
        "从者 servant_2 (#309) 技能 1"
    );
    assert_eq!(
        equipment_skill_failure_label(2, true),
        "御主技能 3 / Order Change"
    );
    assert_eq!(command_spell_failure_label("restore"), "令咒 回复");
}

fn empty_advanced_scene() -> AdvancedBattleScene {
    AdvancedBattleScene {
        id: "advanced_scene_1".into(),
        enemy_target: None,
        main_output: None,
        grand_auto_order_change: None,
        command_conditions: Vec::new(),
        control_actions: Vec::new(),
        turns: Vec::new(),
        startup_actions: Vec::new(),
        rules: Vec::new(),
    }
}

fn normal_turn(preparation_actions: Vec<Action>, attack_priority: Vec<AttackCard>) -> BattleTurn {
    BattleTurn {
        id: "turn_1".into(),
        preparation_actions,
        servant_actions: Vec::new(),
        equipment_actions: Vec::new(),
        command_spell_actions: Vec::new(),
        enemy_target: None,
        attack_priority,
        attack_mode: AttackMode::Normal,
        critical_strategy: CriticalAttackStrategy::default(),
        advanced_card_strategy: AdvancedCardStrategy::default(),
    }
}

fn normal_scene(id: &str, turns: Vec<BattleTurn>) -> BattleScene {
    BattleScene {
        id: id.into(),
        turns,
        preparation_actions: Vec::new(),
        servant_actions: Vec::new(),
        equipment_actions: Vec::new(),
        command_spell_actions: Vec::new(),
        enemy_target: None,
        attack_priority: Vec::new(),
    }
}

pub(super) fn grand_config(
    servant_id: u32,
    np_card: &str,
    priority: &str,
) -> GrandServantRuntimeConfig {
    grand_config_at(0, servant_id, np_card, priority)
}

fn grand_config_at(
    slot_index: usize,
    servant_id: u32,
    np_card: &str,
    priority: &str,
) -> GrandServantRuntimeConfig {
    GrandServantRuntimeConfig {
        slot_index,
        servant_id,
        is_support: false,
        np_card: np_card.into(),
        priority: priority.into(),
        role: if servant_id == 20 { "deputy" } else { "main" }.into(),
    }
}

fn pick_labels(picks: &[Pick]) -> Vec<String> {
    picks
        .iter()
        .map(|pick| match pick {
            Pick::Card { slot, .. } => format!("C{slot}"),
            Pick::Np { slot, .. } => format!("NP{slot}"),
        })
        .collect()
}

fn picked_servant_ids(picks: &[Pick], cards: &[CommandCardMatch]) -> Vec<Option<u32>> {
    picks
        .iter()
        .map(|pick| match pick {
            Pick::Card { slot, .. } => cards
                .iter()
                .find(|card| card.slot == *slot)
                .and_then(|card| card.servant_id),
            Pick::Np { .. } => None,
        })
        .collect()
}

pub(super) fn frontline_member(
    member_id: &str,
    slot_index: usize,
    servant_id: u32,
    is_support: bool,
) -> Option<PartyMemberRuntime> {
    Some(PartyMemberRuntime {
        member_id: Some(member_id.into()),
        slot_index,
        servant_id: Some(servant_id),
        is_support,
    })
}

#[test]
fn battle_result_popup_skip_only_applies_to_result_screens() {
    assert!(is_battle_result_screen(Screen::BattleResultBond));
    assert!(is_battle_result_screen(Screen::BattleResultExp));
    assert!(is_battle_result_screen(Screen::BattleResultLoot));
    assert!(is_battle_result_screen(Screen::BattleResultFriendRequest));
    assert!(is_battle_result_screen(Screen::BattleResultContinue));

    assert!(!is_battle_result_screen(Screen::Battle));
    assert!(!is_battle_result_screen(Screen::Attack));
    assert!(!is_battle_result_screen(Screen::SupportSelect));
    assert!(!is_battle_result_screen(Screen::APRecovery));
    assert!(!is_battle_result_screen(Screen::Unknown));
}

#[test]
fn support_search_worker_releases_only_after_a_confirmed_screen_exit() {
    assert!(support_search_screen_exited(
        Screen::SupportSelect,
        Screen::TeamConfirm
    ));
    assert!(!support_search_screen_exited(
        Screen::SupportSelect,
        Screen::SupportSelect
    ));
    assert!(!support_search_screen_exited(
        Screen::SupportSelect,
        Screen::Unknown
    ));
    assert!(!support_search_screen_exited(
        Screen::Battle,
        Screen::TeamConfirm
    ));
}

#[test]
fn support_selection_waits_two_seconds_on_entry_and_each_reentry() {
    use super::engine::support_select_entry_wait;

    for previous in [Screen::Unknown, Screen::RankUpQuest, Screen::TeamConfirm] {
        assert_eq!(
            support_select_entry_wait(previous, Screen::SupportSelect),
            Some(Duration::from_secs(2))
        );
    }
    assert_eq!(
        support_select_entry_wait(Screen::SupportSelect, Screen::SupportSelect),
        None
    );
    assert_eq!(
        support_select_entry_wait(Screen::SupportSelect, Screen::Unknown),
        None
    );
    assert_eq!(
        support_select_entry_wait(Screen::RankUpQuest, Screen::TeamConfirm),
        None
    );
}

#[test]
fn bond_level_up_screenshot_path_uses_dedicated_directory_and_sortable_name() {
    let root = PathBuf::from("/tmp/mash-app-test");
    let timestamp = std::time::UNIX_EPOCH + Duration::from_millis(12_345);

    assert_eq!(
        bond_level_up_screenshot_dir_in_root(&root),
        root.join("screenshots").join("bond-level-up")
    );
    assert_eq!(
        bond_level_up_screenshot_filename(timestamp, 2),
        "bond-level-up-0000000012345-run0003.jpg"
    );
}

#[test]
fn ce_search_region_uses_fixed_ce_column_and_anchor_y() {
    let anchor = NormRect {
        x: 0.84,
        y: 0.29,
        w: 0.07,
        h: 0.06,
    };
    let out = ce_search_region(anchor);
    approx(out.x, SUPPORT_CE_X);
    approx(
        out.y,
        0.29 + SUPPORT_CE_CENTER_FROM_BUTTON_TOP_Y - SUPPORT_CE_H / 2.0,
    );
    approx(out.w, SUPPORT_CE_W);
    approx(out.h, SUPPORT_CE_H);
}

#[test]
fn ce_search_region_tracks_anchor_when_list_scrolls() {
    let anchor = NormRect {
        x: 0.84,
        y: 0.61,
        w: 0.07,
        h: 0.06,
    };
    let out = ce_search_region(anchor);
    approx(out.x, SUPPORT_CE_X);
    approx(
        out.y,
        0.61 + SUPPORT_CE_CENTER_FROM_BUTTON_TOP_Y - SUPPORT_CE_H / 2.0,
    );
}

#[test]
fn grand_ce_search_region_anchors_to_confirm_button() {
    let region = NormRect {
        x: 0.30,
        y: 0.40,
        w: 0.50,
        h: 0.10,
    };
    let mut row = support_row(None, vec![], vec![]);
    row.row_region = region;
    row.score_anchor = Some(NormRect {
        x: 0.80,
        y: 0.60,
        w: 0.04,
        h: 0.06,
    });
    let first = grand_ce_search_region(&row, 0).unwrap();
    let second = grand_ce_search_region(&row, 1).unwrap();
    let third = grand_ce_search_region(&row, 2).unwrap();

    assert!(first.y < second.y);
    assert!(second.y < third.y);
    approx(first.x, SUPPORT_GRAND_CE_X);
    approx(first.w, SUPPORT_GRAND_CE_W);
    approx(
        third.y + third.h / 2.0,
        0.60 + SUPPORT_GRAND_CE_THIRD_CENTER_FROM_BUTTON_TOP_Y,
    );
    assert!(grand_ce_search_region(&row, 3).is_none());
}

// --- RunConfig serde -----------------------------------------------

/// Build the smallest valid RunConfig JSON (omitting all
/// `#[serde(default)]` fields so the test exercises the defaults).
fn minimal_run_config_json() -> serde_json::Value {
    serde_json::json!({
        "projectId": "p1",
        "partyOrder": null,
        "supportClassFilter": null,
        "supportServantName": null,
        "servantSelections": [],
        "maxSupportScrolls": 5,
    })
}

#[test]
fn run_config_defaults_support_ce_to_none_when_field_missing() {
    let cfg: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    assert!(cfg.support_craft_essence_id.is_none());
    assert!(cfg.support_craft_essence_ids.is_empty());
    assert_eq!(
        cfg.support_ce_threshold,
        crate::commands::settings::SUPPORT_CE_THRESHOLD_DEFAULT
    );
    assert_eq!(
        cfg.support_ce_full_gate_threshold,
        crate::commands::settings::SUPPORT_CE_FULL_GATE_THRESHOLD_DEFAULT
    );
    assert_eq!(
        cfg.support_mlb_icon_threshold,
        crate::commands::settings::SUPPORT_ICON_THRESHOLD_DEFAULT
    );
    assert_eq!(
        cfg.support_bond_icon_threshold,
        crate::commands::settings::SUPPORT_ICON_THRESHOLD_DEFAULT
    );
    assert!(!cfg.stop_on_bond_level_up);
    assert!(!cfg.stop_on_bond_max_level);
    assert!(!cfg.auto_capture_bond_level_up);
    assert_eq!(cfg.support_craft_essence_mlb_required, true);
    assert_eq!(cfg.support_grand_mode, false);
    assert_eq!(cfg.support_grand_craft_essence_ids, [None; 3]);
    assert!(cfg
        .support_grand_craft_essence_id_lists
        .iter()
        .all(Vec::is_empty));
    assert_eq!(cfg.support_grand_craft_essence_mlb_required, [true; 3]);
    assert_eq!(cfg.support_grand_bond_ce_mode, SupportGrandBondCeMode::Any);
    assert!(cfg.grand_servants.is_empty());
    assert_eq!(
        cfg.grand_card_strategy.chain_priority,
        default_grand_chain_priority()
    );
    assert!(cfg.grand_card_strategy.custom_rules.is_empty());
    // Other defaults travel through the same path; sanity-check
    // them so legacy `projects.json` rows keep deserializing.
    assert!(cfg.support_servant_id.is_none());
    assert!(cfg.support_servant_variant_key.is_none());
    assert!(cfg.enable_extra_class_filter);
    assert!(!cfg.support_full_list_ocr_fallback);
    assert!(cfg.support_slot_index.is_none());
    assert!(cfg.support_servant_level_min.is_none());
    assert!(cfg.support_noble_phantasm_level_min.is_none());
    assert!(cfg.support_star_map_score_min.is_none());
    assert!(cfg.support_grand_star_map_score_min.is_none());
    assert_eq!(cfg.support_skill_level_mins, [None; 3]);
    assert_eq!(cfg.support_append_skill_level_mins, [None; 5]);
    assert_eq!(cfg.repeat_mission, false);
    assert_eq!(cfg.max_mission_runs, None);
    assert!(cfg.ap_recovery_items.is_empty());
    assert_eq!(cfg.ap_recovery_limits, ApRecoveryLimits::default());
    assert!(!cfg.verify_skill_activation);
    assert_eq!(
        cfg.unknown_screen_timeout_count,
        crate::commands::settings::UNKNOWN_SCREEN_TIMEOUT_COUNT_DEFAULT
    );
    assert!(!cfg.auto_capture_battle_before_attack);
    assert!(!cfg.auto_capture_battle_result_loot);
    assert!(!cfg.auto_capture_skill_use_probe);
    assert!(!cfg.auto_capture_unrecognized_critical_chance);
    assert!(!cfg.prefer_higher_critical_chance);
}

#[test]
fn run_config_round_trips_support_craft_essence_id() {
    let mut payload = minimal_run_config_json();
    payload["supportCraftEssenceId"] = serde_json::json!(1485);
    payload["supportCraftEssenceIds"] = serde_json::json!([1485, 1001]);
    payload["supportSlotIndex"] = serde_json::json!(5);
    payload["supportGrandMode"] = serde_json::json!(true);
    payload["supportGrandCraftEssenceIds"] = serde_json::json!([1001, null, 1003]);
    payload["supportGrandCraftEssenceIdLists"] =
        serde_json::json!([[1001, 1002], [], [1003, 1004]]);
    payload["supportCraftEssenceMlbRequired"] = serde_json::json!(false);
    payload["supportCeFullGateThreshold"] = serde_json::json!(0.55);
    payload["supportMlbIconThreshold"] = serde_json::json!(0.76);
    payload["supportBondIconThreshold"] = serde_json::json!(0.78);
    payload["verifySkillActivation"] = serde_json::json!(true);
    payload["supportGrandCraftEssenceMlbRequired"] = serde_json::json!([true, false, true]);
    payload["supportGrandBondCeMode"] = serde_json::json!("bondNp");
    payload["grandServants"] = serde_json::json!([
        { "slotIndex": 0, "npCard": "buster", "priority": "damage" },
        { "slotIndex": 2, "npCard": "auto", "priority": "np" }
    ]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    assert_eq!(cfg.support_craft_essence_id, Some(1485));
    assert_eq!(cfg.support_craft_essence_ids, vec![1485, 1001]);
    assert_eq!(cfg.support_craft_essence_mlb_required, false);
    assert_eq!(cfg.support_ce_full_gate_threshold, 0.55);
    assert_eq!(cfg.support_mlb_icon_threshold, 0.76);
    assert_eq!(cfg.support_bond_icon_threshold, 0.78);
    assert!(cfg.verify_skill_activation);
    assert_eq!(cfg.support_slot_index, Some(5));
    assert_eq!(cfg.support_grand_mode, true);
    assert_eq!(
        cfg.support_grand_craft_essence_ids,
        [Some(1001), None, Some(1003)]
    );
    assert_eq!(
        cfg.support_grand_craft_essence_id_lists,
        [vec![1001, 1002], vec![], vec![1003, 1004]]
    );
    assert_eq!(
        cfg.support_grand_craft_essence_mlb_required,
        [true, false, true]
    );
    assert_eq!(
        cfg.support_grand_bond_ce_mode,
        SupportGrandBondCeMode::BondNp
    );
    assert_eq!(cfg.grand_servants.len(), 2);
    assert_eq!(cfg.grand_servants[0].slot_index, 0);
    assert_eq!(cfg.grand_servants[0].np_card, "buster");
    assert_eq!(cfg.grand_servants[1].priority, "np");

    // Re-serialize and confirm the field round-trips under the
    // camelCase rename rule applied to the whole struct.
    let json = serde_json::to_value(&cfg).unwrap();
    assert_eq!(json["supportCraftEssenceId"], serde_json::json!(1485));
    assert_eq!(
        json["supportCraftEssenceIds"],
        serde_json::json!([1485, 1001])
    );
    assert_eq!(json["supportSlotIndex"], serde_json::json!(5));
    assert_eq!(json["supportGrandMode"], serde_json::json!(true));
    assert_eq!(
        json["supportGrandCraftEssenceIds"],
        serde_json::json!([1001, null, 1003])
    );
    assert_eq!(
        json["supportGrandCraftEssenceIdLists"],
        serde_json::json!([[1001, 1002], [], [1003, 1004]])
    );
    assert_eq!(
        json["supportCraftEssenceMlbRequired"],
        serde_json::json!(false)
    );
    assert_eq!(
        json["supportGrandCraftEssenceMlbRequired"],
        serde_json::json!([true, false, true])
    );
    assert_eq!(json["supportGrandBondCeMode"], serde_json::json!("bondNp"));
    assert_eq!(
        json["grandServants"],
        serde_json::json!([
            { "memberId": null, "slotIndex": 0, "servantId": null, "isSupport": false, "npCard": "buster", "priority": "damage" },
            { "memberId": null, "slotIndex": 2, "servantId": null, "isSupport": false, "npCard": "auto", "priority": "np" }
        ])
    );
}

#[test]
fn ordinary_support_ce_ids_deduplicates_and_caps_the_allow_list() {
    let mut payload = minimal_run_config_json();
    payload["supportCraftEssenceId"] = serde_json::json!(99);
    payload["supportCraftEssenceIds"] = serde_json::json!([1, 2, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(
        ordinary_support_ce_ids(&cfg),
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    );
}

#[test]
fn grand_support_ce_ids_caps_outer_slots_and_keeps_middle_slot_single() {
    let mut payload = minimal_run_config_json();
    payload["supportGrandCraftEssenceIds"] = serde_json::json!([99, 88, 77]);
    payload["supportGrandCraftEssenceIdLists"] =
        serde_json::json!([[1, 2, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11], [20, 21], [30, 31]]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(
        grand_support_ce_ids(&cfg, 0),
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    );
    assert_eq!(grand_support_ce_ids(&cfg, 1), vec![20]);
    assert_eq!(grand_support_ce_ids(&cfg, 2), vec![30, 31, 77]);
}

#[test]
fn advanced_rule_matches_np_and_command_groups_with_and_between_types() {
    let rule = AdvancedRule {
        id: "rule".into(),
        np_condition_groups: vec![
            crate::AdvancedNpConditionGroup {
                id: "np1".into(),
                slots: vec![crate::AdvancedNpSlotCondition {
                    servant: "servant_1".into(),
                    ready: false,
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            },
            crate::AdvancedNpConditionGroup {
                id: "np2".into(),
                slots: vec![crate::AdvancedNpSlotCondition {
                    servant: "servant_2".into(),
                    ready: true,
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            },
        ],
        command_condition_groups: vec![crate::AdvancedCommandConditionGroup {
            id: "cmd".into(),
            cards: vec![AdvancedCommandCardCondition {
                slot: 0,
                servant: "servant_1".into(),
                suit: "buster".into(),
                min_crit_chance: Some(80),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        }],
        actions: vec![],
    };
    let cards = vec![command_card(0, Some(11), Some("b"), Some(80))];
    let nps = vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)];
    let party_ids = [Some(11), Some(22), Some(33)];

    assert!(advanced_rule_matches(
        &rule,
        &cards,
        &nps,
        &party_ids,
        &[false, false, false],
    ));
}

#[test]
fn advanced_rule_rejects_when_command_group_misses_even_if_np_matches() {
    let rule = AdvancedRule {
        id: "rule".into(),
        np_condition_groups: vec![crate::AdvancedNpConditionGroup {
            id: "np".into(),
            slots: vec![crate::AdvancedNpSlotCondition {
                servant: "servant_1".into(),
                ready: true,
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        }],
        command_condition_groups: vec![crate::AdvancedCommandConditionGroup {
            id: "cmd".into(),
            cards: vec![AdvancedCommandCardCondition {
                slot: 0,
                servant: "servant_1".into(),
                suit: "arts".into(),
                min_crit_chance: Some(90),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        }],
        actions: vec![],
    };
    let cards = vec![command_card(0, Some(11), Some("a"), Some(80))];
    let nps = vec![np_slot(0, true)];
    let party_ids = [Some(11), None, None];

    assert!(!advanced_rule_matches(
        &rule,
        &cards,
        &nps,
        &party_ids,
        &[false, false, false],
    ));
}

#[test]
fn advanced_startup_conditions_match_only_configured_command_cards() {
    let scene = AdvancedBattleScene {
        id: "advanced_scene_1".into(),
        enemy_target: None,
        main_output: None,
        grand_auto_order_change: None,
        command_conditions: vec![
            AdvancedCommandCardCondition {
                slot: 0,
                servant: "servant_1".into(),
                suit: "buster".into(),
                min_crit_chance: None,
                member_id: None,
                servant_id: None,
                is_support: false,
            },
            AdvancedCommandCardCondition {
                slot: 1,
                servant: "any".into(),
                suit: "any".into(),
                min_crit_chance: None,
                member_id: None,
                servant_id: None,
                is_support: false,
            },
        ],
        control_actions: Vec::new(),
        turns: Vec::new(),
        startup_actions: Vec::new(),
        rules: Vec::new(),
    };
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(20), Some("a"), None),
    ];
    let party_ids = [Some(10), Some(20), Some(30)];

    assert!(advanced_startup_conditions_match(
        &scene,
        &cards,
        &party_ids,
        &[false, false, false],
    ));
}

#[test]
fn grand_startup_skips_precheck_without_conditions_or_backline_swap() {
    let scene = empty_advanced_scene();
    let front_main = grand_config_at(1, 10, "buster", "damage");

    assert!(grand_startup_can_run_before_attack(&scene, &[front_main]));
}

#[test]
fn grand_startup_keeps_attack_precheck_for_backline_auto_order_change() {
    let mut scene = empty_advanced_scene();
    scene.grand_auto_order_change = Some(true);
    let back_main = grand_config_at(4, 10, "buster", "damage");

    assert!(!grand_startup_can_run_before_attack(&scene, &[back_main]));
}

#[test]
fn grand_startup_keeps_attack_precheck_for_command_card_conditions() {
    let mut scene = empty_advanced_scene();
    scene.command_conditions = vec![AdvancedCommandCardCondition {
        slot: 0,
        servant: "servant_1".into(),
        member_id: None,
        servant_id: Some(10),
        is_support: false,
        suit: "buster".into(),
        min_crit_chance: None,
    }];
    let front_main = grand_config_at(1, 10, "buster", "damage");

    assert!(!grand_startup_can_run_before_attack(&scene, &[front_main]));
}

#[test]
fn advanced_startup_conditions_match_duplicate_servant_cards_in_any_slots() {
    let scene = AdvancedBattleScene {
        id: "advanced_scene_1".into(),
        enemy_target: None,
        main_output: None,
        grand_auto_order_change: None,
        command_conditions: vec![
            AdvancedCommandCardCondition {
                slot: 0,
                servant: "servant_1".into(),
                suit: "any".into(),
                min_crit_chance: None,
                member_id: None,
                servant_id: None,
                is_support: false,
            },
            AdvancedCommandCardCondition {
                slot: 1,
                servant: "servant_1".into(),
                suit: "any".into(),
                min_crit_chance: None,
                member_id: None,
                servant_id: None,
                is_support: false,
            },
        ],
        control_actions: Vec::new(),
        turns: Vec::new(),
        startup_actions: Vec::new(),
        rules: Vec::new(),
    };
    let cards = vec![
        command_card(0, Some(20), Some("a"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(30), Some("b"), None),
        command_card(3, Some(10), Some("q"), None),
        command_card(4, Some(20), Some("q"), None),
    ];
    let party_ids = [Some(10), Some(20), Some(30)];

    assert!(advanced_startup_conditions_match(
        &scene,
        &cards,
        &party_ids,
        &[false, false, false],
    ));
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
fn battle_flow_runs_full_attack_cycle_through_explicit_states() {
    let mut battle = BattleState::new();
    let started_at = Instant::now();

    let loading = battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at: started_at,
    });
    assert!(loading.accepted);
    assert_eq!(
        battle.flow,
        BattleFlowState::AwaitingBattleLoad {
            source: BattleLoadSource::TeamConfirm,
            wait: BattleLoadWait::new(started_at),
        }
    );

    let ready = battle.transition(BattleFlowEvent::BattleActionable);
    assert!(ready.accepted);
    assert_eq!(battle.flow, BattleFlowState::BattleReady);

    let waiting = battle.transition(BattleFlowEvent::AttackButtonTapped { at: started_at });
    assert!(waiting.accepted);
    assert_eq!(
        battle.flow,
        BattleFlowState::AwaitingAttackScreen { started_at }
    );
    assert_eq!(battle.attack_screen_wait_started_at(), Some(started_at));

    let attack = battle.transition(BattleFlowEvent::AttackScreenDetected);
    assert!(attack.accepted);
    assert_eq!(battle.flow, BattleFlowState::AttackScreen);

    let submitted = battle.transition(BattleFlowEvent::AttackCardsSubmitted { at: started_at });
    assert!(submitted.accepted);
    assert_eq!(
        battle.flow,
        BattleFlowState::AwaitingAttackResolution { started_at }
    );
    assert!(battle.awaiting_attack_resolution());
    assert_eq!(battle.attack_submission_started_at(), Some(started_at));

    let hud_wait_started_at = started_at + Duration::from_secs(1);
    let hud_wait = battle.transition(BattleFlowEvent::PostAttackHudWaitStarted {
        at: hud_wait_started_at,
    });
    assert!(hud_wait.accepted);
    assert_eq!(
        battle.flow,
        BattleFlowState::AwaitingPostAttackHud {
            started_at: hud_wait_started_at
        }
    );
    assert!(battle.awaiting_attack_resolution());

    let resolved = battle.transition(BattleFlowEvent::PostAttackHudResolved);
    assert!(resolved.accepted);
    assert_eq!(battle.flow, BattleFlowState::BattleReady);
    assert!(!battle.awaiting_attack_resolution());
}

#[test]
fn attack_animation_skip_requires_a_successful_submission_and_one_second_between_taps() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    assert!(!battle.attack_animation_skip_due(Screen::Unknown, false, at));
    assert!(
        !battle
            .transition(BattleFlowEvent::AttackCardsSubmitted { at })
            .accepted
    );
    assert!(!battle.attack_animation_skip_due(Screen::Battle, false, at + Duration::from_secs(2)));

    battle.transition(BattleFlowEvent::AttackScreenDetected);
    battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
    for (millis, screen, due) in [
        (999, Screen::Battle, false),
        (1000, Screen::Battle, true),
        (1500, Screen::Unknown, false),
        (2000, Screen::Unknown, true),
        (5000, Screen::Battle, true),
        (5000, Screen::Battle, false),
        (5999, Screen::Unknown, false),
        (6000, Screen::Unknown, true),
    ] {
        assert_eq!(
            battle.attack_animation_skip_due(screen, false, at + Duration::from_millis(millis)),
            due,
            "at {millis} ms on {screen:?}"
        );
    }
}

#[test]
fn attack_animation_skip_stops_when_actionable_even_before_hud_is_readable() {
    let at = Instant::now();
    let mut battle = BattleState::new();
    battle.transition(BattleFlowEvent::AttackScreenDetected);
    battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
    assert!(!battle.attack_animation_skip_due(Screen::Battle, true, at + Duration::from_secs(1)));
    // Turn progression still waits for the HUD; skips must already be disabled.
    assert!(battle.awaiting_attack_resolution());
    assert!(!battle.attack_animation_skip_due(Screen::Unknown, false, at + Duration::from_secs(2)));
    battle.transition(BattleFlowEvent::PostAttackHudWaitStarted { at });
    assert!(!battle.attack_animation_skip_due(Screen::Battle, false, at + Duration::from_secs(3)));
}

#[test]
fn attack_animation_skip_stays_disabled_after_another_page_until_next_submission() {
    let at = Instant::now();
    for screen in [
        Screen::BattleResultBond,
        Screen::BattleResultExp,
        Screen::BattleResultLoot,
        Screen::BattleResultFriendRequest,
        Screen::BattleResultContinue,
        Screen::SupportSelect,
        Screen::TeamConfirm,
        Screen::TeamChange,
        Screen::ServantSelect,
        Screen::RankUpQuest,
        Screen::APRecovery,
    ] {
        let mut battle = BattleState::new();
        battle.transition(BattleFlowEvent::AttackScreenDetected);
        battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
        assert!(!battle.attack_animation_skip_due(screen, false, at + Duration::from_secs(1)));
        assert!(!battle.attack_animation_skip_due(
            Screen::Unknown,
            false,
            at + Duration::from_secs(2)
        ));
        assert!(!battle.attack_animation_skip_due(
            Screen::Battle,
            false,
            at + Duration::from_secs(3)
        ));

        battle.transition(BattleFlowEvent::PostAttackHudResolved);
        battle.transition(BattleFlowEvent::AttackScreenDetected);
        let next_at = at + Duration::from_secs(4);
        battle.transition(BattleFlowEvent::AttackCardsSubmitted { at: next_at });
        assert!(!battle.attack_animation_skip_due(Screen::Battle, false, next_at));
        assert!(battle.attack_animation_skip_due(
            Screen::Unknown,
            false,
            next_at + Duration::from_secs(1)
        ));
    }
}

#[test]
fn attack_animation_skip_preserves_lingering_card_screen_recovery() {
    let at = Instant::now();
    let mut battle = BattleState::new();
    battle.transition(BattleFlowEvent::AttackScreenDetected);
    battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
    assert!(!battle.attack_animation_skip_due(Screen::Attack, false, at + Duration::from_secs(1)));
    assert_eq!(battle.attack_submission_started_at(), Some(at));
    assert!(battle.attack_animation_skip_due(Screen::Battle, false, at + Duration::from_secs(2)));
    battle.transition(BattleFlowEvent::BattleActionable);
    assert!(!battle.attack_animation_skip_due(Screen::Unknown, false, at + Duration::from_secs(3)));
}

#[test]
fn battle_load_ignores_setup_frames_during_start_grace_period() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    for (index, screen) in [
        Screen::TeamConfirm,
        Screen::TeamConfirm,
        Screen::Unknown,
        Screen::TeamChange,
        Screen::SupportSelect,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            battle.observe_battle_load(screen, at + Duration::from_millis(500 * index as u64), 100),
            BattleLoadGate::Waiting
        );
        assert!(matches!(
            battle.flow,
            BattleFlowState::AwaitingBattleLoad { .. }
        ));
    }
}

#[test]
fn battle_load_retries_only_after_delay_and_consecutive_team_confirm_polls() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_millis(2999), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(3), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_millis(3500), 100),
        BattleLoadGate::RetryStart { attempt: 2 }
    );
    let retry_at = at + Duration::from_millis(3500);
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at: retry_at,
    });
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, retry_at + Duration::from_secs(2), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, retry_at + Duration::from_secs(3), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(
            Screen::TeamConfirm,
            retry_at + Duration::from_millis(3500),
            100
        ),
        BattleLoadGate::RetryStart { attempt: 3 }
    );
}

#[test]
fn battle_load_unknown_and_other_screens_break_retry_confirmation() {
    for screen in [
        Screen::Unknown,
        Screen::SupportSelect,
        Screen::TeamChange,
        Screen::ServantSelect,
    ] {
        let mut battle = BattleState::new();
        let at = Instant::now();
        battle.transition(BattleFlowEvent::QuestStartTapped {
            source: BattleLoadSource::TeamConfirm,
            at,
        });
        assert_eq!(
            battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(4), 100),
            BattleLoadGate::Waiting
        );
        assert_eq!(
            battle.observe_battle_load(screen, at + Duration::from_secs(5), 100),
            BattleLoadGate::Waiting
        );
        assert_eq!(
            battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(6), 100),
            BattleLoadGate::Waiting
        );
        assert_eq!(
            battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(7), 100),
            BattleLoadGate::RetryStart { attempt: 2 }
        );
    }
}

#[test]
fn battle_load_changed_retry_snapshot_requires_fresh_stability() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(4), 100);
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(5), 100),
        BattleLoadGate::RetryStart { attempt: 2 }
    );
    assert!(
        battle
            .transition(BattleFlowEvent::BattleLoadRetryDeferred)
            .accepted
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(6), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(7), 100),
        BattleLoadGate::RetryStart { attempt: 2 }
    );
}

#[test]
fn battle_load_limits_successful_taps_to_initial_plus_two_retries() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    for attempt in 2..=3 {
        let poll_at = at + Duration::from_secs(4 * (attempt - 1) as u64);
        assert_eq!(
            battle.observe_battle_load(Screen::TeamConfirm, poll_at, 100),
            BattleLoadGate::Waiting
        );
        assert_eq!(
            battle.observe_battle_load(
                Screen::TeamConfirm,
                poll_at + Duration::from_millis(500),
                100
            ),
            BattleLoadGate::RetryStart { attempt }
        );
        battle.transition(BattleFlowEvent::QuestStartTapped {
            source: BattleLoadSource::TeamConfirm,
            at: poll_at + Duration::from_millis(500),
        });
    }
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(12), 100),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(13), 100),
        BattleLoadGate::StartRetriesExhausted
    );
}

#[test]
fn battle_load_timeout_counts_mixed_frames_and_survives_a_retry() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    assert_eq!(
        battle.observe_battle_load(Screen::Unknown, at + Duration::from_secs(1), 5),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(4), 5),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(5), 5),
        BattleLoadGate::RetryStart { attempt: 2 }
    );
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at: at + Duration::from_secs(5),
    });
    assert_eq!(
        battle.observe_battle_load(Screen::Unknown, at + Duration::from_secs(6), 5),
        BattleLoadGate::Waiting
    );
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(7), 5),
        BattleLoadGate::TimedOut
    );
}

#[test]
fn battle_load_waits_through_unknown_until_battle_or_attack_arrives() {
    for (screen, flow) in [
        (Screen::Battle, BattleFlowState::BattleReady),
        (Screen::Attack, BattleFlowState::AttackScreen),
    ] {
        let mut battle = BattleState::new();
        let at = Instant::now();
        battle.transition(BattleFlowEvent::QuestStartTapped {
            source: BattleLoadSource::TeamConfirm,
            at,
        });
        for seconds in 1..4 {
            assert_eq!(
                battle.observe_battle_load(Screen::Unknown, at + Duration::from_secs(seconds), 4),
                BattleLoadGate::Waiting
            );
        }
        // A destination arriving on the final allowed poll is still success.
        assert_eq!(
            battle.observe_battle_load(screen, at + Duration::from_secs(4), 4),
            BattleLoadGate::NotWaiting
        );
        assert_eq!(battle.flow, flow);
        assert_eq!(
            battle.observe_battle_load(Screen::Unknown, at + Duration::from_secs(5), 4),
            BattleLoadGate::NotWaiting
        );
    }
}

#[test]
fn battle_load_ap_recovery_releases_guard_and_allows_a_fresh_start() {
    let mut battle = BattleState::new();
    let at = Instant::now();
    battle.transition(BattleFlowEvent::QuestStartTapped {
        source: BattleLoadSource::TeamConfirm,
        at,
    });
    assert_eq!(
        battle.observe_battle_load(Screen::APRecovery, at + Duration::from_secs(1), 100),
        BattleLoadGate::NotWaiting
    );
    assert_eq!(battle.flow, BattleFlowState::PreBattle);
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, at + Duration::from_secs(2), 100),
        BattleLoadGate::NotWaiting
    );
    let restarted_at = at + Duration::from_secs(3);
    assert!(
        battle
            .transition(BattleFlowEvent::QuestStartTapped {
                source: BattleLoadSource::TeamConfirm,
                at: restarted_at
            })
            .accepted
    );
    assert_eq!(
        battle.flow,
        BattleFlowState::AwaitingBattleLoad {
            source: BattleLoadSource::TeamConfirm,
            wait: BattleLoadWait::new(restarted_at)
        }
    );
}

#[test]
fn battle_load_guard_is_not_active_without_a_successful_start_tap() {
    let mut battle = BattleState::new();
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, Instant::now(), 100),
        BattleLoadGate::NotWaiting
    );
    assert_eq!(battle.flow, BattleFlowState::PreBattle);
    battle.transition(BattleFlowEvent::BattleActionable);
    assert!(
        !battle
            .transition(BattleFlowEvent::QuestStartTapped {
                source: BattleLoadSource::TeamConfirm,
                at: Instant::now()
            })
            .accepted
    );
    // Settlement replaces BattleState, so the next quest starts unverified.
    battle = BattleState::new();
    assert_eq!(
        battle.observe_battle_load(Screen::TeamConfirm, Instant::now(), 100),
        BattleLoadGate::NotWaiting
    );
}

#[test]
fn battle_flow_rejects_attack_submission_outside_attack_screen() {
    let mut battle = BattleState::new();

    let rejected = battle.transition(BattleFlowEvent::AttackCardsSubmitted { at: Instant::now() });

    assert!(!rejected.accepted);
    assert_eq!(rejected.previous, BattleFlowState::PreBattle);
    assert_eq!(rejected.next, BattleFlowState::PreBattle);
    assert_eq!(battle.flow, BattleFlowState::PreBattle);
}

#[test]
fn battle_flow_attack_wait_timeout_returns_to_battle_ready() {
    let mut battle = BattleState::new();
    let started_at = Instant::now();

    battle.transition(BattleFlowEvent::BattleActionable);
    battle.transition(BattleFlowEvent::AttackButtonTapped { at: started_at });
    let timed_out = battle.transition(BattleFlowEvent::AttackScreenWaitTimedOut);

    assert!(timed_out.accepted);
    assert_eq!(battle.flow, BattleFlowState::BattleReady);
}

#[test]
fn battle_flow_accepts_mid_quest_attack_screen_start() {
    let mut battle = BattleState::new();

    let detected = battle.transition(BattleFlowEvent::AttackScreenDetected);

    assert!(detected.accepted);
    assert_eq!(battle.flow, BattleFlowState::AttackScreen);
}

#[test]
fn runner_lifecycle_accepts_normal_start_finish_path() {
    let started =
        runner_lifecycle_transition(RunnerState::Starting, RunnerLifecycleEvent::WorkerStarted);
    assert!(started.accepted);
    assert_eq!(started.next, RunnerState::Running);

    let finished = runner_lifecycle_transition(started.next, RunnerLifecycleEvent::Finished);
    assert!(finished.accepted);
    assert_eq!(finished.next, RunnerState::Finished);
}

#[test]
fn runner_lifecycle_rejects_finish_before_running() {
    let transition =
        runner_lifecycle_transition(RunnerState::Starting, RunnerLifecycleEvent::Finished);

    assert!(!transition.accepted);
    assert_eq!(transition.next, RunnerState::Starting);
}

#[test]
fn runner_lifecycle_allows_failure_from_any_state() {
    let transition = runner_lifecycle_transition(
        RunnerState::Idle,
        RunnerLifecycleEvent::Failed {
            message: "boom".into(),
        },
    );

    assert!(transition.accepted);
    assert_eq!(
        transition.next,
        RunnerState::Error {
            message: "boom".into()
        }
    );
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

#[test]
fn critical_mode_alternates_four_cards_from_one_member_with_the_other_member() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(90)),
        command_card(1, Some(10), Some("a"), Some(80)),
        command_card(2, Some(10), Some("q"), Some(70)),
        command_card(3, Some(10), Some("b"), Some(60)),
        command_card(4, Some(20), Some("a"), Some(50)),
    ];
    let members = [
        frontline_member("owned-10", 0, 10, false),
        frontline_member("owned-20", 1, 20, false),
        None,
    ];
    let strategy = CriticalAttackStrategy {
        member_priority: vec![
            AttackMemberPriorityItem {
                member_id: Some("owned-10".into()),
                slot_index: 0,
                servant_id: Some(10),
                is_support: false,
            },
            AttackMemberPriorityItem {
                member_id: Some("owned-20".into()),
                slot_index: 1,
                servant_id: Some(20),
                is_support: false,
            },
        ],
        ..CriticalAttackStrategy::default()
    };

    let (picks, summary) = choose_critical_picks(&cards, &members, &strategy);

    assert_eq!(
        picked_servant_ids(&picks, &cards),
        vec![Some(10), Some(20), Some(10)]
    );
    assert!(!summary.relaxed_alternation);
}

#[test]
fn critical_mode_prioritizes_three_full_crit_cards_before_member_priority() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(30)),
        command_card(1, Some(10), Some("a"), Some(30)),
        command_card(2, Some(20), Some("a"), Some(100)),
        command_card(3, Some(20), Some("q"), Some(100)),
        command_card(4, Some(30), Some("b"), Some(100)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];
    let strategy = CriticalAttackStrategy {
        member_priority: vec![
            AttackMemberPriorityItem {
                member_id: Some("one".into()),
                slot_index: 0,
                servant_id: Some(10),
                is_support: false,
            },
            AttackMemberPriorityItem {
                member_id: Some("two".into()),
                slot_index: 1,
                servant_id: Some(20),
                is_support: false,
            },
            AttackMemberPriorityItem {
                member_id: Some("three".into()),
                slot_index: 2,
                servant_id: Some(30),
                is_support: false,
            },
        ],
        ..CriticalAttackStrategy::default()
    };

    let (picks, summary) = choose_critical_picks(&cards, &members, &strategy);

    assert_eq!(pick_labels(&picks), vec!["C2", "C4", "C3"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::MightyChain));
}

#[test]
fn critical_mode_applies_twenty_percent_for_mighty_chain_in_any_order() {
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];
    for suits in [["b", "a", "q"], ["a", "q", "b"], ["q", "b", "a"]] {
        let cards = vec![
            command_card(0, Some(10), Some(suits[0]), Some(80)),
            command_card(1, Some(20), Some(suits[1]), Some(80)),
            command_card(2, Some(30), Some(suits[2]), Some(80)),
        ];
        let (picks, summary) =
            choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());
        assert_eq!(picks.len(), 3);
        assert_eq!(summary.bonus, Some(CriticalBonusType::MightyChain));
    }
}

#[test]
fn critical_mode_applies_twenty_percent_when_quick_is_first_including_quick_chain() {
    let cards = vec![
        command_card(0, Some(10), Some("q"), Some(80)),
        command_card(1, Some(20), Some("q"), Some(80)),
        command_card(2, Some(30), Some("q"), Some(80)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C2"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::QuickChain));
}

#[test]
fn critical_mode_prefers_mighty_chain_over_quick_chain_when_crit_rates_match() {
    let cards = vec![
        command_card(0, Some(30), Some("b"), Some(50)),
        command_card(1, Some(20), Some("a"), Some(50)),
        command_card(2, Some(10), Some("q"), Some(50)),
        command_card(3, Some(20), Some("q"), Some(50)),
        command_card(4, Some(10), Some("q"), Some(50)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C2", "C1", "C0"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::MightyChain));
}

#[test]
fn critical_mode_uses_prioritized_bonus_chain_before_higher_crit_cards() {
    let cards = vec![
        command_card(0, Some(30), Some("b"), Some(10)),
        command_card(1, Some(20), Some("a"), Some(10)),
        command_card(2, Some(10), Some("q"), Some(60)),
        command_card(3, Some(20), Some("q"), Some(60)),
        command_card(4, Some(10), Some("q"), Some(60)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C2", "C1", "C0"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::MightyChain));
}

#[test]
fn critical_mode_prefers_quick_chain_over_quick_first_when_crit_rates_match() {
    let cards = vec![
        command_card(0, Some(10), Some("q"), Some(50)),
        command_card(1, Some(20), Some("q"), Some(50)),
        command_card(2, Some(30), Some("q"), Some(50)),
        command_card(3, Some(20), Some("b"), Some(50)),
        command_card(4, Some(10), Some("b"), Some(50)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C2"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::QuickChain));
}

#[test]
fn critical_mode_uses_configured_quick_before_mighty_fallback_priority() {
    let cards = vec![
        command_card(0, Some(30), Some("b"), Some(50)),
        command_card(1, Some(20), Some("a"), Some(50)),
        command_card(2, Some(10), Some("q"), Some(50)),
        command_card(3, Some(20), Some("q"), Some(50)),
        command_card(4, Some(10), Some("q"), Some(50)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];
    let strategy = CriticalAttackStrategy {
        chain_priority: vec![
            CriticalChainType::Quick,
            CriticalChainType::Mighty,
            CriticalChainType::Buster,
            CriticalChainType::Arts,
        ],
        ..CriticalAttackStrategy::default()
    };

    let (picks, summary) = choose_critical_picks(&cards, &members, &strategy);

    assert_eq!(pick_labels(&picks), vec!["C2", "C3", "C4"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::QuickChain));
}

#[test]
fn critical_mode_uses_configured_chain_priority_after_three_full_crit_cards() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(100)),
        command_card(1, Some(20), Some("b"), Some(100)),
        command_card(2, Some(10), Some("b"), Some(100)),
        command_card(3, Some(20), Some("a"), Some(100)),
        command_card(4, Some(30), Some("q"), Some(100)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];
    let strategy = CriticalAttackStrategy {
        chain_priority: vec![
            CriticalChainType::Buster,
            CriticalChainType::Mighty,
            CriticalChainType::Arts,
            CriticalChainType::Quick,
        ],
        ..CriticalAttackStrategy::default()
    };

    let (picks, summary) = choose_critical_picks(&cards, &members, &strategy);

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C2"]);
    assert_eq!(summary.chain, Some(CriticalChainType::Buster));
    assert_eq!(summary.bonus, None);
}

#[test]
fn critical_mode_distinguishes_owned_and_support_copies() {
    let cards = vec![
        command_card_with_support(0, Some(10), true, Some("b"), Some(50)),
        command_card_with_support(1, Some(10), false, Some("a"), Some(50)),
        command_card_with_support(2, Some(10), true, Some("q"), Some(50)),
        command_card_with_support(3, Some(10), false, Some("b"), Some(50)),
        command_card_with_support(4, Some(10), false, Some("q"), Some(50)),
    ];
    let members = [
        frontline_member("support", 0, 10, true),
        frontline_member("owned", 1, 10, false),
        None,
    ];
    let strategy = CriticalAttackStrategy {
        member_priority: vec![
            AttackMemberPriorityItem {
                member_id: Some("support".into()),
                slot_index: 0,
                servant_id: Some(10),
                is_support: true,
            },
            AttackMemberPriorityItem {
                member_id: Some("owned".into()),
                slot_index: 1,
                servant_id: Some(10),
                is_support: false,
            },
        ],
        ..CriticalAttackStrategy::default()
    };

    let (picks, summary) = choose_critical_picks(&cards, &members, &strategy);

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C2"]);
    assert!(!summary.relaxed_alternation);
}

#[test]
fn critical_mode_excludes_stunned_cards_and_never_selects_np_candidates() {
    let cards = vec![
        command_card_with_state(0, Some(10), false, true, Some("b"), Some(100)),
        command_card(1, Some(10), Some("b"), Some(20)),
        command_card(2, Some(20), Some("a"), Some(30)),
        command_card(3, Some(10), Some("q"), Some(40)),
        command_card(4, Some(20), Some("b"), Some(50)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        None,
    ];

    let (picks, _) = choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(picks.len(), 3);
    assert!(!pick_labels(&picks).contains(&"C0".to_string()));
    assert!(picks.iter().all(|pick| matches!(pick, Pick::Card { .. })));
}

#[test]
fn critical_mode_reports_actionable_shortage_before_positional_fill() {
    let cards = vec![
        command_card_with_state(0, Some(10), false, true, Some("b"), Some(100)),
        command_card(1, Some(10), Some("a"), Some(20)),
        command_card_with_state(2, Some(20), false, true, Some("q"), Some(100)),
        command_card_with_state(3, Some(10), false, true, Some("b"), Some(100)),
        command_card(4, Some(20), Some("q"), Some(30)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        None,
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C1", "C4"]);
    assert_eq!(summary.relaxed_reason, Some("可行动卡不足"));
}

#[test]
fn critical_mode_uses_highest_crit_cards_when_no_bonus_route_exists() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(10)),
        command_card(1, Some(10), Some("b"), Some(90)),
        command_card(2, Some(20), Some("a"), Some(20)),
        command_card(3, Some(30), Some("a"), Some(30)),
        command_card(4, Some(20), Some("b"), Some(100)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C1", "C4", "C3"]);
    assert_eq!(summary.bonus, None);
}

#[test]
fn critical_mode_uses_quick_first_when_no_quick_or_mighty_chain_exists() {
    let cards = vec![
        command_card(0, Some(10), Some("q"), Some(10)),
        command_card(1, Some(20), Some("b"), Some(100)),
        command_card(2, Some(10), Some("b"), Some(90)),
        command_card(3, Some(30), Some("b"), Some(80)),
        command_card(4, Some(20), Some("b"), Some(70)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C2"]);
    assert_eq!(summary.bonus, Some(CriticalBonusType::QuickFirst));
}

#[test]
fn critical_mode_relaxes_alternation_when_card_owner_recognition_failed() {
    let cards = vec![
        command_card(0, None, Some("b"), Some(90)),
        command_card(1, Some(10), Some("a"), Some(80)),
        command_card(2, Some(10), Some("q"), Some(70)),
        command_card(3, Some(10), Some("b"), Some(60)),
        command_card(4, Some(10), Some("a"), Some(50)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        None,
    ];

    let (picks, summary) =
        choose_critical_picks(&cards, &members, &CriticalAttackStrategy::default());

    assert_eq!(picks.len(), 3);
    assert!(summary.relaxed_alternation);
    assert_eq!(summary.relaxed_reason.as_deref(), Some("成员识别失败"));
}

#[test]
fn ordinary_advanced_mode_uses_the_first_matching_rule_in_configured_order() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(20)),
        command_card(1, Some(20), Some("a"), Some(30)),
        command_card(2, Some(10), Some("q"), Some(40)),
        command_card(3, Some(20), Some("b"), Some(50)),
        command_card(4, Some(10), Some("a"), Some(60)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        None,
    ];
    let slot =
        |member_id: &str, slot_index: u32, servant_id: u32, color: &str| GrandCardRuleSlotConfig {
            command_code_id: None,
            member_id: Some(member_id.into()),
            slot_index: Some(slot_index),
            servant_id: Some(servant_id),
            is_support: false,
            grand_servant: false,
            kind: "command".into(),
            color: color.into(),
        };
    let strategy = AdvancedCardStrategy {
        custom_rules: vec![
            GrandCardRuleConfig {
                id: "miss".into(),
                name: "不会命中".into(),
                slots: vec![
                    slot("one", 0, 10, "buster"),
                    slot("one", 0, 10, "buster"),
                    slot("one", 0, 10, "buster"),
                ],
            },
            GrandCardRuleConfig {
                id: "match".into(),
                name: "交错规则".into(),
                slots: vec![
                    slot("two", 1, 20, "arts"),
                    slot("one", 0, 10, "quick"),
                    slot("two", 1, 20, "buster"),
                ],
            },
        ],
    };

    let (picks, matched) = choose_ordinary_advanced_picks(&cards, &[], &members, &strategy);

    assert_eq!(pick_labels(&picks), vec!["C1", "C2", "C3"]);
    assert_eq!(matched.as_deref(), Some("交错规则"));
}

#[test]
fn ordinary_advanced_rule_prefers_higher_crit_between_equivalent_cards() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(20)),
        command_card(1, Some(20), Some("a"), Some(40)),
        command_card(2, Some(30), Some("q"), Some(100)),
        command_card(3, Some(10), Some("b"), Some(80)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        frontline_member("three", 2, 30, false),
    ];
    let slot =
        |member_id: &str, slot_index: u32, servant_id: u32, color: &str| GrandCardRuleSlotConfig {
            command_code_id: None,
            member_id: Some(member_id.into()),
            slot_index: Some(slot_index),
            servant_id: Some(servant_id),
            is_support: false,
            grand_servant: false,
            kind: "command".into(),
            color: color.into(),
        };
    let strategy = AdvancedCardStrategy {
        custom_rules: vec![GrandCardRuleConfig {
            id: "same-card".into(),
            name: "同色卡".into(),
            slots: vec![
                slot("one", 0, 10, "buster"),
                slot("two", 1, 20, "arts"),
                slot("one", 0, 10, "buster"),
            ],
        }],
    };

    let (picks, matched) = choose_ordinary_advanced_picks_with_crit(
        &cards,
        &[],
        &members,
        &strategy,
        true,
        CommandCodeMode::Strict,
        &mut |_| {},
    );

    assert_eq!(pick_labels(&picks), vec!["C3", "C1", "C0"]);
    assert_eq!(matched.as_deref(), Some("同色卡"));
}

#[test]
fn ordinary_advanced_mode_falls_back_to_actionable_command_cards_from_left_to_right() {
    let cards = vec![
        command_card_with_state(0, Some(10), false, true, Some("b"), Some(100)),
        command_card(1, Some(20), Some("a"), Some(30)),
        command_card(2, Some(10), Some("q"), Some(40)),
        command_card(3, Some(20), Some("b"), Some(50)),
        command_card(4, Some(10), Some("a"), Some(60)),
    ];
    let members = [
        frontline_member("one", 0, 10, false),
        frontline_member("two", 1, 20, false),
        None,
    ];

    let (picks, matched) =
        choose_ordinary_advanced_picks(&cards, &[], &members, &AdvancedCardStrategy::default());

    assert_eq!(pick_labels(&picks), vec!["C1", "C2", "C3"]);
    assert_eq!(matched, None);
}

#[test]
fn np_gauge_read_retries_until_all_three_slots_have_glow_scores() {
    let mut complete = vec![np_slot(0, true), np_slot(1, false), np_slot(2, true)];
    complete[0].np_glow_score = Some(0.8);
    complete[1].np_glow_score = Some(0.3);
    complete[2].np_glow_score = Some(0.7);
    assert!(np_gauge_read_complete(&complete));

    let mut obscured = complete.clone();
    obscured[1].np_glow_score = None;
    assert!(!np_gauge_read_complete(&obscured));

    assert!(!np_gauge_read_complete(&complete[..2]));
    assert!(!np_gauge_read_complete(&[]));
}

#[test]
fn normal_priority_skips_missing_chain_card_then_uses_fallbacks() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_1_buster".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_1_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: Some("servant_1_arts".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "fallback_1".into(),
            card: Some("servant_2_quick".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(20), Some("q"), None),
    ];
    let nps = vec![np_slot(0, true)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C1", "NP0", "C0"]);
}

#[test]
fn normal_priority_preserves_chain_order_between_duplicate_card_colors_and_np() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_1_buster".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_1_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: Some("servant_1_buster".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(10), Some("b"), None),
    ];
    let nps = vec![np_slot(0, true)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "NP0", "C1"]);
}

#[test]
fn normal_priority_prefers_higher_crit_between_same_member_and_color() {
    let priority = vec![AttackCard {
        command_code_id: None,
        id: "chain_1".into(),
        card: Some("servant_1_buster".into()),
        member_id: None,
        servant_id: None,
        is_support: false,
    }];
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(20)),
        command_card(1, Some(20), Some("a"), Some(100)),
        command_card(3, Some(10), Some("b"), Some(80)),
    ];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority_with_crit(
        &priority,
        &cards,
        &[],
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
        true,
        CommandCodeMode::Strict,
        &mut |_| {},
    );

    assert_eq!(pick_labels(&picks), vec!["C3"]);
}

#[test]
fn normal_fallback_prefers_higher_crit_between_same_member_and_color() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(20)),
        command_card(1, Some(20), Some("a"), Some(40)),
        command_card(2, Some(30), Some("q"), Some(60)),
        command_card(3, Some(10), Some("b"), Some(80)),
    ];
    let mut picks = Vec::new();
    let mut used_cards = HashSet::new();

    fill_remaining(&mut picks, &cards, &mut used_cards, true);

    assert_eq!(pick_labels(&picks), vec!["C3", "C1", "C2"]);
}

#[test]
fn normal_preference_keeps_slot_order_when_equivalent_crit_is_unrecognized() {
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(20), Some("a"), Some(40)),
        command_card(3, Some(10), Some("b"), Some(80)),
    ];
    let mut picks = Vec::new();
    let mut used_cards = HashSet::new();

    fill_remaining(&mut picks, &cards, &mut used_cards, true);

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C3"]);
}

#[test]
fn normal_priority_all_matches_any_suit_for_servant() {
    let priority = vec![AttackCard {
        command_code_id: None,
        id: "chain_1".into(),
        card: Some("servant_1_all".into()),
        member_id: None,
        servant_id: None,
        is_support: false,
    }];
    let cards = vec![
        command_card(0, Some(20), Some("b"), None),
        command_card(1, Some(10), Some("q"), None),
        command_card(2, Some(10), Some("a"), None),
    ];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &[],
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C1"]);
}

#[test]
fn normal_priority_empty_fixed_slot_inherits_previous_non_np_rule() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_1_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_1_all".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: None,
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(20), Some("b"), None),
        command_card(2, Some(10), Some("a"), None),
        command_card(3, Some(20), Some("a"), None),
        command_card(4, Some(10), Some("q"), None),
    ];
    let nps = vec![np_slot(0, true)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "C0", "C2"]);
}

#[test]
fn normal_priority_fills_missed_first_fixed_slot_in_place() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_3_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_3_all".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: Some("servant_3_all".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![
        command_card(0, Some(284), Some("a"), None),
        command_card(1, Some(309), Some("b"), None),
        command_card(2, Some(37), Some("a"), None),
        command_card(3, Some(309), Some("q"), None),
        command_card(4, Some(37), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(284), Some(37), Some(309)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "C3"]);
}

#[test]
fn normal_fallback_priority_repeats_before_next_fallback() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_1_buster".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_1_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: Some("servant_1_arts".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "fallback_1".into(),
            card: Some("servant_1_all".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "fallback_2".into(),
            card: Some("servant_2_all".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![
        command_card(0, Some(20), Some("b"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(10), Some("q"), None),
        command_card(3, Some(20), Some("b"), None),
        command_card(4, Some(10), Some("q"), None),
    ];
    let nps = vec![np_slot(0, false)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C2", "C4", "C1"]);
}

#[test]
fn normal_fallback_fills_missing_fixed_chain_slot_before_ready_nps() {
    let priority = vec![
        AttackCard {
            command_code_id: None,
            id: "chain_1".into(),
            card: Some("servant_1_arts".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_2".into(),
            card: Some("servant_1_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "chain_3".into(),
            card: Some("servant_2_np".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "fallback_1".into(),
            card: Some("servant_2_arts".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
        AttackCard {
            command_code_id: None,
            id: "fallback_2".into(),
            card: Some("servant_3_arts".into()),
            member_id: None,
            servant_id: None,
            is_support: false,
        },
    ];
    let cards = vec![command_card(0, Some(30), Some("a"), None)];
    let nps = vec![np_slot(0, true), np_slot(1, true)];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "NP0", "NP1"]);
}

#[test]
fn normal_attack_priority_is_used_even_when_scene_was_not_reexecuted() {
    let scene = normal_scene(
        "scene_1",
        vec![normal_turn(
            vec![],
            vec![AttackCard {
                command_code_id: None,
                id: "chain_1".into(),
                card: Some("servant_1_all".into()),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        )],
    );

    let scenes = [scene];
    let priority = attack_priority_for_current_scene(false, false, &scenes, 0, 0).unwrap();

    assert_eq!(priority[0].card.as_deref(), Some("servant_1_all"));
}

#[test]
fn normal_attack_priority_reuses_last_turn_after_configured_turns() {
    let scene = normal_scene(
        "scene_1",
        vec![
            normal_turn(
                vec![],
                vec![AttackCard {
                    command_code_id: None,
                    id: "turn_1_attack".into(),
                    card: Some("servant_1_buster".into()),
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            ),
            normal_turn(
                vec![],
                vec![AttackCard {
                    command_code_id: None,
                    id: "turn_2_attack".into(),
                    card: Some("servant_2_arts".into()),
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            ),
        ],
    );

    let scenes = [scene];
    let priority = attack_priority_for_current_scene(false, false, &scenes, 0, 2).unwrap();

    assert_eq!(priority[0].card.as_deref(), Some("servant_2_arts"));
}

#[test]
fn normal_scenes_skip_command_card_recognition_when_no_regular_cards_are_configured() {
    let scenes = [
        normal_scene(
            "scene_1",
            vec![normal_turn(
                vec![],
                vec![AttackCard {
                    command_code_id: None,
                    id: "np_1".into(),
                    card: Some("servant_1_np".into()),
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            )],
        ),
        normal_scene("scene_2", vec![normal_turn(vec![], vec![])]),
    ];

    assert!(!normal_scenes_need_command_card_recognition(&scenes));
}

#[test]
fn normal_scenes_need_command_card_recognition_when_regular_card_is_configured() {
    let scenes = [normal_scene(
        "scene_1",
        vec![normal_turn(
            vec![],
            vec![AttackCard {
                command_code_id: None,
                id: "card_1".into(),
                card: Some("servant_1_all".into()),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        )],
    )];

    assert!(normal_scenes_need_command_card_recognition(&scenes));
}

#[test]
fn normal_turn_for_current_state_marks_over_configured_turns() {
    let mut first = normal_turn(vec![], vec![]);
    first.id = "turn_1".into();
    let mut second = normal_turn(vec![], vec![]);
    second.id = "turn_2".into();
    let scene = normal_scene("scene_1", vec![first, second]);

    let (turn, over_configured_turns) = normal_turn_for_current_state(&[scene], 0, 2).unwrap();

    assert_eq!(turn.id, "turn_2");
    assert!(over_configured_turns);
}

#[test]
fn advanced_enemy_target_is_selected_only_when_scene_first_executes() {
    let mut first = empty_advanced_scene();
    first.enemy_target = Some("enemy_5".into());
    let scenes = [first, empty_advanced_scene()];

    assert_eq!(
        advanced_enemy_target_for_current_scene(&scenes, 0, true),
        Some("enemy_5")
    );
    assert_eq!(
        advanced_enemy_target_for_current_scene(&scenes, 0, false),
        None
    );
    assert_eq!(
        advanced_enemy_target_for_current_scene(&scenes, 1, true),
        None
    );
    assert_eq!(
        advanced_enemy_target_for_current_scene(&scenes, 2, true),
        None
    );
}

#[test]
fn advanced_attack_priority_still_requires_scene_config_used() {
    let scene = normal_scene(
        "scene_1",
        vec![normal_turn(
            vec![],
            vec![AttackCard {
                command_code_id: None,
                id: "chain_1".into(),
                card: Some("servant_1_all".into()),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        )],
    );

    assert!(attack_priority_for_current_scene(true, false, &[scene], 0, 0).is_none());
}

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
fn pick_by_priority_distinguishes_owned_and_support_cards_with_same_servant_id() {
    let cards = vec![
        command_card_with_support(0, Some(309), false, Some("a"), None),
        command_card_with_support(1, Some(309), true, Some("a"), None),
    ];
    let priority = vec![AttackCard {
        command_code_id: None,
        id: "atk_1".into(),
        card: Some("servant_1_arts".into()),
        member_id: None,
        servant_id: Some(309),
        is_support: true,
    }];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &[],
        &[Some(309), None, None],
        &[true, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert_eq!(picks.len(), 1);
    match &picks[0] {
        Pick::Card {
            slot, servant_id, ..
        } => {
            assert_eq!(*slot, 1);
            assert_eq!(*servant_id, Some(309));
        }
        _ => panic!("expected command card pick"),
    }
}

#[test]
fn command_card_priority_uses_stunned_cards_only_when_no_actionable_match_exists() {
    let cards = vec![
        command_card_with_state(0, Some(309), false, true, Some("a"), None),
        command_card_with_state(1, Some(309), false, false, Some("a"), None),
        command_card_with_state(2, Some(309), false, false, Some("b"), None),
    ];
    let priority = vec![AttackCard {
        command_code_id: None,
        id: "atk_1".into(),
        card: Some("servant_1_arts".into()),
        member_id: None,
        servant_id: Some(309),
        is_support: false,
    }];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();

    let picks = pick_by_priority(
        &priority,
        &cards,
        &[],
        &[Some(309), None, None],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );

    assert!(matches!(picks.first(), Some(Pick::Card { slot: 1, .. })));

    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();
    let only_stunned = vec![command_card_with_state(
        0,
        Some(309),
        false,
        true,
        Some("a"),
        None,
    )];
    let picks = pick_by_priority(
        &priority,
        &only_stunned,
        &[],
        &[Some(309), None, None],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );
    assert!(matches!(picks.first(), Some(Pick::Card { slot: 0, .. })));
}

#[test]
fn command_card_fillers_use_stunned_cards_only_after_actionable_cards() {
    let cards = vec![
        command_card_with_state(0, Some(1), false, true, Some("a"), None),
        command_card_with_state(1, Some(1), false, false, Some("a"), None),
        command_card_with_state(2, Some(1), false, false, Some("a"), None),
    ];
    let mut used_cards = HashSet::new();
    let mut fixed = [None, None, None];

    fill_empty_pick_slots(&mut fixed, &cards, &mut used_cards, false);
    assert!(matches!(fixed[0], Some(Pick::Card { slot: 1, .. })));
    assert!(matches!(fixed[1], Some(Pick::Card { slot: 2, .. })));
    assert!(matches!(fixed[2], Some(Pick::Card { slot: 0, .. })));

    let mut remaining = Vec::new();
    let mut used_cards = HashSet::new();
    fill_remaining(&mut remaining, &cards, &mut used_cards, false);
    assert!(matches!(remaining[0], Pick::Card { slot: 1, .. }));
    assert!(matches!(remaining[1], Pick::Card { slot: 2, .. }));
    assert!(matches!(remaining[2], Pick::Card { slot: 0, .. }));
}

#[test]
fn normal_mode_uses_other_actionable_cards_before_a_stunned_priority_target() {
    let all_cards = vec![
        // C1 Oberon Arts; C2/C3 Morgan Arts/Quick (stunned); C4 Oberon
        // Buster; C5 Nocnaree Quick. With a "Morgan, any card" rule, the
        // normal cards must fill left-to-right as C1, C4, C5.
        command_card_with_state(0, Some(304), false, false, Some("a"), None),
        command_card_with_state(1, Some(309), false, true, Some("a"), None),
        command_card_with_state(2, Some(309), false, true, Some("q"), None),
        command_card_with_state(3, Some(304), false, false, Some("b"), None),
        command_card_with_state(4, Some(383), false, false, Some("q"), None),
    ];
    let actionable = actionable_command_cards(&all_cards);
    let priority = vec![AttackCard {
        command_code_id: None,
        id: "atk_1".into(),
        card: Some("servant_1_all".into()),
        member_id: None,
        servant_id: Some(309),
        is_support: false,
    }];
    let mut used_cards = HashSet::new();
    let mut used_nps = HashSet::new();
    let mut picks = pick_by_priority(
        &priority,
        &actionable,
        &[],
        &[Some(309), Some(304), Some(383)],
        &[false, false, false],
        &mut used_cards,
        &mut used_nps,
    );
    fill_remaining(&mut picks, &actionable, &mut used_cards, false);

    assert_eq!(pick_labels(&picks), vec!["C0", "C3", "C4"]);
}

#[test]
fn advanced_auto_picks_exclude_stunned_command_cards() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card_with_state(0, Some(10), false, true, Some("b"), None),
        command_card_with_state(1, Some(10), false, false, Some("a"), None),
        command_card_with_state(2, Some(20), false, false, Some("q"), None),
        command_card_with_state(3, Some(20), false, false, Some("b"), None),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &[],
        &[Some(10), Some(20), None],
        &[false, false, false],
        &[],
        &GrandCardStrategy::default(),
    );

    assert_eq!(pick_labels(&picks), vec!["C2", "C3", "C1"]);
}

#[test]
fn advanced_auto_picks_prefer_higher_crit_between_equivalent_cards() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("b"), Some(20)),
        command_card(1, Some(20), Some("a"), Some(40)),
        command_card(2, Some(30), Some("q"), Some(60)),
        command_card(3, Some(10), Some("b"), Some(80)),
        command_card(4, Some(40), Some("q"), Some(100)),
    ];

    let picks = choose_advanced_auto_picks_with_crit(
        &scene,
        &cards,
        &[],
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &[],
        &GrandCardStrategy::default(),
        GrandClass::Saber,
        true,
        CommandCodeMode::Strict,
        &mut |_| {},
    );

    assert!(pick_labels(&picks).contains(&"C3".to_string()));
    assert!(!pick_labels(&picks).contains(&"C0".to_string()));
}

#[test]
fn advanced_auto_picks_fill_leftmost_stunned_card_when_actionable_cards_are_short() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card_with_state(0, None, false, true, Some("b"), None),
        command_card_with_state(1, Some(10), false, false, Some("a"), None),
        command_card_with_state(2, Some(20), false, false, Some("q"), None),
        command_card_with_state(3, None, false, true, Some("b"), None),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &[],
        &[Some(10), Some(20), None],
        &[false, false, false],
        &[],
        &GrandCardStrategy::default(),
    );

    assert_eq!(pick_labels(&picks), vec!["C2", "C1", "C0"]);
}

#[test]
fn unavailable_np_replacements_skip_planned_cards_and_prefer_actionable_cards() {
    let picks = vec![
        Pick::Np {
            slot: 0,
            point: Point::new(0.1, 0.1),
            from_priority: "servant_1_np".into(),
        },
        Pick::Card {
            code_match: None,
            slot: 1,
            point: Point::new(0.3, 0.7),
            servant_id: Some(10),
            suit: Some("a".into()),
            from_priority: None,
        },
        Pick::Card {
            code_match: None,
            slot: 3,
            point: Point::new(0.7, 0.7),
            servant_id: Some(20),
            suit: Some("b".into()),
            from_priority: None,
        },
    ];
    let cards = vec![
        command_card_with_state(0, Some(30), false, true, Some("q"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("q"), None),
        command_card(3, Some(20), Some("b"), None),
        command_card(4, Some(30), Some("a"), None),
    ];

    let replacements: Vec<Pick> = replacement_command_card_picks(&picks, &cards)
        .into_iter()
        .collect();

    assert_eq!(pick_labels(&replacements), vec!["C2", "C4", "C0"]);
}

#[test]
fn grand_auto_picks_fill_leftmost_stunned_card_when_actionable_cards_are_short() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card_with_state(0, None, false, true, Some("b"), None),
        command_card_with_state(1, Some(10), false, false, Some("a"), None),
        command_card_with_state(2, Some(20), false, false, Some("q"), None),
        command_card_with_state(3, None, false, true, Some("b"), None),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &[],
        &[Some(10), Some(20), None],
        &[false, false, false],
        &[grand_config(10, "buster", "damage")],
        &GrandCardStrategy::default(),
    );

    assert_eq!(picks.len(), 3);
    assert_eq!(pick_labels(&picks)[2], "C0");
}

#[test]
fn advanced_startup_conditions_match_respects_support_flag() {
    let scene = AdvancedBattleScene {
        id: "scene".into(),
        enemy_target: None,
        main_output: None,
        grand_auto_order_change: None,
        command_conditions: vec![AdvancedCommandCardCondition {
            slot: 0,
            servant: "servant_1".into(),
            member_id: None,
            servant_id: Some(309),
            is_support: true,
            suit: "arts".into(),
            min_crit_chance: None,
        }],
        control_actions: vec![],
        turns: Vec::new(),
        startup_actions: vec![],
        rules: vec![],
    };
    let support_cards = vec![command_card_with_support(
        0,
        Some(309),
        true,
        Some("a"),
        None,
    )];

    assert!(advanced_startup_conditions_match(
        &scene,
        &support_cards,
        &[Some(309), None, None],
        &[true, false, false],
    ));
    assert!(!advanced_startup_conditions_match(
        &scene,
        &support_cards,
        &[Some(309), None, None],
        &[false, false, false],
    ));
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

fn runtime_member(
    member_id: &str,
    slot_index: usize,
    servant_id: u32,
    is_support: bool,
) -> PartyMemberRuntime {
    PartyMemberRuntime {
        member_id: Some(member_id.into()),
        slot_index,
        servant_id: Some(servant_id),
        is_support,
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
fn auto_order_change_startup_flow_replays_control_after_swap() {
    let auto_order_change = Action::Equipment {
        id: "auto_oc".into(),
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
    };
    let first_control = Action::Equipment {
        id: "control_1".into(),
        skill: Some("skill_1".into()),
        target: Some("servant_1".into()),
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
        order_change: None,
    };
    let second_control = Action::Equipment {
        id: "control_2".into(),
        skill: Some("skill_2".into()),
        target: Some("servant_2".into()),
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
        order_change: None,
    };
    let startup = Action::Servant {
        id: "startup_1".into(),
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
    let scene = AdvancedBattleScene {
        id: "advanced_scene_1".into(),
        enemy_target: None,
        main_output: None,
        grand_auto_order_change: Some(true),
        command_conditions: Vec::new(),
        control_actions: vec![first_control, second_control],
        turns: vec![crate::AdvancedBattleTurn {
            id: "turn_1".into(),
            grand_card_strategy: None,
            actions: vec![startup],
        }],
        startup_actions: Vec::new(),
        rules: Vec::new(),
    };

    let actions = advanced_startup_flow_actions(&scene, 2, 1, 1, Some(&auto_order_change));
    let ids: Vec<&str> = actions
        .iter()
        .map(|action| match action {
            Action::Servant { id, .. }
            | Action::Equipment { id, .. }
            | Action::CommandSpell { id, .. }
            | Action::EnemyTarget { id, .. } => id.as_str(),
        })
        .collect();

    assert_eq!(ids, vec!["auto_oc", "control_1", "startup_1", "control_2"]);
}

#[test]
fn advanced_startup_flow_interleaves_multi_turn_actions_and_later_controls() {
    let turn_action = |id: &str| Action::EnemyTarget {
        id: id.into(),
        target: None,
    };
    let control_action = |id: &str, order_change| Action::Equipment {
        id: id.into(),
        skill: Some("skill_3".into()),
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
        order_change,
    };
    let scene = AdvancedBattleScene {
        id: "advanced_scene_1".into(),
        enemy_target: None,
        main_output: None,
        grand_auto_order_change: None,
        command_conditions: Vec::new(),
        control_actions: vec![
            control_action("control_1", None),
            control_action(
                "order_change_control_2",
                Some(crate::OrderChangeSelection {
                    front: Some("servant_1".into()),
                    front_member_id: None,
                    front_servant_id: None,
                    front_is_support: false,
                    back: Some("servant_4".into()),
                    back_member_id: None,
                    back_servant_id: None,
                    back_is_support: false,
                }),
            ),
            control_action("control_3", None),
        ],
        turns: vec![
            crate::AdvancedBattleTurn {
                id: "turn_1".into(),
                grand_card_strategy: None,
                actions: vec![turn_action("turn_1")],
            },
            crate::AdvancedBattleTurn {
                id: "turn_2".into(),
                grand_card_strategy: None,
                actions: vec![turn_action("turn_2")],
            },
            crate::AdvancedBattleTurn {
                id: "turn_3".into(),
                grand_card_strategy: None,
                actions: vec![turn_action("turn_3")],
            },
        ],
        startup_actions: Vec::new(),
        rules: Vec::new(),
    };

    let actions = advanced_startup_flow_actions(&scene, 3, 1, 3, None);
    let ids: Vec<&str> = actions
        .iter()
        .map(|action| match action {
            Action::Servant { id, .. }
            | Action::Equipment { id, .. }
            | Action::CommandSpell { id, .. }
            | Action::EnemyTarget { id, .. } => id.as_str(),
        })
        .collect();

    assert_eq!(
        ids,
        vec![
            "control_1",
            "turn_1",
            "order_change_control_2",
            "turn_2",
            "control_3",
            "turn_3",
        ]
    );
}

#[test]
fn advanced_turn_actions_supports_legacy_and_multi_turn_scenes() {
    let legacy_action = Action::EnemyTarget {
        id: "legacy".into(),
        target: Some("enemy_1".into()),
    };
    let mut scene = empty_advanced_scene();
    scene.startup_actions = vec![legacy_action];

    assert_eq!(advanced_turn_actions(&scene, 0).unwrap().len(), 1);
    assert!(advanced_turn_actions(&scene, 1).is_none());

    scene.turns = vec![
        crate::AdvancedBattleTurn {
            id: "turn_1".into(),
            grand_card_strategy: None,
            actions: Vec::new(),
        },
        crate::AdvancedBattleTurn {
            id: "turn_2".into(),
            grand_card_strategy: None,
            actions: vec![Action::EnemyTarget {
                id: "second".into(),
                target: Some("enemy_2".into()),
            }],
        },
    ];

    assert!(advanced_turn_actions(&scene, 0).unwrap().is_empty());
    assert_eq!(advanced_turn_actions(&scene, 1).unwrap().len(), 1);
    assert!(advanced_turn_actions(&scene, 2).is_none());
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
fn advanced_auto_np_output_prefers_ready_np_and_arts_cards() {
    let scene = AdvancedBattleScene {
        id: "advanced_scene_1".into(),
        enemy_target: None,
        main_output: Some(crate::AdvancedMainOutput {
            member_id: None,
            servant: Some("servant_1".into()),
            servant_id: None,
            is_support: false,
            output_type: Some(AdvancedOutputType::Np),
            np_card: Some("arts".into()),
        }),
        grand_auto_order_change: None,
        command_conditions: Vec::new(),
        control_actions: Vec::new(),
        turns: Vec::new(),
        startup_actions: Vec::new(),
        rules: Vec::new(),
    };
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("a"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("b"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &[],
        &GrandCardStrategy::default(),
    );

    assert!(picks
        .iter()
        .any(|pick| matches!(pick, Pick::Np { slot: 0, .. })));
    assert!(picks
        .iter()
        .any(|pick| matches!(pick, Pick::Card { slot: 1, .. })));
    assert!(picks
        .iter()
        .any(|pick| matches!(pick, Pick::Card { slot: 2, .. })));
}

#[test]
fn grand_auto_main_exquisite_damage_puts_np_last() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("q"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(10, "buster", "damage")];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "NP0"]);
}

#[test]
fn grand_auto_main_np_color_chain_places_np_last() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(10), Some("b"), None),
        command_card(2, Some(20), Some("a"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(10, "buster", "np")];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "NP0"]);
}

#[test]
fn grand_auto_fallback_uses_deputy_np_as_overcharge_before_main_np() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(20), Some("q"), None),
        command_card(2, Some(30), Some("b"), None),
        command_card(3, Some(30), Some("b"), None),
        command_card(4, Some(30), Some("b"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "arts", "np"),
        grand_config(20, "quick", "damage"),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    assert_eq!(pick_labels(&picks), vec!["NP1", "C0", "NP0"]);
}

/// Reproduces the real-world Iori (id 405, buster NP) hand:
/// front [405, 7, 8] with hand [a/8, a/405, a/8, b/7, a/7] and NP1
/// (slot 0) ready. The hand can form a tier-3 "same-color arts +
/// has main 405" combo, but main NP is buster and only 1 buster
/// card is available, so the NP cannot fit any same-color chain.
/// Pre-fix the picker chose the all-arts combo and let the ready
/// main NP rot. With the new "main NP ready" tier, the picker must
/// include NP0 in the final picks.
#[test]
fn grand_auto_fires_ready_main_np_when_color_does_not_fit_same_color_chain() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(8), Some("a"), None),
        command_card(1, Some(405), Some("a"), None),
        command_card(2, Some(8), Some("a"), None),
        command_card(3, Some(7), Some("b"), None),
        command_card(4, Some(7), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(405, "buster", "damage")];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(405), Some(7), Some(8)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    assert!(
        picks
            .iter()
            .any(|pick| matches!(pick, Pick::Np { slot: 0, .. })),
        "picker dropped the ready main NP: {:?}",
        pick_labels(&picks)
    );
}

/// A ready main NP must outrank a deputy three-card same-color
/// chain, even though tier-4 deputy chains used to score above any
/// non-main combo. Front party: [10 (main), 20 (deputy), 30].
/// Hand contains a clean three-arts deputy chain plus the main NP
/// alone with no support cards from main, so the ONLY way to fire
/// the main NP is to give up the deputy chain.
#[test]
fn grand_auto_main_np_outranks_deputy_three_card_chain() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(20), Some("a"), None),
        command_card(1, Some(20), Some("a"), None),
        command_card(2, Some(20), Some("a"), None),
        command_card(3, Some(30), Some("b"), None),
        command_card(4, Some(30), Some("q"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "arts", "np"),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    assert!(
        picks
            .iter()
            .any(|pick| matches!(pick, Pick::Np { slot: 0, .. })),
        "main NP was not fired: {:?}",
        pick_labels(&picks)
    );
}

#[test]
fn grand_auto_respects_custom_exquisite_brave_chain_priority_order() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(20), Some("a"), None),
        command_card(1, Some(20), Some("b"), None),
        command_card(2, Some(20), Some("q"), None),
        command_card(3, Some(30), Some("a"), None),
        command_card(4, Some(30), Some("q"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "arts", "np"),
    ];
    let strategy = GrandCardStrategy {
        chain_priority: vec![
            GrandChainPriorityItem::DeputyBraveChain,
            GrandChainPriorityItem::MainReadyNp,
            GrandChainPriorityItem::MainBraveChain,
            GrandChainPriorityItem::MainColorChain,
            GrandChainPriorityItem::DeputyColorChain,
            GrandChainPriorityItem::Fallback,
        ],
        custom_rules: Vec::new(),
    };
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &strategy,
    );

    assert_eq!(pick_labels(&picks), vec!["C1", "C0", "C2"]);
}

#[test]
fn berserker_grand_auto_main_np_color_chain_clicks_np_last() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(20), Some("b"), None),
        command_card(1, Some(30), Some("b"), None),
        command_card(2, Some(10), Some("a"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(20), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(10, "buster", "damage")];
    let picks = choose_advanced_auto_picks_with_grand_class(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        GrandClass::Berserker,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "NP0"]);
}

fn lancer_picks(
    cards: Vec<CommandCardMatch>,
    nps: Vec<NoblePhantasmMatch>,
    single_color: &str,
    aoe_color: &str,
) -> Vec<Pick> {
    choose_advanced_auto_picks_with_grand_class(
        &empty_advanced_scene(),
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &[
            grand_config_at(0, 10, single_color, "damage"),
            grand_config_at(1, 20, aoe_color, "damage"),
        ],
        &GrandCardStrategy::default(),
        GrandClass::Lancer,
    )
}

#[test]
fn lancer_grand_dual_np_prefers_exquisite_chain_and_fixed_np_order() {
    let picks = lancer_picks(
        vec![
            command_card(0, Some(30), Some("b"), None),
            command_card(1, Some(20), Some("q"), None),
            command_card(2, Some(10), Some("q"), None),
        ],
        vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)],
        "buster",
        "arts",
    );

    assert_eq!(pick_labels(&picks), vec!["NP1", "NP0", "C2"]);
}

#[test]
fn lancer_grand_dual_np_prefers_same_color_then_owner_priority() {
    let same_color = lancer_picks(
        vec![
            command_card(0, Some(20), Some("a"), None),
            command_card(1, Some(10), Some("a"), None),
            command_card(2, Some(10), Some("b"), None),
        ],
        vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)],
        "arts",
        "arts",
    );
    assert_eq!(pick_labels(&same_color), vec!["NP1", "NP0", "C1"]);

    let fallback = lancer_picks(
        vec![
            command_card(0, Some(20), Some("a"), None),
            command_card(1, Some(10), Some("b"), None),
            command_card(2, Some(30), Some("a"), None),
        ],
        vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)],
        "buster",
        "arts",
    );
    assert_eq!(pick_labels(&fallback), vec!["NP1", "NP0", "C1"]);
}

#[test]
fn lancer_grand_single_ready_np_uses_single_aoe_other_and_a_q_b_filler_order() {
    let picks = lancer_picks(
        vec![
            command_card(0, Some(20), Some("a"), None),
            command_card(1, Some(10), Some("b"), None),
            command_card(2, Some(10), Some("q"), None),
            command_card(3, Some(10), Some("a"), None),
            command_card(4, Some(30), Some("a"), None),
        ],
        vec![np_slot(0, false), np_slot(1, true), np_slot(2, false)],
        "buster",
        "arts",
    );

    assert_eq!(pick_labels(&picks), vec!["NP1", "C3", "C2"]);
}

#[test]
fn lancer_grand_ignores_non_grand_np_and_uses_command_cards_when_grand_nps_unready() {
    let picks = lancer_picks(
        vec![
            command_card(0, Some(20), Some("a"), None),
            command_card(1, Some(10), Some("b"), None),
            command_card(2, Some(10), Some("q"), None),
            command_card(3, Some(10), Some("a"), None),
            command_card(4, Some(30), Some("a"), None),
        ],
        vec![np_slot(0, false), np_slot(1, false), np_slot(2, true)],
        "buster",
        "arts",
    );

    assert_eq!(pick_labels(&picks), vec!["C3", "C2", "C1"]);
}

#[test]
fn lancer_grand_incomplete_hand_keeps_owner_and_a_q_b_priority() {
    let picks = lancer_picks(
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("a"), None),
        ],
        Vec::new(),
        "buster",
        "arts",
    );

    assert_eq!(pick_labels(&picks), vec!["C1", "C0"]);
}

fn extra_picks(
    grand_class: GrandClass,
    cards: Vec<CommandCardMatch>,
    nps: Vec<NoblePhantasmMatch>,
    grands: Vec<GrandServantRuntimeConfig>,
) -> Vec<Pick> {
    choose_advanced_auto_picks_with_grand_class(
        &empty_advanced_scene(),
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        grand_class,
    )
}

#[test]
fn extra_grand_dual_np_prefers_same_color_and_main_deputy_order() {
    for grand_class in [
        GrandClass::Extra1Fire,
        GrandClass::Assassin,
        GrandClass::Archer,
        GrandClass::Rider,
        GrandClass::Caster,
    ] {
        let picks = extra_picks(
            grand_class,
            vec![
                command_card(0, Some(30), Some("q"), None),
                command_card(1, Some(10), Some("a"), None),
                command_card(2, Some(20), Some("a"), None),
            ],
            vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)],
            vec![
                grand_config(10, "arts", "damage"),
                grand_config_at(1, 20, "arts", "damage"),
            ],
        );

        assert_eq!(pick_labels(&picks), vec!["NP0", "NP1", "C1"]);
    }
}

#[test]
fn shared_default_dual_np_prefers_exquisite_before_unrestricted_filler() {
    for grand_class in [
        GrandClass::Archer,
        GrandClass::Rider,
        GrandClass::Caster,
        GrandClass::Assassin,
        GrandClass::Extra1Fire,
        GrandClass::Extra1Earth,
        GrandClass::Extra2Wind,
        GrandClass::Extra2Water,
    ] {
        let picks = extra_picks(
            grand_class,
            vec![
                command_card(0, Some(30), Some("b"), None),
                command_card(1, Some(20), Some("q"), None),
                command_card(2, Some(30), Some("b"), None),
            ],
            vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)],
            vec![
                grand_config(10, "arts", "damage"),
                grand_config_at(1, 20, "buster", "damage"),
            ],
        );

        assert_eq!(pick_labels(&picks), vec!["NP0", "NP1", "C1"]);
    }
}

#[test]
fn shared_default_dual_np_fallback_precedes_main_brave_chain() {
    let picks = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("a"), None),
            command_card(1, Some(10), Some("a"), None),
            command_card(2, Some(30), Some("a"), None),
        ],
        vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)],
        vec![
            grand_config(10, "arts", "damage"),
            grand_config_at(1, 20, "buster", "damage"),
        ],
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "NP1", "C0"]);
}

#[test]
fn extra_grand_main_np_prefers_same_color_brave_chain_before_fallback() {
    for grand_class in [
        GrandClass::Extra2Wind,
        GrandClass::Assassin,
        GrandClass::Archer,
        GrandClass::Caster,
    ] {
        let picks = extra_picks(
            grand_class,
            vec![
                command_card(0, Some(10), Some("a"), None),
                command_card(1, Some(10), Some("a"), None),
                command_card(2, Some(20), Some("a"), None),
                command_card(3, Some(30), Some("a"), None),
            ],
            vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
            vec![
                grand_config(10, "arts", "damage"),
                grand_config_at(1, 20, "arts", "damage"),
            ],
        );

        assert_eq!(pick_labels(&picks), vec!["NP0", "C0", "C1"]);
    }
}

#[test]
fn shared_default_main_brave_prefers_exquisite_before_unrestricted_cards() {
    let picks = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("q"), None),
            command_card(2, Some(30), Some("a"), None),
            command_card(3, Some(30), Some("a"), None),
            command_card(4, Some(30), Some("b"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "C0", "C1"]);

    let unrestricted = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("b"), None),
            command_card(2, Some(30), Some("a"), None),
            command_card(3, Some(30), Some("a"), None),
            command_card(4, Some(30), Some("q"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );

    assert_eq!(pick_labels(&unrestricted), vec!["NP0", "C0", "C1"]);
}

#[test]
fn shared_default_main_np_uses_same_then_exquisite_then_unrestricted_cards() {
    let same_color = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("a"), None),
            command_card(1, Some(30), Some("a"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("q"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&same_color), vec!["NP0", "C0", "C1"]);

    let exquisite = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(30), Some("q"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("q"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&exquisite), vec!["NP0", "C0", "C1"]);

    let unrestricted = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(30), Some("b"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("b"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&unrestricted), vec!["NP0", "C0", "C1"]);
}

#[test]
fn shared_default_deputy_np_uses_same_then_exquisite_then_unrestricted_cards() {
    let same_color = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("a"), None),
            command_card(1, Some(20), Some("a"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("q"), None),
        ],
        vec![np_slot(0, false), np_slot(1, true), np_slot(2, false)],
        vec![
            grand_config(10, "arts", "damage"),
            grand_config_at(1, 20, "arts", "damage"),
        ],
    );
    assert_eq!(pick_labels(&same_color), vec!["NP1", "C0", "C1"]);

    let exquisite = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("a"), None),
            command_card(1, Some(30), Some("q"), None),
            command_card(2, Some(30), Some("b"), None),
        ],
        vec![np_slot(0, false), np_slot(1, true), np_slot(2, false)],
        vec![
            grand_config(10, "arts", "damage"),
            grand_config_at(1, 20, "buster", "damage"),
        ],
    );
    assert_eq!(pick_labels(&exquisite), vec!["NP1", "C0", "C1"]);

    let unrestricted = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("b"), None),
            command_card(2, Some(20), Some("b"), None),
            command_card(3, Some(30), Some("b"), None),
        ],
        vec![np_slot(0, false), np_slot(1, true), np_slot(2, false)],
        vec![
            grand_config(10, "arts", "damage"),
            grand_config_at(1, 20, "arts", "damage"),
        ],
    );
    assert_eq!(pick_labels(&unrestricted), vec!["NP1", "C0", "C1"]);
}

#[test]
fn shared_default_command_cards_use_same_then_exquisite_then_unrestricted() {
    let same_color = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("b"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("a"), None),
            command_card(4, Some(30), Some("q"), None),
        ],
        Vec::new(),
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&same_color), vec!["C0", "C1", "C2"]);

    let exquisite = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("a"), None),
            command_card(2, Some(30), Some("q"), None),
            command_card(3, Some(30), Some("b"), None),
        ],
        Vec::new(),
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&exquisite), vec!["C0", "C1", "C2"]);

    let unrestricted = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(10), Some("q"), None),
            command_card(2, Some(30), Some("b"), None),
            command_card(3, Some(30), Some("q"), None),
        ],
        Vec::new(),
        vec![grand_config(10, "arts", "damage")],
    );
    assert_eq!(pick_labels(&unrestricted), vec!["C0", "C1", "C2"]);
}

#[test]
fn shared_default_caster_original_hand_picks_arts_chain_with_main_np() {
    let picks = extra_picks(
        GrandClass::Caster,
        vec![
            command_card(0, Some(10), Some("a"), None),
            command_card(1, Some(30), Some("q"), None),
            command_card(2, Some(30), Some("a"), None),
            command_card(3, Some(30), Some("a"), None),
            command_card(4, Some(30), Some("b"), None),
        ],
        vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
        vec![grand_config(10, "arts", "damage")],
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "C0", "C2"]);
}

#[test]
fn shared_default_main_np_exquisite_chain_uses_available_cards() {
    for grand_class in [
        GrandClass::Extra1Earth,
        GrandClass::Assassin,
        GrandClass::Archer,
        GrandClass::Caster,
    ] {
        let picks = extra_picks(
            grand_class,
            vec![
                command_card(0, Some(30), Some("a"), None),
                command_card(1, Some(10), Some("b"), None),
                command_card(2, Some(30), Some("q"), None),
                command_card(3, Some(30), Some("a"), None),
            ],
            vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)],
            vec![grand_config(10, "buster", "damage")],
        );

        assert_eq!(pick_labels(&picks), vec!["NP0", "C0", "C2"]);
    }
}

#[test]
fn shared_default_fallback_prefers_main_then_deputy_then_other_and_b_a_q() {
    for grand_class in [
        GrandClass::Extra2Water,
        GrandClass::Assassin,
        GrandClass::Archer,
        GrandClass::Caster,
    ] {
        let picks = extra_picks(
            grand_class,
            vec![
                command_card(0, Some(30), None, None),
                command_card(1, Some(20), Some("b"), None),
                command_card(2, Some(10), Some("q"), None),
                command_card(3, Some(30), Some("q"), None),
                command_card(4, Some(10), Some("b"), None),
            ],
            Vec::new(),
            vec![
                grand_config(10, "buster", "damage"),
                grand_config_at(1, 20, "buster", "damage"),
            ],
        );

        assert_eq!(pick_labels(&picks), vec!["C4", "C2", "C1"]);
    }
}

#[test]
fn assassin_grand_uses_default_np_fallbacks_and_incomplete_hand_order() {
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "arts", "damage"),
    ];
    let cards = vec![
        command_card(0, Some(30), Some("b"), None),
        command_card(1, Some(20), Some("b"), None),
        command_card(2, Some(10), Some("q"), None),
        command_card(3, Some(10), Some("a"), None),
    ];
    for (main_ready, deputy_ready, expected) in [
        (true, true, vec!["NP0", "NP1", "C2"]),
        (true, false, vec!["NP0", "C2", "C3"]),
        (false, true, vec!["NP1", "C2", "C1"]),
    ] {
        let picks = extra_picks(
            GrandClass::Assassin,
            cards.clone(),
            vec![np_slot(0, main_ready), np_slot(1, deputy_ready)],
            grands.clone(),
        );
        assert_eq!(pick_labels(&picks), expected);
    }
    let picks = extra_picks(
        GrandClass::Assassin,
        vec![
            command_card(0, Some(10), Some("q"), None),
            command_card(1, Some(10), Some("b"), None),
        ],
        Vec::new(),
        grands,
    );
    assert_eq!(pick_labels(&picks), vec!["C1", "C0"]);
}

#[test]
fn berserker_grand_auto_main_np_color_chain_prioritizes_grand_any_slots() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(30), Some("b"), None),
        command_card(1, Some(10), Some("b"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(30), Some("b"), None),
        command_card(4, Some(30), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "arts", "damage"),
    ];
    let picks = choose_advanced_auto_picks_with_grand_class(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        GrandClass::Berserker,
    );

    assert_eq!(pick_labels(&picks), vec!["C1", "C2", "NP0"]);
}

#[test]
fn berserker_grand_auto_main_np_outranks_deputy_np_color_chain() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(30), Some("b"), None),
        command_card(4, Some(30), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "arts", "damage"),
        grand_config_at(1, 20, "buster", "damage"),
    ];
    let picks = choose_advanced_auto_picks_with_grand_class(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        GrandClass::Berserker,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "NP0"]);
}

#[test]
fn berserker_grand_auto_main_np_ready_prioritizes_grand_free_cards() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(20), Some("q"), None),
        command_card(2, Some(30), Some("b"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("b"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, true)];
    let grands = vec![
        grand_config(10, "arts", "damage"),
        grand_config_at(1, 20, "buster", "damage"),
    ];
    let picks = choose_advanced_auto_picks_with_grand_class(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        GrandClass::Berserker,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "NP0"]);
}

#[test]
fn berserker_grand_auto_main_np_color_chain_places_ready_deputy_np_second() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(20), Some("q"), None),
        command_card(2, Some(30), Some("b"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("q"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "buster", "damage"),
    ];
    let picks = choose_advanced_auto_picks_with_grand_class(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        GrandClass::Berserker,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "NP1", "NP0"]);
}

#[test]
fn berserker_grand_auto_main_np_ready_places_ready_deputy_np_second() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(20), Some("q"), None),
        command_card(2, Some(30), Some("b"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("q"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "arts", "damage"),
        grand_config_at(1, 20, "buster", "damage"),
    ];
    let picks = choose_advanced_auto_picks_with_grand_class(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        GrandClass::Berserker,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "NP1", "NP0"]);
}

#[test]
fn berserker_grand_auto_deputy_np_color_chain_outranks_main_other_same_color_without_main_np() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(30), Some("b"), None),
        command_card(4, Some(30), Some("a"), None),
    ];
    let nps = vec![np_slot(0, false), np_slot(1, true), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "arts", "damage"),
        grand_config_at(1, 20, "buster", "damage"),
    ];
    let picks = choose_advanced_auto_picks_with_grand_class(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        GrandClass::Berserker,
    );

    assert_eq!(pick_labels(&picks), vec!["C3", "C2", "NP1"]);
}

#[test]
fn berserker_grand_auto_other_same_color_runs_when_main_np_is_unavailable() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(20), Some("a"), None),
        command_card(2, Some(30), Some("a"), None),
        command_card(3, Some(20), Some("b"), None),
        command_card(4, Some(30), Some("q"), None),
    ];
    let nps = vec![np_slot(0, false), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(10, "quick", "damage")];
    let picks = choose_advanced_auto_picks_with_grand_class(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        GrandClass::Berserker,
    );

    assert_eq!(pick_labels(&picks), vec!["C1", "C2", "C0"]);
}

#[test]
fn berserker_grand_auto_exquisite_chain_uses_buster_arts_quick_slot_order() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(30), Some("q"), None),
        command_card(1, Some(20), Some("a"), None),
        command_card(2, Some(30), Some("b"), None),
        command_card(3, Some(10), Some("q"), None),
        command_card(4, Some(20), Some("a"), None),
    ];
    let nps = vec![np_slot(0, false), np_slot(1, false), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "arts", "damage"),
    ];
    let picks = choose_advanced_auto_picks_with_grand_class(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        GrandClass::Berserker,
    );

    assert_eq!(pick_labels(&picks), vec!["C2", "C1", "C3"]);
}

/// A ready DEPUTY NP, on its own, must NOT outrank a main same-
/// color chain (tier 3). Only the main NP gets the priority bump,
/// because the user expectation of "fire NP instead of charging
/// it" is specifically about the main output.
#[test]
fn grand_auto_deputy_ready_np_does_not_outrank_main_same_color_chain() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(30), Some("a"), None),
        command_card(3, Some(30), Some("b"), None),
        command_card(4, Some(30), Some("q"), None),
    ];
    let nps = vec![np_slot(0, false), np_slot(1, true), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "arts", "np"),
        grand_config_at(1, 20, "buster", "damage"),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    let labels = pick_labels(&picks);
    assert!(
        !labels.iter().any(|label| label == "NP1"),
        "deputy NP should not displace main same-color chain: {:?}",
        labels
    );
}

fn custom_rule_slot(servant_id: Option<u32>, kind: &str, color: &str) -> GrandCardRuleSlotConfig {
    GrandCardRuleSlotConfig {
        command_code_id: None,
        member_id: None,
        slot_index: None,
        servant_id,
        is_support: false,
        grand_servant: false,
        kind: kind.into(),
        color: color.into(),
    }
}

fn custom_rule_slot_at(
    slot_index: u32,
    servant_id: u32,
    kind: &str,
    color: &str,
) -> GrandCardRuleSlotConfig {
    GrandCardRuleSlotConfig {
        command_code_id: None,
        member_id: None,
        slot_index: Some(slot_index),
        servant_id: Some(servant_id),
        is_support: false,
        grand_servant: false,
        kind: kind.into(),
        color: color.into(),
    }
}

fn custom_grand_rule_slot(kind: &str, color: &str) -> GrandCardRuleSlotConfig {
    GrandCardRuleSlotConfig {
        command_code_id: None,
        member_id: None,
        slot_index: None,
        servant_id: None,
        is_support: false,
        grand_servant: true,
        kind: kind.into(),
        color: color.into(),
    }
}

fn custom_strategy(rule: GrandCardRuleConfig) -> GrandCardStrategy {
    GrandCardStrategy {
        chain_priority: default_grand_chain_priority(),
        custom_rules: vec![rule],
    }
}

#[test]
fn custom_grand_rule_config_maps_supported_constraints() {
    let rule = custom_rule_config_to_rule(&GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "约束".into(),
        slots: vec![
            custom_rule_slot(None, "any", "buster"),
            custom_rule_slot(Some(20), "np", "quick"),
            custom_grand_rule_slot("command", "arts"),
        ],
    })
    .expect("supported custom rule should convert");

    assert!(!rule.same_color);
    assert!(!rule.color_set_baq);
    assert!(rule.include.is_empty());
    assert!(rule.exclude.is_empty());
    assert_eq!(rule.slots[0].owner, RuleOwner::Any);
    assert_eq!(rule.slots[0].kind, RuleKind::Any);
    assert_eq!(rule.slots[1].owner, RuleOwner::ExactServant(20));
    assert_eq!(rule.slots[1].kind, RuleKind::Np);
    assert_eq!(rule.slots[2].owner, RuleOwner::AnyGrand);
    assert_eq!(rule.slots[2].kind, RuleKind::Command);
    assert_eq!(rule.target_role, None);
}

#[test]
fn custom_grand_rule_accepts_any_servant_slots() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("q"), None),
        command_card(1, Some(20), Some("b"), None),
        command_card(2, Some(30), Some("a"), None),
        command_card(3, Some(20), Some("q"), None),
        command_card(4, Some(30), Some("b"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(10, "buster", "damage")];
    let strategy = custom_strategy(GrandCardRuleConfig {
        id: "custom_any".into(),
        name: "指定宝具加任意两张".into(),
        slots: vec![
            custom_rule_slot(Some(10), "np", "any"),
            custom_rule_slot(None, "any", "any"),
            custom_rule_slot(None, "any", "any"),
        ],
    });

    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &strategy,
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "C1", "C0"]);
}

#[test]
fn grand_attack_uses_each_turns_rules_before_builtin_rules_and_repeats_the_last() {
    let mut scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("q"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "arts", "damage"),
    ];
    let project_strategy = custom_strategy(GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "先打副手红卡".into(),
        slots: vec![
            custom_rule_slot(Some(20), "any", "buster"),
            custom_rule_slot(Some(10), "any", "quick"),
            custom_rule_slot(Some(10), "np", "any"),
        ],
    });
    let second_turn = custom_strategy(GrandCardRuleConfig {
        id: "custom_2".into(),
        name: "先打主手宝具".into(),
        slots: vec![
            custom_rule_slot(Some(10), "np", "any"),
            custom_rule_slot(Some(10), "command", "quick"),
            custom_rule_slot(Some(20), "command", "buster"),
        ],
    });
    scene.turns = vec![
        crate::AdvancedBattleTurn {
            id: "first".into(),
            actions: vec![],
            grand_card_strategy: None,
        },
        crate::AdvancedBattleTurn {
            id: "second".into(),
            actions: vec![],
            grand_card_strategy: Some(second_turn),
        },
    ];
    for (prepared_turn_count, expected) in [
        (0, ["C2", "C0", "NP0"]),
        (1, ["C2", "C0", "NP0"]),
        (2, ["NP0", "C0", "C2"]),
        (3, ["NP0", "C0", "C2"]),
    ] {
        let strategy =
            grand_card_strategy_for_attack(&scene, prepared_turn_count, &project_strategy);
        let picks = choose_advanced_auto_picks(
            &scene,
            &cards,
            &nps,
            &[Some(10), Some(20), Some(30)],
            &[false, false, false],
            &grands,
            strategy,
        );
        assert_eq!(pick_labels(&picks), expected);
    }
}

#[test]
fn custom_grand_rule_matches_duplicate_servant_by_slot_index() {
    let candidates = vec![
        AdvancedPickCandidate {
            command_code_id: None,
            pick: Pick::Np {
                slot: 0,
                point: Point::new(0.0, 0.0),
                from_priority: "test".into(),
            },
            servant_index: Some(0),
            servant_id: Some(10),
            is_support: false,
            color: None,
            original_order: 0,
            is_np: true,
        },
        AdvancedPickCandidate {
            command_code_id: None,
            pick: Pick::Np {
                slot: 1,
                point: Point::new(0.0, 0.0),
                from_priority: "test".into(),
            },
            servant_index: Some(1),
            servant_id: Some(10),
            is_support: true,
            color: None,
            original_order: 1,
            is_np: true,
        },
        AdvancedPickCandidate {
            command_code_id: None,
            pick: Pick::Card {
                code_match: None,
                slot: 0,
                point: Point::new(0.0, 0.0),
                servant_id: Some(30),
                suit: Some("b".into()),
                from_priority: Some("test".into()),
            },
            servant_index: Some(2),
            servant_id: Some(30),
            is_support: false,
            color: Some("b".into()),
            original_order: 10,
            is_np: false,
        },
    ];
    let rule = custom_rule_config_to_rule(&GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "指定支援槽".into(),
        slots: vec![
            custom_rule_slot_at(1, 10, "np", "any"),
            custom_rule_slot(Some(30), "command", "buster"),
            custom_rule_slot_at(0, 10, "np", "any"),
        ],
    })
    .expect("slot-index rule should convert");
    let combo = vec![&candidates[0], &candidates[1], &candidates[2]];
    let matched = match_grand_rule(&combo, &rule, &[])
        .expect("rule should match by slot");
    let labels = pick_labels(
        &matched
            .ordered
            .into_iter()
            .map(|candidate| candidate.pick)
            .collect::<Vec<_>>(),
    );

    assert_eq!(labels, vec!["NP1", "C0", "NP0"]);
}

#[test]
fn grand_role_for_candidate_distinguishes_duplicate_servant_id_by_support() {
    let grands = vec![
        GrandServantRuntimeConfig {
            slot_index: 0,
            servant_id: 10,
            is_support: false,
            np_card: "buster".into(),
            priority: "damage".into(),
            role: "main".into(),
        },
        GrandServantRuntimeConfig {
            slot_index: 1,
            servant_id: 10,
            is_support: true,
            np_card: "arts".into(),
            priority: "damage".into(),
            role: "deputy".into(),
        },
    ];
    let candidate = AdvancedPickCandidate {
        command_code_id: None,
        pick: Pick::Np {
            slot: 1,
            point: Point::new(0.0, 0.0),
            from_priority: "test".into(),
        },
        servant_index: Some(1),
        servant_id: Some(10),
        is_support: true,
        color: None,
        original_order: 1,
        is_np: true,
    };

    assert_eq!(
        grand_role_for_candidate(&candidate, &grands),
        GrandRole::Deputy
    );
}

#[test]
fn grand_role_for_candidate_rejects_unconfigured_support_duplicate() {
    let grands = vec![GrandServantRuntimeConfig {
        slot_index: 0,
        servant_id: 10,
        is_support: false,
        np_card: "buster".into(),
        priority: "damage".into(),
        role: "main".into(),
    }];
    let candidate = AdvancedPickCandidate {
        command_code_id: None,
        pick: Pick::Np {
            slot: 1,
            point: Point::new(0.0, 0.0),
            from_priority: "test".into(),
        },
        servant_index: Some(1),
        servant_id: Some(10),
        is_support: true,
        color: None,
        original_order: 1,
        is_np: true,
    };

    assert_eq!(
        grand_role_for_candidate(&candidate, &grands),
        GrandRole::Other
    );
}

#[test]
fn grand_role_for_candidate_follows_servant_after_order_change() {
    let grands = vec![
        grand_config_at(1, 20, "buster", "damage"),
        grand_config_at(3, 40, "arts", "damage"),
    ];
    // Servant 40 was originally in slot 4, then moved into the old slot 2
    // position. Slot-based matching would incorrectly call it the main.
    let candidate = AdvancedPickCandidate {
        command_code_id: None,
        pick: Pick::Np {
            slot: 1,
            point: Point::new(0.0, 0.0),
            from_priority: "test".into(),
        },
        servant_index: Some(1),
        servant_id: Some(40),
        is_support: false,
        color: None,
        original_order: 1,
        is_np: true,
    };

    assert_eq!(
        grand_role_for_candidate(&candidate, &grands),
        GrandRole::Deputy
    );
}

#[test]
fn grand_config_for_candidate_prefers_identity_after_order_change() {
    let grands = vec![
        grand_config_at(0, 10, "buster", "damage"),
        grand_config_at(3, 40, "arts", "damage"),
    ];

    let config =
        grand_config_for_candidate(Some(0), Some(40), false, &grands).expect("moved deputy config");

    assert_eq!(config.servant_id, 40);
    assert_eq!(grand_np_color(config), Some("a"));
}

#[test]
fn grand_config_for_candidate_does_not_inherit_occupied_original_slot() {
    let grands = vec![grand_config_at(0, 10, "buster", "damage")];

    assert!(grand_config_for_candidate(Some(0), Some(30), false, &grands).is_none());
}

#[test]
fn custom_grand_rule_with_member_metadata_follows_servant_after_order_change() {
    let rule = custom_rule_config_to_rule(&GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "换位后仍选择从者 4 宝具".into(),
        slots: vec![
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: Some("slot-4".into()),
                slot_index: Some(3),
                servant_id: Some(40),
                is_support: false,
                grand_servant: false,
                kind: "np".into(),
                color: "any".into(),
            },
            custom_rule_slot(None, "any", "any"),
            custom_rule_slot(None, "any", "any"),
        ],
    })
    .expect("custom rule should convert");
    let candidate = AdvancedPickCandidate {
        command_code_id: None,
        pick: Pick::Np {
            slot: 1,
            point: Point::new(0.0, 0.0),
            from_priority: "test".into(),
        },
        servant_index: Some(1),
        servant_id: Some(40),
        is_support: false,
        color: None,
        original_order: 1,
        is_np: true,
    };

    assert!(owner_matches(&candidate, rule.slots[0].owner, &[],));
}

#[test]
fn custom_grand_np_rule_selects_all_configured_nps_after_order_change() {
    let strategy = custom_strategy(GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "换位后的三张宝具".into(),
        slots: vec![
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: Some("slot-1".into()),
                slot_index: Some(0),
                servant_id: Some(10),
                is_support: false,
                grand_servant: false,
                kind: "np".into(),
                color: "any".into(),
            },
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: Some("slot-4".into()),
                slot_index: Some(3),
                servant_id: Some(40),
                is_support: false,
                grand_servant: false,
                kind: "np".into(),
                color: "any".into(),
            },
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: Some("slot-3".into()),
                slot_index: Some(2),
                servant_id: Some(30),
                is_support: false,
                grand_servant: false,
                kind: "np".into(),
                color: "any".into(),
            },
        ],
    });
    let picks = choose_advanced_auto_picks(
        &empty_advanced_scene(),
        &[
            command_card(0, Some(10), Some("b"), None),
            command_card(1, Some(40), Some("a"), None),
            command_card(2, Some(30), Some("q"), None),
        ],
        &[np_slot(0, true), np_slot(1, true), np_slot(2, true)],
        &[Some(10), Some(40), Some(30)],
        &[false, false, false],
        &[grand_config(10, "buster", "damage")],
        &strategy,
    );

    assert_eq!(pick_labels(&picks), vec!["NP0", "NP1", "NP2"]);
}

#[test]
fn custom_grand_rule_prioritizes_main_then_deputy_for_grand_slots() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(30), Some("a"), None),
        command_card(1, Some(10), Some("b"), None),
        command_card(2, Some(20), Some("q"), None),
        command_card(3, Some(30), Some("b"), None),
        command_card(4, Some(20), Some("a"), None),
    ];
    let nps = vec![np_slot(0, false), np_slot(1, false), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "arts", "damage"),
    ];
    let strategy = custom_strategy(GrandCardRuleConfig {
        id: "custom_1".into(),
        name: "冠位优先".into(),
        slots: vec![
            custom_grand_rule_slot("any", "any"),
            custom_grand_rule_slot("any", "any"),
            custom_grand_rule_slot("any", "any"),
        ],
    });

    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &strategy,
    );

    assert_eq!(pick_labels(&picks), vec!["C1", "C2", "C4"]);
}

#[test]
fn invalid_custom_grand_rule_falls_back_to_builtin_rules() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("q"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(10, "buster", "damage")];
    let strategy = custom_strategy(GrandCardRuleConfig {
        id: "invalid".into(),
        name: "无效".into(),
        slots: vec![
            custom_rule_slot(Some(20), "invalid", "buster"),
            custom_rule_slot(Some(10), "any", "quick"),
            custom_rule_slot(Some(10), "np", "any"),
        ],
    });

    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &strategy,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "NP0"]);
}

#[test]
fn run_config_round_trips_support_servant_id_and_repeat_flag() {
    let mut payload = minimal_run_config_json();
    payload["supportServantId"] = serde_json::json!(284);
    payload["supportServantVariantKey"] = serde_json::json!("284:2");
    payload["enableExtraClassFilter"] = serde_json::json!(false);
    payload["supportFullListOcrFallback"] = serde_json::json!(true);
    payload["supportNoblePhantasmLevelMin"] = serde_json::json!(2);
    payload["supportStarMapScoreMin"] = serde_json::json!(40);
    payload["supportGrandStarMapScoreMin"] = serde_json::json!(16);
    payload["supportSkillLevelMins"] = serde_json::json!([10, null, 9]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, 6]);
    payload["repeatMission"] = serde_json::json!(true);
    payload["maxMissionRuns"] = serde_json::json!(3);
    payload["apRecoveryItems"] = serde_json::json!(["gold", "bronze"]);
    payload["apRecoveryLimits"] = serde_json::json!({
        "gold": 2,
        "bronze": null
    });
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    assert_eq!(cfg.support_servant_id, Some(284));
    assert_eq!(cfg.support_servant_variant_key.as_deref(), Some("284:2"));
    assert!(!cfg.enable_extra_class_filter);
    assert!(cfg.support_full_list_ocr_fallback);
    assert_eq!(cfg.grand_class, GrandClass::Saber);
    assert_eq!(cfg.support_noble_phantasm_level_min, Some(2));
    assert_eq!(cfg.support_star_map_score_min, Some(40));
    assert_eq!(cfg.support_grand_star_map_score_min, Some(16));
    assert_eq!(cfg.support_skill_level_mins, [Some(10), None, Some(9)]);
    assert_eq!(
        cfg.support_append_skill_level_mins,
        [None, Some(10), None, None, Some(6)]
    );
    assert_eq!(cfg.repeat_mission, true);
    assert_eq!(cfg.max_mission_runs, Some(3));
    assert_eq!(
        cfg.ap_recovery_items,
        vec![ApRecoveryItem::Gold, ApRecoveryItem::Bronze]
    );
    assert_eq!(cfg.ap_recovery_limits.gold, Some(2));
    assert_eq!(cfg.ap_recovery_limits.bronze, None);
}

#[test]
fn run_config_round_trips_grand_class() {
    let mut payload = minimal_run_config_json();
    payload["grandClass"] = serde_json::json!("berserker");

    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(cfg.grand_class, GrandClass::Berserker);
    let serialized = serde_json::to_value(&cfg).unwrap();
    assert_eq!(serialized["grandClass"], serde_json::json!("berserker"));
}

#[test]
fn run_config_round_trips_rider_grand_class() {
    let mut payload = minimal_run_config_json();
    payload["grandClass"] = serde_json::json!("rider");

    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(cfg.grand_class, GrandClass::Rider);
    let serialized = serde_json::to_value(&cfg).unwrap();
    assert_eq!(serialized["grandClass"], serde_json::json!("rider"));
}

#[test]
fn run_config_round_trips_assassin_grand_class() {
    let mut payload = minimal_run_config_json();
    payload["grandClass"] = serde_json::json!("assassin");

    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(cfg.grand_class, GrandClass::Assassin);
    let serialized = serde_json::to_value(&cfg).unwrap();
    assert_eq!(serialized["grandClass"], serde_json::json!("assassin"));
}

#[test]
fn run_config_round_trips_archer_grand_class() {
    let mut payload = minimal_run_config_json();
    payload["grandClass"] = serde_json::json!("archer");

    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(cfg.grand_class, GrandClass::Archer);
    let serialized = serde_json::to_value(&cfg).unwrap();
    assert_eq!(serialized["grandClass"], serde_json::json!("archer"));
}

#[test]
fn run_config_round_trips_lancer_roles() {
    let mut payload = minimal_run_config_json();
    payload["grandClass"] = serde_json::json!("lancer");
    payload["grandServants"] = serde_json::json!([
        { "slotIndex": 0, "lancerRole": "single" },
        { "slotIndex": 1, "lancerRole": "aoe" }
    ]);

    let mut cfg: RunConfig = serde_json::from_value(payload).unwrap();
    assert_eq!(cfg.grand_class, GrandClass::Lancer);
    grand_strategy(cfg.grand_class).normalize_servants(&mut cfg.grand_servants);
    assert_eq!(cfg.grand_servants[0].role.as_deref(), Some("single"));
    assert_eq!(cfg.grand_servants[1].role.as_deref(), Some("aoe"));
    let serialized = serde_json::to_value(&cfg).unwrap();
    assert_eq!(serialized["grandServants"][0]["role"], "single");
    assert_eq!(serialized["grandServants"][1]["role"], "aoe");
    assert!(serialized["grandServants"][0].get("lancerRole").is_none());
}

#[test]
fn support_class_filter_keeps_single_tap_for_jp_extra_and_cn_standard_classes() {
    let jp_extra = support_class_filter_action(Server::Jp, "ruler", true, false).unwrap();
    let jp_draco = support_class_filter_action(Server::Jp, "beast", true, false).unwrap();
    let jp_ereshkigal = support_class_filter_action(Server::Jp, "beasteresh", true, false).unwrap();
    let jp_u_olga_marie =
        support_class_filter_action(Server::Jp, "unbeastolgamarie", true, false).unwrap();
    let cn_standard = support_class_filter_action(Server::Cn, "caster", true, false).unwrap();

    for (action, expected) in [
        (jp_extra, SUPPORT_TAB_EXTRA),
        (jp_draco, SUPPORT_TAB_EXTRA),
        (jp_ereshkigal, SUPPORT_TAB_EXTRA),
        (jp_u_olga_marie, SUPPORT_TAB_EXTRA),
        (cn_standard, SUPPORT_TAB_CASTER),
    ] {
        let SupportClassFilterAction::Tap(point) = action else {
            panic!("expected a single class-tab tap");
        };
        approx(point.x, expected.x);
        approx(point.y, expected.y);
    }
}

#[test]
fn support_class_filter_uses_cn_extra_dialog_slots() {
    let expected = [
        ("shielder", "盾兵", 0.260, 0.427),
        ("ruler", "裁定者", 0.420, 0.427),
        ("avenger", "复仇者", 0.580, 0.427),
        ("mooncancer", "月之癌", 0.740, 0.427),
        ("alterego", "他人格", 0.260, 0.649),
        ("foreigner", "降临者", 0.420, 0.649),
        ("pretender", "身披角色者", 0.580, 0.649),
        ("beasteresh", "兽", 0.740, 0.649),
        ("unbeastolgamarie", "兽", 0.740, 0.649),
    ];

    for (class_name, label, x, y) in expected {
        let action = support_class_filter_action(Server::Cn, class_name, true, false).unwrap();
        let SupportClassFilterAction::CnExtra(extra) = action else {
            panic!("expected CN EXTRA dialog action for {class_name}");
        };
        assert_eq!(extra.label, label);
        approx(extra.point.x, x);
        approx(extra.point.y, y);
    }
}

#[test]
fn support_class_filter_reuses_saved_cn_extra_choice_after_first_configuration() {
    let action = support_class_filter_action(Server::Cn, "foreigner", true, true).unwrap();
    let SupportClassFilterAction::Tap(point) = action else {
        panic!("expected saved CN EXTRA choice to reuse the ordinary tab");
    };
    approx(point.x, SUPPORT_TAB_EXTRA.x);
    approx(point.y, SUPPORT_TAB_EXTRA.y);
}

#[test]
fn support_class_filter_rejects_enemy_only_beast_variants() {
    assert!(support_class_filter_action(Server::Jp, "beastii", true, false).is_none());
    assert!(support_class_filter_action(Server::Cn, "beastii", true, false).is_none());
}

#[test]
fn support_class_filter_uses_plain_extra_tab_when_cn_extra_filter_is_disabled() {
    let action = support_class_filter_action(Server::Cn, "unbeastolgamarie", false, false).unwrap();
    let SupportClassFilterAction::Tap(point) = action else {
        panic!("expected disabled CN EXTRA filtering to use the ordinary tab");
    };
    approx(point.x, SUPPORT_TAB_EXTRA.x);
    approx(point.y, SUPPORT_TAB_EXTRA.y);
}

#[test]
fn cn_extra_filter_uses_retriable_two_second_press_and_waits_for_result_overlay() {
    assert_eq!(SUPPORT_EXTRA_FILTER_LONG_PRESS_MS, 2000);
    assert_eq!(SUPPORT_EXTRA_FILTER_CONFIRM_PRESS_MS, 100);
    assert_eq!(SUPPORT_EXTRA_FILTER_RESULT_SETTLE, Duration::from_secs(2));
    assert!(should_retry_support_extra_filter_dialog(
        SupportExtraFilterDialogWait::TimedOut
    ));
    assert!(!should_retry_support_extra_filter_dialog(
        SupportExtraFilterDialogWait::Matched
    ));
    assert!(!should_retry_support_extra_filter_dialog(
        SupportExtraFilterDialogWait::Aborted
    ));
}

#[test]
fn support_level_meets_treats_none_requirement_as_any() {
    assert!(support_level_meets(None, None));
    assert!(support_level_meets(Some(1), None));
    assert!(!support_level_meets(None, Some(1)));
    assert!(!support_level_meets(Some(4), Some(5)));
    assert!(support_level_meets(Some(5), Some(5)));
    assert!(support_level_meets(Some(10), Some(5)));
}

#[test]
fn support_level_filtering_is_enabled_for_jp_and_cn() {
    assert!(support_level_filtering_enabled(Server::Jp));
    assert!(support_level_filtering_enabled(Server::Cn));
}

#[test]
fn support_servant_level_filter_accepts_levels_at_or_above_the_minimum() {
    let mut payload = minimal_run_config_json();
    payload["supportServantLevelMin"] = serde_json::json!(120);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();

    let mut row = support_row(None, vec![], vec![]);
    row.servant_level = Some(119);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Jp, &cfg, &row, &mut progress,),
        SupportLevelFilter::Fail("从者等级 ≥ 120（实际 119）".into())
    );

    row.servant_level = Some(120);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Cn, &cfg, &row, &mut progress,),
        SupportLevelFilter::Pass
    );

    row.servant_level = None;
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Cn, &cfg, &row, &mut progress,),
        SupportLevelFilter::Fail("从者等级 ≥ 120（实际 -）".into())
    );
}

fn support_row(
    panel: Option<&str>,
    skills: Vec<Option<u32>>,
    append: Vec<Option<u32>>,
) -> SupportRowMatch {
    let region = NormRect {
        x: 0.1,
        y: 0.5,
        w: 0.4,
        h: 0.1,
    };
    SupportRowMatch {
        row_region: region,
        tap: Point::new(0.3, 0.55),
        name_text: "哈贝特洛特".into(),
        name_score: 1.0,
        name_matched_name: None,
        name_region: region,
        np_text: "为你纺织的时光之轮等级5".into(),
        np_score: 1.0,
        np_region: region,
        score_anchor: None,
        score_region: None,
        star_map_score: None,
        grand_star_map_score: None,
        score_text: None,
        score_confidence: None,
        np_matched_name: "为你纺织的时光之轮".into(),
        np_level: Some(5),
        servant_level: None,
        skill_panel: panel.map(str::to_string),
        skill_levels: skills,
        append_skill_levels: append,
        skill_level_diagnostics: Vec::new(),
    }
}

#[test]
fn support_row_tap_point_uses_left_side_of_confirm_button_anchor() {
    let mut row = support_row(None, vec![], vec![]);
    row.tap = Point::new(0.30, 0.55);
    row.score_anchor = Some(NormRect {
        x: 0.85,
        y: 0.86,
        w: 0.08,
        h: 0.06,
    });

    let point = support_row_tap_point(&row);
    assert!((point.x - 0.82).abs() < 1e-9);
    assert!((point.y - 0.89).abs() < 1e-9);
}

#[test]
fn support_row_tap_point_falls_back_to_ocr_row_tap() {
    let mut row = support_row(None, vec![], vec![]);
    row.tap = Point::new(0.30, 0.55);

    let point = support_row_tap_point(&row);
    assert!((point.x - 0.30).abs() < 1e-9);
    assert!((point.y - 0.55).abs() < 1e-9);
}

#[test]
fn support_found_logs_use_readable_summary_and_keep_recognition_details_for_debug() {
    let mut row = support_row(Some("owned"), vec![Some(10), Some(10), Some(10)], vec![]);
    row.name_score = 0.89;
    row.np_score = 1.0;
    row.star_map_score = Some(62);
    row.grand_star_map_score = Some(16);
    row.skill_level_diagnostics = vec![
        serde_json::json!({"level": 10, "score": 0.84, "source": "support_template10"}),
        serde_json::json!({"level": 10, "score": 0.88, "source": "support_template10"}),
        serde_json::json!({"level": 10, "score": 0.84, "source": "support_template10"}),
    ];

    assert_eq!(
        support_found_summary("教えて！シエル先生", &row),
        "找到助战 [教えて！シエル先生] 宝具等级 [5] 技能 [10,10,10] 星图分值 [+62/+16]"
    );
    assert_eq!(
        support_found_debug_detail("教えて！シエル先生", &row),
        "找到助战 教えて！シエル先生 (name 0.89, np 1.00) skill [1:10@0.84/support_template10 2:10@0.88/support_template10 3:10@0.84/support_template10]"
    );
}

#[test]
fn support_found_summary_marks_unread_details_with_dashes() {
    let mut row = support_row(None, vec![], vec![]);
    row.np_level = None;

    assert_eq!(
        support_found_summary("哈贝特洛特", &row),
        "找到助战 [哈贝特洛特] 宝具等级 [-] 技能 [-] 星图分值 [-/-]"
    );
}

#[test]
fn support_score_filter_handles_ordinary_and_grand_thresholds() {
    let mut payload = minimal_run_config_json();
    payload["supportStarMapScoreMin"] = serde_json::json!(40);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();
    let mut row = support_row(None, vec![], vec![]);
    row.star_map_score = Some(40);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Cn, &cfg, &row, &mut progress,),
        SupportLevelFilter::Pass
    );
    row.star_map_score = Some(39);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Jp, &cfg, &row, &mut progress,),
        SupportLevelFilter::Fail("星图分值 ≥ 40（实际 39）".into())
    );

    let mut payload = minimal_run_config_json();
    payload["supportGrandMode"] = serde_json::json!(true);
    payload["supportStarMapScoreMin"] = serde_json::json!(62);
    payload["supportGrandStarMapScoreMin"] = serde_json::json!(16);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    row.star_map_score = Some(62);
    row.grand_star_map_score = Some(15);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Jp, &cfg, &row, &mut progress,),
        SupportLevelFilter::Fail("冠位星图分值 ≥ 16（实际 15）".into())
    );
    row.grand_star_map_score = Some(16);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Jp, &cfg, &row, &mut progress,),
        SupportLevelFilter::Pass
    );
}

#[test]
fn support_level_progress_resets_panel_toggle_taps_on_new_candidate() {
    // The runner increments `panel_toggle_taps` outside the matcher,
    // but the matcher owns the lifecycle: whenever it sees a new
    // `candidate_key` it must also reset the tap counter so the
    // budget only applies to the current row. Across calls that
    // keep the same key the counter must be left untouched.
    let mut payload = minimal_run_config_json();
    payload["supportSkillLevelMins"] = serde_json::json!([10, null, null]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, null]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();

    // First call: row A on the owned panel — owned passes, still
    // need append → WaitingForPanel; tap counter untouched.
    support_row_matches_level_requirements_with_progress(
        Server::Cn,
        &cfg,
        &support_row(Some("owned"), vec![Some(10), None, None], vec![]),
        &mut progress,
    );
    assert!(progress.owned_met);
    progress.panel_toggle_taps = 2;

    // Second call: row A again, same panel — matcher must not
    // clobber the counter the runner just incremented.
    support_row_matches_level_requirements_with_progress(
        Server::Cn,
        &cfg,
        &support_row(Some("owned"), vec![Some(10), None, None], vec![]),
        &mut progress,
    );
    assert_eq!(progress.panel_toggle_taps, 2);

    // Third call: row B (different y → different candidate_key) —
    // matcher resets the whole accumulator, including tap counter.
    let mut row_b = support_row(Some("owned"), vec![Some(10), None, None], vec![]);
    row_b.row_region.y = 0.62;
    support_row_matches_level_requirements_with_progress(Server::Cn, &cfg, &row_b, &mut progress);
    assert_eq!(progress.panel_toggle_taps, 0);
}

#[test]
fn support_level_filter_accumulates_owned_and_append_panels() {
    let mut payload = minimal_run_config_json();
    payload["supportSkillLevelMins"] = serde_json::json!([10, null, 9]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, null]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();

    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &support_row(Some("owned"), vec![Some(10), Some(1), Some(9)], vec![]),
            &mut progress,
        ),
        SupportLevelFilter::WaitingForPanel
    );
    assert!(progress.owned_met);
    assert!(!progress.append_met);

    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &support_row(
                Some("append"),
                vec![],
                vec![None, Some(10), None, None, None],
            ),
            &mut progress,
        ),
        SupportLevelFilter::Pass
    );
}

#[test]
fn support_level_filter_fails_visible_panel_before_waiting_for_other_panel() {
    let mut payload = minimal_run_config_json();
    payload["supportSkillLevelMins"] = serde_json::json!([10, null, null]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, null]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();

    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &support_row(Some("owned"), vec![Some(9), Some(10), Some(10)], vec![]),
            &mut progress,
        ),
        SupportLevelFilter::Fail("持有技能 1 ≥ 10（实际 9）".into())
    );
    assert!(!progress.owned_met);
}

#[test]
fn support_level_filter_reports_first_mismatch_per_panel() {
    // The Fail payload is what the runner surfaces in the UI log,
    // so pin the format down: NP / 持有 / 追加 each get their own
    // labelled reason, with the offending slot index (1-based)
    // and the OCR'd actual value (or `-` when not detected).
    let mut payload = minimal_run_config_json();
    payload["supportNoblePhantasmLevelMin"] = serde_json::json!(5);
    payload["supportSkillLevelMins"] = serde_json::json!([10, 10, 10]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, null]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    // NP miss is checked before the panel branch is even consulted,
    // so a row whose owned panel would otherwise pass still fails
    // early with an NP reason.
    let mut progress = SupportLevelPanelProgress::default();
    let mut np_low = support_row(Some("owned"), vec![Some(10), Some(10), Some(10)], vec![]);
    np_low.np_level = Some(3);
    for server in [Server::Jp, Server::Cn] {
        assert_eq!(
            support_row_matches_level_requirements_with_progress(
                server,
                &cfg,
                &np_low,
                &mut progress,
            ),
            SupportLevelFilter::Fail("宝具 ≥ 5（实际 3）".into())
        );
    }

    // Owned miss reports the first failing slot — slot 2 here —
    // even though slot 3 also fails downstream.
    let mut progress = SupportLevelPanelProgress::default();
    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &support_row(Some("owned"), vec![Some(10), Some(8), Some(7)], vec![]),
            &mut progress,
        ),
        SupportLevelFilter::Fail("持有技能 2 ≥ 10（实际 8）".into())
    );

    // Append miss with `None` value ⇒ formatted as `-` so
    // "skill icon never OCR'd" reads distinctly from "level 0".
    let mut progress = SupportLevelPanelProgress::default();
    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &support_row(Some("append"), vec![], vec![None, None, None, None, None],),
            &mut progress,
        ),
        SupportLevelFilter::Fail("追加技能 2 ≥ 10（实际 -）".into())
    );
}

#[derive(Debug, PartialEq, Eq)]
enum ApRecoverySearchStep {
    Scan(ApRecoveryItem),
    TapScrollbar(u32, u32),
}

fn trace_ap_recovery_search(
    available: &[ApRecoveryItem],
    matching_item: Option<ApRecoveryItem>,
    screen_size: (u32, u32),
) -> (ApRecoverySearchOutcome, Vec<ApRecoverySearchStep>) {
    let mut steps = Vec::new();
    let outcome = search_ap_recovery_pages(
        &mut steps,
        available,
        |steps, items| {
            Ok(items.into_iter().any(|item| {
                steps.push(ApRecoverySearchStep::Scan(item.item));
                Some(item.item) == matching_item
            }))
        },
        |steps, point| {
            let (x, y) = point.to_physical(screen_size.0, screen_size.1);
            steps.push(ApRecoverySearchStep::TapScrollbar(x, y));
            true
        },
    )
    .unwrap();
    (outcome, steps)
}

#[test]
fn ap_recovery_taps_the_scaled_scrollbar_once_before_checking_the_bottom() {
    use ApRecoveryItem::{Bronze, Gold};
    use ApRecoverySearchStep::{Scan, TapScrollbar};

    for (screen_size, (x, y)) in [
        ((1920, 1080), (1520, 820)),
        ((2560, 1440), (2026, 1093)),
        ((1280, 720), (1013, 546)),
    ] {
        let (outcome, steps) = trace_ap_recovery_search(&[Gold, Bronze], Some(Bronze), screen_size);
        assert_eq!(outcome, ApRecoverySearchOutcome::Handled);
        assert_eq!(steps, [Scan(Gold), TapScrollbar(x, y), Scan(Bronze)]);
    }
}

#[test]
fn ap_recovery_skips_the_scrollbar_if_the_top_matches_or_the_bottom_has_no_candidates() {
    use ApRecoveryItem::{Bronze, Gold};
    use ApRecoverySearchStep::Scan;

    let (outcome, steps) = trace_ap_recovery_search(&[Gold, Bronze], Some(Gold), (1920, 1080));
    assert_eq!(outcome, ApRecoverySearchOutcome::Handled);
    assert_eq!(steps, [Scan(Gold)]);

    let (outcome, steps) = trace_ap_recovery_search(&[Gold], None, (1920, 1080));
    assert_eq!(outcome, ApRecoverySearchOutcome::NoBottomCandidates);
    assert_eq!(steps, [Scan(Gold)]);
}

#[test]
fn ap_recovery_template_maps_frontend_items_to_template_keys() {
    assert_eq!(
        ap_recovery_template(ApRecoveryItem::Rainbow),
        ApRecoveryTemplate {
            item: ApRecoveryItem::Rainbow,
            page: ApRecoveryPage::Top,
            label: "圣晶石",
            template_key: "items/item_saint_quartz",
        }
    );
    assert_eq!(
        ap_recovery_template(ApRecoveryItem::Bronze),
        ApRecoveryTemplate {
            item: ApRecoveryItem::Bronze,
            page: ApRecoveryPage::Bottom,
            label: "青铜苹果",
            template_key: "items/item_apple_bronzed_cobalt",
        }
    );
    assert_eq!(
        ap_recovery_template(ApRecoveryItem::Copper),
        ApRecoveryTemplate {
            item: ApRecoveryItem::Copper,
            page: ApRecoveryPage::Bottom,
            label: "赤铜苹果",
            template_key: "items/item_apple_bronze",
        }
    );
}

#[test]
fn ap_recovery_list_label_probes_keep_old_cn_template_and_add_new_one() {
    assert_eq!(
        ap_recovery_list_label_probes(Server::Cn),
        &[
            (AP_RECOVERY_LIST_LABEL_TEMPLATE, None),
            (
                AP_RECOVERY_LIST_LABEL_NEW_TEMPLATE,
                Some(AP_RECOVERY_LIST_LABEL_NEW_REFERENCE_WIDTH),
            ),
        ]
    );
    assert_eq!(
        ap_recovery_list_label_probes(Server::Jp),
        &[(AP_RECOVERY_LIST_LABEL_TEMPLATE, None)]
    );
}

#[test]
fn ap_recovery_candidates_for_page_preserves_priority_within_page() {
    let top = ap_recovery_candidates_for_page(
        &[
            ApRecoveryItem::Silver,
            ApRecoveryItem::Copper,
            ApRecoveryItem::Gold,
            ApRecoveryItem::Rainbow,
        ],
        ApRecoveryPage::Top,
    );
    assert_eq!(
        top.iter().map(|item| item.item).collect::<Vec<_>>(),
        vec![
            ApRecoveryItem::Gold,
            ApRecoveryItem::Silver,
            ApRecoveryItem::Rainbow,
        ]
    );

    let bottom = ap_recovery_candidates_for_page(
        &[
            ApRecoveryItem::Silver,
            ApRecoveryItem::Copper,
            ApRecoveryItem::Gold,
            ApRecoveryItem::Bronze,
        ],
        ApRecoveryPage::Bottom,
    );
    assert_eq!(
        bottom.iter().map(|item| item.item).collect::<Vec<_>>(),
        vec![ApRecoveryItem::Bronze, ApRecoveryItem::Copper]
    );
}

#[test]
fn ap_recovery_limits_skip_exhausted_items_and_keep_unlimited_items() {
    let configured = [
        ApRecoveryItem::Gold,
        ApRecoveryItem::Silver,
        ApRecoveryItem::Bronze,
    ];
    let limits = ApRecoveryLimits {
        gold: Some(2),
        silver: Some(1),
        bronze: None,
        ..Default::default()
    };
    let usage = BattleRunApRecoveryUsage {
        gold: 2,
        silver: 0,
        bronze: 20,
        ..Default::default()
    };

    assert_eq!(
        available_ap_recovery_items(&configured, limits, &usage),
        vec![ApRecoveryItem::Silver, ApRecoveryItem::Bronze]
    );
}

#[test]
fn ap_recovery_limits_report_no_candidate_after_every_cap_is_reached() {
    let configured = [ApRecoveryItem::Gold, ApRecoveryItem::Silver];
    let limits = ApRecoveryLimits {
        gold: Some(1),
        silver: Some(3),
        ..Default::default()
    };
    let usage = BattleRunApRecoveryUsage {
        gold: 1,
        silver: 3,
        ..Default::default()
    };

    assert!(available_ap_recovery_items(&configured, limits, &usage).is_empty());
}

#[test]
fn ap_recovery_defaults_to_one_second_before_confirmation() {
    let cfg: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    assert_eq!(cfg.ap_recovery_confirm_wait_ms, 1_000);
    let mut json = minimal_run_config_json();
    json["apRecoveryConfirmWaitMs"] = serde_json::json!(2_500);
    let cfg: RunConfig = serde_json::from_value(json).unwrap();
    assert_eq!(cfg.ap_recovery_confirm_wait_ms, 2_500);
    assert_eq!(AP_RECOVERY_TAP_SETTLE, Duration::from_millis(500));
}

#[test]
fn ap_recovery_confirmation_always_waits_at_least_500_ms() {
    for wait_ms in [0, 1, 499, 500] {
        assert_eq!(
            ap_recovery_confirm_wait_duration(wait_ms),
            Duration::from_millis(500)
        );
    }
    assert_eq!(
        ap_recovery_confirm_wait_duration(1_750),
        Duration::from_millis(1_750)
    );
}

#[test]
fn ap_recovery_confirm_point_uses_dialog_layout_for_each_item_group() {
    for item in [ApRecoveryItem::Rainbow, ApRecoveryItem::Gold] {
        let point = ap_recovery_confirm_point(item);
        approx(point.x, 0.66);
        approx(point.y, 0.78);
    }
    for item in [
        ApRecoveryItem::Silver,
        ApRecoveryItem::Bronze,
        ApRecoveryItem::Copper,
    ] {
        let point = ap_recovery_confirm_point(item);
        approx(point.x, 0.66);
        approx(point.y, 0.81);
    }
}

#[test]
fn ap_recovery_close_observation_yields_unknown_to_the_main_loop() {
    assert_eq!(
        classify_ap_recovery_close_observation(Screen::APRecovery),
        ApRecoveryCloseObservation::StillOpen
    );
    assert_eq!(
        classify_ap_recovery_close_observation(Screen::Unknown),
        ApRecoveryCloseObservation::Obscured
    );
    assert_eq!(
        classify_ap_recovery_close_observation(Screen::Battle),
        ApRecoveryCloseObservation::Closed
    );
}

#[test]
fn unknown_element_error_helper_matches_exact_lookup() {
    assert!(is_unknown_element_error(
        "unknown element: SupportSelect.dialog_refresh_support",
        "SupportSelect",
        "dialog_refresh_support",
    ));
    assert!(!is_unknown_element_error(
        "unknown element: SupportSelect.support_scroll_end",
        "SupportSelect",
        "dialog_refresh_support",
    ));
}

// --- tick_scene_state -----------------------------------------------
//
// These cover the full state-transition matrix for the BATTLE m/n
// reading. The previous implementation reset `skills_executed` (and
// therefore re-fired skills) on every iteration where the CV read
// returned `None`, which double-fired skills any time the NP overlay
// covered the strip. The helper now treats failed reads as "stay
// put" so the bug can't come back without breaking these tests.

#[test]
fn tick_scene_state_first_successful_read_snaps_index_to_screen_scene() {
    // First successful read of scene 1 from a fresh runner. The
    // snap takes m=1 → index 0, which matches the runner's default
    // starting index, so behaviour is identical to the legacy
    // "lock in but don't advance" semantics for the m=1 case.
    let tick = tick_scene_state(None, 0, None, Some(1));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(1),
            current_scene_index: 0,
            needs_exec: true,
        }
    );
}

#[test]
fn tick_scene_state_first_successful_read_at_scene_two_snaps_to_index_one() {
    // Mid-quest start: the runner is launched while the screen is
    // already on scene 2/3. The first successful read must snap
    // current_scene_index to 1 so the user's second configured
    // command block runs — without the snap we would execute
    // block 0 for the actual scene 2 and only advance after the
    // *next* on-screen transition (i.e. when the screen moves to
    // 3/3), wasting block 1 entirely.
    let tick = tick_scene_state(None, 0, None, Some(2));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(2),
            current_scene_index: 1,
            needs_exec: true,
        }
    );
}

#[test]
fn tick_scene_state_delayed_first_read_at_scene_two_replaces_default_exec() {
    // First poll's CV read failed (e.g. NP overlay covered the
    // strip), so the runner emitted the default block 0. The next
    // poll succeeds with m=2: we must snap the index to 1 and
    // re-execute, otherwise the user's scene-2 block never fires
    // for the entire scene.
    let tick = tick_scene_state(None, 0, Some(0), Some(2));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(2),
            current_scene_index: 1,
            needs_exec: true,
        }
    );
}

#[test]
fn tick_scene_state_first_successful_read_at_scene_three_snaps_to_index_two() {
    // Same as the scene-2 case but proves the snap is general,
    // not a special-case of m=2.
    let tick = tick_scene_state(None, 0, None, Some(3));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(3),
            current_scene_index: 2,
            needs_exec: true,
        }
    );
}

#[test]
fn tick_scene_state_failed_read_after_lockin_holds_state_and_skips_exec() {
    // We executed scene 0 last iteration; the CV now fails (NP
    // overlay). Index must not advance, last_screen_scene must
    // stay at the previously locked value, and needs_exec must be
    // false so we don't double-fire skills.
    let tick = tick_scene_state(Some(1), 0, Some(0), None);
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(1),
            current_scene_index: 0,
            needs_exec: false,
        }
    );
}

#[test]
fn tick_scene_state_same_scene_read_skips_exec() {
    let tick = tick_scene_state(Some(1), 0, Some(0), Some(1));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(1),
            current_scene_index: 0,
            needs_exec: false,
        }
    );
}

#[test]
fn tick_scene_state_real_transition_advances_and_triggers_exec() {
    let tick = tick_scene_state(Some(1), 0, Some(0), Some(2));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(2),
            current_scene_index: 1,
            needs_exec: true,
        }
    );
}

// --- command_spell_index -------------------------------------------

#[test]
fn command_spell_index_maps_known_names_to_dialog_rows() {
    // Dialog row order is documented next to `COMMAND_SPELL_OPTIONS`:
    // 0 = 宝具解放 (np_release), 1 = 灵基修复 (restore). If anyone
    // swaps the array entries without updating the helper the runner
    // would tap the wrong spell; this test pins the mapping.
    assert_eq!(command_spell_index(Some("np_release")), Some(0));
    assert_eq!(command_spell_index(Some("restore")), Some(1));
}

#[test]
fn battle_close_button_element_names_are_stable() {
    assert_eq!(
        SKILL_TARGET_CLOSE_BUTTON_ELEMENT,
        "skill_target_close_button"
    );
    assert_eq!(
        COMMAND_SPELL_CLOSE_BUTTON_ELEMENT,
        "command_spell_close_button"
    );
    assert_eq!(
        ORDER_CHANGE_CLOSE_BUTTON_ELEMENT,
        "order_change_close_button"
    );
    assert_eq!(ATTACK_BUTTON_ELEMENT, "attack_button");
    assert_eq!(BATTLE_ACTION_MENU_ELEMENT, "battle_action_menu");
    assert_eq!(
        CANNOT_USE_NP_CLOSE_BUTTON_ELEMENT,
        "cannot_use_np_close_button"
    );
    approx(CANNOT_USE_NP_CLOSE_POINT.x, 0.7765);
    approx(CANNOT_USE_NP_CLOSE_POINT.y, 0.356);
}

#[test]
fn attack_speed_element_names_are_stable() {
    assert_eq!(ATTACK_SCREEN, "Attack");
    assert_eq!(ATTACK_SCREEN_SPEED_2_ELEMENT, "battle_speed_2");
    assert_eq!(ATTACK_SCREEN_SPEED_1_ELEMENT, "battle_speed_1");
}

#[test]
fn attack_recovery_uses_the_bottom_right_return_button() {
    approx(ATTACK_SCREEN_RETURN.x, 0.938);
    approx(ATTACK_SCREEN_RETURN.y, 0.947);
}

#[test]
fn order_change_extra_settle_matches_expected_delay() {
    assert_eq!(ORDER_CHANGE_EXTRA_SETTLE, Duration::from_secs(1));
}

#[test]
fn order_change_selection_confirmation_is_bounded() {
    assert_eq!(
        ORDER_CHANGE_SELECTION_CONFIRM_DELAY,
        Duration::from_millis(500)
    );
    assert_eq!(ORDER_CHANGE_SELECTION_TIMEOUT, Duration::from_secs(3));
}

#[test]
fn command_spell_index_returns_none_for_unknown_or_missing() {
    // Unknown / missing spell names cause the runner's loop to
    // `continue` instead of tapping a phantom row; mirrors how
    // `skill_position` handles malformed inputs.
    assert_eq!(command_spell_index(None), None);
    assert_eq!(command_spell_index(Some("")), None);
    assert_eq!(command_spell_index(Some("self_destruct")), None);
}

#[test]
fn skill_selection_option_position_maps_supported_dialogs() {
    let selection = |selection_type: &str, index: u32, option_count: u32| crate::SkillSelection {
        selection_type: selection_type.into(),
        index,
        option_count: Some(option_count),
        label: None,
    };
    let point = |selection_type: &str, index: u32, option_count: u32| {
        skill_selection_option_position(&selection(selection_type, index, option_count))
            .map(|point| (point.x, point.y))
    };

    assert_eq!(
        point("SelectAddInfo", 0, 2),
        Some((
            SELECT_ADD_INFO_OPTIONS_2[0].x,
            SELECT_ADD_INFO_OPTIONS_2[0].y
        ))
    );
    assert_eq!(
        point("SelectAddInfo", 2, 3),
        Some((
            SELECT_ADD_INFO_OPTIONS_3[2].x,
            SELECT_ADD_INFO_OPTIONS_3[2].y
        ))
    );
    assert_eq!(
        point("selectTreasureDeviceInfo", 1, 2),
        Some((NP_SELECTION_OPTIONS_2[1].x, NP_SELECTION_OPTIONS_2[1].y))
    );
    assert_eq!(
        point("commandTypeSelfTreasureDevice", 2, 3),
        Some((NP_SELECTION_OPTIONS_3[2].x, NP_SELECTION_OPTIONS_3[2].y))
    );
    assert_eq!(point("SelectAddInfo", 2, 2), None);
    assert_eq!(point("SelectAddInfo", 0, 4), None);
    assert_eq!(point("unknown", 0, 2), None);
}

#[test]
fn classify_skill_use_dialog_luma_separates_confirm_and_already_used() {
    assert_eq!(
        classify_skill_use_dialog_luma(236.0, 210.0),
        SkillUseDialogState::Confirm
    );
    assert_eq!(
        classify_skill_use_dialog_luma(182.0, 210.0),
        SkillUseDialogState::AlreadyUsed
    );
}

#[test]
fn skill_selection_close_region_maps_supported_dialogs() {
    assert_eq!(
        skill_selection_close_region(SelectionDialogKind::AddInfo).x,
        SELECT_ADD_INFO_CLOSE.x
    );
    assert_eq!(
        skill_selection_close_region(SelectionDialogKind::TreasureDevice).y,
        SELECT_TREASURE_DEVICE_CLOSE.y
    );
    assert_eq!(
        skill_selection_close_region(SelectionDialogKind::SelfTreasureDevice).w,
        COMMAND_TYPE_SELF_TREASURE_DEVICE_CLOSE.w
    );
    assert_eq!(
        selection_dialog_kind("SelectAddInfo"),
        Some(SelectionDialogKind::AddInfo)
    );
    assert!(selection_dialog_kind("unknown").is_none());
}

#[test]
fn skill_post_tap_expectation_prefers_selection_before_target_or_activation() {
    let selection = crate::SkillSelection {
        selection_type: "SelectAddInfo".into(),
        index: 0,
        option_count: Some(2),
        label: None,
    };
    assert!(matches!(
        skill_post_tap_expectation(Some(&selection), Some(SKILL_TARGETS[0]), false),
        SkillPostTapExpectation::SelectionDialog(SelectionDialogKind::AddInfo)
    ));
    assert!(matches!(
        skill_post_tap_expectation(None, Some(SKILL_TARGETS[0]), false),
        SkillPostTapExpectation::TargetPicker
    ));
    assert!(matches!(
        skill_post_tap_expectation(None, None, true),
        SkillPostTapExpectation::OrderChange
    ));
    assert!(matches!(
        skill_post_tap_expectation(None, None, false),
        SkillPostTapExpectation::ActivationStart
    ));
}

#[test]
fn order_change_slot_position_requires_one_front_and_one_back_range() {
    let front = order_change_slot_position(Some("servant_1"), 0..3).unwrap();
    assert_eq!(
        (front.x, front.y),
        (ORDER_CHANGE_SLOTS[0].x, ORDER_CHANGE_SLOTS[0].y)
    );
    let front_probe = order_change_selection_position(Some("servant_1"), 0..3).unwrap();
    approx(front_probe.x, 274.0 / 2560.0);
    approx(front_probe.y, 368.0 / 1440.0);

    let back = order_change_slot_position(Some("servant_4"), 3..6).unwrap();
    assert_eq!(
        (back.x, back.y),
        (ORDER_CHANGE_SLOTS[3].x, ORDER_CHANGE_SLOTS[3].y)
    );
    let back_probe = order_change_selection_position(Some("servant_4"), 3..6).unwrap();
    approx(back_probe.x, 1474.0 / 2560.0);
    approx(back_probe.y, 368.0 / 1440.0);

    assert!(order_change_slot_position(Some("servant_4"), 0..3).is_none());
    assert!(order_change_slot_position(Some("servant_2"), 3..6).is_none());
}

#[test]
fn enemy_target_position_maps_six_2k_reference_points() {
    let expected = [
        (282.0 / 2560.0, 66.0 / 1440.0),
        (682.0 / 2560.0, 66.0 / 1440.0),
        (1082.0 / 2560.0, 66.0 / 1440.0),
        (85.0 / 2560.0, 263.0 / 1440.0),
        (485.0 / 2560.0, 263.0 / 1440.0),
        (885.0 / 2560.0, 263.0 / 1440.0),
    ];

    for (index, (x, y)) in expected.into_iter().enumerate() {
        let point = enemy_target_position(Some(&format!("enemy_{}", index + 1))).unwrap();
        assert!((point.x - x).abs() < f64::EPSILON);
        assert!((point.y - y).abs() < f64::EPSILON);
    }

    assert!(enemy_target_position(None).is_none());
    assert!(enemy_target_position(Some("enemy_7")).is_none());
    assert!(enemy_target_position(Some("servant_1")).is_none());
}

#[test]
fn format_skill_tap_debug_includes_normalized_and_physical_position() {
    assert_eq!(
        format_skill_tap_debug("点击从者技能", Point::new(0.25, 0.5), 2560, 1440),
        "点击从者技能: x=0.250, y=0.500 (640, 720)"
    );
}

#[test]
fn debug_coordinates_include_all_enemy_targets() {
    let coords = debug_coordinates();
    let group = coords
        .groups
        .iter()
        .find(|group| group.id == "enemyTargets")
        .expect("enemy target coordinate group");

    let labels: Vec<&str> = group
        .points
        .iter()
        .map(|point| point.label.as_str())
        .collect();
    assert_eq!(
        labels,
        vec!["Enemy1", "Enemy2", "Enemy3", "Enemy4", "Enemy5", "Enemy6"]
    );
}

#[test]
fn turn_preparation_actions_preserves_configured_row_order() {
    let turn = BattleTurn {
        id: "turn_1".into(),
        preparation_actions: vec![
            Action::Equipment {
                id: "eq_1".into(),
                skill: Some("skill_2".into()),
                target: None,
                target_member_id: None,
                target_servant_id: None,
                target_is_support: false,
                order_change: None,
            },
            Action::Servant {
                id: "sa_1".into(),
                servant: Some("servant_1".into()),
                servant_member_id: None,
                servant_id: None,
                servant_is_support: false,
                skill: Some("skill_3".into()),
                skill_form_id: None,
                skill_selection: None,
                target: Some("servant_2".into()),
                target_member_id: None,
                target_servant_id: None,
                target_is_support: false,
            },
            Action::CommandSpell {
                id: "cs_1".into(),
                spell: Some("restore".into()),
                target: Some("servant_1".into()),
                target_member_id: None,
                target_servant_id: None,
                target_is_support: false,
            },
        ],
        servant_actions: vec![],
        equipment_actions: vec![],
        command_spell_actions: vec![],
        enemy_target: None,
        attack_priority: vec![],
        attack_mode: AttackMode::Normal,
        critical_strategy: CriticalAttackStrategy::default(),
        advanced_card_strategy: AdvancedCardStrategy::default(),
    };

    let kinds: Vec<&str> = turn_preparation_actions(&turn)
        .map(|action| match action {
            Action::Servant { .. } => "servant",
            Action::Equipment { .. } => "equipment",
            Action::CommandSpell { .. } => "commandSpell",
            Action::EnemyTarget { .. } => "enemyTarget",
        })
        .collect();

    assert_eq!(kinds, vec!["equipment", "servant", "commandSpell"]);
}

#[test]
fn tick_scene_state_failed_first_read_executes_default_index_zero() {
    // CV fails before we ever locked in a scene → we still want to
    // execute the configured first block so the runner doesn't
    // stall on a missing read. Subsequent successful reads must
    // not re-trigger execution for the same index.
    let first = tick_scene_state(None, 0, None, None);
    assert_eq!(
        first,
        SceneTick {
            last_screen_scene: None,
            current_scene_index: 0,
            needs_exec: true,
        }
    );
    // Caller would then mark executed_scene_index = Some(0). Next
    // iteration: still no successful read.
    let second = tick_scene_state(None, 0, Some(0), None);
    assert_eq!(second.needs_exec, false);
    // First successful read of scene 1: locks in but does NOT
    // advance the index (we never observed a transition), and
    // does NOT re-execute (executed already at index 0).
    let third = tick_scene_state(None, 0, Some(0), Some(1));
    assert_eq!(
        third,
        SceneTick {
            last_screen_scene: Some(1),
            current_scene_index: 0,
            needs_exec: false,
        }
    );
}

#[test]
fn initial_hud_read_waits_and_uses_the_second_wave_once_confirmed() {
    let mut battle = BattleState::new();
    let started_at = Instant::now();
    assert_eq!(
        battle.initial_hud_read_gate(true, None, started_at),
        HudReadGate::Waiting { started_at }
    );

    let scene = Some((2, 2));
    let next_poll = started_at + Duration::from_millis(300);
    assert_eq!(
        battle.initial_hud_read_gate(true, scene, next_poll),
        HudReadGate::Ready
    );
    let tick = tick_scene_state(
        battle.last_screen_scene,
        battle.current_scene_index,
        battle.executed_scene_index,
        scene.map(|(current, _)| current),
    );
    assert_eq!(tick.current_scene_index, 1);
    assert!(tick.needs_exec);

    battle.last_screen_scene = tick.last_screen_scene;
    assert_eq!(
        battle.initial_hud_read_gate(true, None, next_poll),
        HudReadGate::Ready
    );
}

#[test]
fn initial_hud_read_with_config_times_out_if_the_wave_is_still_unknown() {
    let mut battle = BattleState::new();
    let started_at = Instant::now();
    battle.initial_hud_read_gate(true, None, started_at);

    assert_eq!(
        battle.initial_hud_read_gate(true, None, started_at + BATTLE_HUD_READ_TIMEOUT),
        HudReadGate::TimedOut
    );
}

#[test]
fn initial_hud_read_does_not_wait_when_scene_is_not_required() {
    let mut battle = BattleState::new();
    assert_eq!(
        battle.initial_hud_read_gate(false, None, Instant::now()),
        HudReadGate::Ready
    );
}

#[test]
fn post_attack_hud_read_gate_continues_when_hud_read_succeeds() {
    let now = Instant::now();
    let gate = post_attack_hud_read_gate(
        false,
        true,
        Some((2, 3)),
        None,
        now,
        BATTLE_HUD_READ_TIMEOUT,
    );

    assert_eq!(gate, HudReadGate::Ready);
}

#[test]
fn post_attack_hud_read_gate_waits_before_timeout() {
    let now = Instant::now();
    let gate = post_attack_hud_read_gate(false, true, None, None, now, BATTLE_HUD_READ_TIMEOUT);

    assert_eq!(gate, HudReadGate::Waiting { started_at: now });
}

#[test]
fn post_attack_hud_read_gate_times_out_to_legacy_progression() {
    let started_at = Instant::now();
    let now = started_at + BATTLE_HUD_READ_TIMEOUT + Duration::from_millis(1);
    let gate = post_attack_hud_read_gate(
        false,
        true,
        None,
        Some(started_at),
        now,
        BATTLE_HUD_READ_TIMEOUT,
    );

    assert_eq!(gate, HudReadGate::TimedOut);
}

#[test]
fn post_attack_hud_read_gate_does_not_delay_advanced_mode() {
    let now = Instant::now();
    let gate = post_attack_hud_read_gate(true, true, None, None, now, BATTLE_HUD_READ_TIMEOUT);

    assert_eq!(gate, HudReadGate::Ready);
}

#[test]
fn attack_screen_wait_gate_allows_normal_battle_when_not_waiting() {
    let now = Instant::now();
    let gate = attack_screen_wait_gate(None, now, ATTACK_SCREEN_WAIT_TIMEOUT);

    assert_eq!(gate, AttackScreenWaitGate::NotWaiting);
}

#[test]
fn attack_screen_wait_gate_suppresses_duplicate_attack_tap_before_timeout() {
    let started_at = Instant::now();
    let now = started_at + ATTACK_SCREEN_WAIT_TIMEOUT - Duration::from_millis(1);
    let gate = attack_screen_wait_gate(Some(started_at), now, ATTACK_SCREEN_WAIT_TIMEOUT);

    assert_eq!(gate, AttackScreenWaitGate::Waiting);
}

#[test]
fn attack_screen_wait_gate_recovers_after_timeout() {
    let started_at = Instant::now();
    let now = started_at + ATTACK_SCREEN_WAIT_TIMEOUT;
    let gate = attack_screen_wait_gate(Some(started_at), now, ATTACK_SCREEN_WAIT_TIMEOUT);

    assert_eq!(gate, AttackScreenWaitGate::TimedOut);
}

#[test]
fn attack_submission_wait_gate_ignores_non_submission_states() {
    let now = Instant::now();
    let gate = attack_submission_wait_gate(None, now, ATTACK_SUBMISSION_STUCK_TIMEOUT);

    assert_eq!(gate, AttackSubmissionWaitGate::NotWaiting);
}

#[test]
fn attack_submission_wait_gate_keeps_waiting_before_stuck_timeout() {
    let started_at = Instant::now();
    let now = started_at + ATTACK_SUBMISSION_STUCK_TIMEOUT - Duration::from_millis(1);
    let gate = attack_submission_wait_gate(Some(started_at), now, ATTACK_SUBMISSION_STUCK_TIMEOUT);

    assert_eq!(gate, AttackSubmissionWaitGate::Waiting);
}

#[test]
fn attack_submission_wait_gate_recovers_when_attack_screen_stays_visible() {
    let started_at = Instant::now();
    let now = started_at + ATTACK_SUBMISSION_STUCK_TIMEOUT;
    let gate = attack_submission_wait_gate(Some(started_at), now, ATTACK_SUBMISSION_STUCK_TIMEOUT);

    assert_eq!(gate, AttackSubmissionWaitGate::TimedOut);
}

fn grand_page_probe(ys: &[f64], scores: &[Option<f64>]) -> SupportGrandPageProbe {
    let mut diagnostics: crate::screen::SupportDiagnostics =
        serde_json::from_value(serde_json::json!({
            "listRegion": {"x": 0.177, "y": 0.233, "w": 0.466, "h": 0.76},
            "nameCandidates": [], "npCandidates": [], "fragmentCount": 0
        }))
        .unwrap();
    diagnostics.confirm_button_anchors = ys.iter().map(|&y| anchor_at_y(y)).collect();
    diagnostics.grand_icon_anchor_scores = scores.to_vec();
    SupportGrandPageProbe::from_diagnostics(&diagnostics)
}

#[test]
fn mixed_grand_page_ends_the_scan_without_waiting_for_an_all_ordinary_page() {
    for scores in [
        vec![Some(0.96), Some(0.20)],
        vec![Some(0.96), Some(0.95), Some(0.20)],
    ] {
        let ys = [0.33, 0.61, 0.89];
        let probe = grand_page_probe(&ys[..scores.len()], &scores);
        assert!(probe.exhausted());
        // Even a scrollable list must end this Grand scan without another swipe.
        assert!(support_list_exhausted(probe.exhausted(), || Ok(false)).unwrap());
    }
}

#[test]
fn first_page_with_only_ordinary_rows_already_ends_the_grand_scan() {
    assert!(grand_page_probe(&[0.33, 0.61], &[Some(0.20), Some(0.18)]).exhausted());
}

#[test]
fn all_grand_rows_continue_scanning() {
    let probe = grand_page_probe(&[0.33, 0.61], &[Some(0.96), Some(0.94)]);
    assert!(!probe.exhausted());
    assert!(!support_list_exhausted(probe.exhausted(), || Ok(false)).unwrap());
}

#[test]
fn unconfirmed_or_missing_row_scores_do_not_establish_a_grand_boundary() {
    for scores in [
        vec![None, None],
        vec![],
        vec![Some(0.96)],
        vec![Some(f64::NAN), Some(2.0)],
    ] {
        assert!(!grand_page_probe(&[0.33, 0.61], &scores).exhausted());
    }
    assert!(!grand_page_probe(&[], &[]).exhausted());
}

#[test]
fn icons_hidden_by_the_header_or_clipped_at_the_bottom_are_not_ordinary_rows() {
    let probe = grand_page_probe(&[0.24, 0.53, 0.99], &[Some(0.20), Some(0.96), Some(0.10)]);
    assert!(!probe.exhausted());
    assert!(support_grand_section_probe_message(&probe).contains("未确认行=2"));
}

#[test]
fn mixed_page_keeps_grand_candidates_but_rejects_ordinary_and_unconfirmed_candidates() {
    let probe = grand_page_probe(&[0.33, 0.61, 0.89], &[Some(0.96), Some(0.20), None]);
    let mut grand = support_row(None, vec![], vec![]);
    grand.score_anchor = Some(anchor_at_y(0.33));
    let mut ordinary = grand.clone();
    ordinary.score_anchor = Some(anchor_at_y(0.61));
    let mut unconfirmed = grand.clone();
    unconfirmed.score_anchor = Some(anchor_at_y(0.89));
    assert!(probe.exhausted());
    // The Grand row on the boundary page is still eligible for selection.
    assert!(probe.allows_candidate(true, &grand));
    assert!(!probe.allows_candidate(true, &ordinary));
    assert!(!probe.allows_candidate(true, &unconfirmed));
    // Ordinary mode does not acquire a new icon requirement.
    assert!(probe.allows_candidate(false, &ordinary));
    assert!(probe.allows_candidate(false, &unconfirmed));
}

#[test]
fn name_only_candidates_use_the_matching_row_not_a_nearby_grand_row() {
    let probe = grand_page_probe(&[0.33, 0.61], &[Some(0.96), Some(0.20)]);
    let mut row = support_row(None, vec![], vec![]);
    row.row_region.y = 0.446;
    assert!(probe.allows_candidate(true, &row));
    row.row_region.y = 0.726;
    assert!(!probe.allows_candidate(true, &row));
    row.row_region.y = 0.99;
    assert!(!probe.allows_candidate(true, &row));
}

#[test]
fn support_not_found_scroll_message_labels_grand_and_normal_scans() {
    assert_eq!(
        support_not_found_scroll_message("Ｕ－奥尔加玛丽", true, 1),
        "未找到从者 Ｕ－奥尔加玛丽 [冠位模式]，继续滚动 (第 1 次)"
    );
    assert_eq!(
        support_not_found_scroll_message("Ｕ－奥尔加玛丽", false, 1),
        "未找到从者 Ｕ－奥尔加玛丽 [普通模式]，继续滚动 (第 1 次)"
    );
}

fn anchor_at_y(y: f64) -> NormRect {
    NormRect {
        x: 0.846,
        y,
        w: 0.079,
        h: 0.05,
    }
}

#[test]
fn scroll_delta_falls_back_to_fixed_when_no_anchors() {
    assert!((scroll_support_list_delta(&[]) - SUPPORT_SCROLL_FALLBACK_DELTA).abs() < 1e-9);
}

#[test]
fn scroll_delta_moves_last_anchor_to_first_row_target() {
    let anchors = vec![anchor_at_y(0.364), anchor_at_y(0.642), anchor_at_y(0.919)];
    let delta = scroll_support_list_delta(&anchors);
    assert!((delta - (0.919 - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y)).abs() < 1e-9);
    let new_position_of_last_button = 0.919 - delta;
    assert!((new_position_of_last_button - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y).abs() < 1e-9);
}

#[test]
fn scroll_delta_uses_last_anchor_even_with_two_visible_buttons() {
    let anchors = vec![anchor_at_y(0.62), anchor_at_y(0.92)];
    let delta = scroll_support_list_delta(&anchors);
    assert!(
        (delta - (0.92 - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y)).abs() < 1e-9,
        "got {delta}"
    );
}

#[test]
fn scroll_delta_does_not_extrapolate_clipped_offscreen_buttons() {
    let anchors = vec![anchor_at_y(0.462), anchor_at_y(0.740)];
    let delta = scroll_support_list_delta(&anchors);
    assert!(
        (delta - (0.740 - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y)).abs() < 1e-9,
        "got {delta}"
    );
}

#[test]
fn scroll_delta_uses_last_anchor_near_screen_edge() {
    let anchors = vec![anchor_at_y(0.55), anchor_at_y(0.90)];
    let delta = scroll_support_list_delta(&anchors);
    assert!(
        (delta - (0.90 - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y)).abs() < 1e-9,
        "got {delta}"
    );
}

#[test]
fn scroll_delta_uses_single_visible_button() {
    let anchors = vec![anchor_at_y(0.50)];
    let delta = scroll_support_list_delta(&anchors);
    assert!((delta - (0.50 - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y)).abs() < 1e-9);
}

#[test]
fn scroll_delta_clamps_unusually_large_distance() {
    // Pathological case: 4+ visible cards with the bottom button
    // way down at y=0.99. Even though the raw delta would be 0.71,
    // the clamp keeps the swipe inside `SUPPORT_SCROLL_MAX_DELTA`
    // so a misdetection can't fling the list past the bottom.
    let anchors = vec![
        anchor_at_y(0.28),
        anchor_at_y(0.50),
        anchor_at_y(0.72),
        anchor_at_y(0.99),
    ];
    let delta = scroll_support_list_delta(&anchors);
    assert!((delta - SUPPORT_SCROLL_MAX_DELTA).abs() < 1e-9);
}

#[test]
fn scroll_delta_independent_of_anchor_input_order() {
    // Runner must not depend on sidecar returning anchors sorted.
    let sorted = vec![anchor_at_y(0.30), anchor_at_y(0.55), anchor_at_y(0.80)];
    let shuffled = vec![anchor_at_y(0.80), anchor_at_y(0.30), anchor_at_y(0.55)];
    let from_sorted = scroll_support_list_delta(&sorted);
    let from_shuffled = scroll_support_list_delta(&shuffled);
    assert!((from_sorted - from_shuffled).abs() < 1e-9);
}

#[test]
fn format_scroll_debug_lists_sorted_anchor_positions() {
    // The shuffled-input case is intentional: the message must be
    // human-readable regardless of detector order so an operator
    // reading the debug log can quickly eyeball whether the row
    // pitch looks right.
    let anchors = vec![anchor_at_y(0.80), anchor_at_y(0.30), anchor_at_y(0.55)];
    let msg = format_scroll_debug(&anchors, 0.500, 0.78, 0.28, 588, 400);
    assert!(
        msg.contains("0.300, 0.550, 0.800"),
        "expected sorted anchor list in message, got: {msg}"
    );
    assert!(msg.contains("Δ=0.500"));
    assert!(msg.contains("n=3"));
    assert!(msg.contains("swipe=0.78→0.28"));
    assert!(msg.contains("(588ms+400ms settle)"));
}

#[test]
fn support_scroll_preserves_adb_wait_and_only_shortens_streamed_input() {
    assert_eq!(
        support_scroll_redraw_wait(crate::touch::TouchTiming::CommandBased),
        Duration::from_millis(450)
    );
    assert_eq!(
        support_scroll_redraw_wait(crate::touch::TouchTiming::Streamed),
        Duration::from_millis(150)
    );
}

#[test]
fn format_scroll_debug_handles_empty_anchors() {
    let msg = format_scroll_debug(
        &[],
        SUPPORT_SCROLL_FALLBACK_DELTA,
        0.78,
        0.38,
        SUPPORT_SCROLL_MIN_DURATION_MS,
        SUPPORT_SCROLL_SETTLE_MS,
    );
    assert!(
        msg.contains("无"),
        "empty anchors should render as 无, got: {msg}"
    );
    assert!(msg.contains("n=0"));
}

#[test]
fn scroll_duration_scales_linearly_with_delta_within_bounds() {
    // Mid-range delta: duration should equal `delta / velocity * 1000`,
    // i.e. the velocity-matched value, neither clamped to the min
    // nor the max.
    let delta = 0.556;
    let expected = (delta / SUPPORT_SCROLL_VELOCITY * 1000.0).round() as u32;
    assert!(expected > SUPPORT_SCROLL_MIN_DURATION_MS);
    assert!(expected < SUPPORT_SCROLL_MAX_DURATION_MS);
    assert_eq!(scroll_support_list_duration_ms(delta), expected);
}

#[test]
fn scroll_duration_clamped_at_minimum_for_tiny_deltas() {
    // A near-zero delta would compute a duration of just a few ms,
    // which the OS touch dispatcher may reject as too fast. The min
    // clamp keeps every swipe a deliberate gesture.
    assert_eq!(
        scroll_support_list_duration_ms(0.01),
        SUPPORT_SCROLL_MIN_DURATION_MS
    );
    assert_eq!(
        scroll_support_list_duration_ms(0.0),
        SUPPORT_SCROLL_MIN_DURATION_MS
    );
}

#[test]
fn scroll_duration_clamped_at_maximum_for_pathological_deltas() {
    // A pathological delta (e.g. detector returning an anchor near
    // y=1.0 on a misaligned frame) must not stall the runner with a
    // multi-second swipe.
    assert_eq!(
        scroll_support_list_duration_ms(5.0),
        SUPPORT_SCROLL_MAX_DURATION_MS
    );
}

// ── CE mismatch reason / debug_summary separation ────────────────────────────

fn artwork_check(variant: &str, score: f64, threshold: f64, passed: bool) -> SupportCeArtworkCheck {
    SupportCeArtworkCheck {
        variant: variant.to_string(),
        region_kind: "ce".to_string(),
        score,
        threshold,
        passed,
        selected: passed,
        error: None,
    }
}

fn icon_check(kind: &str, score: f64, threshold: f64, passed: bool) -> SupportCeIconCheck {
    SupportCeIconCheck {
        kind: kind.to_string(),
        template_key: format!("{kind}_template"),
        region: NormRect {
            x: 0.0,
            y: 0.0,
            w: 0.1,
            h: 0.1,
        },
        score,
        threshold,
        passed,
        error: None,
    }
}

fn ce_result() -> SupportCeVerificationResult {
    SupportCeVerificationResult {
        score: 0.0,
        passed: false,
        threshold: 0.0,
        full_gate_score: 0.0,
        full_gate_threshold: 0.80,
        full_gate_passed: true,
        error: None,
        icon_checks: vec![],
        artwork_checks: vec![],
    }
}

fn mismatch(
    label: &str,
    effective_threshold: f64,
    result: SupportCeVerificationResult,
) -> SupportCeMismatch {
    mismatch_from_ce_result(label, &result, effective_threshold).expect("expected mismatch")
}

fn assert_reason_and_debug(
    mismatch: &SupportCeMismatch,
    expected_reason: &str,
    expected_debug_fragments: &[&str],
) {
    assert_eq!(mismatch.reason(), expected_reason);
    let debug = mismatch
        .debug_summary()
        .expect("debug_summary should be Some");
    for fragment in expected_debug_fragments {
        assert!(
            debug.contains(fragment),
            "debug summary should contain {fragment:?}, got {debug:?}"
        );
    }
}

#[test]
fn format_ce_verification_summary_empty_when_no_checks() {
    assert_eq!(format_ce_verification_summary(&[], &[]), "");
}

#[test]
fn format_ce_verification_summary_artwork_only() {
    let summary = format_ce_verification_summary(&[artwork_check("full", 0.85, 0.70, true)], &[]);
    assert!(summary.contains("完整匹配"), "should contain variant label");
    assert!(summary.contains("0.85"), "should contain score");
    assert!(summary.contains("0.70"), "should contain threshold");
    assert!(!summary.contains("满破"), "should not contain icon label");
}

#[test]
fn format_ce_verification_summary_includes_icon_check() {
    let summary = format_ce_verification_summary(&[], &[icon_check("mlb", 0.60, 0.75, false)]);
    assert!(summary.contains("满破图标"), "should contain mlb label");
    assert!(summary.contains("0.60"), "should contain score");
}

#[test]
fn mismatch_from_ce_result_none_when_passed() {
    let mut result = ce_result();
    result.score = 0.90;
    result.passed = true;
    assert!(mismatch_from_ce_result("礼装 1", &result, 0.70).is_none());
}

#[test]
fn mismatch_from_ce_result_plain_mismatch_reason_has_no_scores() {
    let mut result = ce_result();
    result.score = 0.55;
    result.artwork_checks = vec![artwork_check("full", 0.55, 0.70, false)];
    let mismatch = mismatch("礼装 1", 0.70, result);

    assert_reason_and_debug(&mismatch, "礼装 1 不匹配", &["完整匹配", "0.55"]);
}

#[test]
fn mismatch_from_ce_result_plain_mismatch_no_score_details_in_reason() {
    let mut result = ce_result();
    result.score = 0.55;
    result.artwork_checks = vec![artwork_check("full", 0.55, 0.70, false)];
    let mismatch = mismatch("礼装 1", 0.70, result);

    assert!(
        !mismatch.reason().contains("0.55"),
        "reason must not contain raw score"
    );
    assert!(
        !mismatch.reason().contains("完整匹配"),
        "reason must not contain variant label"
    );
}

#[test]
fn mismatch_from_ce_result_icon_mismatch_names_icon_kind() {
    let mut result = ce_result();
    result.score = 0.85;
    result.artwork_checks = vec![artwork_check("full", 0.85, 0.70, true)];
    result.icon_checks = vec![icon_check("mlb", 0.50, 0.75, false)];
    let mismatch = mismatch("礼装 2", 0.70, result);

    assert_reason_and_debug(&mismatch, "礼装 2 满破图标不匹配", &["满破图标"]);
    assert!(
        !mismatch.reason().contains("0.50"),
        "reason must not contain score"
    );
}

#[test]
fn mismatch_from_ce_result_full_gate_mismatch_reason_contains_scores_but_not_summary() {
    let mut result = ce_result();
    result.score = 0.90;
    result.artwork_checks = vec![
        artwork_check("full", 0.72, 0.80, false),
        artwork_check("center", 0.90, 0.70, true),
    ];
    result.full_gate_passed = false;
    result.full_gate_score = 0.72;
    result.full_gate_threshold = 0.80;

    let mismatch = mismatch("礼装 3", 0.70, result);

    assert!(
        mismatch.reason().contains("礼装 3 完整匹配不足"),
        "reason should start with label"
    );
    assert!(
        mismatch.reason().contains("0.72"),
        "reason should include gate score"
    );
    assert!(
        mismatch.reason().contains("0.80"),
        "reason should include gate threshold"
    );
    assert!(
        !mismatch.reason().contains("完整匹配（"),
        "reason must not contain variant summary"
    );
    assert_reason_and_debug(&mismatch, mismatch.reason(), &["完整匹配"]);
}

fn scrollbar_tip(found: bool, x: f64, y: f64) -> crate::screen::ElementMatch {
    crate::screen::ElementMatch {
        found,
        x,
        y,
        score: if found { 0.97 } else { 0.5 },
        region: None,
    }
}

#[test]
fn support_scrollbar_middle_and_long_thumb_are_not_exhausted_on_first_scan() {
    let mut progress = SupportScrollEndProgress::default();
    for (top, bottom) in [(0.335, 0.395), (0.252, 0.85)] {
        assert_eq!(
            progress.observe(
                &scrollbar_tip(true, 0.980, top),
                &scrollbar_tip(true, 0.979, bottom),
                false,
                0
            ),
            SupportScrollEndDecision::Scrollable
        );
    }
}

#[test]
fn support_scrollbar_requires_a_valid_thumb_pair_at_the_bottom() {
    let mut progress = SupportScrollEndProgress::default();
    assert_eq!(
        progress.observe(
            &scrollbar_tip(true, 0.98, 0.91),
            &scrollbar_tip(true, 0.98, 0.96),
            true,
            2
        ),
        SupportScrollEndDecision::AtEnd
    );
    for (top, bottom) in [
        (
            scrollbar_tip(false, 0.98, 0.91),
            scrollbar_tip(true, 0.98, 0.96),
        ),
        (
            scrollbar_tip(true, 0.98, 0.91),
            scrollbar_tip(false, 0.98, 0.96),
        ),
        (
            scrollbar_tip(true, 0.90, 0.91),
            scrollbar_tip(true, 0.98, 0.96),
        ),
        (
            scrollbar_tip(true, 0.98, 0.97),
            scrollbar_tip(true, 0.98, 0.96),
        ),
    ] {
        assert_eq!(
            progress.observe(&top, &bottom, true, 2),
            SupportScrollEndDecision::Unconfirmed
        );
    }
    // A bottom-region false positive elsewhere cannot exhaust a middle thumb.
    assert_eq!(
        progress.observe(
            &scrollbar_tip(true, 0.98, 0.335),
            &scrollbar_tip(true, 0.98, 0.395),
            true,
            0
        ),
        SupportScrollEndDecision::Scrollable
    );
}

#[test]
fn support_scrollbar_absence_needs_an_intervening_scroll_attempt() {
    let mut progress = SupportScrollEndProgress::default();
    let missing = scrollbar_tip(false, 0.0, 0.0);
    assert_eq!(
        progress.observe(&missing, &missing, false, 0),
        SupportScrollEndDecision::Unconfirmed
    );
    assert_eq!(
        progress.observe(&missing, &missing, false, 0),
        SupportScrollEndDecision::Unconfirmed
    );
    assert_eq!(
        progress.observe(&missing, &missing, false, 1),
        SupportScrollEndDecision::NoScrollbar
    );
    // A new search starts from zero even if the previous one ended there.
    assert_eq!(
        progress.observe(&missing, &missing, false, 0),
        SupportScrollEndDecision::Unconfirmed
    );
}

#[test]
fn support_scrollbar_visible_or_partial_observation_clears_pending_absence() {
    let mut progress = SupportScrollEndProgress::default();
    let missing = scrollbar_tip(false, 0.0, 0.0);
    for partial in [false, true] {
        assert_eq!(
            progress.observe(&missing, &missing, false, 0),
            SupportScrollEndDecision::Unconfirmed
        );
        progress.observe(
            &scrollbar_tip(true, 0.98, 0.30),
            &scrollbar_tip(!partial, 0.98, 0.50),
            false,
            1,
        );
        assert_eq!(
            progress.observe(&missing, &missing, false, 2),
            SupportScrollEndDecision::Unconfirmed
        );
    }
    progress = SupportScrollEndProgress::default();
    progress.observe(&missing, &missing, false, 5);
    // Refresh resets the scroll counter, so an earlier miss is not reused.
    assert_eq!(
        progress.observe(&missing, &missing, false, 0),
        SupportScrollEndDecision::Unconfirmed
    );
}

#[test]
fn support_class_search_mode_defaults_for_old_start_payloads() {
    use crate::SupportClassFilterMode;
    let config: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    assert_eq!(
        config.support_class_filter_mode,
        SupportClassFilterMode::CorrespondingClass
    );
    for (wire, mode) in [
        (
            "correspondingClass",
            SupportClassFilterMode::CorrespondingClass,
        ),
        ("allClasses", SupportClassFilterMode::AllClasses),
        ("both", SupportClassFilterMode::Both),
    ] {
        let mut payload = minimal_run_config_json();
        payload["supportClassFilterMode"] = serde_json::json!(wire);
        let config: RunConfig = serde_json::from_value(payload).unwrap();
        assert_eq!(config.support_class_filter_mode, mode);
    }
}

fn support_search_tap(
    progress: &SupportClassSearchProgress,
    mode: crate::SupportClassFilterMode,
) -> Point {
    match progress
        .filter_action(Server::Jp, Some("caster"), mode, true, false)
        .unwrap()
    {
        SupportClassFilterAction::Tap(point) => point,
        _ => panic!("expected a class-tab tap"),
    }
}

#[test]
fn support_class_search_single_modes_repeat_the_same_tab_after_refresh() {
    use crate::SupportClassFilterMode;
    for (mode, expected) in [
        (
            SupportClassFilterMode::CorrespondingClass,
            SUPPORT_TAB_CASTER,
        ),
        (SupportClassFilterMode::AllClasses, SUPPORT_TAB_ALL),
    ] {
        let mut progress = SupportClassSearchProgress::default();
        for _ in 0..3 {
            let point = support_search_tap(&progress, mode);
            approx(point.x, expected.x);
            approx(point.y, expected.y);
            progress.tab_done = true;
            assert!(progress
                .filter_action(Server::Jp, Some("caster"), mode, true, false)
                .is_none());
            assert!(!progress.advance_to_all_classes(mode));
            progress = SupportClassSearchProgress::default();
        }
    }
    // Extrapolate the leftmost ALL from Saber/Archer's existing spacing.
    approx(
        SUPPORT_TAB_ALL.x,
        SUPPORT_TAB_SABER.x - (SUPPORT_TAB_ARCHER.x - SUPPORT_TAB_SABER.x),
    );
}

#[test]
fn support_class_search_both_scans_class_then_all_before_each_refresh() {
    use crate::SupportClassFilterMode;
    let mode = SupportClassFilterMode::Both;
    let mut progress = SupportClassSearchProgress::default();
    for _ in 0..3 {
        approx(support_search_tap(&progress, mode).x, SUPPORT_TAB_CASTER.x);
        progress.tab_done = true;
        assert!(progress.advance_to_all_classes(mode));
        assert!(!progress.tab_done);
        approx(support_search_tap(&progress, mode).x, SUPPORT_TAB_ALL.x);
        progress.tab_done = true;
        assert!(!progress.advance_to_all_classes(mode));
        // The runner resets progress on refresh, selection, and new quests.
        progress = SupportClassSearchProgress::default();
    }
}

#[test]
fn support_class_search_both_ends_at_mixed_grand_page_before_switching_or_refreshing() {
    use crate::SupportClassFilterMode;
    let mode = SupportClassFilterMode::Both;
    let mut progress = SupportClassSearchProgress::default();
    let mixed_page = grand_page_probe(&[0.33, 0.61], &[Some(0.96), Some(0.20)]);
    assert!(support_list_exhausted(mixed_page.exhausted(), || Ok(false)).unwrap());
    progress.tab_done = true;
    assert!(progress.advance_to_all_classes(mode));
    approx(support_search_tap(&progress, mode).x, SUPPORT_TAB_ALL.x);
    progress.tab_done = true;
    // Once ALL also reaches an ordinary row, the next action is refresh.
    assert!(!progress.advance_to_all_classes(mode));
}

#[test]
fn support_class_search_without_pinned_servant_never_taps_a_tab() {
    use crate::SupportClassFilterMode;
    for mode in [
        SupportClassFilterMode::CorrespondingClass,
        SupportClassFilterMode::AllClasses,
        SupportClassFilterMode::Both,
    ] {
        let progress = SupportClassSearchProgress::default();
        assert!(progress
            .filter_action(Server::Cn, None, mode, true, false)
            .is_none());
    }
}

#[test]
fn support_class_search_both_preserves_cn_extra_choice_across_all_scan_and_refresh() {
    use crate::SupportClassFilterMode;
    let mode = SupportClassFilterMode::Both;
    let mut progress = SupportClassSearchProgress::default();
    assert!(matches!(
        progress.filter_action(Server::Cn, Some("foreigner"), mode, true, false),
        Some(SupportClassFilterAction::CnExtra(_))
    ));
    progress.tab_done = true;
    assert!(progress.advance_to_all_classes(mode));
    match progress
        .filter_action(Server::Cn, Some("foreigner"), mode, true, true)
        .unwrap()
    {
        SupportClassFilterAction::Tap(point) => approx(point.x, SUPPORT_TAB_ALL.x),
        _ => panic!("ALL must not configure the EXTRA dialog"),
    }
    progress = SupportClassSearchProgress::default();
    match progress
        .filter_action(Server::Cn, Some("foreigner"), mode, true, true)
        .unwrap()
    {
        SupportClassFilterAction::Tap(point) => approx(point.x, SUPPORT_TAB_EXTRA.x),
        _ => panic!("saved EXTRA choice only needs a tab tap after refresh"),
    }
    assert!(
        matches!(progress.filter_action(Server::Cn, Some("foreigner"), SupportClassFilterMode::AllClasses, true, false),
        Some(SupportClassFilterAction::Tap(point)) if point.x == SUPPORT_TAB_ALL.x)
    );
}

#[test]
fn grand_exhaustion_still_runs_the_scrollbar_probe_before_refreshing() {
    for (grand_exhausted, scrollbar_exhausted, expected) in [
        (true, false, true),
        (true, true, true),
        (false, false, false),
        (false, true, true),
    ] {
        let mut calls = 0;
        let exhausted = support_list_exhausted(grand_exhausted, || {
            calls += 1;
            Ok(scrollbar_exhausted)
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(exhausted, expected);
    }
}

#[test]
fn grand_exhaustion_does_not_hide_a_fatal_scrollbar_probe_error() {
    let result = support_list_exhausted(true, || {
        Err(crate::automation_error::AutomationError::Message(
            "probe failed".into(),
        ))
    });
    assert_eq!(result.unwrap_err().to_string(), "probe failed");
}

#[test]
fn grand_exhaustion_debug_message_explains_mixed_and_unconfirmed_rows() {
    assert_eq!(
        support_grand_section_probe_message(&grand_page_probe(&[0.33, 0.61], &[Some(0.96), Some(0.20)])),
        "冠位区域: 冠位行=1 普通行=1 未确认行=0 逐行=[#1 冠位=0.960, #2 普通=0.200] 判定=已出现普通助战，冠位区域扫描结束"
    );
    assert_eq!(
        support_grand_section_probe_message(&grand_page_probe(&[0.33], &[None])),
        "冠位区域: 冠位行=0 普通行=0 未确认行=1 逐行=[#1 未确认=未知] 判定=尚未确认普通助战，继续查找"
    );
}
#[test]
fn project_run_uses_saved_lineup_repeat_ap_and_stop_settings() {
    let mut project =
        crate::commands::projects::new_project("周回".into(), false, Default::default());
    project.slots.swap(0, 2);
    project.slots[1].servant_id = Some(9);
    project.support_servant_id = Some(9);
    project.slots[0].craft_essence_ids = vec![14, 15];
    project.slots[0].craft_essence_mlb_required = false;
    project.repeat_mode = Some(crate::ProjectRepeatMode::Count);
    project.repeat_count = Some(12);
    project.ap_recovery_items = vec![ApRecoveryItem::Gold, ApRecoveryItem::Rainbow];
    project.ap_recovery_limits.gold = Some(3);
    project.ap_recovery_limits.rainbow = Some(0);
    project.recognition_settings = Some(crate::ProjectRecognitionSettings {
        stop_on_five_star_ce_drop: Some(true),
        five_star_ce_drop_target_count: Some(2),
        ..Default::default()
    });

    let run = RunConfig::from_project(&project);
    assert_eq!(run.support_slot_index, Some(0));
    assert_eq!(run.support_servant_id, Some(9));
    assert_eq!(
        run.support_member_id.as_deref(),
        Some(project.slots[0].id.as_str())
    );
    assert_eq!(run.support_craft_essence_ids, vec![14, 15]);
    assert!(!run.support_craft_essence_mlb_required);
    assert_eq!(run.servant_selections.len(), 1);
    assert_eq!(
        run.servant_selections[0].member_id.as_deref(),
        Some(project.slots[1].id.as_str())
    );
    assert!(!run.repeat_mission);
    assert_eq!(run.max_mission_runs, Some(12));
    assert_eq!(run.ap_recovery_items, project.ap_recovery_items);
    assert_eq!(run.ap_recovery_limits.gold, Some(3));
    assert_eq!(run.ap_recovery_limits.rainbow, None);
    assert!(run.stop_on_five_star_ce_drop);
    assert_eq!(run.five_star_ce_drop_target_count, 2);
}

#[test]
fn project_run_respects_repeat_modes_and_legacy_repeat_flag() {
    use crate::ProjectRepeatMode::{Count, Infinite, Single};

    let mut project =
        crate::commands::projects::new_project("编队".into(), false, Default::default());
    for (mode, count, legacy_repeat, expected_repeat) in [
        (Some(Single), Some(12), true, false),
        (Some(Infinite), Some(12), false, true),
        (Some(Count), Some(0), true, false),
        (None, None, true, true),
        (None, None, false, false),
    ] {
        project.repeat_mode = mode;
        project.repeat_count = count;
        project.repeat_mission = legacy_repeat;
        let normalized = crate::commands::projects::normalize_project(project.clone());
        let run = RunConfig::from_project(&normalized);
        assert_eq!(run.repeat_mission, expected_repeat);
        assert_eq!(run.max_mission_runs, None);
    }
}

#[test]
fn command_code_selection_reserves_later_red_card_before_color_fallback() {
    let member = Some(42);
    let mut cards = vec![
        command_card(0, member, Some("b"), Some(100)),
        command_card(1, member, Some("b"), Some(10)),
        command_card(2, member, Some("a"), None),
        command_card(3, member, Some("q"), None),
    ];
    cards[0].command_code = Some(crate::screen::CommandCodeMatch {
        id: 2,
        score: 0.9,
        region: rect(),
    });
    let priority: Vec<AttackCard> = serde_json::from_value(serde_json::json!([
        {"id":"r1","card":"servant_1_buster","commandCodeId":1},
        {"id":"r2","card":"servant_1_buster","commandCodeId":2},
        {"id":"a","card":"servant_1_arts"},
        {"id":"q","card":"servant_1_quick"}
    ]))
    .unwrap();
    let mut slots = vec![
        custom_rule_slot(member, "command", "buster"),
        custom_rule_slot(member, "command", "buster"),
        custom_rule_slot(member, "command", "arts"),
    ];
    for slot in &mut slots { slot.member_id = Some("one".into()); slot.slot_index = Some(0); }
    slots[0].command_code_id = Some(1);
    slots[1].command_code_id = Some(2);
    let strategy = AdvancedCardStrategy {
        custom_rules: vec![GrandCardRuleConfig {
            id: "codes".into(),
            name: "双红".into(),
            slots,
        }],
    };
    let members = [frontline_member("one", 0, 42, false), None, None];
    let card_slots = |picks: &[Pick]| {
        picks
            .iter()
            .map(|pick| match pick {
                Pick::Card { slot, .. } => *slot,
                Pick::Np { .. } => panic!("unexpected NP"),
            })
            .collect::<Vec<_>>()
    };
    for (mode, expected) in [
        (CommandCodeMode::Prefer, [1, 0, 2]),
        (CommandCodeMode::Strict, [3, 0, 2]),
    ] {
        let mut skipped = Vec::new();
        let picks = pick_by_priority_with_crit(
            &priority,
            &cards,
            &[],
            &[member, None, None],
            &[false; 3],
            &mut HashSet::new(),
            &mut HashSet::new(),
            true,
            mode,
            &mut |skip| skipped.push(skip),
        );
        assert_eq!(card_slots(&picks), expected);
        assert!(matches!(picks[1], Pick::Card { code_match: Some((2, CommandCodeOutcome::Matched)), .. }));
        assert_eq!(skipped.iter().map(|s| s.id).collect::<Vec<_>>(), if mode == CommandCodeMode::Strict { vec![1] } else { vec![] });
        skipped.clear();
        if mode == CommandCodeMode::Prefer {
            assert!(
                matches!(&picks[0], Pick::Card { code_match: Some((1, CommandCodeOutcome::ColorFallback)), .. })
            );
        }
        let (picks, rule) =
            choose_ordinary_advanced_picks_with_crit(&cards, &[], &members, &strategy, true, mode, &mut |skip| skipped.push(skip));
        if mode == CommandCodeMode::Prefer {
            assert_eq!(rule.as_deref(), Some("双红"));
            assert_eq!(card_slots(&picks), [1, 0, 2]);
        } else {
            assert!(rule.is_none());
            assert_eq!(skipped.len(), 1);
            assert_eq!(skipped[0].id, 1);
            assert!(skipped[0].source.contains("双红"));
        }
    }
    let mut ranked = strategy.clone();
    let mut alternate = ranked.custom_rules[0].clone();
    alternate.name = "蓝先".into();
    alternate.slots.rotate_right(1);
    for slot in &mut alternate.slots {
        slot.command_code_id = None;
    }
    ranked.custom_rules.push(alternate);
    let grand_strategy = GrandCardStrategy {
        custom_rules: ranked.custom_rules.clone(),
        ..Default::default()
    };
    for (mode, first_slot, name) in [
        (CommandCodeMode::Prefer, 1, "双红"),
        (CommandCodeMode::Strict, 2, "蓝先"),
    ] {
        let mut skipped = Vec::new();
        let grand_picks = choose_advanced_auto_picks_with_crit(
            &empty_advanced_scene(), &cards, &[], &[member, None, None], &[false; 3],
            &[grand_config(42, "buster", "damage")], &grand_strategy,
            GrandClass::Saber, true, mode,
            &mut |skip| skipped.push(skip),
        );
        assert_eq!(card_slots(&grand_picks)[0], first_slot);
        if mode == CommandCodeMode::Strict {
            assert_eq!(skipped.len(), 1);
            assert_eq!(skipped[0].id, 1);
            assert_eq!(skipped[0].suit.as_deref(), Some("b"));
            assert!(skipped[0].source.contains("双红"));
        } else {
            assert!(skipped.is_empty());
            assert!(matches!(grand_picks[0], Pick::Card { code_match: Some((1, CommandCodeOutcome::ColorFallback)), .. }));
            assert!(matches!(grand_picks[1], Pick::Card { code_match: Some((2, CommandCodeOutcome::Matched)), .. }));
        }
        let (_, selected_rule) = choose_ordinary_advanced_picks_with_crit(
            &cards, &[], &members, &ranked, true, mode,
            &mut |_| {},
        );
        assert_eq!(selected_rule.as_deref(), Some(name));
    }
    for unavailable in [
        command_card(1, Some(99), Some("b"), None),
        command_card_with_state(1, member, false, true, Some("b"), None),
    ] {
        let mut constrained = cards.clone();
        constrained[1] = unavailable;
        let (_, matched) = choose_ordinary_advanced_picks_with_crit(
            &constrained, &[], &members, &strategy, true, CommandCodeMode::Prefer,
            &mut |_| {},
        );
        assert!(matched.is_none());
    }
    cards[1].command_code = Some(crate::screen::CommandCodeMatch {
        id: 1,
        score: 0.9,
        region: rect(),
    });
    let (picks, rule) = choose_ordinary_advanced_picks_with_crit(
        &cards,
        &[],
        &members,
        &strategy,
        true,
        CommandCodeMode::Strict,
        &mut |_| {},
    );
    assert_eq!(rule.as_deref(), Some("双红"));
    assert_eq!(card_slots(&picks), [1, 0, 2]);
}

#[test]
fn strict_command_code_skips_distinguish_same_named_rules_in_both_editors() {
    let cards = ["b", "a", "q", "a", "b"]
        .iter()
        .enumerate()
        .map(|(slot, suit)| command_card(slot as u32, Some(42), Some(suit), None))
        .collect::<Vec<_>>();
    let mut red = custom_rule_slot(None, "command", "buster");
    red.command_code_id = Some(8400120);
    let first = GrandCardRuleConfig {
        id: "first".into(),
        name: "自定义规则".into(),
        slots: vec![
            red,
            custom_rule_slot(None, "command", "arts"),
            custom_rule_slot(None, "command", "quick"),
        ],
    };
    let mut second = first.clone();
    second.id = "second".into();
    second.slots.swap(1, 2);
    let strategy = AdvancedCardStrategy {
        custom_rules: vec![first, second],
    };
    let expected = ["01 自定义规则 第 1 手", "02 自定义规则 第 1 手"];
    let mut sources = Vec::new();
    choose_ordinary_advanced_picks_with_crit(
        &cards,
        &[],
        &[frontline_member("one", 0, 42, false), None, None],
        &strategy,
        false,
        CommandCodeMode::Strict,
        &mut |skip| sources.push(skip.source),
    );
    assert_eq!(sources, expected);

    sources.clear();
    choose_advanced_auto_picks_with_crit(
        &empty_advanced_scene(),
        &cards,
        &[],
        &[Some(42), None, None],
        &[false; 3],
        &[grand_config(42, "buster", "damage")],
        &GrandCardStrategy {
            custom_rules: strategy.custom_rules,
            ..Default::default()
        },
        GrandClass::Saber,
        false,
        CommandCodeMode::Strict,
        &mut |skip| sources.push(skip.source),
    );
    assert_eq!(sources, expected);
}

#[test]
fn command_code_read_reports_unloaded_templates_and_stage_errors() {
    let read = |value| serde_json::from_value(value).unwrap();
    let partial = read(serde_json::json!({"cards":[],"loadedCommandCodeIds":[1]}));
    assert!(command_code_read_warning(&[1, 2], &partial).unwrap().contains("[2]"));
    assert!(command_code_read_warning(&[1], &partial).is_none());
    let failed = read(serde_json::json!({"cards":[],"commandCodeError":"读取失败"}));
    assert!(command_code_read_warning(&[1], &failed).unwrap().contains("读取失败"));
}

#[test]
fn only_active_attack_mode_contributes_command_code_templates() {
    let priority = serde_json::from_value(serde_json::json!([
        {"id":"a","card":"servant_1_buster","commandCodeId":1},
        {"id":"b","card":"servant_1_np","commandCodeId":2}
    ])).unwrap();
    let mut turn = normal_turn(vec![], priority);
    assert_eq!(turn_command_code_ids(&turn), [1]);
    let mut slot = custom_rule_slot(None, "command", "arts");
    slot.command_code_id = Some(3);
    turn.advanced_card_strategy.custom_rules.push(GrandCardRuleConfig {
        id:"b".into(), name:"蓝".into(), slots:vec![slot],
    });
    turn.attack_mode = AttackMode::Advanced;
    assert_eq!(turn_command_code_ids(&turn), [3]);
    turn.attack_mode = AttackMode::Critical;
    assert!(turn_command_code_ids(&turn).is_empty());
}
