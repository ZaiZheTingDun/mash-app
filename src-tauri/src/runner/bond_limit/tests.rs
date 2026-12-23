use super::*;
use serde_json::json;

const OBERON: u32 = 316;
const MASH: u32 = 1;
const LANCER: u32 = 119;

/// Support first, then two selected servants and one that is not selected.
fn config() -> RunConfig {
    let mut config = crate::runner::tests::minimal_run_config_json();
    config["supportSlotIndex"] = json!(0);
    config["servantSelections"] = json!([
        { "slotIndex": 1, "servantId": OBERON, "bondLimitTarget": 15 },
        { "slotIndex": 2, "servantId": MASH, "bondLimitTarget": 15 },
        { "slotIndex": 5, "servantId": LANCER },
    ]);
    serde_json::from_value(config).unwrap()
}

/// The state after both initial checks found the servants below 13 and 14.
fn checked() -> BondLimitRuntime {
    let mut runtime = BondLimitRuntime::new(&config(), Server::Cn);
    runtime.resolve(1, Some(13), true);
    runtime.resolve(2, Some(14), true);
    runtime
}

fn level_up(servant_id: Option<u32>, level: u32) -> BondLevelUpReadResult {
    serde_json::from_value(json!({
        "ok": true, "bondLevelAfter": level, "servantCollectionNo": servant_id
    }))
    .unwrap()
}

fn column(state: Option<BondColumnState>) -> BondColumn {
    BondColumn {
        state,
        ..BondColumn::default()
    }
}

fn page(value: serde_json::Value) -> BondLimitPage {
    serde_json::from_value(value).unwrap()
}

fn release_page(change: serde_json::Value) -> BondLimitPage {
    let mut value = json!({
        "page": "release", "level": 13, "cap": 13, "nextCap": 14, "required": 1, "owned": 33,
        "qpRequired": 16_000_000, "qpOwned": 2_111_040_902_u64, "button": { "x": 0.89, "y": 0.93 },
    });
    for (key, field) in change.as_object().unwrap() {
        value[key] = field.clone();
    }
    page(value)
}

#[test]
fn only_selected_servants_in_ordinary_cn_runs_are_tracked() {
    let runtime = BondLimitRuntime::new(&config(), Server::Cn);
    assert_eq!(runtime.columns_to_read(), [0, 1]);
    assert_eq!(runtime.next_check().unwrap().slot_index, 1);
    // The initial check runs on the way in and never forces a detour.
    assert!(!runtime.release_pending());

    for server in [Server::Jp, Server::Tw] {
        assert!(BondLimitRuntime::new(&config(), server)
            .next_check()
            .is_none());
    }
    let mut rank_up = config();
    rank_up.rank_up_quest = Some(RankUpQuestWorkflowConfig::all());
    assert!(BondLimitRuntime::new(&rank_up, Server::Cn)
        .next_check()
        .is_none());
    let mut interlude = config();
    interlude.interlude = Some(InterludeWorkflowConfig::All);
    assert!(BondLimitRuntime::new(&interlude, Server::Cn)
        .next_check()
        .is_none());
}

#[test]
fn support_behind_a_servant_does_not_shift_its_result_column() {
    let mut config = config();
    config.support_slot_index = Some(2);
    config.servant_selections[1].slot_index = 3;
    let runtime = BondLimitRuntime::new(&config, Server::Cn);
    assert_eq!(runtime.columns_to_read(), [1, 2]);
}

#[test]
fn reaching_the_known_cap_schedules_only_that_servant() {
    let mut runtime = checked();
    assert!(runtime.observe_level_up(&level_up(Some(MASH), 13)));
    assert!(!runtime.release_pending());
    assert!(!runtime.observe_level_up(&level_up(Some(LANCER), 10)));
    assert!(!runtime.release_pending());
    assert!(runtime.observe_level_up(&level_up(Some(OBERON), 13)));
    assert!(runtime.release_pending());
    assert_eq!(runtime.next_check().unwrap().servant_id, OBERON);
    // The scheduled servant no longer needs its column.
    assert_eq!(runtime.columns_to_read(), [1]);
}

#[test]
fn unnamed_level_up_counts_only_when_it_equals_a_known_cap() {
    let mut runtime = checked();
    assert!(!runtime.observe_level_up(&level_up(None, 10)));
    assert!(!runtime.release_pending());
    assert!(runtime.observe_level_up(&level_up(None, 14)));
    assert_eq!(runtime.next_check().unwrap().servant_id, MASH);
}

/// The overlay only says "美杜莎"; the saber has a goal, the lancer has none.
mod shared_name {
    use super::*;

    const MEDUSA_LANCER: u32 = 146;
    const MEDUSA_SABER: u32 = 384;
    /// Result columns: saber, Mash, a slot left empty in Mash, lancer.
    const SABER: usize = 0;
    const EMPTY: usize = 2;
    const OTHER: usize = 3;
    const COLUMNS: [u32; 5] = [0, 1, 2, 3, 4];

    fn runtime(other: serde_json::Value, saber_goal: Option<u32>) -> BondLimitRuntime {
        let mut value = crate::runner::tests::minimal_run_config_json();
        value["supportSlotIndex"] = json!(0);
        value["stopOnBondMaxLevel"] = json!(true);
        value["servantSelections"] = json!([
            { "slotIndex": 1, "servantId": MEDUSA_SABER, "bondLimitTarget": saber_goal },
            { "slotIndex": 2, "servantId": MASH, "bondLimitTarget": 15 },
            { "slotIndex": 5, "servantId": LANCER },
        ]);
        if !other.is_null() {
            value["servantSelections"]
                .as_array_mut()
                .unwrap()
                .push(other);
        }
        let config = serde_json::from_value(value).unwrap();
        let mut runtime = BondLimitRuntime::new(&config, Server::Cn);
        runtime.resolve(1, Some(12), true);
        runtime.resolve(2, Some(10), true);
        runtime
    }

    fn medusas() -> BondLimitRuntime {
        runtime(
            json!({ "slotIndex": 4, "servantId": MEDUSA_LANCER }),
            Some(15),
        )
    }

    fn medusa(level: u32) -> BondLevelUpReadResult {
        // The reader reports the lancer first.
        serde_json::from_value(json!({
            "ok": true, "bondLevelAfter": level, "servantCollectionNo": MEDUSA_LANCER,
            "servantCollectionNos": [MEDUSA_LANCER, MEDUSA_SABER],
        }))
        .unwrap()
    }

    fn gaining() -> BondColumn {
        column(Some(BondColumnState::Gaining))
    }

    fn leveled(state: BondColumnState, above_base_cap: bool) -> BondColumn {
        BondColumn {
            state: Some(state),
            leveled_up: true,
            above_base_cap,
        }
    }

    /// Everyone still gains points except for the given columns.
    fn settle(runtime: &mut BondLimitRuntime, changes: &[(usize, BondColumn)]) {
        let mut reads = [gaining(); 5];
        for (index, read) in changes {
            reads[*index] = *read;
        }
        let columns = runtime.columns_to_read();
        let reads: Vec<_> = columns.iter().map(|c| reads[*c as usize]).collect();
        runtime.observe_columns(&columns, &reads);
    }

    /// The outcome of the overlays in the order they are shown.
    fn stops(runtime: &mut BondLimitRuntime, overlays: &[BondLevelUpReadResult]) -> bool {
        overlays.iter().any(|read| {
            let releases = runtime.observe_level_up(read);
            let action = bond_result_stop_action(
                true,
                Some(read),
                false,
                true,
                releases,
                runtime.full_namesake().is_some(),
            );
            action == BondResultStopAction::StopOnMaxLevel
        })
    }

    #[test]
    fn the_servant_with_a_goal_keeps_farming() {
        let mut runtime = medusas();
        settle(
            &mut runtime,
            &[(SABER, leveled(BondColumnState::Gaining, true))],
        );
        assert!(!stops(&mut runtime, &[medusa(11)]));
        assert!(!runtime.release_pending());

        // At her own cap she is fed, which still does not stop the run.
        let mut runtime = medusas();
        settle(
            &mut runtime,
            &[(SABER, leveled(BondColumnState::Max, true))],
        );
        assert!(!stops(&mut runtime, &[medusa(12)]));
        assert!(runtime.release_pending());
    }

    #[test]
    fn a_full_namesake_stops_the_run_without_sending_the_other_one_to_be_fed() {
        let mut runtime = medusas();
        runtime.targets[0].cap = Some(10);
        settle(
            &mut runtime,
            &[(OTHER, leveled(BondColumnState::Max, false))],
        );
        assert!(stops(&mut runtime, &[medusa(10)]));
        assert_eq!(runtime.full_namesake(), Some(4));
        assert!(!runtime.release_pending());

        // Its cap may have been raised by hand before.
        let mut runtime = medusas();
        settle(
            &mut runtime,
            &[(OTHER, leveled(BondColumnState::Gaining, true))],
        );
        assert!(stops(&mut runtime, &[medusa(11)]));
    }

    #[test]
    fn both_filling_up_in_the_same_battle_stops_whichever_overlay_is_read() {
        let read = || {
            let mut runtime = medusas();
            settle(
                &mut runtime,
                &[
                    (SABER, leveled(BondColumnState::Max, false)),
                    (OTHER, leveled(BondColumnState::Max, false)),
                ],
            );
            runtime
        };
        // Both overlays look the same, and the second one may be tapped away.
        assert!(stops(&mut read(), &[medusa(10), medusa(10)]));
        assert!(stops(&mut read(), &[medusa(10)]));

        // One of them got further than the other, in either order.
        for overlays in [[medusa(11), medusa(10)], [medusa(10), medusa(11)]] {
            let mut runtime = medusas();
            settle(
                &mut runtime,
                &[
                    (SABER, leveled(BondColumnState::Gaining, true)),
                    (OTHER, leveled(BondColumnState::Max, false)),
                ],
            );
            assert!(stops(&mut runtime, &overlays[..1]));
        }
    }

    #[test]
    fn a_namesake_below_level_ten_does_not_stop_the_run() {
        for overlays in [[medusa(11), medusa(6)], [medusa(6), medusa(11)]] {
            let mut runtime = medusas();
            settle(
                &mut runtime,
                &[
                    (SABER, leveled(BondColumnState::Gaining, true)),
                    (OTHER, leveled(BondColumnState::Gaining, false)),
                ],
            );
            assert!(!stops(&mut runtime, &overlays));
        }
    }

    #[test]
    fn a_namesake_that_was_full_before_the_run_does_not_stop_it() {
        let mut runtime = medusas();
        for _ in 0..4 {
            settle(
                &mut runtime,
                &[
                    (SABER, leveled(BondColumnState::Gaining, true)),
                    (OTHER, column(Some(BondColumnState::Max))),
                ],
            );
            assert!(!stops(&mut runtime, &[medusa(11)]));
            assert_eq!(runtime.overlooked_namesake(), None);
            runtime.finish_round();
        }
    }

    #[test]
    fn two_goals_leave_nobody_to_stop_for() {
        let mut runtime = runtime(
            json!({ "slotIndex": 4, "servantId": MEDUSA_LANCER, "bondLimitTarget": 12 }),
            Some(12),
        );
        settle(
            &mut runtime,
            &[
                (SABER, leveled(BondColumnState::Max, false)),
                (OTHER, leveled(BondColumnState::Max, false)),
            ],
        );
        assert!(!stops(&mut runtime, &[medusa(10), medusa(10)]));
        assert!(runtime.release_pending());
    }

    #[test]
    fn no_goal_at_all_stops_as_usual() {
        // Mash's cap equals the level, which used to pass for her level-up.
        let mut runtime = runtime(json!({ "slotIndex": 4, "servantId": MEDUSA_LANCER }), None);
        assert_eq!(runtime.columns_to_read(), [1]);
        settle(&mut runtime, &[]);
        assert!(stops(&mut runtime, &[medusa(10)]));
        assert!(!runtime.release_pending());
    }

    #[test]
    fn a_namesake_in_a_slot_left_empty_counts_too() {
        let mut runtime = runtime(json!(null), Some(12));
        settle(
            &mut runtime,
            &[(SABER, leveled(BondColumnState::Gaining, true))],
        );
        assert!(!stops(&mut runtime, &[medusa(11)]));
        runtime.finish_round();
        settle(
            &mut runtime,
            &[(EMPTY, leveled(BondColumnState::Max, false))],
        );
        assert!(stops(&mut runtime, &[medusa(10)]));
        assert_eq!(runtime.full_namesake(), Some(3));

        // Nobody may stand there, which must not delay every settlement.
        let mut reads = COLUMNS.map(|_| gaining());
        reads[EMPTY] = column(None);
        assert!(runtime.columns_complete(&COLUMNS, &reads));
        reads[SABER] = column(None);
        assert!(!runtime.columns_complete(&COLUMNS, &reads));
        assert!(!runtime.columns_complete(&COLUMNS, &[column(None); 5]));
    }

    #[test]
    fn marks_may_appear_after_the_totals() {
        let mut runtime = medusas();
        settle(&mut runtime, &[]);
        assert_eq!(runtime.full_namesake(), None);
        // Behind the overlay the total is hidden, but the marks show.
        settle(
            &mut runtime,
            &[(
                OTHER,
                BondColumn {
                    state: None,
                    leveled_up: true,
                    above_base_cap: true,
                },
            )],
        );
        assert!(stops(&mut runtime, &[medusa(11)]));
    }

    #[test]
    fn a_total_that_filled_up_since_the_last_battle_replaces_a_covered_mark() {
        let full = (OTHER, column(Some(BondColumnState::Max)));
        let mut runtime = medusas();
        settle(&mut runtime, &[]);
        runtime.finish_round();
        settle(&mut runtime, &[full]);
        assert!(stops(&mut runtime, &[medusa(10)]));

        // It may have been full all along when no earlier battle tells.
        let mut runtime = medusas();
        settle(&mut runtime, &[full]);
        assert!(!stops(&mut runtime, &[medusa(11)]));
        runtime.finish_round();
        settle(&mut runtime, &[full]);
        assert!(!stops(&mut runtime, &[medusa(11)]));
    }

    #[test]
    fn an_overlooked_full_bond_stops_a_round_later() {
        let mut runtime = medusas();
        let full = (OTHER, column(Some(BondColumnState::Max)));
        settle(&mut runtime, &[]);
        runtime.finish_round();
        // No overlay was seen. One reading alone may still be a mistake.
        settle(&mut runtime, &[full]);
        assert_eq!(runtime.overlooked_namesake(), None);
        runtime.finish_round();
        settle(&mut runtime, &[full]);
        assert_eq!(runtime.overlooked_namesake(), Some(4));

        // Someone else may stand there after the party page.
        runtime.forget_namesakes();
        settle(&mut runtime, &[full]);
        runtime.finish_round();
        settle(&mut runtime, &[full]);
        assert_eq!(runtime.overlooked_namesake(), None);
    }

    #[test]
    fn a_misread_total_is_forgotten_when_points_are_gained_again() {
        let mut runtime = medusas();
        let full = (OTHER, column(Some(BondColumnState::Max)));
        for changes in [&[][..], &[full], &[], &[full]] {
            settle(&mut runtime, changes);
            assert_eq!(runtime.overlooked_namesake(), None);
            runtime.finish_round();
        }
    }

    #[test]
    fn a_battle_starts_without_the_marks_of_the_last_one() {
        let mut runtime = medusas();
        settle(
            &mut runtime,
            &[(OTHER, leveled(BondColumnState::Gaining, true))],
        );
        assert!(runtime.full_namesake().is_some());
        runtime.finish_round();
        settle(
            &mut runtime,
            &[(SABER, leveled(BondColumnState::Gaining, true))],
        );
        assert!(!stops(&mut runtime, &[medusa(11)]));
    }

    #[test]
    fn an_unread_namesake_keeps_farming_with_a_warning() {
        let mut runtime = medusas();
        settle(&mut runtime, &[(OTHER, column(None))]);
        assert!(!stops(&mut runtime, &[medusa(10)]));
        assert_eq!(runtime.unread_namesake(&medusa(10)), Some(4));
        assert_eq!(runtime.unread_namesake(&medusa(9)), None);
        assert_eq!(runtime.unread_namesake(&level_up(Some(LANCER), 10)), None);
    }

    #[test]
    fn an_unread_own_column_falls_back_to_the_detail_check() {
        let mut runtime = medusas();
        assert!(!stops(&mut runtime, &[medusa(11)]));
        assert!(!runtime.release_pending());
        assert!(!stops(&mut runtime, &[medusa(12)]));
        assert!(runtime.release_pending());
        // The goal itself is only settled by the detail page.
        let mut runtime = medusas();
        runtime.targets[0].cap = Some(10);
        assert!(!stops(&mut runtime, &[medusa(12)]));
        assert!(runtime.release_pending() && !runtime.targets[0].reached_goal());
    }

    #[test]
    fn other_columns_are_read_only_when_they_can_stop_the_run() {
        assert_eq!(medusas().columns_to_read(), [0, 1, 2, 3]);
        // Oberon and Mash share their names with nobody.
        let mut config = config();
        config.stop_on_bond_max_level = true;
        assert_eq!(
            BondLimitRuntime::new(&config, Server::Cn).columns_to_read(),
            [0, 1]
        );
        config.servant_selections[0].servant_id = MEDUSA_SABER;
        assert_eq!(
            BondLimitRuntime::new(&config, Server::Cn).columns_to_read(),
            [0, 1, 2, 3]
        );
        config.stop_on_bond_max_level = false;
        assert_eq!(
            BondLimitRuntime::new(&config, Server::Cn).columns_to_read(),
            [0, 1]
        );
    }
}

#[test]
fn unknown_cap_starts_checking_from_the_base_cap() {
    let mut runtime = BondLimitRuntime::new(&config(), Server::Cn);
    assert!(runtime.observe_level_up(&level_up(Some(MASH), 9)));
    assert!(!runtime.release_pending());
    assert!(runtime.observe_level_up(&level_up(Some(MASH), 10)));
    assert!(runtime.release_pending());
}

#[test]
fn several_capped_columns_are_released_one_after_another() {
    let mut runtime = checked();
    let max = column(Some(BondColumnState::Max));
    runtime.observe_columns(
        &[0, 1],
        &[column(Some(BondColumnState::Gaining)), column(None)],
    );
    assert!(!runtime.release_pending());
    runtime.observe_columns(&[0, 1], &[max, max]);
    assert_eq!(runtime.next_check().unwrap().slot_index, 1);
    runtime.resolve(1, Some(14), false);
    assert_eq!(runtime.next_check().unwrap().slot_index, 2);
    assert!(runtime.release_pending());
    runtime.resolve(2, Some(14), false);
    assert!(runtime.next_check().is_none() && !runtime.release_pending());
    // The raised cap is what the next level-up is measured against.
    assert!(runtime.observe_level_up(&level_up(Some(OBERON), 13)));
    assert!(!runtime.release_pending());
    runtime.observe_level_up(&level_up(Some(OBERON), 14));
    assert!(runtime.release_pending());
}

#[test]
fn contradicted_column_cannot_force_a_detour_every_round() {
    let mut runtime = checked();
    runtime.observe_columns(&[0], &[column(Some(BondColumnState::Max))]);
    runtime.resolve(1, Some(13), true);
    assert_eq!(runtime.columns_to_read(), [1]);
    // A real level-up still counts.
    runtime.observe_level_up(&level_up(Some(OBERON), 13));
    assert!(runtime.release_pending());
}

#[test]
fn detail_page_decides_from_level_and_visible_button() {
    let detail = |level: u32, cap: u32, button: bool| {
        page(json!({
            "page": "detail", "servantMatched": true, "level": level, "cap": cap,
            "button": button.then(|| json!({ "x": 0.89, "y": 0.88 })),
        }))
    };
    assert_eq!(
        detail_decision(&detail(12, 13, false), 15),
        Some(DetailDecision::BelowCap)
    );
    // A button without a full level must not be followed.
    assert_eq!(
        detail_decision(&detail(12, 13, true), 15),
        Some(DetailDecision::BelowCap)
    );
    assert_eq!(
        detail_decision(&detail(13, 13, true), 15),
        Some(DetailDecision::OpenRelease)
    );
    assert_eq!(
        detail_decision(&detail(15, 15, false), 15),
        Some(DetailDecision::ReachedGoal)
    );
    assert_eq!(
        detail_decision(&detail(10, 10, false), 15),
        Some(DetailDecision::Unavailable("当前无法开放羁绊上限"))
    );
    assert_eq!(
        detail_decision(&page(json!({ "page": "detail" })), 15),
        None
    );
}

#[test]
fn release_needs_the_exact_cap_step_and_one_affordable_lantern() {
    assert_eq!(release_blocker(&release_page(json!({})), 13), None);
    assert_eq!(
        release_blocker(&release_page(json!({ "owned": 0 })), 13),
        Some("梦火不足")
    );
    assert_eq!(
        release_blocker(&release_page(json!({ "qpOwned": 1 })), 13),
        Some("量子不足")
    );
    for change in [
        json!({ "required": 2 }),
        json!({ "required": null }),
        json!({ "owned": null }),
        json!({ "nextCap": 15 }),
        json!({ "level": 12 }),
        json!({ "button": null }),
    ] {
        assert_eq!(
            release_blocker(&release_page(change.clone()), 13),
            Some("开放页内容无法确认"),
            "{change}"
        );
    }
    // The page of another servant shows a different cap.
    assert_eq!(
        release_blocker(&release_page(json!({})), 10),
        Some("开放页内容无法确认")
    );
}

/// Oberon stops at 14 while the cap is still 13; Mash is already past 13.
fn with_goals() -> BondLimitRuntime {
    let mut config = config();
    config.servant_selections[0].bond_limit_target = Some(14);
    config.servant_selections[1].bond_limit_target = Some(13);
    let mut runtime = BondLimitRuntime::new(&config, Server::Cn);
    runtime.resolve(1, Some(13), true);
    runtime.resolve(2, Some(14), false);
    runtime
}

#[test]
fn a_full_bond_at_the_goal_neither_detours_nor_stops_the_run() {
    let mut runtime = with_goals();
    // Mash reached the goal, so its column no longer matters.
    assert_eq!(runtime.columns_to_read(), [0]);
    assert!(runtime.observe_level_up(&level_up(Some(MASH), 14)));
    assert!(!runtime.release_pending());

    // Oberon is released once to 14 and then left alone at 14/14.
    assert!(runtime.observe_level_up(&level_up(Some(OBERON), 13)));
    assert!(runtime.release_pending());
    runtime.resolve(1, Some(14), false);
    for name in [Some(OBERON), None] {
        assert!(runtime.observe_level_up(&level_up(name, 14)));
    }
    assert!(!runtime.release_pending());
    assert!(runtime.columns_to_read().is_empty());
}

#[test]
fn a_goal_opened_before_the_run_is_recognized_from_the_level_alone() {
    let mut config = config();
    config.servant_selections[0].bond_limit_target = Some(12);
    let mut runtime = BondLimitRuntime::new(&config, Server::Cn);
    assert!(runtime.observe_level_up(&level_up(Some(OBERON), 12)));
    assert!(!runtime.release_pending());
    assert_eq!(runtime.columns_to_read(), [1]);
}

#[test]
fn the_goal_wins_over_an_offered_release_button() {
    let detail = |level: u32, cap: u32, button: bool| {
        page(json!({
            "page": "detail", "servantMatched": true, "level": level, "cap": cap,
            "button": button.then(|| json!({ "x": 0.89, "y": 0.88 })),
        }))
    };
    for (level, cap) in [(14, 14), (12, 14), (15, 15)] {
        assert_eq!(
            detail_decision(&detail(level, cap, true), 14),
            Some(DetailDecision::ReachedGoal)
        );
    }
    assert_eq!(
        detail_decision(&detail(13, 13, true), 14),
        Some(DetailDecision::OpenRelease)
    );
    assert_eq!(
        detail_decision(&detail(13, 13, false), 14),
        Some(DetailDecision::Unavailable("当前无法开放羁绊上限"))
    );
}
