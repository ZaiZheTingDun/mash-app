use super::*;

#[test]
fn support_class_filter_keeps_single_tap_for_jp_extra_and_cn_standard_classes() {
    let jp_extra = support_class_filter_action(Server::Jp, "ruler", true, false).unwrap();
    let jp_draco = support_class_filter_action(Server::Jp, "beast", true, false).unwrap();
    let jp_ereshkigal = support_class_filter_action(Server::Jp, "beasteresh", true, false).unwrap();
    let jp_u_olga_marie =
        support_class_filter_action(Server::Jp, "unbeastolgamarie", true, false).unwrap();
    let cn_standard = support_class_filter_action(Server::Cn, "caster", true, false).unwrap();

    for (action, expected) in [
        (jp_extra, SUPPORT_TAB_EXTRA),
        (jp_draco, SUPPORT_TAB_EXTRA),
        (jp_ereshkigal, SUPPORT_TAB_EXTRA),
        (jp_u_olga_marie, SUPPORT_TAB_EXTRA),
        (cn_standard, SUPPORT_TAB_CASTER),
    ] {
        let SupportClassFilterAction::Tap(point) = action else {
            panic!("expected a single class-tab tap");
        };
        approx(point.x, expected.x);
        approx(point.y, expected.y);
    }
}

#[test]
fn support_class_filter_uses_cn_extra_dialog_slots() {
    let expected = [
        ("shielder", "盾兵", 0.260, 0.427),
        ("ruler", "裁定者", 0.420, 0.427),
        ("avenger", "复仇者", 0.580, 0.427),
        ("mooncancer", "月之癌", 0.740, 0.427),
        ("alterego", "他人格", 0.260, 0.649),
        ("foreigner", "降临者", 0.420, 0.649),
        ("pretender", "身披角色者", 0.580, 0.649),
        ("beasteresh", "兽", 0.740, 0.649),
        ("unbeastolgamarie", "兽", 0.740, 0.649),
    ];

    for (class_name, label, x, y) in expected {
        let action = support_class_filter_action(Server::Cn, class_name, true, false).unwrap();
        let SupportClassFilterAction::CnExtra(extra) = action else {
            panic!("expected CN EXTRA dialog action for {class_name}");
        };
        assert_eq!(extra.label, label);
        approx(extra.point.x, x);
        approx(extra.point.y, y);
    }
}

#[test]
fn support_class_filter_reuses_saved_cn_extra_choice_after_first_configuration() {
    let action = support_class_filter_action(Server::Cn, "foreigner", true, true).unwrap();
    let SupportClassFilterAction::Tap(point) = action else {
        panic!("expected saved CN EXTRA choice to reuse the ordinary tab");
    };
    approx(point.x, SUPPORT_TAB_EXTRA.x);
    approx(point.y, SUPPORT_TAB_EXTRA.y);
}

#[test]
fn support_class_filter_rejects_enemy_only_beast_variants() {
    assert!(support_class_filter_action(Server::Jp, "beastii", true, false).is_none());
    assert!(support_class_filter_action(Server::Cn, "beastii", true, false).is_none());
}

#[test]
fn support_class_filter_uses_plain_extra_tab_when_cn_extra_filter_is_disabled() {
    let action = support_class_filter_action(Server::Cn, "unbeastolgamarie", false, false).unwrap();
    let SupportClassFilterAction::Tap(point) = action else {
        panic!("expected disabled CN EXTRA filtering to use the ordinary tab");
    };
    approx(point.x, SUPPORT_TAB_EXTRA.x);
    approx(point.y, SUPPORT_TAB_EXTRA.y);
}

#[test]
fn cn_extra_filter_uses_retriable_two_second_press_and_waits_for_result_overlay() {
    assert_eq!(SUPPORT_EXTRA_FILTER_LONG_PRESS_MS, 2000);
    assert_eq!(SUPPORT_EXTRA_FILTER_CONFIRM_PRESS_MS, 100);
    assert_eq!(SUPPORT_EXTRA_FILTER_RESULT_SETTLE, Duration::from_secs(2));
    assert!(should_retry_support_extra_filter_dialog(
        SupportExtraFilterDialogWait::TimedOut
    ));
    assert!(!should_retry_support_extra_filter_dialog(
        SupportExtraFilterDialogWait::Matched
    ));
    assert!(!should_retry_support_extra_filter_dialog(
        SupportExtraFilterDialogWait::Aborted
    ));
}

#[test]
fn support_level_meets_treats_none_requirement_as_any() {
    assert!(support_level_meets(None, None));
    assert!(support_level_meets(Some(1), None));
    assert!(!support_level_meets(None, Some(1)));
    assert!(!support_level_meets(Some(4), Some(5)));
    assert!(support_level_meets(Some(5), Some(5)));
    assert!(support_level_meets(Some(10), Some(5)));
}

#[test]
fn support_level_filtering_is_enabled_for_jp_and_cn() {
    assert!(support_level_filtering_enabled(Server::Jp));
    assert!(support_level_filtering_enabled(Server::Cn));
}

#[test]
fn support_servant_level_filter_accepts_levels_at_or_above_the_minimum() {
    let mut payload = minimal_run_config_json();
    payload["supportServantLevelMin"] = serde_json::json!(120);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();

    let mut row = support_row(None, vec![], vec![]);
    row.servant_level = Some(119);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Jp, &cfg, &row, &mut progress,),
        SupportLevelFilter::Fail("从者等级 ≥ 120（实际 119）".into())
    );

    row.servant_level = Some(120);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Cn, &cfg, &row, &mut progress,),
        SupportLevelFilter::Pass
    );

    row.servant_level = None;
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Cn, &cfg, &row, &mut progress,),
        SupportLevelFilter::Fail("从者等级 ≥ 120（实际 -）".into())
    );
}

#[test]
fn support_row_tap_point_uses_left_side_of_confirm_button_anchor() {
    let mut row = support_row(None, vec![], vec![]);
    row.tap = Point::new(0.30, 0.55);
    row.score_anchor = Some(NormRect {
        x: 0.85,
        y: 0.86,
        w: 0.08,
        h: 0.06,
    });

    let point = support_row_tap_point(&row);
    assert!((point.x - 0.82).abs() < 1e-9);
    assert!((point.y - 0.89).abs() < 1e-9);
}

#[test]
fn support_row_tap_point_falls_back_to_ocr_row_tap() {
    let mut row = support_row(None, vec![], vec![]);
    row.tap = Point::new(0.30, 0.55);

    let point = support_row_tap_point(&row);
    assert!((point.x - 0.30).abs() < 1e-9);
    assert!((point.y - 0.55).abs() < 1e-9);
}

#[test]
fn support_found_logs_use_readable_summary_and_keep_recognition_details_for_debug() {
    let mut row = support_row(Some("owned"), vec![Some(10), Some(10), Some(10)], vec![]);
    row.name_score = 0.89;
    row.np_score = 1.0;
    row.star_map_score = Some(62);
    row.grand_star_map_score = Some(16);
    row.skill_level_diagnostics = vec![
        serde_json::json!({"level": 10, "score": 0.84, "source": "support_template10"}),
        serde_json::json!({"level": 10, "score": 0.88, "source": "support_template10"}),
        serde_json::json!({"level": 10, "score": 0.84, "source": "support_template10"}),
    ];

    assert_eq!(
        support_found_summary("教えて！シエル先生", &row),
        "找到助战 [教えて！シエル先生] 宝具等级 [5] 技能 [10,10,10] 星图分值 [+62/+16]"
    );
    assert_eq!(
        support_found_debug_detail("教えて！シエル先生", &row),
        "找到助战 教えて！シエル先生 (name 0.89, np 1.00) skill [1:10@0.84/support_template10 2:10@0.88/support_template10 3:10@0.84/support_template10]"
    );
}

#[test]
fn support_found_summary_marks_unread_details_with_dashes() {
    let mut row = support_row(None, vec![], vec![]);
    row.np_level = None;

    assert_eq!(
        support_found_summary("哈贝特洛特", &row),
        "找到助战 [哈贝特洛特] 宝具等级 [-] 技能 [-] 星图分值 [-/-]"
    );
}

#[test]
fn support_score_filter_handles_ordinary_and_grand_thresholds() {
    let mut payload = minimal_run_config_json();
    payload["supportStarMapScoreMin"] = serde_json::json!(40);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();
    let mut row = support_row(None, vec![], vec![]);
    row.star_map_score = Some(40);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Cn, &cfg, &row, &mut progress,),
        SupportLevelFilter::Pass
    );
    row.star_map_score = Some(39);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Jp, &cfg, &row, &mut progress,),
        SupportLevelFilter::Fail("星图分值 ≥ 40（实际 39）".into())
    );

    let mut payload = minimal_run_config_json();
    payload["supportGrandMode"] = serde_json::json!(true);
    payload["supportStarMapScoreMin"] = serde_json::json!(62);
    payload["supportGrandStarMapScoreMin"] = serde_json::json!(16);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    row.star_map_score = Some(62);
    row.grand_star_map_score = Some(15);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Jp, &cfg, &row, &mut progress,),
        SupportLevelFilter::Fail("冠位星图分值 ≥ 16（实际 15）".into())
    );
    row.grand_star_map_score = Some(16);
    assert_eq!(
        support_row_matches_level_requirements_with_progress(Server::Jp, &cfg, &row, &mut progress,),
        SupportLevelFilter::Pass
    );
}

#[test]
fn portrait_match_still_needs_levels_skills_and_score_before_selection() {
    let mut cfg: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    cfg.support_servant_id = Some(315);
    cfg.support_servant_level_min = Some(80);
    cfg.support_noble_phantasm_level_min = Some(5);
    cfg.support_skill_level_mins[0] = Some(10);
    cfg.support_star_map_score_min = Some(40);
    let mut second = support_row(Some("owned"), vec![Some(10); 3], vec![]);
    second.score_anchor = Some(anchor_at_y(0.61));
    second.servant_level = Some(80);
    second.star_map_score = Some(40);
    for (level, np, skill, score) in [
        (79, Some(5), 10, 40),
        (80, None, 10, 40),
        (80, Some(5), 9, 40),
        (80, Some(5), 10, 39),
    ] {
        let mut first = portrait_support_row(0.33);
        first.servant_level = Some(level);
        first.np_level = np;
        first.skill_panel = Some("owned".into());
        first.skill_levels = vec![Some(skill); 3];
        first.star_map_score = Some(score);
        let mut progress = SupportLevelPanelProgress::default();
        let mut observations = Vec::new();
        for (index, row) in [&first, &second].into_iter().enumerate() {
            let filter = support_row_matches_level_requirements_with_progress(
                Server::Cn,
                &cfg,
                row,
                &mut progress,
            );
            observations.push(SupportLevelCandidateObservation {
                index,
                key: progress.candidate_key.clone().unwrap_or_default(),
                filter,
                toggle_taps: progress.current_toggle_taps(),
                diagnostic: String::new(),
            });
        }
        assert_eq!(
            support_level_scan_action(&observations),
            SupportLevelScanAction::Select(1)
        );
    }
}

#[test]
fn anchored_skill_progress_survives_ocr_misses_but_not_row_or_page_changes() {
    let mut cfg: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    cfg.support_servant_id = Some(315);
    cfg.support_servant_variant_key = Some("315:1".into());
    cfg.support_skill_level_mins[0] = Some(10);
    cfg.support_append_skill_level_mins[1] = Some(10);
    let mut search = SupportSearch::default();
    let check = |search: &mut SupportSearch, row: &SupportRowMatch| {
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            row,
            &mut search.levels,
        )
    };

    let mut owned = support_row(Some("owned"), vec![Some(10); 3], vec![]);
    owned.score_anchor = Some(anchor_at_y(212.0 / 720.0));
    assert_eq!(
        check(&mut search, &owned),
        SupportLevelFilter::WaitingForPanel
    );
    assert_eq!(search.levels.increment_current_toggle_taps(), 1);

    let append_row = |y| SupportRowMatch {
        skill_panel: Some("append".into()),
        append_skill_levels: vec![None, Some(10), None, None, None],
        ..portrait_support_row(y)
    };
    assert_eq!(
        check(&mut search, &append_row(0.61)),
        SupportLevelFilter::WaitingForPanel
    );
    assert_eq!(search.levels.current_toggle_taps(), 0);

    // At 720p the same button can move from pixel 212 to 213, crossing
    // the old decimal rounding boundary while both labels disappear.
    let append = append_row(213.0 / 720.0);
    assert_eq!(check(&mut search, &append), SupportLevelFilter::Pass);
    assert_eq!(search.levels.current_toggle_taps(), 1);

    // Each new page needs both panels again even at the exact same position.
    for next_page in [Some(1), Some(0), None] {
        match next_page {
            Some(count) => search.begin_page(count),
            None => search.refresh(),
        }
        assert_eq!(
            check(&mut search, &append),
            SupportLevelFilter::WaitingForPanel
        );
        assert_eq!(search.levels.current_toggle_taps(), 0);
        search.levels.increment_current_toggle_taps();
        assert_eq!(check(&mut search, &owned), SupportLevelFilter::Pass);
    }
}

#[test]
fn anchored_skill_progress_uses_nearest_original_position_for_the_same_target() {
    let mut cfg: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    cfg.support_servant_id = Some(315);
    cfg.support_skill_level_mins[1] = Some(10);
    cfg.support_append_skill_level_mins[1] = Some(10);
    let mut progress = SupportLevelPanelProgress::default();
    let owned = |y| SupportRowMatch {
        skill_panel: Some("owned".into()),
        skill_levels: vec![Some(6), Some(10), Some(6)],
        ..portrait_support_row(y)
    };
    let check = |cfg: &RunConfig, progress: &mut SupportLevelPanelProgress, y| {
        assert_eq!(
            support_row_matches_level_requirements_with_progress(
                Server::Cn,
                cfg,
                &owned(y),
                progress,
            ),
            SupportLevelFilter::WaitingForPanel
        );
        progress.current_toggle_taps()
    };

    assert_eq!(check(&cfg, &mut progress, 0.30), 0);
    progress.increment_current_toggle_taps();
    assert_eq!(check(&cfg, &mut progress, 0.32), 1);
    // A further small shift is outside the initial row's range.
    assert_eq!(check(&cfg, &mut progress, 0.336), 0);
    // Both positions are now close enough. The nearest one owns the budget.
    assert_eq!(check(&cfg, &mut progress, 0.319), 0);
    assert_eq!(check(&cfg, &mut progress, 0.317), 1);
    cfg.support_servant_id = Some(1);
    cfg.support_servant_variant_key = Some("1:1".into());
    assert_eq!(check(&cfg, &mut progress, 0.30), 0);
    progress.increment_current_toggle_taps();
    cfg.support_servant_variant_key = Some("1:2".into());
    assert_eq!(check(&cfg, &mut progress, 0.30), 0);
}

#[test]
fn support_level_progress_keeps_separate_state_when_rows_alternate() {
    // OCR can return two same-named rows at different y positions after a
    // panel toggle. Each physical row must retain its own panel evidence and
    // toggle budget; otherwise the runner can keep resetting the budget and
    // clicking forever without ever selecting or skipping a row.
    let mut payload = minimal_run_config_json();
    payload["supportServantId"] = serde_json::json!(315);
    payload["supportSkillLevelMins"] = serde_json::json!([10, null, null]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, null]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();

    let mut row_a = support_row(Some("owned"), vec![Some(10), None, None], vec![]);
    row_a.row_region.y = 0.419;
    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &row_a,
            &mut progress,
        ),
        SupportLevelFilter::WaitingForPanel
    );
    assert!(progress.current_candidate().unwrap().owned_met);
    assert_eq!(progress.current_toggle_taps(), 0);
    progress.increment_current_toggle_taps();

    // The next OCR result is a different row on the append panel. It gets a
    // fresh state, while row A's owned evidence and tap count remain stored.
    let mut row_b = support_row(
        Some("append"),
        vec![],
        vec![None, Some(10), None, None, None],
    );
    row_b.row_region.y = 0.694;
    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &row_b,
            &mut progress,
        ),
        SupportLevelFilter::WaitingForPanel
    );
    assert!(!progress.current_candidate().unwrap().owned_met);
    assert!(progress.current_candidate().unwrap().append_met);
    assert_eq!(progress.current_toggle_taps(), 0);
    progress.increment_current_toggle_taps();

    // When row A reappears on the append panel, its owned evidence is reused
    // and the row passes instead of starting from an empty accumulator.
    row_a.skill_panel = Some("append".into());
    row_a.skill_levels.clear();
    row_a.append_skill_levels = vec![None, Some(10), None, None, None];
    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &row_a,
            &mut progress,
        ),
        SupportLevelFilter::Pass
    );
    assert_eq!(progress.current_toggle_taps(), 1);
}

#[test]
fn support_level_progress_keeps_toggle_budget_per_candidate() {
    let mut payload = minimal_run_config_json();
    payload["supportSkillLevelMins"] = serde_json::json!([10, null, null]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, null]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();

    let mut row_a = support_row(Some("owned"), vec![Some(10), None, None], vec![]);
    row_a.row_region.y = 0.419;
    support_row_matches_level_requirements_with_progress(Server::Cn, &cfg, &row_a, &mut progress);
    progress.increment_current_toggle_taps();

    let mut row_b = support_row(
        Some("append"),
        vec![],
        vec![None, Some(10), None, None, None],
    );
    row_b.row_region.y = 0.694;
    support_row_matches_level_requirements_with_progress(Server::Cn, &cfg, &row_b, &mut progress);
    progress.increment_current_toggle_taps();

    // Returning to row A must restore its previous count instead of taking
    // row B's count or resetting to zero.
    support_row_matches_level_requirements_with_progress(Server::Cn, &cfg, &row_a, &mut progress);
    assert_eq!(progress.current_toggle_taps(), 1);
}

#[test]
fn support_level_scan_checks_later_passing_row_before_toggling() {
    let mut payload = minimal_run_config_json();
    payload["supportSkillLevelMins"] = serde_json::json!([10, null, null]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, null]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();

    // Row A is below the owned-skill requirement, while row B passes it.
    let mut row_a_owned = support_row(Some("owned"), vec![Some(9), None, None], vec![]);
    row_a_owned.row_region.y = 0.419;
    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &row_a_owned,
            &mut progress,
        ),
        SupportLevelFilter::Fail("持有技能 1 ≥ 10（实际 9）".into())
    );
    let mut row_b_owned = support_row(Some("owned"), vec![Some(10), None, None], vec![]);
    row_b_owned.row_region.y = 0.694;
    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &row_b_owned,
            &mut progress,
        ),
        SupportLevelFilter::WaitingForPanel
    );

    // On the append panel, A still waits because its owned panel failed, but
    // B now satisfies both panels and must be selected in the same scan.
    let mut row_a_append = support_row(
        Some("append"),
        vec![],
        vec![None, Some(10), None, None, None],
    );
    row_a_append.row_region.y = 0.419;
    let a_filter = support_row_matches_level_requirements_with_progress(
        Server::Cn,
        &cfg,
        &row_a_append,
        &mut progress,
    );
    assert_eq!(a_filter, SupportLevelFilter::WaitingForPanel);
    let a_key = progress.candidate_key.clone().unwrap();
    let mut row_b_append = row_a_append.clone();
    row_b_append.row_region.y = 0.694;
    let b_filter = support_row_matches_level_requirements_with_progress(
        Server::Cn,
        &cfg,
        &row_b_append,
        &mut progress,
    );
    assert_eq!(b_filter, SupportLevelFilter::Pass);
    let b_key = progress.candidate_key.clone().unwrap();

    let observations = vec![
        SupportLevelCandidateObservation {
            index: 0,
            key: a_key,
            filter: a_filter,
            toggle_taps: 0,
            diagnostic: "first row still needs append panel".into(),
        },
        SupportLevelCandidateObservation {
            index: 1,
            key: b_key,
            filter: b_filter,
            toggle_taps: 0,
            diagnostic: String::new(),
        },
    ];

    // A waiting first row must not stop the scan from selecting a later row
    // whose owned and append panels have already both passed.
    assert_eq!(
        support_level_scan_action(&observations),
        SupportLevelScanAction::Select(1)
    );
}

#[test]
fn support_level_progress_keeps_exhausted_budget_when_row_reappears() {
    let mut progress = SupportLevelPanelProgress::default();
    progress.activate_candidate("row-a");
    for _ in 0..SUPPORT_SKILL_PANEL_MAX_TOGGLE_TAPS {
        progress.increment_current_toggle_taps();
    }
    progress.deactivate_current_candidate();

    // Another visible row becomes active while OCR temporarily misses row A.
    progress.activate_candidate("row-b");
    progress.deactivate_current_candidate();

    // Row A must remain exhausted when it is seen again, rather than
    // restarting its budget at one tap.
    progress.activate_candidate("row-a");
    assert_eq!(
        progress.current_toggle_taps(),
        SUPPORT_SKILL_PANEL_MAX_TOGGLE_TAPS
    );
    let action = support_level_scan_action(&[SupportLevelCandidateObservation {
        index: 0,
        key: "row-a".into(),
        filter: SupportLevelFilter::WaitingForPanel,
        toggle_taps: progress.current_toggle_taps(),
        diagnostic: "row A".into(),
    }]);
    assert_eq!(action, SupportLevelScanAction::Continue);
}

#[test]
fn support_level_filter_accumulates_owned_and_append_panels() {
    let mut payload = minimal_run_config_json();
    payload["supportSkillLevelMins"] = serde_json::json!([10, null, 9]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, null]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();

    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &support_row(Some("owned"), vec![Some(10), Some(1), Some(9)], vec![]),
            &mut progress,
        ),
        SupportLevelFilter::WaitingForPanel
    );
    assert!(progress.current_candidate().unwrap().owned_met);
    assert!(!progress.current_candidate().unwrap().append_met);

    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &support_row(
                Some("append"),
                vec![],
                vec![None, Some(10), None, None, None],
            ),
            &mut progress,
        ),
        SupportLevelFilter::Pass
    );
}

#[test]
fn support_level_filter_fails_visible_panel_before_waiting_for_other_panel() {
    let mut payload = minimal_run_config_json();
    payload["supportSkillLevelMins"] = serde_json::json!([10, null, null]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, null]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();
    let mut progress = SupportLevelPanelProgress::default();

    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &support_row(Some("owned"), vec![Some(9), Some(10), Some(10)], vec![]),
            &mut progress,
        ),
        SupportLevelFilter::Fail("持有技能 1 ≥ 10（实际 9）".into())
    );
    assert!(!progress.current_candidate().unwrap().owned_met);
}

#[test]
fn support_level_filter_reports_first_mismatch_per_panel() {
    // The Fail payload is what the runner surfaces in the UI log,
    // so pin the format down: NP / 持有 / 追加 each get their own
    // labelled reason, with the offending slot index (1-based)
    // and the OCR'd actual value (or `-` when not detected).
    let mut payload = minimal_run_config_json();
    payload["supportNoblePhantasmLevelMin"] = serde_json::json!(5);
    payload["supportSkillLevelMins"] = serde_json::json!([10, 10, 10]);
    payload["supportAppendSkillLevelMins"] = serde_json::json!([null, 10, null, null, null]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    // NP miss is checked before the panel branch is even consulted,
    // so a row whose owned panel would otherwise pass still fails
    // early with an NP reason.
    let mut progress = SupportLevelPanelProgress::default();
    let mut np_low = support_row(Some("owned"), vec![Some(10), Some(10), Some(10)], vec![]);
    np_low.np_level = Some(3);
    for server in [Server::Jp, Server::Cn] {
        assert_eq!(
            support_row_matches_level_requirements_with_progress(
                server,
                &cfg,
                &np_low,
                &mut progress,
            ),
            SupportLevelFilter::Fail("宝具 ≥ 5（实际 3）".into())
        );
    }

    // Owned miss reports the first failing slot — slot 2 here —
    // even though slot 3 also fails downstream.
    let mut progress = SupportLevelPanelProgress::default();
    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &support_row(Some("owned"), vec![Some(10), Some(8), Some(7)], vec![]),
            &mut progress,
        ),
        SupportLevelFilter::Fail("持有技能 2 ≥ 10（实际 8）".into())
    );

    // Append miss with `None` value ⇒ formatted as `-` so
    // "skill icon never OCR'd" reads distinctly from "level 0".
    let mut progress = SupportLevelPanelProgress::default();
    assert_eq!(
        support_row_matches_level_requirements_with_progress(
            Server::Cn,
            &cfg,
            &support_row(Some("append"), vec![], vec![None, None, None, None, None],),
            &mut progress,
        ),
        SupportLevelFilter::Fail("追加技能 2 ≥ 10（实际 -）".into())
    );
}
