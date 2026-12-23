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

#[test]
fn shared_name_means_the_servant_in_the_party() {
    // The overlay only says "美杜莎"; the reader reports the lancer first.
    const MEDUSA_LANCER: u32 = 146;
    const MEDUSA_SABER: u32 = 384;
    let party = |other: u32| {
        let mut config = config();
        config.servant_selections[0].servant_id = MEDUSA_SABER;
        config.servant_selections[0].bond_limit_target = Some(11);
        config.servant_selections[2].servant_id = other;
        let mut runtime = BondLimitRuntime::new(&config, Server::Cn);
        runtime.resolve(1, Some(10), true);
        runtime.resolve(2, Some(14), true);
        runtime
    };
    let medusa = |level: u32| -> BondLevelUpReadResult {
        serde_json::from_value(json!({
            "ok": true, "bondLevelAfter": level, "servantCollectionNo": MEDUSA_LANCER,
            "servantCollectionNos": [MEDUSA_LANCER, MEDUSA_SABER],
        }))
        .unwrap()
    };

    let mut runtime = party(LANCER);
    assert!(runtime.observe_level_up(&medusa(9)));
    assert!(!runtime.release_pending());
    assert!(runtime.observe_level_up(&medusa(10)));
    assert_eq!(runtime.next_check().unwrap().servant_id, MEDUSA_SABER);
    assert!(runtime.release_pending());

    // The lancer may sit in a slot left empty in Mash, so a shared name only
    // schedules the detail check and never settles the goal.
    let mut runtime = party(LANCER);
    assert!(runtime.observe_level_up(&medusa(11)));
    assert!(runtime.release_pending() && !runtime.targets[0].reached_goal());

    // With both in the party the other one may have leveled up: it must not
    // settle the goal, while a level equal to the cap still gets checked.
    let mut runtime = party(MEDUSA_LANCER);
    runtime.observe_level_up(&medusa(11));
    assert!(!runtime.release_pending() && !runtime.targets[0].reached_goal());
    assert!(runtime.observe_level_up(&medusa(10)));
    assert!(runtime.release_pending());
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
    let max = Some(BondColumnState::Max);
    runtime.observe_columns(&[0, 1], &[Some(BondColumnState::Gaining), None]);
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
    runtime.observe_columns(&[0], &[Some(BondColumnState::Max)]);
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
