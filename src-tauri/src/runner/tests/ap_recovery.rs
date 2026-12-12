use super::*;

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
