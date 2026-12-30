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
    in_stock: &[ApRecoveryItem],
    page: impl Into<Option<ApRecoveryPage>>,
) -> (ApRecoverySearchOutcome, Vec<ApRecoverySearchStep>) {
    let mut steps = Vec::new();
    let outcome = search_ap_recovery_pages(
        &mut steps,
        available,
        page.into(),
        |_| false,
        |steps, item| {
            steps.push(ApRecoverySearchStep::Scan(item.item));
            Ok(in_stock.contains(&item.item))
        },
        |steps, target| {
            let (x, y) = target.scroll_point().to_physical(1920, 1080);
            steps.push(ApRecoverySearchStep::TapScrollbar(x, y));
            true
        },
    )
    .unwrap();
    (outcome, steps)
}

#[test]
fn scrollbar_taps_stay_on_the_track_with_touch_jitter() {
    let jitter = crate::touch::TOUCH_JITTER_PX;
    for (width, height, x, top, bottom) in [
        (1280, 720, 1013, 186, 546),
        (1920, 1080, 1520, 280, 820),
        (2560, 1440, 2026, 373, 1093),
    ] {
        for (point, y, reference_y) in [
            (AP_RECOVERY_SCROLLBAR_TOP, top, 280),
            (AP_RECOVERY_SCROLLBAR_BOTTOM, bottom, 820),
        ] {
            assert_eq!(point.to_physical(width, height), (x, y));
            // Bounds inside the shared rail on the CN, JP and TW captures at 1080p.
            for offset in [-jitter, jitter] {
                let ref_x = (x as i32 + offset) * 1920 / width as i32;
                let ref_y = (y as i32 + offset) * 1080 / height as i32;
                assert!((1509..=1535).contains(&ref_x));
                assert!((ref_y - reference_y).abs() <= 20);
            }
        }
    }
}

#[test]
fn ap_recovery_stops_at_the_first_available_item_even_across_pages() {
    use ApRecoveryItem::{Bronze, Copper, Gold, Rainbow};
    use ApRecoverySearchStep::{Scan, TapScrollbar};

    let order = [Bronze, Gold, Copper, Rainbow];
    let expected = [
        TapScrollbar(1520, 820),
        Scan(Bronze),
        TapScrollbar(1520, 280),
        Scan(Gold),
        TapScrollbar(1520, 820),
        Scan(Copper),
        TapScrollbar(1520, 280),
        Scan(Rainbow),
    ];
    for first in 0..order.len() {
        let (outcome, steps) =
            trace_ap_recovery_search(&order, &order[first..], ApRecoveryPage::Top);
        assert_eq!(outcome, ApRecoverySearchOutcome::Handled);
        assert_eq!(steps, expected[..2 * (first + 1)]);
    }
    let (outcome, steps) = trace_ap_recovery_search(&order, &[], ApRecoveryPage::Top);
    assert_eq!(outcome, ApRecoverySearchOutcome::NotFound);
    assert_eq!(steps, expected);
}

#[test]
fn ap_recovery_scans_consecutive_items_without_repeating_the_scroll() {
    use ApRecoveryItem::{Bronze, Copper, Gold, Silver};
    use ApRecoverySearchStep::{Scan, TapScrollbar};

    let (outcome, steps) = trace_ap_recovery_search(&[Copper, Bronze], &[], ApRecoveryPage::Top);
    assert_eq!(outcome, ApRecoverySearchOutcome::NotFound);
    assert_eq!(steps, [TapScrollbar(1520, 820), Scan(Copper), Scan(Bronze)]);

    let (outcome, steps) = trace_ap_recovery_search(&[Silver, Gold], &[], ApRecoveryPage::Top);
    assert_eq!(outcome, ApRecoverySearchOutcome::NotFound);
    assert_eq!(steps, [Scan(Silver), Scan(Gold)]);
}

#[test]
fn ap_recovery_can_use_quartz_first_until_its_limit() {
    use ApRecoveryItem::{Gold, Rainbow, Silver};
    use ApRecoverySearchStep::Scan;

    let order = [Rainbow, Silver, Gold];
    let mut usage = BattleRunApRecoveryUsage::default();
    let limits = ApRecoveryLimits {
        rainbow: Some(1),
        ..Default::default()
    };
    for expected in [Rainbow, Silver] {
        let available = available_ap_recovery_items(&order, limits, &usage);
        let (outcome, steps) = trace_ap_recovery_search(&available, &order, ApRecoveryPage::Top);
        assert_eq!(outcome, ApRecoverySearchOutcome::Handled);
        assert_eq!(steps, [Scan(expected)]);
        usage.increment(expected);
    }
}

#[test]
fn saved_project_uses_copper_before_quartz_until_its_cap_is_reached() {
    use crate::commands::projects::{read_projects_from_path, write_projects_to_path};
    use ApRecoveryItem::{Bronze, Copper, Gold, Rainbow};
    use ApRecoverySearchStep::{Scan, TapScrollbar};

    let project: crate::Project = serde_json::from_value(serde_json::json!({
        "id": "p", "name": "周回",
        "apRecoveryOrder": ["bronze", "gold", "copper", "rainbow", "silver"],
        "apRecoveryItems": ["gold", "bronze", "copper", "rainbow"],
        "apRecoveryLimits": {"copper": 1, "gold": 2}
    }))
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("projects.json");
    write_projects_to_path(&path, &[project]).unwrap();
    let saved = read_projects_from_path(&path).unwrap();
    let run = RunConfig::from_project(&saved[0]);
    assert_eq!(run.ap_recovery_items, [Bronze, Gold, Copper, Rainbow]);
    let search = |usage: &BattleRunApRecoveryUsage| {
        let available =
            available_ap_recovery_items(&run.ap_recovery_items, run.ap_recovery_limits, usage);
        let (outcome, steps) =
            trace_ap_recovery_search(&available, &[Copper, Rainbow], ApRecoveryPage::Top);
        assert_eq!(outcome, ApRecoverySearchOutcome::Handled);
        steps
    };
    let mut usage = BattleRunApRecoveryUsage::default();
    assert_eq!(
        search(&usage),
        [
            TapScrollbar(1520, 820),
            Scan(Bronze),
            TapScrollbar(1520, 280),
            Scan(Gold),
            TapScrollbar(1520, 820),
            Scan(Copper),
        ]
    );
    usage.increment(Copper);
    assert_eq!(
        search(&usage),
        [
            TapScrollbar(1520, 820),
            Scan(Bronze),
            TapScrollbar(1520, 280),
            Scan(Gold),
            Scan(Rainbow),
        ]
    );
}

#[test]
fn starting_on_an_existing_list_locates_the_first_candidate_before_scanning() {
    use ApRecoveryItem::{Bronze, Copper, Gold, Rainbow, Silver};
    use ApRecoveryPage::{Bottom, Top};
    use ApRecoverySearchStep::{Scan, TapScrollbar};

    let mut page = None;
    for screen in [Screen::Unknown, Screen::APRecovery] {
        page = ApRecoveryPage::after_observation(page, screen);
    }
    assert_eq!(page, None);

    // At the bottom Silver is already visible. It must not win over Gold.
    let visible = [Silver, Bronze, Copper];
    let top = Top.probe_target(|edge| {
        assert_eq!(edge.item, Rainbow);
        visible.contains(&edge.item)
    });
    assert_eq!(
        trace_ap_recovery_search(&[Gold, Silver], &[Gold, Silver], top).1,
        [TapScrollbar(1520, 280), Scan(Gold)]
    );
    let bottom = Bottom.probe_target(|edge| {
        assert_eq!(edge.item, Copper);
        visible.contains(&edge.item)
    });
    assert_eq!(
        trace_ap_recovery_search(&[Bronze, Silver], &visible, bottom).1,
        [Scan(Bronze)]
    );
    let top = Top.probe_target(|edge| edge.item == Rainbow);
    assert_eq!(
        trace_ap_recovery_search(&[Gold, Silver], &[Gold, Silver], top).1,
        [Scan(Gold)]
    );
    assert_eq!(
        trace_ap_recovery_search(&[Copper, Gold], &[Copper, Gold], None).1,
        [TapScrollbar(1520, 820), Scan(Copper)]
    );
}

#[test]
fn stop_during_scroll_or_scan_prevents_all_further_recovery_actions() {
    use ApRecoveryItem::{Bronze, Gold, Rainbow};
    use ApRecoverySearchStep::{Scan, TapScrollbar};
    let order = [Bronze, Gold, Rainbow];
    for stop_after in 0..=3 {
        let mut steps = Vec::new();
        let outcome = search_ap_recovery_pages(
            &mut steps,
            &order,
            Some(ApRecoveryPage::Top),
            |steps| steps.len() >= stop_after,
            |steps, item| {
                steps.push(Scan(item.item));
                Ok(false)
            },
            |steps, page| {
                let (x, y) = page.scroll_point().to_physical(1920, 1080);
                steps.push(TapScrollbar(x, y));
                true
            },
        )
        .unwrap();
        assert_eq!(outcome, ApRecoverySearchOutcome::Handled);
        assert_eq!(
            steps,
            [
                TapScrollbar(1520, 820),
                Scan(Bronze),
                TapScrollbar(1520, 280)
            ][..stop_after]
        );
    }
}

#[test]
fn failed_scroll_or_scan_never_falls_through_to_quartz() {
    use ApRecoveryItem::{Bronze, Rainbow};
    use ApRecoveryPage::{Bottom, Top};
    let order = [Bronze, Rainbow];
    let mut page = Top;
    let result = search_ap_recovery_pages(
        &mut page,
        &order,
        Some(Top),
        |_| false,
        |_, _| panic!("must not scan after a failed tap"),
        |_, target| {
            assert_eq!(target, Bottom);
            false
        },
    )
    .unwrap();
    assert_eq!(result, ApRecoverySearchOutcome::Handled);
    assert_eq!(page, Top);

    let result = search_ap_recovery_pages(
        &mut page,
        &order,
        Some(Top),
        |_| false,
        |_, item| {
            assert_eq!(item.item, Bronze);
            Err("recognition failed".into())
        },
        |page, target| {
            *page = target;
            true
        },
    );
    assert!(result.is_err());
    assert_eq!(page, Bottom);
}

#[test]
fn retry_keeps_the_last_page_until_the_list_closes_and_counts_only_once() {
    use ApRecoveryItem::{Bronze, Gold};
    use ApRecoverySearchStep::{Scan, TapScrollbar};
    let mut page = Some(ApRecoveryPage::Bottom);
    let mut pending = Some(Bronze);
    let mut usage = BattleRunApRecoveryUsage::default();
    for screen in [Screen::Unknown, Screen::APRecovery] {
        page = ApRecoveryPage::after_observation(page, screen);
        let (next, confirmed) = resolve_pending_ap_recovery_item(pending, screen);
        assert_eq!(confirmed, None);
        pending = next;
    }
    assert_eq!(pending, None);
    assert_eq!(
        trace_ap_recovery_search(&[Bronze, Gold], &[Bronze], page).1,
        [Scan(Bronze)]
    );
    assert_eq!(
        trace_ap_recovery_search(&[Gold, Bronze], &[Gold], page).1,
        [TapScrollbar(1520, 280), Scan(Gold)]
    );

    pending = Some(Bronze);
    for screen in [Screen::Unknown, Screen::TeamConfirm, Screen::Battle] {
        page = ApRecoveryPage::after_observation(page, screen);
        let (next, confirmed) = resolve_pending_ap_recovery_item(pending, screen);
        pending = next;
        if let Some(item) = confirmed {
            usage.increment(item);
        }
    }
    assert_eq!(usage.bronze, 1);
    let limits = ApRecoveryLimits {
        bronze: Some(1),
        ..Default::default()
    };
    let available = available_ap_recovery_items(&[Bronze, Gold], limits, &usage);
    assert_eq!(
        trace_ap_recovery_search(&available, &[Bronze, Gold], page).1,
        [Scan(Gold)]
    );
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

#[test]
fn pending_pause_does_not_split_item_and_confirm_but_stop_prevents_spending() {
    for stop in [false, true] {
        let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, None);
        let selection = Point::new(0.35, 0.4);
        let mut taps = Vec::new();
        let result = search_ap_recovery_pages(
            &mut taps,
            &[ApRecoveryItem::Gold, ApRecoveryItem::Rainbow],
            Some(ap_recovery_template(ApRecoveryItem::Gold).page),
            |_| run.control.is_cancelled(),
            |taps, item| {
                select_and_confirm_ap_recovery(
                    &run,
                    item.item,
                    selection,
                    Duration::ZERO,
                    |point| {
                        taps.push(point.to_physical(1920, 1080));
                        if taps.len() == 1 {
                            run.set_paused(true).unwrap();
                            if stop {
                                run.request_stop();
                            }
                        }
                        true
                    },
                )
            },
            |_, _| panic!("should not switch pages"),
        );
        if stop {
            assert!(result.unwrap_err().is_cancelled());
            assert_eq!(taps, [selection.to_physical(1920, 1080)]);
        } else {
            assert_eq!(result.unwrap(), ApRecoverySearchOutcome::Handled);
            assert_eq!(
                taps,
                [
                    selection.to_physical(1920, 1080),
                    AP_RECOVERY_CONFIRM_UPPER.to_physical(1920, 1080)
                ]
            );
            assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
            assert!(run.control.snapshot().manual_pause);
        }
    }
}
