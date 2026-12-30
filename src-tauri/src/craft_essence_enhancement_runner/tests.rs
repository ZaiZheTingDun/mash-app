use super::*;
use crate::automation_control::test_support::{element, Rig};
use crate::device_operation::AutomationKind;
use crate::screen::ReadCraftEssenceMainTargetResult;
use serde_json::Value;

pub(crate) fn screen_elements(found: &[&str]) -> Vec<Value> {
    PROBES
        .iter()
        .map(|probe| probe.key)
        .map(|key| element(found.contains(&key)))
        .collect()
}

pub(super) fn ce_cell(
    level: u32,
    cap: u32,
    rarity: u8,
    limit_breaks: u8,
    locked: bool,
    fingerprint: &str,
) -> CraftEssenceGridCell {
    CraftEssenceGridCell {
        row: 0,
        col: 0,
        region: NormRect {
            x: 0.1,
            y: 0.2,
            w: 0.09,
            h: 0.18,
        },
        level: Some(level),
        level_cap: Some(cap),
        rarity: Some(rarity),
        limit_breaks: Some(limit_breaks),
        locked,
        lock_score: if locked { 0.95 } else { 0.25 },
        level_text: format!("{level}/{cap}"),
        level_confidence: 0.8,
        art_fingerprint: fingerprint.into(),
        current_target: false,
        same_as_target: false,
        same_as_target_score: 0.0,
        valid: true,
    }
}

#[test]
fn classifies_main_status_combinations() {
    for (extra, selected, ready) in [
        (vec!["element_enhancement_new"], false, false),
        (vec![], true, false),
        (
            vec!["element_enhancement_new", "button_enhancement_ready"],
            false,
            true,
        ),
        (vec!["button_enhancement_ready"], true, true),
    ] {
        let mut keys = vec!["icon_enhancement_result", "element_enhancement_ce_stripe"];
        keys.extend(extra);
        assert_eq!(
            classify_screen(&ProbeSnapshot::from_keys(&keys)),
            Screen::Main {
                target_selected: selected,
                ready,
            }
        );
    }
}

#[test]
fn reconciles_material_counter_before_selecting_or_committing() {
    assert_eq!(
        material_counter_decision(0, 0, false),
        MaterialCounterDecision::Confirmed
    );
    assert_eq!(
        material_counter_decision(0, 17, false),
        MaterialCounterDecision::ClearAutomaticSelection
    );
    assert_eq!(
        material_counter_decision(5, 5, false),
        MaterialCounterDecision::Confirmed
    );
    assert_eq!(
        material_counter_decision(7, 6, true),
        MaterialCounterDecision::AcceptLevelMax
    );
    assert_eq!(
        material_counter_decision(7, 6, false),
        MaterialCounterDecision::Mismatch
    );
    assert_eq!(
        material_counter_decision(5, 17, true),
        MaterialCounterDecision::Mismatch
    );
}

#[test]
fn level_max_requires_both_ocr_fragments_and_an_allowed_stage() {
    assert!(material_level_max_text_detected(
        "等级达到\n等级达到\n最大值\n最大值"
    ));
    assert!(!material_level_max_text_detected("等级1/15\n等级提升"));
    assert!(!material_accepts_level_max(StrategyStage::PacketSelected));
    assert!(material_accepts_level_max(
        StrategyStage::BombSelectedForFeed
    ));
    assert!(!material_accepts_level_max(StrategyStage::BombBaseSelected));
}

#[test]
fn distinguishes_target_material_and_dialog_states() {
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "button_enhancement_ce_select_ce_mark",
            "button_enhancement_ce_lock_mode_active",
        ])),
        Screen::CraftEssenceLockMode
    );
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "button_enhancement_ce_select_ce_mark"
        ])),
        Screen::CraftEssenceSelect { descending: false }
    );
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "button_enhancement_ce_select_ce_mark",
            "button_enhancement_ce_clean_all_select"
        ])),
        Screen::MaterialSelect
    );
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "button_enhancement_ce_select_ce_mark",
            "dialog_enhancement_ce_filter",
            "button_enhancement_ce_filter_init"
        ])),
        Screen::FilterDialog
    );
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "button_enhancement_ce_select_ce_mark",
            "dialog_enhancement_ce_order"
        ])),
        Screen::OrderDialog
    );
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "icon_enhancement_result",
            "element_enhancement_ce_stripe",
            "dialog_enhancement_ce_recommend_material",
            "dialog_enhancement_ce_recommend_empty"
        ])),
        Screen::RecommendMaterialEmptyDialog
    );
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "icon_enhancement_result",
            "element_enhancement_ce_stripe",
            "dialog_enhancement_ce_recommend_material"
        ])),
        Screen::RecommendMaterialDialog
    );
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "icon_enhancement_result",
            "element_enhancement_ce_stripe",
            "button_enhancement_ready",
            "dialog_enhancement_ce_confirm",
            "dialog_enhancement_ce_enhanced_material_warning"
        ])),
        Screen::EnhancedMaterialWarningDialog
    );
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "icon_enhancement_result",
            "element_enhancement_ce_stripe",
            "button_enhancement_ready",
            "dialog_enhancement_ce_confirm"
        ])),
        Screen::EnhancementConfirmDialog
    );
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "icon_enhancement_result",
            "element_enhancement_ce_stripe",
            "dialog_enhancement_ce_confirm_compact"
        ])),
        Screen::EnhancementConfirmDialog
    );
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "icon_enhancement_result",
            "element_enhancement_ce_stripe",
            "text_exp_overflow",
            "element_enhancement_ce_success"
        ])),
        Screen::ExpOverflowDialog
    );
    assert_eq!(
        classify_screen(&ProbeSnapshot::from_keys(&[
            "icon_enhancement_result",
            "element_enhancement_ce_stripe",
            "element_enhancement_ce_success"
        ])),
        Screen::EnhancementSuccess
    );
}

#[test]
fn lifecycle_covers_start_finish_stop_and_failure() {
    let running = lifecycle_transition(
        CraftEssenceEnhancementRunnerState::Starting,
        LifecycleEvent::WorkerStarted,
    );
    assert_eq!(running, CraftEssenceEnhancementRunnerState::Running);
    assert_eq!(
        lifecycle_transition(running.clone(), LifecycleEvent::Finished),
        CraftEssenceEnhancementRunnerState::Finished
    );
    assert_eq!(
        lifecycle_transition(running, LifecycleEvent::StopRequested),
        CraftEssenceEnhancementRunnerState::Idle
    );
    assert_eq!(
        lifecycle_transition(
            CraftEssenceEnhancementRunnerState::Idle,
            LifecycleEvent::Failed {
                message: "boom".into()
            }
        ),
        CraftEssenceEnhancementRunnerState::Error {
            message: "boom".into()
        }
    );
}

#[test]
fn restored_task_reports_its_strategy_with_status_and_errors_for_its_profile() {
    let kind = AutomationKind::CraftEssenceEnhancement;
    let (_, rig) = Rig::new(kind);
    let publisher = crate::automation_protocol::ControlPublisher::default();
    let handle = CraftEssenceEnhancementRunnerHandle::starting(
        CraftEssenceEnhancementMode::Fast,
        publisher.bind(kind, rig.control.clone()),
    );
    let worker_state = handle.state.clone();
    let other = CraftEssenceEnhancementRunnerHandle::new_idle();
    let read = || serde_json::to_value(handle.snapshot()).unwrap();
    assert_eq!(
        read(),
        serde_json::json!({"status": "starting", "mode": "fast"})
    );
    *worker_state.lock().unwrap() = CraftEssenceEnhancementRunnerState::Running;
    assert_eq!(
        read(),
        serde_json::json!({"status": "running", "mode": "fast"})
    );
    assert_eq!(
        serde_json::to_value(other.snapshot()).unwrap(),
        serde_json::json!({"status": "idle", "mode": "qpEfficient"})
    );
    *worker_state.lock().unwrap() = CraftEssenceEnhancementRunnerState::Error {
        message: "识别失败".into(),
    };
    assert_eq!(
        read(),
        serde_json::json!({"status": "error", "mode": "fast", "message": "识别失败"})
    );
}

#[test]
fn only_cn_server_is_supported() {
    assert!(server_supported(Server::Cn));
    assert!(!server_supported(Server::Jp));
}

#[test]
fn automation_modes_deserialize_to_the_two_bomb_strategies() {
    assert_eq!(
        serde_json::from_str::<CraftEssenceEnhancementMode>("\"qpEfficient\"").unwrap(),
        CraftEssenceEnhancementMode::QpEfficient
    );
    assert_eq!(
        serde_json::from_str::<CraftEssenceEnhancementMode>("\"fast\"").unwrap(),
        CraftEssenceEnhancementMode::Fast
    );
    assert!(serde_json::from_str::<CraftEssenceEnhancementMode>("\"feedBombs\"").is_err());
    assert_eq!(
        stage_after_bomb_selection(CraftEssenceEnhancementMode::QpEfficient),
        StrategyStage::BombSelected
    );
    assert_eq!(
        stage_after_bomb_selection(CraftEssenceEnhancementMode::Fast),
        StrategyStage::FastAutoFeedPending
    );
    assert_eq!(
        exhausted_bomb_search(
            CraftEssenceEnhancementMode::QpEfficient,
            StrategyStage::SelectBomb
        ),
        BombSearchAction::BuildBase,
        "both strategies must create a new max-limit-break base when no bomb exists"
    );
    assert_eq!(
        recommend_profile_for_mode(CraftEssenceEnhancementMode::Fast),
        RecommendMaterialProfile::OneAndTwoStar
    );
}

#[test]
fn bomb_policy_uses_first_safe_candidate_from_game_sorted_order() {
    let cells = vec![
        ce_cell(44, 50, 1, 4, true, "bomb-a"),
        ce_cell(49, 50, 1, 4, false, "unlocked"),
        ce_cell(11, 55, 2, 4, true, "two-star"),
        ce_cell(46, 50, 1, 4, true, "bomb-b"),
        ce_cell(50, 50, 1, 4, true, "finished"),
    ];

    let selected = choose_incomplete_bomb(&cells).unwrap();
    assert_eq!(selected.level, Some(44));
    assert_eq!(selected.art_fingerprint, "bomb-a");
    assert!(!is_incomplete_locked_bomb(&cells[1]));
    assert!(!is_incomplete_locked_bomb(&cells[2]));
    assert!(!is_incomplete_locked_bomb(&cells[4]));
    assert!(is_complete_locked_bomb(&cells[4]));
}

#[test]
fn packet_policy_requires_two_unlocked_one_star_base_copies() {
    let cells = vec![
        ce_cell(1, 10, 1, 0, false, "single"),
        ce_cell(1, 10, 1, 0, false, "pair"),
        ce_cell(1, 10, 1, 0, false, "pair"),
        ce_cell(1, 15, 2, 0, false, "two-star"),
        ce_cell(1, 10, 1, 0, true, "locked-pair"),
        ce_cell(1, 10, 1, 0, false, "locked-pair"),
    ];

    let selected = choose_packet_base(&cells).unwrap();
    assert_eq!(selected.art_fingerprint, "pair");
    assert!(is_raw_food(&cells[0]));
    assert!(is_raw_food(&cells[3]));
    assert!(!is_raw_food(&cells[4]));
    assert!(is_packet(&ce_cell(8, 20, 1, 1, false, "packet")));
    assert!(is_packet(&ce_cell(13, 50, 1, 4, false, "packet-mlb")));
    assert!(is_packet(&ce_cell(11, 30, 1, 2, false, "packet-two-break")));
    assert!(!is_packet(&ce_cell(8, 20, 1, 1, true, "locked")));
    assert!(!is_packet(&ce_cell(10, 10, 1, 0, false, "raw")));
}

#[test]
fn new_bomb_returns_to_the_selected_copy_before_and_after_locking() {
    let art = "c1f1b5a9b0b5e467";
    let mut selected = ce_cell(6, 50, 1, 4, false, "c1f1b5a9b0b5e477");
    selected.col = 1;
    selected.current_target = true;
    let mut cards = [
        ce_cell(40, 50, 1, 4, false, "353555d353535656"),
        selected,
        ce_cell(1, 10, 1, 0, false, art),
    ];
    let base = find_new_bomb_base(&cards, art, false).unwrap();
    assert_eq!(base.col, 1);
    assert!(find_new_bomb_base(&cards, art, true).is_none());

    // Even an identical copy earlier in the list must not replace the active target.
    cards[0].art_fingerprint = art.into();
    assert_eq!(find_new_bomb_base(&cards, art, false).unwrap().col, 1);
    cards[1].locked = true;
    assert!(find_new_bomb_base(&cards, art, false).is_none());
    cards[0].locked = true;
    let locked = find_new_bomb_base(&cards, art, true).unwrap();
    assert_eq!(locked.col, 1);
    let point = target_selection_point(locked);
    assert_eq!(
        (point.x, point.y),
        (TARGET_LIST_CLOSE_BUTTON.x, TARGET_LIST_CLOSE_BUTTON.y)
    );

    cards[1].current_target = false;
    let point = target_selection_point(&cards[1]);
    assert!((point.x - 0.145).abs() < 1e-6);
    assert!((point.y - 0.29).abs() < 1e-6);
}

#[test]
fn locked_base_closes_the_list_and_reopens_only_from_main() {
    use StrategyStage::{ExitBombBaseLockMode, RecheckLockedBombBase};
    let mut base = ce_cell(6, 50, 1, 4, false, "21aaed4d4c4cccd4");
    base.col = 1;
    base.current_target = true;
    let mut cells = [ce_cell(40, 50, 1, 4, true, "353555d353535656"), base];
    assert!(verified_lock_close_button(&cells, Some(0), Some(1)).is_none());
    cells[1].locked = true;
    let close = verified_lock_close_button(&cells, Some(0), Some(1)).unwrap();
    assert_eq!(close.to_physical(1920, 1080), (76, 64));

    let list = Screen::CraftEssenceSelect { descending: true };
    for stale in [Screen::CraftEssenceLockMode, list] {
        assert_eq!(
            lock_exit_action(ExitBombBaseLockMode, stale, 0),
            Some(LockExitAction::Wait)
        );
    }
    for target_selected in [true, false] {
        let main = Screen::Main {
            target_selected,
            ready: true,
        };
        assert_eq!(
            lock_exit_action(ExitBombBaseLockMode, main, 1),
            Some(LockExitAction::Reopen { target_selected })
        );
        assert_eq!(
            lock_exit_action(RecheckLockedBombBase, main, 0),
            Some(LockExitAction::Wait)
        );
    }
    assert_eq!(lock_exit_action(RecheckLockedBombBase, list, 0), None);
    let selected = find_new_bomb_base(&cells, "21aaed4d4c4cccd4", true).unwrap();
    assert_eq!(
        target_selection_point(selected).to_physical(1920, 1080),
        (76, 64)
    );
}

#[test]
fn lock_exit_does_not_toggle_cards_or_bypass_unexpected_lock_mode() {
    use StrategyStage::*;
    let lock = Screen::CraftEssenceLockMode;
    assert_eq!(lock_exit_action(SelectBomb, lock, 0), None);
    assert_eq!(lock_exit_action(RecheckLockedBombBase, lock, 0), None);
    assert_eq!(
        lock_exit_action(ExitBombBaseLockMode, lock, 5),
        Some(LockExitAction::Stop)
    );
    let main = Screen::Main {
        target_selected: true,
        ready: true,
    };
    let actions = (0..=5)
        .filter_map(|waits| lock_exit_action(RecheckLockedBombBase, main, waits))
        .collect::<Vec<_>>();
    assert_eq!(
        actions
            .iter()
            .filter(|action| matches!(action, LockExitAction::Reopen { .. }))
            .count(),
        1
    );
    assert_eq!(actions.last(), Some(&LockExitAction::Stop));
}

#[test]
fn remove_button_alone_cannot_authorize_locking_or_material_selection() {
    let mut card = ce_cell(1, 10, 1, 0, false, "base");
    card.current_target = true;
    assert!(!is_raw_food(&card));
    assert!(find_new_bomb_base(&[card.clone()], "base", false).is_none());
    card.level = Some(6);
    card.level_cap = Some(50);
    card.limit_breaks = Some(4);
    assert!(!is_packet(&card));
    assert!(find_new_bomb_base(&[card.clone()], "other", false).is_none());
    card.valid = false;
    assert!(find_new_bomb_base(&[card], "base", false).is_none());
}

#[test]
fn bomb_base_policy_requires_five_unlocked_same_art_copies() {
    let near_fingerprints = [
        "353555d353535656",
        "3535555353535656",
        "353555535b535656",
        "3535555353535656",
        "353555d353535656",
    ];
    let mut cells = near_fingerprints[..4]
        .iter()
        .map(|fingerprint| ce_cell(1, 10, 1, 0, false, fingerprint))
        .collect::<Vec<_>>();
    assert!(choose_bomb_base(&cells).is_none());

    cells.push(ce_cell(1, 10, 1, 0, false, near_fingerprints[4]));
    let selected = choose_bomb_base(&cells).unwrap();
    assert!(same_art_fingerprint(
        &selected.art_fingerprint,
        near_fingerprints[2]
    ));
    assert!(!same_art_fingerprint(
        &selected.art_fingerprint,
        "ffffffffffffffff"
    ));

    let mut locked = ce_cell(1, 10, 1, 0, true, "base");
    locked.row = 2;
    locked.col = 3;
    assert!(!is_verified_locked_bomb_base(&locked, Some(2), Some(3)));
    let mut finished = ce_cell(6, 50, 1, 4, true, "base");
    finished.row = 2;
    finished.col = 3;
    assert!(is_verified_locked_bomb_base(&finished, Some(2), Some(3)));
    assert!(!is_verified_locked_bomb_base(&finished, Some(2), Some(4)));
}

#[test]
fn packet_material_plan_selects_exactly_one_same_copy_and_nothing_else() {
    let mut same = ce_cell(1, 10, 1, 0, false, "packet");
    same.same_as_target = true;
    same.same_as_target_score = 0.06;
    let other_one = ce_cell(1, 10, 1, 0, false, "other-one");
    let other_two = ce_cell(1, 15, 2, 0, false, "other-two");
    let locked = ce_cell(1, 10, 1, 0, true, "locked");

    let without_same = [&other_one, &other_two, &locked];
    let planned = plan_packet_materials(&without_same, false);
    assert!(planned.is_empty());

    let with_same = [&other_one, &same, &other_two, &locked];
    let planned = plan_packet_materials(&with_same, false);
    assert_eq!(
        planned
            .iter()
            .map(|cell| cell.art_fingerprint.as_str())
            .collect::<Vec<_>>(),
        vec!["packet"]
    );
    assert!(plan_packet_materials(&with_same, true).is_empty());
}

#[test]
fn same_copy_selection_is_confirmed_only_after_the_page_counter_matches() {
    let mut pending = true;
    let mut selected = false;
    assert!(!confirm_pending_same_copy(
        MaterialCounterDecision::Mismatch,
        &mut pending,
        &mut selected,
    ));
    assert!(pending);
    assert!(!selected);

    assert!(confirm_pending_same_copy(
        MaterialCounterDecision::Confirmed,
        &mut pending,
        &mut selected,
    ));
    assert!(!pending);
    assert!(selected);

    let mut automatic_pending = true;
    let mut automatic_selected = false;
    assert!(!confirm_pending_same_copy(
        MaterialCounterDecision::ClearAutomaticSelection,
        &mut automatic_pending,
        &mut automatic_selected,
    ));
    assert!(!automatic_pending);
    assert!(!automatic_selected);
}

#[test]
fn material_commit_waits_for_the_same_copy_counter_confirmation_frame() {
    assert!(!material_selection_ready_to_commit(1, 1, true));
    assert!(material_selection_ready_to_commit(1, 1, false));
    assert!(!material_selection_ready_to_commit(0, 1, false));
    assert!(same_copy_counter_update_pending(true, 1, 0));
    assert!(!same_copy_counter_update_pending(true, 1, 1));
    assert!(!same_copy_counter_update_pending(false, 1, 0));
}

#[test]
fn packet_feed_plan_matches_the_created_fingerprint_multiset() {
    let cells = vec![
        ce_cell(20, 20, 1, 1, false, "packet-a"),
        ce_cell(18, 20, 1, 1, false, "packet-a"),
        ce_cell(20, 20, 1, 1, false, "unrelated"),
        ce_cell(20, 20, 1, 1, true, "packet-b"),
        ce_cell(19, 20, 1, 1, false, "packet-b"),
    ];
    let wanted = vec![
        "packet-a".to_string(),
        "packet-a".to_string(),
        "packet-b".to_string(),
    ];

    let cell_refs = cells.iter().collect::<Vec<_>>();
    let planned = plan_packet_feed(&cell_refs, &wanted);
    assert_eq!(
        planned
            .iter()
            .map(|cell| cell.art_fingerprint.as_str())
            .collect::<Vec<_>>(),
        vec!["packet-a", "packet-a", "packet-b"]
    );
}

#[test]
fn inventory_packet_feed_accepts_only_unlocked_upgraded_one_star_cards() {
    let cells = vec![
        ce_cell(15, 20, 1, 1, false, "one-break"),
        ce_cell(12, 30, 1, 2, false, "two-break"),
        ce_cell(1, 10, 1, 0, false, "raw"),
        ce_cell(15, 20, 1, 1, true, "locked"),
        ce_cell(15, 25, 2, 1, false, "two-star"),
    ];
    let refs = cells.iter().collect::<Vec<_>>();
    let planned = plan_inventory_packet_feed(&refs);

    assert_eq!(
        planned
            .iter()
            .map(|cell| cell.art_fingerprint.as_str())
            .collect::<Vec<_>>(),
        vec!["one-break", "two-break"]
    );
    assert!(inventory_feed_ready_at_bottom(true, 2, true));
    assert!(!inventory_feed_ready_at_bottom(true, 0, true));
    assert!(!inventory_feed_ready_at_bottom(false, 2, true));
    assert_eq!(
        packet_base_exhaustion_action(0),
        PacketBaseExhaustionAction::ReturnToCurrentBomb
    );
    assert_eq!(
        packet_base_exhaustion_action(1),
        PacketBaseExhaustionAction::ReselectBomb
    );
    assert!(target_selection_descending(StrategyStage::SelectBomb));
    assert!(target_selection_descending(
        StrategyStage::SelectBombForTransfer
    ));
    assert!(!target_selection_descending(
        StrategyStage::SelectPacketBase
    ));
    assert!(!material_selection_descending(
        StrategyStage::BombSelectedForFeed
    ));
    assert_eq!(
        material_batch_click_limit(StrategyStage::PacketSelected, 0, 1),
        1
    );
    assert_eq!(
        material_batch_click_limit(StrategyStage::BombSelectedForFeed, 0, 20),
        20
    );
    assert_eq!(
        material_batch_click_limit(StrategyStage::BombSelectedForFeed, 14, 20),
        6
    );
}

#[test]
fn scrollbar_reset_requires_a_detected_top_position() {
    assert_eq!(
        scrollbar_reset_drag_y(Some(0.35), Some(0.276), 21, 21, 0),
        Ok(None)
    );
    assert_eq!(
        scrollbar_reset_drag_y(Some(0.43), Some(0.31), 21, 21, 0),
        Ok(Some(0.43))
    );
    assert_eq!(
        scrollbar_reset_drag_y(Some(0.35), None, 21, 21, 0),
        Ok(None)
    );
    assert_eq!(
        scrollbar_reset_drag_y(Some(0.93), Some(0.82), 15, 21, 0),
        Ok(Some(0.93))
    );
    assert_eq!(scrollbar_reset_drag_y(None, None, 12, 21, 0), Ok(None));
    assert!(scrollbar_reset_drag_y(None, Some(0.276), 21, 21, 0).is_err());
    assert!(scrollbar_reset_drag_y(Some(0.35), Some(1.2), 21, 21, 0).is_err());
    assert!(
        scrollbar_reset_drag_y(Some(0.93), Some(0.82), 15, 21, LIST_RESET_MAX_ATTEMPTS).is_err()
    );
}

#[test]
fn filter_scrollbar_top_threshold_is_strict() {
    assert!(filter_scrollbar_at_top(0.145));
    assert!(filter_scrollbar_at_top(FILTER_SCROLLBAR_TOP_MAX_Y));
    assert!(!filter_scrollbar_at_top(0.149));
    assert!(!filter_scrollbar_at_top(0.153));
    assert!(!filter_scrollbar_at_top(f64::NAN));
}

#[test]
fn filter_scrollbar_reset_allows_one_retry_after_the_first_drag() {
    assert_eq!(filter_scrollbar_reset_needs_drag(0.153, 0), Ok(true));
    assert_eq!(filter_scrollbar_reset_needs_drag(0.153, 1), Ok(true));
    assert!(filter_scrollbar_reset_needs_drag(0.153, 2).is_err());
    assert_eq!(filter_scrollbar_reset_needs_drag(0.148, 2), Ok(false));
}

#[test]
fn scroll_end_probe_exhausts_the_current_scan_immediately() {
    assert_eq!(next_page_scan_count(2, 12, false), 3);
    assert_eq!(next_page_scan_count(0, 12, true), 13);
    assert_eq!(next_page_scan_count(12, 12, true), 13);
}

#[test]
fn recommendation_filters_cover_qp_efficient_and_fast_profiles() {
    let two_star_targets = RECOMMEND_FILTERS
        .iter()
        .map(|filter| {
            (
                filter.label,
                filter.target_on(RecommendMaterialProfile::TwoStarOnly),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        two_star_targets,
        vec![
            ("1 星", false),
            ("2 星", true),
            ("3 星", false),
            ("4 星", false),
            ("5 星", false),
            ("未强化", true),
            ("已强化", false),
        ]
    );

    let one_star_targets = RECOMMEND_FILTERS
        .iter()
        .map(|filter| {
            (
                filter.label,
                filter.target_on(RecommendMaterialProfile::OneStarOnly),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        one_star_targets,
        vec![
            ("1 星", true),
            ("2 星", false),
            ("3 星", false),
            ("4 星", false),
            ("5 星", false),
            ("未强化", true),
            ("已强化", false),
        ]
    );

    let fast_targets = RECOMMEND_FILTERS
        .iter()
        .map(|filter| {
            (
                filter.label,
                filter.target_on(RecommendMaterialProfile::OneAndTwoStar),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        fast_targets,
        vec![
            ("1 星", true),
            ("2 星", true),
            ("3 星", false),
            ("4 星", false),
            ("5 星", false),
            ("未强化", true),
            ("已强化", false),
        ]
    );
}

#[test]
fn packet_requires_one_break_enhancement_then_exactly_one_auto_feed_enhancement() {
    assert_eq!(
        next_packet_stage_after_enhancement(StrategyStage::PacketSelected, 0),
        Some(StrategyStage::PacketAutoFeedPending)
    );
    assert_eq!(
        next_packet_stage_after_enhancement(StrategyStage::PacketAutoFeedPending, 1),
        Some(StrategyStage::SelectPacketBase)
    );
    assert_eq!(
        next_packet_stage_after_enhancement(
            StrategyStage::PacketAutoFeedPending,
            usize::from(PACKET_BATCH_SIZE)
        ),
        Some(StrategyStage::SelectBombForTransfer)
    );
    assert_eq!(
        next_packet_stage_after_enhancement(StrategyStage::SelectPacketBase, 0),
        None
    );
    assert!(recommendation_needs_execution(
        false,
        Some(RecommendMaterialProfile::TwoStarOnly),
        RecommendMaterialProfile::TwoStarOnly
    ));
    assert!(!recommendation_needs_execution(
        true,
        Some(RecommendMaterialProfile::TwoStarOnly),
        RecommendMaterialProfile::TwoStarOnly
    ));
    assert!(recommendation_needs_execution(
        true,
        Some(RecommendMaterialProfile::TwoStarOnly),
        RecommendMaterialProfile::OneStarOnly
    ));
}

#[test]
fn enhancement_return_requires_leaving_main_before_accepting_main_again() {
    let main = Screen::Main {
        target_selected: true,
        ready: true,
    };
    assert_eq!(
        enhancement_return_action(main, false),
        EnhancementReturnAction::TapSkip {
            mark_left_main: false
        }
    );
    assert_eq!(
        enhancement_return_action(Screen::Unknown, false),
        EnhancementReturnAction::TapSkip {
            mark_left_main: true
        }
    );
    assert_eq!(
        enhancement_return_action(Screen::EnhancementSuccess, true),
        EnhancementReturnAction::TapSkip {
            mark_left_main: true
        }
    );
    assert_eq!(
        enhancement_return_action(Screen::ExpOverflowDialog, false),
        EnhancementReturnAction::CloseExpOverflow
    );
    assert_eq!(
        enhancement_return_action(main, true),
        EnhancementReturnAction::ObserveReturnedMain
    );
    assert_eq!(
        enhancement_return_action(Screen::EnhancementConfirmDialog, false),
        EnhancementReturnAction::WaitForConfirmationClose
    );
    assert_eq!(
        enhancement_return_action(Screen::RecommendMaterialDialog, true),
        EnhancementReturnAction::Unexpected
    );
    assert!(!enhancement_main_return_confirmed(1));
    assert!(enhancement_main_return_confirmed(2));
}

#[test]
fn post_enhancement_caps_cover_only_committed_stages() {
    assert_eq!(
        expected_post_enhancement_cap(StrategyStage::BombBaseSelected),
        Some(50)
    );
    assert_eq!(
        expected_post_enhancement_cap(StrategyStage::PacketSelected),
        Some(20)
    );
    assert_eq!(
        expected_post_enhancement_cap(StrategyStage::PacketAutoFeedPending),
        Some(20)
    );
    assert_eq!(
        expected_post_enhancement_cap(StrategyStage::BombSelectedForFeed),
        Some(50)
    );
    assert_eq!(
        expected_post_enhancement_cap(StrategyStage::FastAutoFeedPending),
        Some(50)
    );
    assert_eq!(
        expected_post_enhancement_cap(StrategyStage::SelectPacketBase),
        None
    );
    assert!(enhancement_confirm_can_arm(
        StrategyStage::PacketSelected,
        true
    ));
    assert!(enhancement_confirm_can_arm(
        StrategyStage::PacketAutoFeedPending,
        true
    ));
    assert!(enhancement_confirm_can_arm(
        StrategyStage::FastAutoFeedPending,
        true
    ));
    assert!(!enhancement_confirm_can_arm(
        StrategyStage::PacketSelected,
        false
    ));
    assert!(!enhancement_confirm_can_arm(
        StrategyStage::SelectPacketBase,
        true
    ));
}

#[test]
fn enhancement_completion_consumes_pending_stage_exactly_once() {
    let target = ReadCraftEssenceMainTargetResult {
        found: true,
        level: Some(12),
        level_cap: Some(20),
        text: "等级12/20".into(),
        region: None,
    };
    let mut pending = Some(StrategyStage::PacketSelected);
    assert_eq!(
        complete_pending_enhancement(&mut pending, &target),
        Ok(StrategyStage::PacketSelected)
    );
    assert_eq!(pending, None);
    assert_eq!(
        complete_pending_enhancement(&mut pending, &target),
        Err(EnhancementCompletionError::MissingPending)
    );
}

#[test]
fn fast_feed_reselects_after_each_full_bomb_even_past_the_qp_goal() {
    let full = ReadCraftEssenceMainTargetResult {
        found: true,
        level: Some(50),
        level_cap: Some(50),
        text: "50/50".into(),
        region: None,
    };
    let mut stage = StrategyStage::SelectBomb;
    let mode = CraftEssenceEnhancementMode::Fast;
    for _ in 0..=TARGET_BOMB_COUNT {
        assert_eq!(stage, StrategyStage::SelectBomb);
        let cards = [
            ce_cell(50, 50, 1, 4, true, "finished"),
            ce_cell(49, 50, 1, 4, true, "next"),
        ];
        assert_eq!(
            choose_incomplete_bomb(&cards).unwrap().art_fingerprint,
            "next"
        );
        let mut pending = Some(stage_after_bomb_selection(mode));
        stage = advance_completed_fast_bomb(&mut pending, FastReturnEvidence::LevelOnly, &full)
            .unwrap();
        assert!(pending.is_none());
        assert_eq!(
            advance_completed_fast_bomb(&mut pending, FastReturnEvidence::LevelOnly, &full),
            None
        );
    }
    let mut qp = Some(StrategyStage::BombSelectedForFeed);
    assert_eq!(
        advance_completed_fast_bomb(&mut qp, FastReturnEvidence::ExpOverflow, &full),
        None
    );
    assert_eq!(qp, Some(StrategyStage::BombSelectedForFeed));
}

#[test]
fn material_exhaustion_keeps_the_dialog_only_for_the_qp_one_star_retry() {
    use EmptyMaterialAction::*;
    use RecommendMaterialProfile::*;
    let dialog = Screen::RecommendMaterialDialog;
    assert_eq!(after_empty_notice(TwoStarOnly, dialog), TryOneStar);
    for profile in [OneStarOnly, OneAndTwoStar] {
        assert_eq!(after_empty_notice(profile, Screen::Unknown), Wait);
        assert_eq!(
            after_empty_notice(profile, Screen::RecommendMaterialEmptyDialog),
            Wait
        );
        assert_eq!(after_empty_notice(profile, dialog), Finish);
        assert!(cleanup_close_button(dialog).is_some());
        let main = Screen::Main {
            target_selected: true,
            ready: false,
        };
        assert_eq!(after_empty_notice(profile, main), Finish);
        assert!(cleanup_close_button(main).is_none());
    }
}

#[test]
fn cleanup_leaves_the_list_or_recommendation_dialog_without_submitting() {
    let close = |screen| cleanup_close_button(screen).map(|point| point.to_physical(1920, 1080));
    assert_eq!(
        close(Screen::CraftEssenceSelect { descending: false }),
        Some((76, 64))
    );
    let (x, y) = close(Screen::RecommendMaterialDialog).unwrap();
    // The middle Close button is left of Execute on the CN recommendation dialog.
    assert!((1090..=1380).contains(&x) && (918..=985).contains(&y));
    for screen in [
        Screen::Main {
            target_selected: true,
            ready: false,
        },
        Screen::Unknown,
        Screen::EnhancementConfirmDialog,
        Screen::RecommendMaterialEmptyDialog,
    ] {
        assert_eq!(close(screen), None);
    }
}

#[test]
fn fast_search_builds_a_base_before_ending_on_insufficient_copies() {
    use CraftEssenceEnhancementMode::*;
    use StrategyStage::*;
    assert_eq!(
        exhausted_bomb_search(Fast, SelectBomb),
        BombSearchAction::BuildBase
    );
    assert_eq!(
        exhausted_bomb_search(Fast, SelectBombBase),
        BombSearchAction::FinishFast
    );
    assert_eq!(
        exhausted_bomb_search(QpEfficient, SelectBombBase),
        BombSearchAction::Other
    );
    for stage in [
        FindBombBaseToLock,
        ExitBombBaseLockMode,
        RecheckLockedBombBase,
        SelectBombForTransfer,
    ] {
        assert_eq!(exhausted_bomb_search(Fast, stage), BombSearchAction::Other);
    }
}

#[test]
fn fast_feed_rechecks_cleared_slot_without_overflow_and_reselects_once() {
    let empty = classify_screen(&ProbeSnapshot {
        found: vec![
            "icon_enhancement_result",
            "element_enhancement_ce_stripe",
            "element_enhancement_new",
        ],
    });
    let mut pending = Some(StrategyStage::FastAutoFeedPending);
    let blank = ReadCraftEssenceMainTargetResult {
        found: false,
        level: None,
        level_cap: None,
        text: "人".into(),
        region: None,
    };
    let verified = FastReturnEvidence::RecheckedSlot(empty, empty);
    assert_eq!(
        advance_completed_fast_bomb(&mut pending, verified, &blank),
        Some(StrategyStage::SelectBomb)
    );
    assert_eq!(
        advance_completed_fast_bomb(&mut pending, verified, &blank),
        None
    );
}

#[test]
fn a_transient_empty_slot_or_conflicting_level_never_settles_a_feed() {
    let empty = Screen::Main {
        target_selected: false,
        ready: false,
    };
    let mut target = ReadCraftEssenceMainTargetResult {
        found: false,
        level: None,
        level_cap: None,
        text: String::new(),
        region: None,
    };
    let mut pending = Some(StrategyStage::FastAutoFeedPending);
    for other in [
        Screen::Main {
            target_selected: true,
            ready: false,
        },
        Screen::Main {
            target_selected: false,
            ready: true,
        },
        Screen::Unknown,
        Screen::EnhancementSuccess,
    ] {
        for pair in [(empty, other), (other, empty), (other, other)] {
            let evidence = FastReturnEvidence::RecheckedSlot(pair.0, pair.1);
            assert_eq!(
                advance_completed_fast_bomb(&mut pending, evidence, &target),
                None
            );
            assert_eq!(pending, Some(StrategyStage::FastAutoFeedPending));
        }
    }
    let verified = FastReturnEvidence::RecheckedSlot(empty, empty);
    for stage in [
        StrategyStage::BombBaseSelected,
        StrategyStage::PacketAutoFeedPending,
        StrategyStage::BombSelectedForFeed,
    ] {
        let mut other = Some(stage);
        assert_eq!(
            advance_completed_fast_bomb(&mut other, verified, &target),
            None
        );
        assert_eq!(other, Some(stage));
    }
    for (level, cap) in [(None, 20), (None, 50), (Some(49), 50)] {
        target.level = level;
        target.level_cap = Some(cap);
        target.found = level.is_some();
        assert_eq!(
            advance_completed_fast_bomb(&mut pending, verified, &target),
            None
        );
        assert_eq!(pending, Some(StrategyStage::FastAutoFeedPending));
    }
}

#[test]
fn overflow_advances_to_another_fast_bomb_once_when_the_main_level_is_blank() {
    let blank = ReadCraftEssenceMainTargetResult {
        found: false,
        level: None,
        level_cap: None,
        text: String::new(),
        region: None,
    };
    let mut pending = Some(StrategyStage::FastAutoFeedPending);
    assert_eq!(
        advance_completed_fast_bomb(&mut pending, FastReturnEvidence::LevelOnly, &blank),
        None
    );
    assert_eq!(pending, Some(StrategyStage::FastAutoFeedPending));
    assert_eq!(
        advance_completed_fast_bomb(&mut pending, FastReturnEvidence::ExpOverflow, &blank),
        Some(StrategyStage::SelectBomb)
    );
    assert_eq!(pending, None);
    assert_eq!(
        advance_completed_fast_bomb(&mut pending, FastReturnEvidence::ExpOverflow, &blank),
        None
    );
}

#[test]
fn overflow_does_not_override_readable_levels_conflicting_caps_or_other_stages() {
    let mut pending = Some(StrategyStage::FastAutoFeedPending);
    let mut target = ReadCraftEssenceMainTargetResult {
        found: true,
        level: Some(49),
        level_cap: Some(50),
        text: "49/50".into(),
        region: None,
    };
    assert_eq!(
        advance_completed_fast_bomb(&mut pending, FastReturnEvidence::ExpOverflow, &target),
        None
    );
    target.found = false;
    target.level = None;
    target.level_cap = Some(20);
    assert_eq!(
        advance_completed_fast_bomb(&mut pending, FastReturnEvidence::ExpOverflow, &target),
        None
    );
    assert_eq!(pending, Some(StrategyStage::FastAutoFeedPending));
    target.level_cap = None;
    for stage in [
        StrategyStage::BombBaseSelected,
        StrategyStage::PacketSelected,
        StrategyStage::PacketAutoFeedPending,
        StrategyStage::BombSelectedForFeed,
    ] {
        let mut pending = Some(stage);
        assert_eq!(
            advance_completed_fast_bomb(&mut pending, FastReturnEvidence::ExpOverflow, &target),
            None
        );
        assert_eq!(pending, Some(stage));
    }
}

#[test]
fn ordinary_fast_feed_keeps_the_same_target_below_fifty() {
    let unreadable = ReadCraftEssenceMainTargetResult {
        found: false,
        level: None,
        level_cap: Some(50),
        text: "/50".into(),
        region: None,
    };
    let mut pending = Some(StrategyStage::FastAutoFeedPending);
    assert_eq!(
        complete_pending_enhancement(&mut pending, &unreadable),
        Err(EnhancementCompletionError::TargetUnreadable)
    );
    assert_eq!(pending, Some(StrategyStage::FastAutoFeedPending));

    let level_49 = ReadCraftEssenceMainTargetResult {
        found: true,
        level: Some(49),
        level_cap: Some(50),
        text: "等级49/50".into(),
        region: None,
    };
    let mut pending = Some(StrategyStage::FastAutoFeedPending);
    assert_eq!(
        advance_completed_fast_bomb(&mut pending, FastReturnEvidence::LevelOnly, &level_49),
        None
    );
    assert_eq!(
        complete_pending_enhancement(&mut pending, &level_49),
        Ok(StrategyStage::FastAutoFeedPending)
    );
    assert!(!fast_bomb_is_complete(&level_49));

    let level_50 = ReadCraftEssenceMainTargetResult {
        found: true,
        level: Some(50),
        level_cap: Some(50),
        text: "等级50/50".into(),
        region: None,
    };
    assert!(fast_bomb_is_complete(&level_50));
}

#[test]
fn packet_enhancement_completion_requires_level_cap_twenty() {
    let cap_ten = ReadCraftEssenceMainTargetResult {
        found: true,
        level: Some(10),
        level_cap: Some(10),
        text: "等级10/10".into(),
        region: None,
    };
    let cap_twenty = ReadCraftEssenceMainTargetResult {
        found: false,
        level: None,
        level_cap: Some(20),
        text: "31 120".into(),
        region: None,
    };
    let mut pending = Some(StrategyStage::PacketSelected);
    assert_eq!(
        complete_pending_enhancement(&mut pending, &cap_ten),
        Err(EnhancementCompletionError::CapMismatch {
            expected: 20,
            actual: Some(10),
        })
    );
    assert_eq!(pending, Some(StrategyStage::PacketSelected));
    let unreadable = ReadCraftEssenceMainTargetResult {
        found: false,
        level: None,
        level_cap: None,
        text: "garbled".into(),
        region: None,
    };
    assert_eq!(
        complete_pending_enhancement(&mut pending, &unreadable),
        Err(EnhancementCompletionError::TargetUnreadable)
    );
    assert_eq!(pending, Some(StrategyStage::PacketSelected));
    assert_eq!(
        complete_pending_enhancement(&mut pending, &cap_twenty),
        Ok(StrategyStage::PacketSelected)
    );
    assert_eq!(pending, None);

    for cap in [20, 30, 40, 50] {
        let auto_result = ReadCraftEssenceMainTargetResult {
            found: true,
            level: Some(13),
            level_cap: Some(cap),
            text: format!("等级13/{cap}"),
            region: None,
        };
        let mut auto_pending = Some(StrategyStage::PacketAutoFeedPending);
        assert_eq!(
            complete_pending_enhancement(&mut auto_pending, &auto_result),
            Ok(StrategyStage::PacketAutoFeedPending)
        );
        assert_eq!(auto_pending, None);
    }

    let mut invalid_auto_pending = Some(StrategyStage::PacketAutoFeedPending);
    assert_eq!(
        complete_pending_enhancement(&mut invalid_auto_pending, &cap_ten),
        Err(EnhancementCompletionError::CapMismatch {
            expected: 20,
            actual: Some(10),
        })
    );
}

#[test]
fn split_packet_cap_can_settle_auto_feed_but_not_the_first_limit_break() {
    let target = ReadCraftEssenceMainTargetResult {
        found: false,
        level: None,
        level_cap: Some(30),
        text: "1 13/3 /30".into(),
        region: None,
    };
    let mut pending = Some(StrategyStage::PacketAutoFeedPending);
    assert_eq!(
        complete_pending_enhancement(&mut pending, &target),
        Ok(StrategyStage::PacketAutoFeedPending)
    );
    assert_eq!(pending, None);

    let mut pending = Some(StrategyStage::PacketSelected);
    assert_eq!(
        complete_pending_enhancement(&mut pending, &target),
        Err(EnhancementCompletionError::CapMismatch {
            expected: 20,
            actual: Some(30),
        })
    );
    assert_eq!(pending, Some(StrategyStage::PacketSelected));
}

#[test]
fn residual_success_without_pending_commit_is_ignored() {
    assert_eq!(
        unawaited_success_action(None),
        UnawaitedSuccessAction::IgnoreResidual
    );
    assert_eq!(
        unawaited_success_action(Some(StrategyStage::PacketSelected)),
        UnawaitedSuccessAction::ResumePending
    );
}

#[test]
fn binary_controls_retry_only_clear_opposite_states_and_fail_ambiguously() {
    assert_eq!(
        decide_binary_control(0.96, 0.82),
        BinaryControlDecision::TargetConfirmed
    );
    assert_eq!(
        decide_binary_control(0.81, 0.97),
        BinaryControlDecision::Toggle
    );
    assert_eq!(
        decide_binary_control(0.93, 0.92),
        BinaryControlDecision::Ambiguous
    );
    assert_eq!(
        decide_binary_control(0.70, 0.69),
        BinaryControlDecision::Ambiguous
    );
}

#[test]
fn density_allows_three_toggles_before_failing() {
    assert_eq!(density_decision(true, 0), DensityDecision::Confirmed);
    for taps_done in 0..3 {
        assert_eq!(density_decision(false, taps_done), DensityDecision::Toggle);
    }
    assert_eq!(density_decision(false, 3), DensityDecision::Failed);
}

#[test]
fn filter_toggle_color_separates_blue_off_from_white_on() {
    assert_eq!(classify_filter_toggle_luma(106.8), FilterToggleState::Off);
    assert_eq!(classify_filter_toggle_luma(216.0), FilterToggleState::On);
    assert_eq!(
        classify_filter_toggle_luma(160.0),
        FilterToggleState::Ambiguous
    );
}

#[test]
fn auto_config_color_requires_a_clear_off_or_on_saturation() {
    assert_eq!(classify_auto_config_saturation(40.0), AutoConfigState::Off);
    assert_eq!(classify_auto_config_saturation(140.0), AutoConfigState::On);
    assert_eq!(
        classify_auto_config_saturation(90.0),
        AutoConfigState::Ambiguous
    );
}

#[test]
fn enhancement_button_requires_shape_before_using_luma_state() {
    // Recorded 1600x900 ready states fall just below the direct template gate.
    for (score, luma) in [(0.96789, 167.48), (0.96852, 165.68)] {
        assert_eq!(
            classify_enhancement_button(score, luma),
            EnhancementReadyState::Ready
        );
    }
    assert_eq!(
        classify_enhancement_button(0.585, 88.0),
        EnhancementReadyState::Absent
    );
    assert_eq!(
        classify_enhancement_button(0.929, 102.0),
        EnhancementReadyState::NotReady
    );
    assert_eq!(
        classify_enhancement_button(0.978, 165.0),
        EnhancementReadyState::Ready
    );
    assert_eq!(
        classify_enhancement_button(0.94, 135.0),
        EnhancementReadyState::Transitioning
    );
    assert_eq!(
        classify_enhancement_button(0.85, 165.0),
        EnhancementReadyState::Absent
    );
}
