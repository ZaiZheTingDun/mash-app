use super::*;
use crate::commands::settings::NoblePhantasmDetectionMode::{Card, GaugeBeforeAttack};

#[test]
fn np_detection_defaults_to_pre_attack_and_preserves_saved_preferences() {
    let profile = tempfile::tempdir().unwrap();
    let root = profile.path();
    let path = root.join("recognition_settings.json");
    let initial = commands::settings::load_recognition_settings(root).unwrap();
    assert_eq!(initial.noble_phantasm_detection_mode, GaugeBeforeAttack);
    assert_eq!(
        serde_json::to_value(initial).unwrap()["noblePhantasmDetectionMode"],
        "gaugeBeforeAttack"
    );
    assert!(!path.exists());

    for (stored, mode, canonical) in [
        (None, GaugeBeforeAttack, "gaugeBeforeAttack"),
        (Some("gauge"), GaugeBeforeAttack, "gaugeBeforeAttack"),
        (
            Some("gaugeBeforeAttack"),
            GaugeBeforeAttack,
            "gaugeBeforeAttack",
        ),
        (Some("card"), Card, "card"),
    ] {
        let mut input =
            serde_json::json!({"supportCeThreshold": 0.66, "verifySkillActivation": true});
        if let Some(value) = stored {
            input["noblePhantasmDetectionMode"] = value.into();
        }
        std::fs::write(&path, input.to_string()).unwrap();

        let settings = commands::settings::load_recognition_settings(root).unwrap();
        assert_eq!(settings.noble_phantasm_detection_mode, mode);
        let output = serde_json::to_value(settings).unwrap();
        assert_eq!(output["noblePhantasmDetectionMode"], canonical);
        assert_eq!(output["supportCeThreshold"], 0.66);
        assert_eq!(output["verifySkillActivation"], true);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), input.to_string());
    }
}

#[test]
fn project_recognition_settings_round_trip_as_camel_case() {
    let json = serde_json::json!({
        "id": "abc",
        "name": "Project Settings",
        "recognitionSettings": {
            "supportCeThreshold": 0.66,
            "supportCeFullGateThreshold": 0.56,
            "supportMlbIconThreshold": 0.77,
            "supportBondIconThreshold": 0.78,
        },
    });
    let project: Project = serde_json::from_value(json).unwrap();
    let settings = project.recognition_settings.unwrap();
    assert_eq!(settings.support_ce_threshold, Some(0.66));
    assert_eq!(settings.support_ce_full_gate_threshold, Some(0.56));
    assert_eq!(settings.support_mlb_icon_threshold, Some(0.77));
    assert_eq!(settings.support_bond_icon_threshold, Some(0.78));

    let serialized = serde_json::to_value(&project).unwrap();
    assert_eq!(
        serialized["recognitionSettings"]["supportCeThreshold"],
        serde_json::json!(0.66)
    );
    assert_eq!(
        serialized["recognitionSettings"]["supportCeFullGateThreshold"],
        serde_json::json!(0.56)
    );
}

#[test]
fn project_recognition_settings_allows_partial_overrides() {
    let json = serde_json::json!({
        "id": "abc",
        "name": "Partial Project Settings",
        "recognitionSettings": {
            "supportCeThreshold": 0.66,
        },
    });
    let project: Project = serde_json::from_value(json).unwrap();
    let settings = project.recognition_settings.unwrap();
    assert_eq!(settings.support_ce_threshold, Some(0.66));
    assert_eq!(settings.support_ce_full_gate_threshold, None);
    assert_eq!(settings.support_mlb_icon_threshold, None);
    assert_eq!(settings.support_bond_icon_threshold, None);

    let serialized = serde_json::to_value(&project).unwrap();
    assert_eq!(
        serialized["recognitionSettings"]["supportCeThreshold"],
        serde_json::json!(0.66)
    );
    assert!(serialized["recognitionSettings"]
        .get("supportCeFullGateThreshold")
        .is_none());
}

#[test]
fn project_recognition_settings_allows_five_star_ce_drop_stop() {
    let json = serde_json::json!({
        "id": "abc",
        "name": "Drop Stop Project",
        "recognitionSettings": {
            "stopOnFiveStarCeDrop": true,
            "fiveStarCeDropTargetCount": 3,
        },
    });
    let project: Project = serde_json::from_value(json).unwrap();
    let settings = project.recognition_settings.unwrap();

    assert_eq!(settings.stop_on_five_star_ce_drop, Some(true));
    assert_eq!(settings.five_star_ce_drop_target_count, Some(3));

    let serialized = serde_json::to_value(&project).unwrap();
    assert_eq!(
        serialized["recognitionSettings"]["stopOnFiveStarCeDrop"],
        serde_json::json!(true)
    );
    assert_eq!(
        serialized["recognitionSettings"]["fiveStarCeDropTargetCount"],
        serde_json::json!(3)
    );
}

#[test]
fn normalize_project_defaults_enabled_five_star_ce_drop_target_to_one() {
    let mut project = new_project("Drop Stop".into(), false, GrandClass::Saber);
    project.recognition_settings = Some(ProjectRecognitionSettings {
        stop_on_five_star_ce_drop: Some(true),
        five_star_ce_drop_target_count: Some(0),
        ..ProjectRecognitionSettings::default()
    });

    let project = normalize_project(project);

    assert_eq!(
        project
            .recognition_settings
            .unwrap()
            .five_star_ce_drop_target_count,
        Some(1)
    );
}

#[test]
fn five_star_ce_drop_regions_cover_first_two_loot_rows() {
    let regions = runner::five_star_ce_drop_regions();

    assert_eq!(regions.len(), 14);
    assert!((regions[0].x - 0.160_934_895_833_333_34).abs() < 0.000_001);
    assert!((regions[0].y - 0.253_683_333_333_333_3).abs() < 0.000_001);
    assert!((regions[0].w - 0.050_518_75).abs() < 0.000_001);
    assert!((regions[0].h - 0.028_740_740_740_740_74).abs() < 0.000_001);
    assert!((regions[1].x - 0.268_226_562_5).abs() < 0.000_001);
    assert!((regions[7].y - 0.450_905_555_555_555_56).abs() < 0.000_001);
}

#[test]
fn five_star_ce_template_size_uses_stream_frame_dimensions() {
    assert_eq!(runner::five_star_ce_template_size(1920, 1080), (88, 20));
    assert_eq!(runner::five_star_ce_template_size(2560, 1440), (117, 27));
}

#[test]
fn five_star_ce_drop_stop_action_uses_cumulative_total() {
    let (total, action) = runner::five_star_ce_drop_stop_action(1, 1, 3);
    assert_eq!(total, 2);
    assert_eq!(action, runner::FiveStarCeDropStopAction::Continue);

    let (total, action) = runner::five_star_ce_drop_stop_action(total, 1, 3);
    assert_eq!(total, 3);
    assert_eq!(action, runner::FiveStarCeDropStopAction::Stop);
}

#[test]
fn battle_result_loot_screenshot_path_uses_debug_directory_and_sortable_name() {
    let root = PathBuf::from("/tmp/mash-app-data");
    let dir = runner::battle_result_loot_screenshot_dir_in_root(&root);
    let filename = runner::battle_result_loot_screenshot_filename(
        std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_781_234_567_890),
        2,
    );

    assert_eq!(dir, root.join("debug").join("loot-screenshots"));
    assert_eq!(filename, "loot-1781234567890-run0003.jpg");
}

#[test]
fn effective_recognition_settings_inherit_global_without_project_override() {
    let global = RecognitionSettings {
        command_code_mode: Default::default(),
        noble_phantasm_detection_mode: Card,
        support_ce_threshold: 0.61,
        support_ce_full_gate_threshold: 0.41,
        support_mlb_icon_threshold: 0.62,
        support_bond_icon_threshold: 0.63,
        stop_on_bond_level_up: true,
        stop_on_bond_max_level: false,
        auto_capture_bond_level_up: true,
        verify_skill_activation: true,
        enable_extra_class_filter: false,
        support_full_list_ocr_fallback: true,
        unknown_screen_timeout_count: 120,
        ap_recovery_confirm_wait_ms: 1_500,
        auto_friend_request: false,
    };

    let effective = commands::automation::effective_recognition_settings(global, None);

    assert_eq!(effective.support_ce_threshold, 0.61);
    assert_eq!(effective.support_ce_full_gate_threshold, 0.41);
    assert_eq!(effective.support_mlb_icon_threshold, 0.62);
    assert_eq!(effective.support_bond_icon_threshold, 0.63);
    assert!(effective.stop_on_bond_level_up);
    assert!(!effective.stop_on_bond_max_level);
    assert!(effective.auto_capture_bond_level_up);
    assert!(effective.verify_skill_activation);
    assert!(!effective.enable_extra_class_filter);
    assert!(effective.support_full_list_ocr_fallback);
    assert_eq!(effective.unknown_screen_timeout_count, 120);
    assert_eq!(effective.ap_recovery_confirm_wait_ms, 1_500);
    assert_eq!(effective.noble_phantasm_detection_mode, Card);
}

#[test]
fn effective_recognition_settings_use_project_override() {
    let global = RecognitionSettings {
        command_code_mode: Default::default(),
        noble_phantasm_detection_mode: GaugeBeforeAttack,
        support_ce_threshold: 0.61,
        support_ce_full_gate_threshold: 0.41,
        support_mlb_icon_threshold: 0.62,
        support_bond_icon_threshold: 0.63,
        stop_on_bond_level_up: false,
        stop_on_bond_max_level: true,
        auto_capture_bond_level_up: true,
        verify_skill_activation: true,
        enable_extra_class_filter: false,
        support_full_list_ocr_fallback: true,
        unknown_screen_timeout_count: 120,
        ap_recovery_confirm_wait_ms: 1_500,
        auto_friend_request: false,
    };
    let project = ProjectRecognitionSettings {
        support_ce_threshold: Some(0.66),
        support_ce_full_gate_threshold: None,
        support_mlb_icon_threshold: Some(0.77),
        support_bond_icon_threshold: None,
        verify_skill_activation: Some(false),
        enable_extra_class_filter: Some(true),
        ..ProjectRecognitionSettings::default()
    };

    let effective = commands::automation::effective_recognition_settings(global, Some(project));

    assert_eq!(effective.support_ce_threshold, 0.66);
    assert_eq!(effective.support_ce_full_gate_threshold, 0.41);
    assert_eq!(effective.support_mlb_icon_threshold, 0.77);
    assert_eq!(effective.support_bond_icon_threshold, 0.63);
    assert!(!effective.stop_on_bond_level_up);
    assert!(effective.stop_on_bond_max_level);
    assert!(effective.auto_capture_bond_level_up);
    assert!(!effective.verify_skill_activation);
    assert!(effective.enable_extra_class_filter);
    assert!(effective.support_full_list_ocr_fallback);
    assert_eq!(effective.unknown_screen_timeout_count, 120);
    assert_eq!(effective.ap_recovery_confirm_wait_ms, 1_500);
    assert_eq!(effective.noble_phantasm_detection_mode, GaugeBeforeAttack);
}
