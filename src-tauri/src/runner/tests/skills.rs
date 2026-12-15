use super::*;

#[test]
fn mystic_code_item_uses_one_size_relative_to_the_cv_frame() {
    use super::prebattle::mystic_code_item_template_size;

    assert_eq!(mystic_code_item_template_size(1920, 1080), (84, 84));
    assert_eq!(mystic_code_item_template_size(2560, 1440), (112, 112));
    assert_eq!(mystic_code_item_template_size(1280, 720), (56, 56));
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
        SkillUseDialogState::Transition
    );
    assert_eq!(
        classify_skill_use_dialog_luma(109.0, 210.0),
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
