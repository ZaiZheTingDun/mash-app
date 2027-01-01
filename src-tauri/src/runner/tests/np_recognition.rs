use super::*;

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
fn pre_attack_digits_override_glow_and_log_percentages_in_slot_order() {
    let frame = [(2, 200), (0, 99), (1, 100)]
        .into_iter()
        .map(|(slot, value)| NoblePhantasmMatch {
            gauge_sequence_value: Some(value.to_string()),
            gauge_sequence_accepted: Some(true),
            gauge_hundreds_visible: Some(value >= 100),
            ..np_slot_with_detectors(slot, value < 100, None, Some(value < 100))
        })
        .collect::<Vec<_>>();
    let samples = vec![frame; 3];
    let nps = aggregate_np_gauge_digit_samples(&samples);

    assert_eq!(
        nps.iter().map(|np| np.ready).collect::<Vec<_>>(),
        [false, true, true]
    );
    assert_eq!(
        diagnostics::format_np_gauge_log(&nps, &samples),
        "宝具条识别：NP1=99%  NP2=100%  NP3=200%"
    );
}

#[test]
fn pre_attack_log_uses_latest_accepted_reading_consistent_with_readiness() {
    // An outlier can be either the last reading or the aggregate's middle frame.
    for readings in [[50, 60, 160], [50, 160, 60]] {
        let samples = readings
            .into_iter()
            .map(|value| {
                vec![
                    NoblePhantasmMatch {
                        gauge_sequence_value: Some(value.to_string()),
                        gauge_sequence_accepted: Some(true),
                        ..np_slot_with_gauge_digits(0, Some(value >= 100))
                    },
                    NoblePhantasmMatch {
                        gauge_sequence_value: Some("120".into()),
                        gauge_sequence_accepted: Some(false),
                        ..np_slot_with_gauge_digits(1, Some(true))
                    },
                    np_slot_with_gauge_digits(2, Some(false)),
                ]
            })
            .collect::<Vec<_>>();
        let nps = aggregate_np_gauge_digit_samples(&samples);

        assert!(!nps[0].ready);
        assert!(nps[1].ready);
        assert_eq!(
            diagnostics::format_np_gauge_log(&nps, &samples),
            "宝具条识别：NP1=60%  NP2=未识别  NP3=未识别"
        );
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
        diagnostics::format_np_gauge_log(&nps, &[]),
        "影子模式数字验证：回合=2；宝具1[百=未识别 十=3 个=0]；宝具2[百=未识别 十=3 个=0]；宝具3[百=未识别 十=3 个=0]；CNN-CTC 数字验证：回合=2；宝具1=30(0.945)；宝具2=143(0.886)；宝具3=0(0.580 拒绝)"
    );
}

#[test]
fn command_card_presentation_wait_is_skipped_for_card_np_detection() {
    use crate::commands::settings::NoblePhantasmDetectionMode::{Card, GaugeBeforeAttack};

    assert!(!should_wait_for_command_card_presentation(Card));
    assert!(should_wait_for_command_card_presentation(GaugeBeforeAttack));
}

#[test]
fn card_detection_requires_complete_card_signals_even_with_valid_glow() {
    let mut slots = vec![
        np_slot_with_detectors(0, false, Some(true), Some(false)),
        np_slot_with_detectors(1, true, Some(false), Some(true)),
        np_slot_with_detectors(2, true, None, Some(true)),
    ];
    assert!(resolve_np_cards(slots[..2].to_vec()).is_none());
    assert!(resolve_np_cards(slots.clone()).is_none());

    slots[2].card_ready = Some(true);
    let cards = resolve_np_cards(slots).unwrap();
    assert!(cards[0].ready);
    assert!(!cards[1].ready);
    assert!(cards[2].ready);
    assert!(cards
        .iter()
        .all(|np| np.ready_source.as_deref() == Some("card")));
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
    obscured[1].np_glow_score = Some(0.9);
    assert!(!np_gauge_digit_read_complete(&obscured));
    let nps = aggregate_np_gauge_digit_samples(&[complete.clone(), complete, obscured]);
    assert!(!np_gauge_digit_read_complete(&nps));
}

#[test]
fn touko_probe_only_uses_accepted_zero_percent_on_the_winning_side() {
    let samples = ["0", "120", "0"].map(|value| {
        vec![
            NoblePhantasmMatch {
                gauge_sequence_value: Some(value.into()),
                gauge_sequence_accepted: Some(true),
                ..np_slot_with_gauge_digits(0, Some(value == "120"))
            },
            NoblePhantasmMatch {
                gauge_sequence_value: Some("0".into()),
                gauge_sequence_accepted: Some(false),
                ..np_slot_with_gauge_digits(1, Some(false))
            },
            NoblePhantasmMatch {
                gauge_sequence_value: Some("9".into()),
                gauge_sequence_accepted: Some(true),
                ..np_slot_with_gauge_digits(2, Some(false))
            },
        ]
    });
    let mut nps = aggregate_np_gauge_digit_samples(&samples);
    let slots = touko_candidates(&nps);
    assert_eq!(slots, [0]);
    apply_touko_matches(&mut nps, &slots, &[]);
    assert!(nps.iter().all(|np| !np.ready));
    apply_touko_matches(&mut nps, &slots, &[0, 1, 2]);
    assert_eq!(
        nps.iter().map(|np| np.ready).collect::<Vec<_>>(),
        [true, false, false]
    );
    assert_eq!(nps[0].ready_source.as_deref(), Some("toukoTitle"));
    assert_eq!(nps[0].gauge_hundreds_visible, Some(false));
    assert!(touko_candidates(&nps).is_empty());
}
