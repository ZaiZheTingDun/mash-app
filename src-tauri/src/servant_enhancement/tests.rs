use super::runner::{
    ascension_wait_done, card_status_from_ocr, classify_screen, current_level_from_result,
    decide_main_action, enhance_progress, face_template_rect, filter_class_point,
    filter_rarity_point, grail_filter_rarity, grail_wait_done, main_shows_empty_selection,
    level_reached_cap, parse_bare_level, read_level_from_ocr, recommends_no_material,
    relative_rect, resolve_current_level_reads, resolve_level_reuse, text_point, wait_outcome,
    CardLevelStatus, CurrentLevelRead, EnhanceProgress, EntryOutcome, LevelResolution, MainAction,
    Screen, SelectionFailure, SelectionOutcome, SelectionProgress, WaitFailure,
    CARD_LEVEL_STRIP, ENHANCE_MENU_SCROLL_DOWN_FROM, ENHANCE_MENU_SCROLL_DOWN_TO,
    ENHANCE_MENU_SCROLL_TOP_FROM, ENHANCE_MENU_SCROLL_TOP_TO, GRAIL_MENU_ENTRY_REGION,
    GRAIL_SELECT_FILTERED_THRESHOLD, SERVANT_FACE_MATCH_CROP, TWO_EXP_FACE_MATCH_CROP,
    UPPER_FACE_MATCH_CROP,
};
use crate::screen::{EnhancementCurrentLevelResult, NormRect, OcrFragment, OcrRegionResult};
use super::*;

#[test]
fn current_level_consensus_requires_two_matching_valid_reads() {
    for level in [1, 37, 90, 150] {
        assert_eq!(resolve_current_level_reads(Ok(level), Ok(level)), Ok(level));
    }
    assert!(resolve_current_level_reads(Ok(37), Ok(38)).unwrap_err().contains("不一致"));
    assert!(resolve_current_level_reads(Err("未找到数字".into()), Ok(37))
        .unwrap_err()
        .contains("不稳定"));
    assert!(resolve_current_level_reads(Err("模型失败".into()), Err("超时".into()))
        .unwrap_err()
        .contains("两次均未识别"));
}

#[test]
fn current_level_result_requires_found_value_inside_bounds() {
    let result = |found, current, text: &str, fail_reason| EnhancementCurrentLevelResult {
        found,
        current,
        max: None,
        text: text.into(),
        fail_reason,
    };
    assert_eq!(current_level_from_result(result(true, Some(37), "37", None)), Ok(37));
    assert!(current_level_from_result(result(false, Some(37), "37/40", Some("ambiguous".into())))
        .unwrap_err()
        .contains("ambiguous"));
    assert!(current_level_from_result(result(true, None, "", None)).is_err());
    for level in [0, 151] {
        assert!(current_level_from_result(result(true, Some(level), "", None)).is_err());
    }
}

#[test]
fn flow_stage_values_round_trip_for_the_debug_panel() {
    for (stage, name) in [
        (ServantEnhancementFlowStage::Full, "full"),
        (ServantEnhancementFlowStage::SelectServant, "selectServant"),
        (ServantEnhancementFlowStage::EnhanceToCap, "enhanceToCap"),
        (ServantEnhancementFlowStage::AscensionOrGrail, "ascensionOrGrail"),
    ] {
        assert_eq!(serde_json::to_value(stage).unwrap(), serde_json::json!(name));
        assert_eq!(
            serde_json::from_value::<ServantEnhancementFlowStage>(serde_json::json!(name)).unwrap(),
            stage
        );
        assert!(!stage.label().is_empty());
    }
    assert_eq!(
        ServantEnhancementFlowStage::default(),
        ServantEnhancementFlowStage::Full
    );
}

#[test]
fn level_reuse_prefers_the_last_confirmed_reading_over_giving_up() {
    assert_eq!(
        resolve_level_reuse(CurrentLevelRead::Confirmed(37), Some(114)),
        LevelResolution::Confirmed(37)
    );
    // A dimmed or overlaid frame falls back to the level this entry already
    // confirmed instead of spending a retry; the caller re-reads next round.
    assert_eq!(
        resolve_level_reuse(CurrentLevelRead::Unknown("slash_not_found".into()), Some(114)),
        LevelResolution::Reused {
            level: 114,
            reason: "slash_not_found".into()
        }
    );
    assert_eq!(
        resolve_level_reuse(CurrentLevelRead::Unknown("slash_not_found".into()), None),
        LevelResolution::Unknown("slash_not_found".into())
    );
    assert_eq!(
        resolve_level_reuse(CurrentLevelRead::Cancelled, Some(114)),
        LevelResolution::Cancelled
    );
}

#[test]
fn enhancement_wait_reports_progress_changes_and_a_stall() {
    const LIMIT: u64 = 20_000;
    // A changed level finishes the wait and refreshes the recorded level.
    assert_eq!(
        enhance_progress(114, &CurrentLevelRead::Confirmed(115), 0, LIMIT, 0, false),
        EnhanceProgress::Advanced(115)
    );
    // Nothing changed yet: keep waiting inside the settle window.
    assert_eq!(
        enhance_progress(114, &CurrentLevelRead::Confirmed(114), 0, LIMIT, 0, false),
        EnhanceProgress::Waiting
    );
    assert_eq!(
        enhance_progress(114, &CurrentLevelRead::Confirmed(114), 1_000, LIMIT, 1_000, false),
        EnhanceProgress::Waiting
    );
    // One batch of EXP cards can move only the EXP bar. Once the game has shown
    // the dialog/animation/result and is back on the old level, the attempt is
    // finished immediately; without that evidence the settle window decides.
    assert_eq!(
        enhance_progress(114, &CurrentLevelRead::Confirmed(114), 0, LIMIT, 500, true),
        EnhanceProgress::Waiting
    );
    assert_eq!(
        enhance_progress(114, &CurrentLevelRead::Confirmed(114), 0, LIMIT, 1_000, true),
        EnhanceProgress::FinishedWithoutChange
    );
    // Without that evidence the longer window guards the "wait started after
    // the game already returned" case.
    assert_eq!(
        enhance_progress(114, &CurrentLevelRead::Confirmed(114), 0, LIMIT, 1_000, false),
        EnhanceProgress::Waiting
    );
    assert_eq!(
        enhance_progress(114, &CurrentLevelRead::Confirmed(114), 0, LIMIT, 5_000, false),
        EnhanceProgress::FinishedWithoutChange
    );
    // The outer stall bound still reports an unverifiable result when the level
    // never settles into that window.
    assert_eq!(
        enhance_progress(114, &CurrentLevelRead::Confirmed(114), LIMIT, LIMIT, 0, false),
        EnhanceProgress::Unverifiable("强化结果无法确认：主界面等级仍为 Lv.114".into())
    );
    // An unreadable level is reused, so it keeps waiting until the stall bound.
    assert_eq!(
        enhance_progress(
            114,
            &CurrentLevelRead::Unknown("slash_not_found".into()),
            5_000,
            LIMIT,
            0,
            true
        ),
        EnhanceProgress::Waiting
    );
    assert_eq!(
        enhance_progress(
            114,
            &CurrentLevelRead::Unknown("slash_not_found".into()),
            LIMIT,
            LIMIT,
            0,
            false
        ),
        EnhanceProgress::Unverifiable("强化结果无法确认：slash_not_found".into())
    );
    assert_eq!(
        enhance_progress(114, &CurrentLevelRead::Cancelled, LIMIT, LIMIT, 0, false),
        EnhanceProgress::Cancelled
    );
}

#[test]
fn unverifiable_result_skips_only_the_current_servant() {
    assert_eq!(
        wait_outcome(WaitFailure::Unverifiable(
            "强化结果无法确认：slash_not_found".into()
        )),
        Ok(EntryOutcome::Skipped(
            "强化结果无法确认：slash_not_found".into()
        ))
    );
    assert_eq!(
        wait_outcome(WaitFailure::Fatal("等级识别命令失败".into())),
        Err("等级识别命令失败".into())
    );
}

#[test]
fn grail_and_ascension_need_the_servant_to_reach_its_current_cap() {
    // 118/120: still room to enhance, so the dim button must not route to the
    // grail (that is the reported regression).
    assert!(!level_reached_cap(118, Some(120)));
    // At the displayed cap the route is allowed.
    assert!(level_reached_cap(116, Some(116)));
    assert!(level_reached_cap(120, Some(120)));
    // A stale reading above the cap still counts as capped.
    assert!(level_reached_cap(121, Some(120)));
    // Unknown cap keeps the previous text-driven behaviour.
    assert!(level_reached_cap(118, None));
}

#[test]
fn recommend_empty_message_is_recognised_from_the_ocr_strip() {
    // Exactly what the game shows instead of selecting materials when no EXP
    // material is left; the runner closes the message and stops the queue.
    assert!(recommends_no_material(
        "未发现符合条件的从者（经验值）。请变更种类、稀有度之后再度尝试。"
    ));
    // A partially read line still identifies the message.
    assert!(recommends_no_material("请变更种类、稀有度之后再度尝试。"));
    assert!(!recommends_no_material("自动配置关"));
    assert!(!recommends_no_material("推荐素材选择"));
    assert!(!recommends_no_material(""));
}

#[test]
fn main_action_uses_level_then_brightness_and_routes_without_material_inference() {
    assert_eq!(decide_main_action(80, 80, false, true, false, false), MainAction::Complete);
    assert_eq!(decide_main_action(37, 80, true, true, true, true), MainAction::Enhance);
    assert_eq!(decide_main_action(37, 80, false, false, true, false), MainAction::Grail);
    assert_eq!(decide_main_action(37, 80, false, false, false, true), MainAction::Ascension);
    assert_eq!(decide_main_action(40, 80, false, true, false, true), MainAction::Ascension);
    assert_eq!(decide_main_action(80, 100, false, true, true, false), MainAction::Grail);
    assert_eq!(decide_main_action(37, 80, false, false, false, false), MainAction::Recommend);
    assert_eq!(decide_main_action(37, 80, false, true, false, false), MainAction::SkipUnlitButton);
}

#[test]
fn ascension_wait_stops_on_the_post_ascension_page_instead_of_polling_forever() {
    // A successful ascension returns to the 灵基再临 page with the raised cap,
    // `未达到可灵基再临的等级` and a dim 强化 button; the direct ascension wait
    // must end there so the runner taps 前往强化从者.
    assert!(ascension_wait_done(
        Screen::Ascension,
        "未达到可灵基再临的等级",
        false,
        false
    ));
    assert!(ascension_wait_done(Screen::Ascension, "无法进行灵基再临", true, true));
    // Non-OCR fallback: the confirmation/animation/result was seen and the page
    // came back still with a dim 强化 button.
    assert!(ascension_wait_done(Screen::Ascension, "", true, true));
    // The still pre-ascension page (bright button) and a frame captured under
    // the confirmation scrim must not end the wait early.
    assert!(!ascension_wait_done(Screen::Ascension, "", true, false));
    assert!(!ascension_wait_done(Screen::Ascension, "", false, true));
    assert!(!ascension_wait_done(Screen::Grail, "", true, true));
    assert!(!ascension_wait_done(Screen::Unknown, "", true, true));
}

#[test]
fn transfer_page_button_is_located_from_its_label() {
    // The final ascension's post page has no readable level message and can
    // move its `前往强化从者` button; the runner locates the label itself.
    let fragments = vec![
        OcrFragment {
            text: "灵基再临结果".into(),
            region: NormRect { x: 0.17, y: 0.13, w: 0.16, h: 0.03 },
            ocr_confidence: 0.99,
        },
        OcrFragment {
            text: "前往强化从者".into(),
            region: NormRect { x: 0.77, y: 0.38, w: 0.14, h: 0.04 },
            ocr_confidence: 0.97,
        },
        OcrFragment {
            text: "前往强化从者".into(),
            region: NormRect { x: 0.0, y: 0.0, w: 0.10, h: 0.03 },
            ocr_confidence: 0.40,
        },
    ];
    let point = text_point(&fragments, "前往强化从者").unwrap();
    assert!((point.x - 0.84).abs() < 1e-9, "x: {}", point.x);
    assert!((point.y - 0.40).abs() < 1e-9, "y: {}", point.y);
    // Unrelated labels and low-confidence noise must not move the tap.
    assert!(text_point(&fragments, "前往灵基再临").is_none());
    assert!(text_point(&fragments[2..], "前往强化从者").is_none());
    assert!(text_point(&fragments, "").is_none());
}

#[test]
fn grail_wait_stops_on_the_post_grail_page_instead_of_tapping_forever() {
    // Result/Main keep ending the wait immediately (enhancement result page).
    for screen in [Screen::Result, Screen::Main] {
        assert!(grail_wait_done(screen, "", false, false));
    }
    // A successful grail returns to the 圣杯转临 page, which reports
    // `尚未达到圣杯转临所需的等级`; the widened message strip reads it in full,
    // so the wait ends there and the caller taps 前往强化从者.
    assert!(grail_wait_done(
        Screen::Grail,
        "尚未达到圣杯转临所需的等级",
        false,
        false
    ));
    assert!(grail_wait_done(
        Screen::Grail,
        "无法进行圣杯转临",
        false,
        false
    ));
    // Fallback that does not depend on OCR: the confirmation dialog was seen
    // and the page came back settled with a dim 强化 button.
    assert!(grail_wait_done(Screen::Grail, "", true, true));
    // The initial 圣杯转临 page (bright button, dialog not seen yet) and a
    // frame captured mid-animation must not end the wait early.
    assert!(!grail_wait_done(Screen::Grail, "", false, true));
    assert!(!grail_wait_done(Screen::Grail, "", true, false));
    assert!(!grail_wait_done(Screen::GrailConfirm, "", true, true));
    assert!(!grail_wait_done(Screen::Ascension, "", true, true));
    assert!(!grail_wait_done(Screen::Unknown, "", true, true));
}

#[test]
fn enhancement_message_strip_covers_the_longest_cn_message() {
    // `尚未达到圣杯转临所需的等级` measured on a CN 1920×1080 grail page
    // (level 94/96, the state left behind by a successful grail) spans
    // x 0.310..0.570 / y 0.167..0.208. The old 0.25-wide crop ended at
    // x 0.54, lost the trailing 级 and never matched the phrase.
    let strip = crate::servant_enhancement::runner::ENHANCEMENT_MESSAGE_STRIP;
    assert!(strip.x <= 0.310, "left edge clips the message: {strip:?}");
    assert!(
        strip.x + strip.w >= 0.570,
        "right edge clips the message: {strip:?}"
    );
    assert!(strip.y <= 0.167, "top edge clips the message: {strip:?}");
    assert!(
        strip.y + strip.h >= 0.208,
        "bottom edge clips the message: {strip:?}"
    );
}

#[test]
fn selection_results_preserve_cancellation_and_real_scroll_count() {
    assert_eq!(SelectionOutcome::Selected.entry_outcome("黄飞虎"), None);
    assert_eq!(
        SelectionOutcome::TargetReached { current: 120 }.entry_outcome("黄飞虎"),
        None
    );
    assert_eq!(
        SelectionOutcome::Failed("未能通过圣杯转临入口选中目标".into())
            .entry_outcome("黄飞虎"),
        Some(EntryOutcome::Skipped(
            "未能通过圣杯转临入口选中目标".into()
        ))
    );
    assert_eq!(
        SelectionOutcome::Cancelled.entry_outcome("黄飞虎"),
        Some(EntryOutcome::Cancelled)
    );
    for (reason, label) in [
        (SelectionFailure::ScrollLimit, "达到列表滑动上限"),
        (SelectionFailure::NavigationLimit, "达到选择页面导航上限"),
        (SelectionFailure::UnknownLimit, "连续多次无法识别选择画面"),
    ] {
        let Some(EntryOutcome::Skipped(message)) =
            (SelectionOutcome::NotFound { reason, scrolls: 4 }).entry_outcome("黄飞虎")
        else {
            panic!("selection failure must retain its skip reason");
        };
        assert!(message.contains(label), "{message}");
        assert!(message.contains("实际滑动 4 次"), "{message}");
        assert!(!message.contains("60"), "{message}");
    }
}

#[test]
fn selection_unknown_limit_requires_consecutive_unrecognized_screens() {
    let mut progress = SelectionProgress::default();
    for _ in 0..16 {
        assert_eq!(progress.observe_screen(Screen::Unknown), None);
    }
    assert_eq!(progress.observe_screen(Screen::Select), None);
    for _ in 0..16 {
        assert_eq!(progress.observe_screen(Screen::Unknown), None);
    }
    assert_eq!(
        progress.observe_screen(Screen::Unknown),
        Some(SelectionOutcome::NotFound {
            reason: SelectionFailure::UnknownLimit,
            scrolls: 0,
        })
    );
}

#[test]
fn selection_scroll_limit_counts_completed_swipes_and_preserves_other_exit_causes() {
    let mut progress = SelectionProgress::default();
    assert_eq!(progress.next_scroll(), Some(1));
    // Planning/rechecking a swipe does not count it as completed.
    assert_eq!(progress.next_scroll(), Some(1));
    for scroll in 1..=60 {
        assert_eq!(progress.next_scroll(), Some(scroll));
        progress.record_scroll();
        if scroll == 4 {
            assert_eq!(
                progress.failure(SelectionFailure::NavigationLimit),
                SelectionOutcome::NotFound {
                    reason: SelectionFailure::NavigationLimit,
                    scrolls: 4,
                }
            );
        }
    }
    assert_eq!(progress.next_scroll(), None);
    assert_eq!(
        progress.failure(SelectionFailure::ScrollLimit),
        SelectionOutcome::NotFound { reason: SelectionFailure::ScrollLimit, scrolls: 60 }
    );
}

#[test]
fn natural_caps_follow_rarity() {
    assert_eq!(natural_max_for_rarity(5), 90);
    assert_eq!(natural_max_for_rarity(4), 80);
    assert_eq!(natural_max_for_rarity(3), 70);
    assert_eq!(natural_max_for_rarity(2), 65);
    assert_eq!(natural_max_for_rarity(1), 60);
    assert_eq!(natural_max_for_rarity(0), 60);
}

#[test]
fn levels_are_clamped_to_supported_range() {
    assert_eq!(normalize_level(0), 1);
    assert_eq!(normalize_level(1), 1);
    assert_eq!(normalize_level(90), 90);
    assert_eq!(normalize_level(120), 120);
    assert_eq!(normalize_level(121), 120);
}

#[test]
fn lifecycle_transitions_are_guarded() {
    use super::ServantEnhancementLifecycleEvent;
    use super::ServantEnhancementRunnerState;

    let started = servant_enhancement_lifecycle_transition(
        ServantEnhancementRunnerState::Starting,
        ServantEnhancementLifecycleEvent::WorkerStarted,
    );
    assert!(started.accepted);
    assert_eq!(started.next, ServantEnhancementRunnerState::Running);

    let finished = servant_enhancement_lifecycle_transition(
        ServantEnhancementRunnerState::Running,
        ServantEnhancementLifecycleEvent::Finished,
    );
    assert!(finished.accepted);
    assert_eq!(finished.next, ServantEnhancementRunnerState::Finished);

    let stopped = servant_enhancement_lifecycle_transition(
        ServantEnhancementRunnerState::Running,
        ServantEnhancementLifecycleEvent::StopRequested,
    );
    assert!(stopped.accepted);
    assert_eq!(stopped.next, ServantEnhancementRunnerState::Finished);

    let failed = servant_enhancement_lifecycle_transition(
        ServantEnhancementRunnerState::Running,
        ServantEnhancementLifecycleEvent::Failed {
            message: "no device".into(),
        },
    );
    assert!(failed.accepted);
    assert_eq!(
        failed.next,
        ServantEnhancementRunnerState::Error {
            message: "no device".into()
        }
    );

    let ignored = servant_enhancement_lifecycle_transition(
        ServantEnhancementRunnerState::Idle,
        ServantEnhancementLifecycleEvent::WorkerStarted,
    );
    assert!(!ignored.accepted);
    assert_eq!(ignored.next, ServantEnhancementRunnerState::Idle);
}

#[test]
fn entry_terminal_states_are_terminal_only_after_completion_skip_or_failure() {
    assert!(!EntryStatus::Pending.is_terminal());
    assert!(!EntryStatus::Running.is_terminal());
    assert!(EntryStatus::Completed.is_terminal());
    assert!(EntryStatus::Skipped.is_terminal());
    assert!(EntryStatus::Failed.is_terminal());
}

#[test]
fn entry_state_starts_pending_and_copies_settings() {
    let entry = ServantEnhancementEntry {
        id: "entry-1".into(),
        servant_id: 100100,
        variant_key: "100100:1".into(),
        name_cn: "阿尔托莉雅·Caster".into(),
        class_name: "caster".into(),
        rarity: 5,
        target_level: 100,
        two_exp: true,
        face_key: Some("face_servant_3".into()),
        enabled: true,
    };
    let state = ServantEnhancementEntryState::from_entry(&entry);
    assert_eq!(state.status, EntryStatus::Pending);
    assert_eq!(state.target_level, 100);
    assert!(state.two_exp);
    assert_eq!(state.face_key.as_deref(), Some("face_servant_3"));
    assert!(state.enabled);
    assert_eq!(state.current_level, None);
    assert!(state.message.is_empty());
}

fn queue_entry(id: &str, enabled: bool) -> ServantEnhancementEntry {
    ServantEnhancementEntry {
        id: id.into(),
        servant_id: 100100,
        variant_key: "100100:1".into(),
        name_cn: "阿尔托莉雅·Caster".into(),
        class_name: "caster".into(),
        rarity: 5,
        target_level: 90,
        two_exp: false,
        face_key: None,
        enabled,
    }
}

#[test]
fn queue_file_migrates_legacy_entries_into_a_default_config() {
    let entry = queue_entry("entry-1", true);
    let raw = serde_json::to_string(&vec![entry.clone()]).unwrap();
    let store = ServantEnhancementQueueStore::from_json(&raw).unwrap();

    assert!(store.auto_disable_on_skip());
    let state = store.state();
    assert_eq!(state.configs.len(), 1);
    assert_eq!(state.configs[0].name, "默认配置");
    assert_eq!(state.active_config_id, state.configs[0].id);
    assert_eq!(store.entries().len(), 1);
    assert_eq!(store.entries()[0], entry);
}

#[test]
fn queue_configs_keep_independent_entries() {
    let mut store = ServantEnhancementQueueStore::default();
    let first_id = store.state().active_config_id;
    store.entries_mut().push(queue_entry("entry-1", true));

    store.create_config("  日服小号 ".into()).unwrap();
    let second_id = store.state().active_config_id;
    assert_ne!(first_id, second_id);
    assert_eq!(store.state().configs.len(), 2);
    assert_eq!(store.state().configs[1].name, "日服小号");
    assert!(store.entries().is_empty());
    store.entries_mut().push(queue_entry("entry-2", true));

    store.select_config(&first_id).unwrap();
    assert_eq!(store.entries()[0].id, "entry-1");
    store.rename_config(&second_id, "账号B".into()).unwrap();
    assert_eq!(store.state().configs[1].name, "账号B");
    assert!(store.create_config("账号B".into()).is_err());
    assert!(store.rename_config(&second_id, "默认配置".into()).is_err());
    assert!(store.create_config("   ".into()).is_err());
    assert!(store.select_config("missing").is_err());
    assert!(store.rename_config("missing", "X".into()).is_err());

    store.delete_config(&second_id).unwrap();
    assert_eq!(store.state().configs.len(), 1);
    assert_eq!(store.state().active_config_id, first_id);
    assert!(store.delete_config(&first_id).is_err());

    store.create_config("账号C".into()).unwrap();
    let third_id = store.state().active_config_id;
    store.delete_config(&third_id).unwrap();
    assert_eq!(store.state().active_config_id, first_id);
}

#[test]
fn skipped_entries_are_disabled_only_when_the_setting_is_on() {
    let mut store = ServantEnhancementQueueStore::default();
    store.entries_mut().push(queue_entry("entry-1", true));

    store.set_auto_disable_on_skip(false);
    assert!(!store.auto_disable_skipped_entry("entry-1"));
    assert!(store.entries()[0].enabled);

    store.set_auto_disable_on_skip(true);
    assert!(store.auto_disable_skipped_entry("entry-1"));
    assert!(!store.entries()[0].enabled);
    // Already disabled and unknown entries are left alone.
    assert!(!store.auto_disable_skipped_entry("entry-1"));
    assert!(!store.auto_disable_skipped_entry("missing"));
}

#[test]
fn queue_file_round_trips_configs_and_camel_case_state() {
    let mut store = ServantEnhancementQueueStore::default();
    let first_id = store.state().active_config_id;
    store.entries_mut().push(queue_entry("entry-1", true));
    store.create_config("账号B".into()).unwrap();
    store.select_config(&first_id).unwrap();
    store.set_auto_disable_on_skip(false);

    let json = serde_json::to_string(&store.to_file()).unwrap();
    let restored = ServantEnhancementQueueStore::from_json(&json).unwrap();
    assert_eq!(
        restored.state().active_config_id,
        store.state().active_config_id
    );
    assert_eq!(restored.entries(), store.entries());
    assert_eq!(restored.state().configs.len(), 2);
    assert!(!restored.auto_disable_on_skip());

    let value = serde_json::to_value(store.state()).unwrap();
    assert_eq!(value["configs"][0]["name"], "默认配置");
    assert_eq!(
        value["activeConfigId"],
        store.state().active_config_id.as_str()
    );
    assert_eq!(value["autoDisableOnSkip"], false);
    assert!(value["entries"].is_array());
}

#[test]
fn queue_file_defaults_to_auto_disable_on_skip() {
    let raw = r#"{"configs":[{"id":"config-1","name":"A","entries":[]}]}"#;
    let store = ServantEnhancementQueueStore::from_json(raw).unwrap();

    assert!(store.auto_disable_on_skip());
    assert_eq!(store.state().active_config_id, "config-1");

    let raw = r#"{"configs":[]}"#;
    let store = ServantEnhancementQueueStore::from_json(raw).unwrap();
    assert_eq!(store.state().configs.len(), 1);
    assert!(store.auto_disable_on_skip());
}

#[test]
fn cn_screens_are_classified_from_ocr_text() {
    assert_eq!(classify_screen("推荐素材选择 将自动选择符合条件的所持从者（经验值）"), Screen::Recommend);
    assert_eq!(classify_screen("圣杯转临 是否进行「圣杯转临」？ 取消 决定"), Screen::GrailConfirm);
    assert_eq!(classify_screen("圣杯转临结果 圣杯转临所必需的道具 强化"), Screen::Grail);
    assert_eq!(classify_screen("灵基再临结果 灵基再临必要道具 强化"), Screen::Ascension);
    assert_eq!(classify_screen("已到达等级上限 请点击游戏界面"), Screen::Result);
    assert_eq!(classify_screen("筛选设定 仅在列表中显示选择的项目 稀有度 职阶 决定"), Screen::Filter);
    assert_eq!(classify_screen("从者强化 包含★3以上的素材！ 是否进行强化合成？ 取消 决定"), Screen::EnhanceConfirm);
    assert_eq!(
        classify_screen(
            "请选择希望进行圣杯转临的从者 只有完成了最终再临，且等级成长至最高的从者才可进行圣杯转临。 持有从者 等级顺序"
        ),
        Screen::GrailSelect
    );
    assert_eq!(classify_screen("请选择想要强化的从者 持有从者 378/1000 等级顺序"), Screen::Select);
    assert_eq!(classify_screen("强化用素材 请选择想在强化时使用的卡牌"), Screen::Main);
    assert_eq!(classify_screen("从者技能强化 概念礼装强化&进化"), Screen::EnhanceMenu);
    // The strengthen submenu can rest at the bottom; the upper entries are
    // off-screen then, so the lower ones must identify it too.
    assert_eq!(classify_screen("圣杯转临 灵衣开放 职阶星图分值"), Screen::EnhanceMenu);
    assert_eq!(classify_screen("个人空间 召唤 商店 强化"), Screen::HomeOpen);
    assert_eq!(classify_screen("通知 活动报酬 菜单"), Screen::HomeClosed);
    assert_eq!(classify_screen("无法识别的画面"), Screen::Unknown);
}

#[test]
fn card_status_reads_level_and_max_banner_separately() {
    assert_eq!(
        card_status_from_ocr(
            "等级120/120",
            &["等级&强化".to_string(), "达到最大".to_string()]
        ),
        CardLevelStatus {
            maxed: true,
            current: Some(120)
        }
    );
    assert_eq!(
        card_status_from_ocr("120/120", &["可以强化".to_string()]),
        CardLevelStatus {
            maxed: false,
            current: Some(120)
        }
    );
    // Full-width glyphs from OCR still normalize to an ASCII level pair.
    assert_eq!(
        card_status_from_ocr(
            "等级１２０/１２０",
            &["等级＆强化".to_string(), "达到最大".to_string()]
        ),
        CardLevelStatus {
            maxed: true,
            current: Some(120)
        }
    );
    assert_eq!(
        card_status_from_ocr("", &[]),
        CardLevelStatus {
            maxed: false,
            current: None
        }
    );
}

#[test]
fn face_template_rect_restores_card_art_from_a_crop_match() {
    let center = (0.5, 0.5);
    let template = face_template_rect(
        (1920, 1080),
        (167, 167),
        center,
        UPPER_FACE_MATCH_CROP,
    )
    .unwrap();
    let width = 167.0 / 1920.0;
    let height = 167.0 / 1080.0;
    assert!((template.w - width).abs() < 1e-9);
    assert!((template.h - height).abs() < 1e-9);
    assert!(
        (template.x - (center.0 - (UPPER_FACE_MATCH_CROP.x + UPPER_FACE_MATCH_CROP.w / 2.0) * width))
            .abs()
            < 1e-9
    );
    assert!(
        (template.y - (center.1 - (UPPER_FACE_MATCH_CROP.y + UPPER_FACE_MATCH_CROP.h / 2.0) * height))
            .abs()
            < 1e-9
    );

    let level = relative_rect(template, CARD_LEVEL_STRIP);
    assert!((level.w - CARD_LEVEL_STRIP.w * width).abs() < 1e-9);
    assert!((level.h - CARD_LEVEL_STRIP.h * height).abs() < 1e-9);
    assert!(face_template_rect((0, 1080), (167, 167), center, UPPER_FACE_MATCH_CROP).is_none());
    assert!(face_template_rect((1920, 1080), (167, 167), (f64::NAN, 0.5), UPPER_FACE_MATCH_CROP).is_none());
}

#[test]
fn enhance_menu_scroll_gestures_start_inside_the_right_side_list() {
    // The character art occupies the left side; dragging at x=0.50 does not
    // scroll the strengthen submenu at all.
    for point in [
        ENHANCE_MENU_SCROLL_TOP_FROM,
        ENHANCE_MENU_SCROLL_TOP_TO,
        ENHANCE_MENU_SCROLL_DOWN_FROM,
        ENHANCE_MENU_SCROLL_DOWN_TO,
    ] {
        assert!(point.x >= 0.55 && point.x <= 0.95, "{point:?}");
        assert!(point.y >= 0.20 && point.y <= 0.90, "{point:?}");
    }
    assert!(ENHANCE_MENU_SCROLL_DOWN_FROM.y > ENHANCE_MENU_SCROLL_DOWN_TO.y);
    assert!(ENHANCE_MENU_SCROLL_TOP_FROM.y < ENHANCE_MENU_SCROLL_TOP_TO.y);
}

#[test]
fn grail_menu_probe_reaches_the_bottom_of_the_scrolled_list() {
    // The row can rest just above the bottom edge while the list continues to
    // scroll; a probe ending at y=0.88 missed it in production.
    assert!(GRAIL_MENU_ENTRY_REGION.y + GRAIL_MENU_ENTRY_REGION.h >= 0.97);
    assert!(GRAIL_MENU_ENTRY_REGION.y <= 0.12);
}

#[test]
fn grail_filtered_match_threshold_rejects_the_observed_false_positive() {
    // A wrong card at 0.644 was clicked when the target was below the first
    // screen; the real target matches around 0.97.
    assert!(GRAIL_SELECT_FILTERED_THRESHOLD > 0.644);
    assert!(GRAIL_SELECT_FILTERED_THRESHOLD < 0.972);
}

#[test]
fn grail_picker_uses_the_shifted_rarity_for_shielder() {
    let mut target = ServantEnhancementTarget {
        entry_id: "1".into(),
        servant_id: 1,
        variant_key: "1".into(),
        name_cn: "玛修".into(),
        class_name: "Shielder".into(),
        rarity: 4,
        target_level: 90,
        two_exp: false,
        face_key: None,
        face_template_paths: Vec::new(),
    };
    assert_eq!(grail_filter_rarity(&target), 5);
    target.class_name = "Caster".into();
    assert_eq!(grail_filter_rarity(&target), 4);
    target.class_name = "盾兵".into();
    assert_eq!(grail_filter_rarity(&target), 5);
}

#[test]
fn level_pair_parser_validates_cn_levels() {
    for (text, expected) in [
        ("等级 1 / 40", (1, 40)),
        ("等级90/90", (90, 90)),
        ("等级 100 / 120", (100, 120)),
        ("120/120", (120, 120)),
        ("等级1/1 等级1/1 等级 40 / 50", (40, 50)),
        ("1/40 1/40", (1, 40)),
    ] {
        assert_eq!(parse_bare_level(text), Some(expected), "{text}");
    }
    for text in [
        "等级 50 / 40", "等级1/1", "等级 7 / 528",
        "0/40", "1/151", "等级 HP75 ATK90", "等级1\nHP40",
        "1/40,000", "1/40.5", "1,1/40", "1/40/50",
    ] {
        assert_eq!(parse_bare_level(text), None, "{text}");
    }
}

#[test]
fn empty_main_page_is_detected_before_reselect() {
    assert!(main_shows_empty_selection("请先选择想要强化的从者"));
    assert!(main_shows_empty_selection("点击选择 想要强化的从者"));
    assert!(!main_shows_empty_selection("请点击「强化」按钮 强化结果 等级 1 / 40"));
    assert!(!main_shows_empty_selection("重新选择从者 强化结果 等级 40 / 40"));
}

#[test]
fn cn_anchor_template_is_full_width_at_reference_scale() {
    // The grid inference uses the anchor's left edge as the card's left edge.
    // A text-only crop shifts every cell right; the CN template must span the
    // full bottom bar and be authored at the 2560 reference width.
    let png = include_bytes!("../../resources/servers/cn/templates/text_servant_avatar_bottom_line.png");
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    assert!(width > 200, "anchor template must span the card width, got {width}");
    assert!(height < 60, "anchor template should stay a bottom-line strip, got {height}");
}

#[test]
fn zero_star_target_skips_the_rarity_row_but_keeps_the_class_filter() {
    // Angra Mainyu is 0★ and the filter dialog only has 1-5★ radios, so the
    // runner must not abandon the class filter for him (previously the whole
    // filter was skipped and the unfiltered list had to be scrolled).
    assert!(filter_rarity_point(0).is_none());
    for rarity in 1..=5 {
        assert!(filter_rarity_point(rarity).is_some(), "rarity {rarity}");
    }
    assert!(filter_rarity_point(6).is_none());
    // His class radio still exists, so the filtered list stays short.
    assert!(filter_class_point("avenger").is_some());
}

#[test]
fn filter_class_point_accepts_catalog_class_names() {
    assert!(filter_class_point("Rider").is_some());
    assert!(filter_class_point("saber").is_some());
    assert!(filter_class_point("骑兵").is_some());
    assert!(filter_class_point("MoonCancer").is_some());
    let spaced = filter_class_point("Moon Cancer").expect("Moon Cancer class");
    let compact = filter_class_point("MoonCancer").expect("MoonCancer class");
    assert_eq!((spaced.x, spaced.y), (compact.x, compact.y));
    assert!(filter_class_point("unknown").is_none());
}

#[test]
fn bare_level_parser_handles_level_region_without_label() {
    assert_eq!(parse_bare_level("1 / 40"), Some((1, 40)));
    assert_eq!(parse_bare_level("1/40"), Some((1, 40)));
    assert_eq!(parse_bare_level("等级 1 / 40"), Some((1, 40)));
    assert_eq!(parse_bare_level("强化 0/1,000"), None);
    assert_eq!(parse_bare_level("等级1/1 等级1/1"), None);
    assert_eq!(parse_bare_level("37/40 1/40"), None);
    assert_eq!(parse_bare_level("7 / 528"), None);
}

fn level_ocr(fragments: Vec<(&str, f64, f64, f64, f64)>) -> OcrRegionResult {
    OcrRegionResult {
        full_text: fragments.iter().map(|f| f.0).collect::<Vec<_>>().join("\n"),
        fragments: fragments
            .into_iter()
            .map(|(text, x, y, w, h)| OcrFragment {
                text: text.into(),
                region: NormRect { x, y, w, h },
                ocr_confidence: 0.99,
            })
            .collect(),
    }
}

#[test]
fn current_level_uses_position_and_preserves_fragment_boundaries() {
    let ocr = level_ocr(vec![
        ("等级1/1", 0.34, 0.27, 0.03, 0.02),
        ("等级提升!90/90", 0.65, 0.63, 0.15, 0.06),
        ("1/40", 0.35, 0.63, 0.10, 0.06),
        ("1234", 0.50, 0.73, 0.06, 0.04),
    ]);
    assert_eq!(read_level_from_ocr(&ocr), Some((1, 40)));
    let only_preview = level_ocr(vec![("等级90/90", 0.65, 0.63, 0.15, 0.06)]);
    assert_eq!(read_level_from_ocr(&only_preview), None);
    let text_without_position = OcrRegionResult {
        full_text: "等级90/90".into(), fragments: vec![],
    };
    assert_eq!(read_level_from_ocr(&text_without_position), None);
}

#[test]
fn current_level_accepts_full_width_digits_and_bbox_edge_overlap() {
    let ocr = level_ocr(vec![("等级 １／４０", 0.305, 0.60, 0.15, 0.11)]);
    assert_eq!(read_level_from_ocr(&ocr), Some((1, 40)));
}

#[test]
fn current_level_joins_split_boxes_only_on_the_same_row() {
    let ocr = level_ocr(vec![
        ("40", 0.40, 0.63, 0.05, 0.06),
        ("等级", 0.305, 0.635, 0.045, 0.05),
        ("40/", 0.35, 0.63, 0.06, 0.06),
    ]);
    assert_eq!(read_level_from_ocr(&ocr), Some((40, 40)));
    let split = level_ocr(vec![
        ("40", 0.40, 0.63, 0.05, 0.06),
        ("/", 0.39, 0.63, 0.01, 0.06),
        ("1", 0.37, 0.63, 0.015, 0.06),
    ]);
    assert_eq!(read_level_from_ocr(&split), Some((1, 40)));
    let different_rows = level_ocr(vec![
        ("1", 0.37, 0.615, 0.02, 0.025),
        ("/40", 0.39, 0.675, 0.05, 0.025),
    ]);
    assert_eq!(read_level_from_ocr(&different_rows), None);
}

#[test]
fn current_level_rejects_conflicts_and_invalid_pairs() {
    for text in ["0/40", "41/40", "1/1", "1/151", "1/40,000", "1/40.5", "401 40"] {
        assert_eq!(read_level_from_ocr(&level_ocr(vec![(text, 0.35, 0.63, 0.10, 0.06)])), None, "{text}");
    }
    let duplicates = level_ocr(vec![
        ("1/40", 0.35, 0.63, 0.10, 0.06),
        ("1/40", 0.35, 0.63, 0.10, 0.06),
    ]);
    assert_eq!(read_level_from_ocr(&duplicates), Some((1, 40)));
    let conflicts = level_ocr(vec![
        ("1/40", 0.35, 0.63, 0.10, 0.06),
        ("2/40", 0.35, 0.63, 0.10, 0.06),
    ]);
    assert_eq!(read_level_from_ocr(&conflicts), None);
}

#[test]
fn current_level_rejects_truncated_numbers_in_adjacent_boxes() {
    let prefix = level_ocr(vec![
        ("10", 0.35, 0.63, 0.025, 0.06),
        ("1/120", 0.38, 0.63, 0.07, 0.06),
    ]);
    assert_eq!(read_level_from_ocr(&prefix), None);
    let suffix = level_ocr(vec![
        ("10/12", 0.35, 0.63, 0.07, 0.06),
        ("0", 0.425, 0.63, 0.015, 0.06),
    ]);
    assert_eq!(read_level_from_ocr(&suffix), None);
    let split_current = level_ocr(vec![
        ("1", 0.35, 0.63, 0.01, 0.06),
        ("2", 0.365, 0.63, 0.01, 0.06),
        ("/", 0.38, 0.63, 0.01, 0.06),
        ("40", 0.395, 0.63, 0.04, 0.06),
    ]);
    assert_eq!(read_level_from_ocr(&split_current), None);
    let split_in_one_box = level_ocr(vec![("1 2 / 40", 0.35, 0.63, 0.10, 0.06)]);
    assert_eq!(read_level_from_ocr(&split_in_one_box), None);
    let split_cap = level_ocr(vec![
        ("1/", 0.35, 0.63, 0.025, 0.06),
        ("40", 0.38, 0.63, 0.025, 0.06),
        ("0", 0.41, 0.63, 0.01, 0.06),
    ]);
    assert_eq!(read_level_from_ocr(&split_cap), None);
}

#[test]
fn post_enhancement_checks_use_current_level_instead_of_preview() {
    let before = level_ocr(vec![
        ("1/40", 0.35, 0.63, 0.10, 0.06),
        ("40/40", 0.70, 0.63, 0.10, 0.06),
    ]);
    let preview_changed = level_ocr(vec![
        ("1/40", 0.35, 0.63, 0.10, 0.06),
        ("39/40", 0.70, 0.63, 0.10, 0.06),
    ]);
    let after = level_ocr(vec![("2/40", 0.35, 0.63, 0.10, 0.06)]);
    assert_eq!(read_level_from_ocr(&before), read_level_from_ocr(&preview_changed));
    assert_ne!(read_level_from_ocr(&before), read_level_from_ocr(&after));
}

#[test]
fn cn_screenshot_ocr_responses_read_levels_at_both_resolutions() {
    #[derive(serde::Deserialize)]
    struct Case {
        screenshot: String,
        width: u32,
        expected: (u32, u32),
        full: OcrRegionResult,
        crop: OcrRegionResult,
    }
    // PP-OCRv6 responses from the saved CN main-screen samples, including
    // selected materials, the right-hand preview and capped/uncapped levels.
    let cases: Vec<Case> = serde_json::from_str(include_str!("fixtures/level_ocr_cn.json")).unwrap();
    assert_eq!(cases.len(), 8);
    for case in cases {
        if case.expected == (40, 40) {
            // The crop OCR reads 401 + 40; never invent the missing slash.
            assert_eq!(read_level_from_ocr(&case.crop), None);
        }
        let level = read_level_from_ocr(&case.full).or_else(|| read_level_from_ocr(&case.crop));
        assert_eq!(level, Some(case.expected), "{} at {}px", case.screenshot, case.width);
    }
}

#[test]
fn two_exp_crop_reads_only_the_clean_bottom_left_corner() {
    // The 2EXP badge spans roughly the middle 60px of a ~194px card (y 0.33-0.69
    // in cell space). The crop must stay clear of it on both axes so no badge
    // pixel reaches cv2.matchTemplate.
    let crop = TWO_EXP_FACE_MATCH_CROP;
    assert_eq!(crop.x, 0.0, "crop must start at the card's left edge");
    assert!(crop.y >= 0.60, "crop must sit below the badge band");
    assert!(crop.y + crop.h <= 1.0, "crop must stay inside the template");
    assert!(crop.w <= 0.50, "crop must stay left of the card centre");
    assert!(crop.w * crop.h <= 0.15, "crop should be a corner, not the whole card");
    assert_ne!(
        (crop.x, crop.y, crop.w, crop.h),
        (
            SERVANT_FACE_MATCH_CROP.x,
            SERVANT_FACE_MATCH_CROP.y,
            SERVANT_FACE_MATCH_CROP.w,
            SERVANT_FACE_MATCH_CROP.h,
        ),
        "2EXP matching must not fall back to the badge-covered centre band"
    );
}

#[test]
fn cn_servant_list_region_stays_on_the_card_grid() {
    // Calibrated against a live capture: the region must start below the
    // header bar (`持有从者` / `筛选` / `等级顺序`), stop at the last card's
    // right edge (not the scrollbar/right panel), and include the partially
    // visible bottom row.
    let region = crate::servant_enhancement::runner::SERVANT_LIST_REGION;
    assert!((0.04..=0.06).contains(&region.x), "left edge: {region:?}");
    assert!(
        (region.x + region.w - 0.785).abs() < 0.02,
        "right edge: {region:?}"
    );
    assert!((0.20..=0.24).contains(&region.y), "top edge: {region:?}");
    assert!(region.y + region.h >= 0.99, "bottom edge: {region:?}");
}
