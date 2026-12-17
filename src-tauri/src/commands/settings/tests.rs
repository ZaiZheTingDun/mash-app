use super::*;

#[test]
fn adb_selection_lifecycle_is_runtime_only() {
    let settings = AdbDeviceSettings {
        selected_adb_serial: Some("emulator-5554".into()),
        selection_revision: 42,
        selection_closing: true,
    };
    let json = serde_json::to_value(&settings).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "selectedAdbSerial": "emulator-5554" })
    );
    let loaded: AdbDeviceSettings = serde_json::from_value(json).unwrap();
    assert_eq!(loaded.selection_revision, 0);
    assert!(!loaded.selection_closing);
    assert_eq!(loaded.selected_adb_serial, settings.selected_adb_serial);
}

#[test]
fn support_ce_threshold_accepts_configured_range() {
    assert_eq!(normalize_support_ce_threshold(0.60).unwrap(), 0.60);
    assert_eq!(normalize_support_ce_threshold(0.70).unwrap(), 0.70);
    assert_eq!(normalize_support_ce_threshold(0.85).unwrap(), 0.85);
}

#[test]
fn support_ce_threshold_rejects_invalid_values() {
    assert!(normalize_support_ce_threshold(0.59).is_err());
    assert!(normalize_support_ce_threshold(0.86).is_err());
    assert!(normalize_support_ce_threshold(f64::NAN).is_err());
}

#[test]
fn support_icon_threshold_accepts_configured_range() {
    assert_eq!(
        normalize_support_icon_threshold(0.60, "满破图标阈值").unwrap(),
        0.60
    );
    assert_eq!(
        normalize_support_icon_threshold(0.70, "满破图标阈值").unwrap(),
        0.70
    );
    assert_eq!(
        normalize_support_icon_threshold(0.85, "满破图标阈值").unwrap(),
        0.85
    );
}

#[test]
fn support_icon_threshold_rejects_invalid_values() {
    assert!(normalize_support_icon_threshold(0.59, "牵绊图标阈值").is_err());
    assert!(normalize_support_icon_threshold(0.86, "牵绊图标阈值").is_err());
    assert!(normalize_support_icon_threshold(f64::NAN, "牵绊图标阈值").is_err());
}

#[test]
fn support_ce_full_gate_threshold_accepts_configured_range() {
    assert_eq!(
        normalize_support_ce_full_gate_threshold(0.40).unwrap(),
        0.40
    );
    assert_eq!(
        normalize_support_ce_full_gate_threshold(0.60).unwrap(),
        0.60
    );
    assert_eq!(
        normalize_support_ce_full_gate_threshold(0.70).unwrap(),
        0.70
    );
}

#[test]
fn support_ce_full_gate_threshold_rejects_invalid_values() {
    assert!(normalize_support_ce_full_gate_threshold(0.39).is_err());
    assert!(normalize_support_ce_full_gate_threshold(0.71).is_err());
    assert!(normalize_support_ce_full_gate_threshold(f64::NAN).is_err());
}

#[test]
fn recognition_settings_default_disables_bond_auto_stop() {
    let settings = RecognitionSettings::default();

    assert!(!settings.stop_on_bond_level_up);
    assert!(!settings.stop_on_bond_max_level);
    assert!(!settings.auto_capture_bond_level_up);
    assert!(!settings.verify_skill_activation);
    assert!(settings.enable_extra_class_filter);
    assert!(!settings.support_full_list_ocr_fallback);
    assert_eq!(
        settings.unknown_screen_timeout_count,
        UNKNOWN_SCREEN_TIMEOUT_COUNT_DEFAULT
    );
}

#[test]
fn recognition_settings_deserializes_legacy_json_with_bond_auto_stop_defaults() {
    let settings: RecognitionSettings = serde_json::from_value(serde_json::json!({
        "noblePhantasmDetectionMode": "card",
        "supportCeThreshold": 0.7,
        "supportCeFullGateThreshold": 0.6,
        "supportMlbIconThreshold": 0.7,
        "supportBondIconThreshold": 0.7
    }))
    .unwrap();

    assert!(!settings.stop_on_bond_level_up);
    assert!(!settings.stop_on_bond_max_level);
    assert!(!settings.auto_capture_bond_level_up);
    assert!(!settings.verify_skill_activation);
    assert!(settings.enable_extra_class_filter);
    assert!(!settings.support_full_list_ocr_fallback);
    assert_eq!(
        settings.unknown_screen_timeout_count,
        UNKNOWN_SCREEN_TIMEOUT_COUNT_DEFAULT
    );
}

#[test]
fn recognition_settings_round_trips_disabled_extra_class_filter() {
    let settings = RecognitionSettings {
        enable_extra_class_filter: false,
        ..RecognitionSettings::default()
    };

    let serialized = serde_json::to_value(settings).unwrap();
    assert_eq!(
        serialized["enableExtraClassFilter"],
        serde_json::json!(false)
    );

    let restored: RecognitionSettings = serde_json::from_value(serialized).unwrap();
    assert!(!restored.enable_extra_class_filter);
}

#[test]
fn recognition_settings_round_trips_full_list_support_ocr_fallback() {
    let settings = RecognitionSettings {
        support_full_list_ocr_fallback: true,
        ..RecognitionSettings::default()
    };

    let serialized = serde_json::to_value(settings).unwrap();
    assert_eq!(
        serialized["supportFullListOcrFallback"],
        serde_json::json!(true)
    );

    let restored: RecognitionSettings = serde_json::from_value(serialized).unwrap();
    assert!(restored.support_full_list_ocr_fallback);
}

#[test]
fn unknown_screen_timeout_count_accepts_configured_range() {
    assert_eq!(
        normalize_unknown_screen_timeout_count(UNKNOWN_SCREEN_TIMEOUT_COUNT_MIN, "识别超时次数")
            .unwrap(),
        UNKNOWN_SCREEN_TIMEOUT_COUNT_MIN
    );
    assert_eq!(
        normalize_unknown_screen_timeout_count(UNKNOWN_SCREEN_TIMEOUT_COUNT_MAX, "识别超时次数")
            .unwrap(),
        UNKNOWN_SCREEN_TIMEOUT_COUNT_MAX
    );
    assert_eq!(
        normalize_unknown_screen_timeout_count(
            UNKNOWN_SCREEN_TIMEOUT_COUNT_UNLIMITED,
            "识别超时次数"
        )
        .unwrap(),
        UNKNOWN_SCREEN_TIMEOUT_COUNT_UNLIMITED
    );
}

#[test]
fn unknown_screen_timeout_count_rejects_values_outside_range() {
    assert!(normalize_unknown_screen_timeout_count(0, "识别超时次数").is_err());
    assert!(normalize_unknown_screen_timeout_count(
        UNKNOWN_SCREEN_TIMEOUT_COUNT_MAX + 1,
        "识别超时次数"
    )
    .is_err());
}

#[test]
fn generic_timeout_update_keeps_state_unchanged_when_persistence_fails() {
    let state = Mutex::new(RecognitionSettings::default());

    let result = update_persisted_state(
        &state,
        |settings| settings.unknown_screen_timeout_count = 200,
        |_| Err("write failed".to_string()),
    );

    assert_eq!(result.unwrap_err(), "write failed");
    assert_eq!(
        state.lock().unwrap().unknown_screen_timeout_count,
        UNKNOWN_SCREEN_TIMEOUT_COUNT_DEFAULT
    );
}

#[test]
fn generic_setting_update_publishes_persisted_state() {
    let state = Mutex::new(RecognitionSettings::default());

    let result = update_persisted_state(
        &state,
        |settings| settings.unknown_screen_timeout_count = 200,
        |_| Ok(()),
    )
    .unwrap();

    assert_eq!(result.unknown_screen_timeout_count, 200);
    assert_eq!(state.lock().unwrap().unknown_screen_timeout_count, 200);
}

#[test]
fn generic_setting_update_keeps_memory_unchanged_when_persistence_fails() {
    let state = Mutex::new(RecognitionSettings::default());

    let result = update_persisted_state(
        &state,
        |settings| settings.verify_skill_activation = true,
        |_| Err("write failed".to_string()),
    );

    assert_eq!(result.unwrap_err(), "write failed");
    assert!(!state.lock().unwrap().verify_skill_activation);
}

#[test]
fn adb_device_settings_migrates_legacy_bluestack_setting() {
    let settings = adb_device_settings_from_value(&serde_json::json!({
        "useBluestack": true,
    }));

    assert_eq!(
        settings.selected_adb_serial.as_deref(),
        Some(BLUESTACKS_SERIAL)
    );
}

#[test]
fn adb_device_settings_prefers_selected_serial_over_legacy_flag() {
    let settings = adb_device_settings_from_value(&serde_json::json!({
        "useBluestack": true,
        "selectedAdbSerial": " emulator-5554 ",
    }));

    assert_eq!(
        settings.selected_adb_serial.as_deref(),
        Some("emulator-5554")
    );
}

#[test]
fn enabling_bond_max_auto_stop_disables_level_up_auto_stop() {
    let mut settings = RecognitionSettings {
        stop_on_bond_level_up: true,
        ..RecognitionSettings::default()
    };

    apply_stop_on_bond_max_level(&mut settings, true);

    assert!(!settings.stop_on_bond_level_up);
    assert!(settings.stop_on_bond_max_level);
}

#[test]
fn disabling_bond_level_up_auto_stop_does_not_affect_max_auto_stop() {
    let mut settings = RecognitionSettings {
        stop_on_bond_level_up: true,
        stop_on_bond_max_level: true,
        ..RecognitionSettings::default()
    };

    apply_stop_on_bond_level_up(&mut settings, false);

    assert!(!settings.stop_on_bond_level_up);
    assert!(settings.stop_on_bond_max_level);
}

#[test]
fn loading_normalizes_bond_max_auto_stop_to_disable_level_up() {
    let settings = RecognitionSettings {
        stop_on_bond_level_up: true,
        stop_on_bond_max_level: true,
        ..RecognitionSettings::default()
    };
    let normalized = RecognitionSettings {
        stop_on_bond_level_up: settings.stop_on_bond_level_up && !settings.stop_on_bond_max_level,
        ..settings
    };

    assert!(!normalized.stop_on_bond_level_up);
    assert!(normalized.stop_on_bond_max_level);
}

#[test]
fn ap_recovery_wait_defaults_for_legacy_settings_and_round_trips_milliseconds() {
    let legacy: RecognitionSettings = serde_json::from_value(serde_json::json!({})).unwrap();
    assert_eq!(legacy.ap_recovery_confirm_wait_ms, 1_000);
    assert_eq!(
        RecognitionSettings::default().ap_recovery_confirm_wait_ms,
        1_000
    );
    let settings = RecognitionSettings {
        ap_recovery_confirm_wait_ms: 1_750,
        ..legacy
    };
    let json = serde_json::to_value(settings).unwrap();
    assert_eq!(json["apRecoveryConfirmWaitMs"], 1_750);
    let restored: RecognitionSettings = serde_json::from_value(json).unwrap();
    assert_eq!(restored.ap_recovery_confirm_wait_ms, 1_750);
}

#[test]
fn ap_recovery_wait_requires_at_least_500_ms_and_rejects_excessive_waits() {
    for value in [500, 1_000, 1_750, AP_RECOVERY_CONFIRM_WAIT_MS_MAX] {
        assert_eq!(normalize_ap_recovery_confirm_wait_ms(value).unwrap(), value);
    }
    for value in [0, 1, 499] {
        assert!(normalize_ap_recovery_confirm_wait_ms(value).is_err());
    }
    assert!(normalize_ap_recovery_confirm_wait_ms(AP_RECOVERY_CONFIRM_WAIT_MS_MAX + 1).is_err());
    for value in [serde_json::json!(-1), serde_json::json!(1.5)] {
        assert!(
            serde_json::from_value::<RecognitionSettings>(serde_json::json!({
                "apRecoveryConfirmWaitMs": value
            }))
            .is_err()
        );
    }
}

#[test]
fn update_notes_show_only_versions_after_the_installed_version_through_the_target() {
    let history = serde_json::json!({
        "0.35.0": "未来版本",
        "0.34.0": "目标版本的重复记录",
        "0.33.0": "较新的中间版本",
        "0.32.0": "较旧的中间版本",
        "0.31.0": "当前版本",
        "0.30.0": "更早版本"
    });

    assert_eq!(
        update_notes::format_update_notes("0.31.0", "0.34.0", Some("目标版本"), &history)
            .as_deref(),
        Some("v0.34.0\n\n目标版本\n\nv0.33.0\n\n较新的中间版本\n\nv0.32.0\n\n较旧的中间版本")
    );
    assert_eq!(
        update_notes::format_update_notes("0.33.0", "0.34.0", Some("目标版本"), &history)
            .as_deref(),
        Some("目标版本")
    );
}

#[test]
fn update_notes_keep_valid_history_and_fall_back_for_older_feeds() {
    let history = serde_json::json!({
        "0.34.0-beta.2": "之前的 Beta",
        "0.34.0-beta.10": "中间 Beta",
        "0.34.0-beta.11": false,
        "0.34.0": "未来正式版",
        "unknown": "无效版本"
    });

    assert_eq!(
        update_notes::format_update_notes(
            "0.34.0-beta.2",
            "0.34.0-beta.12",
            Some("Mash 0.34.0-beta.12"),
            &history,
        )
        .as_deref(),
        Some("v0.34.0-beta.10\n\n中间 Beta")
    );
    assert_eq!(
        update_notes::format_update_notes(
            "0.31.0",
            "0.34.0",
            Some("旧清单中的目标版本"),
            &serde_json::Value::Null,
        )
        .as_deref(),
        Some("旧清单中的目标版本")
    );
}

#[test]
fn command_code_mode_is_strict_for_legacy_and_isolated_between_profiles() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    std::fs::write(a.path().join("recognition_settings.json"), "{}").unwrap();
    assert_eq!(load_recognition_settings(a.path()).unwrap().command_code_mode, CommandCodeMode::Strict);
    let preferred = RecognitionSettings { command_code_mode: CommandCodeMode::Prefer, ..Default::default() };
    write_json_atomic(&a.path().join("recognition_settings.json"), &preferred, "识别设置").unwrap();
    assert_eq!(load_recognition_settings(a.path()).unwrap().command_code_mode, CommandCodeMode::Prefer);
    assert_eq!(load_recognition_settings(b.path()).unwrap().command_code_mode, CommandCodeMode::Strict);
}
