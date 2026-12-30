use super::*;

#[test]
fn ce_search_region_uses_fixed_ce_column_and_anchor_y() {
    let anchor = NormRect {
        x: 0.84,
        y: 0.29,
        w: 0.07,
        h: 0.06,
    };
    let out = ce_search_region(anchor);
    approx(out.x, SUPPORT_CE_X);
    approx(
        out.y,
        0.29 + SUPPORT_CE_CENTER_FROM_BUTTON_TOP_Y - SUPPORT_CE_H / 2.0,
    );
    approx(out.w, SUPPORT_CE_W);
    approx(out.h, SUPPORT_CE_H);
}

#[test]
fn ce_search_region_tracks_anchor_when_list_scrolls() {
    let anchor = NormRect {
        x: 0.84,
        y: 0.61,
        w: 0.07,
        h: 0.06,
    };
    let out = ce_search_region(anchor);
    approx(out.x, SUPPORT_CE_X);
    approx(
        out.y,
        0.61 + SUPPORT_CE_CENTER_FROM_BUTTON_TOP_Y - SUPPORT_CE_H / 2.0,
    );
}

#[test]
fn grand_ce_search_region_anchors_to_confirm_button() {
    let region = NormRect {
        x: 0.30,
        y: 0.40,
        w: 0.50,
        h: 0.10,
    };
    let mut row = support_row(None, vec![], vec![]);
    row.row_region = region;
    row.score_anchor = Some(NormRect {
        x: 0.80,
        y: 0.60,
        w: 0.04,
        h: 0.06,
    });
    let first = grand_ce_search_region(&row, 0).unwrap();
    let second = grand_ce_search_region(&row, 1).unwrap();
    let third = grand_ce_search_region(&row, 2).unwrap();

    assert!(first.y < second.y);
    assert!(second.y < third.y);
    approx(first.x, SUPPORT_GRAND_CE_X);
    approx(first.w, SUPPORT_GRAND_CE_W);
    approx(
        third.y + third.h / 2.0,
        0.60 + SUPPORT_GRAND_CE_THIRD_CENTER_FROM_BUTTON_TOP_Y,
    );
    assert!(grand_ce_search_region(&row, 3).is_none());
}

#[test]
fn ordinary_support_ce_ids_deduplicates_and_caps_the_allow_list() {
    let mut payload = minimal_run_config_json();
    payload["supportCraftEssenceId"] = serde_json::json!(99);
    payload["supportCraftEssenceIds"] = serde_json::json!([1, 2, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(
        ordinary_support_ce_ids(&cfg),
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    );
}

#[test]
fn grand_support_ce_ids_caps_outer_slots_and_keeps_middle_slot_single() {
    let mut payload = minimal_run_config_json();
    payload["supportGrandCraftEssenceIds"] = serde_json::json!([99, 88, 77]);
    payload["supportGrandCraftEssenceIdLists"] =
        serde_json::json!([[1, 2, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11], [20, 21], [30, 31]]);
    let cfg: RunConfig = serde_json::from_value(payload).unwrap();

    assert_eq!(
        grand_support_ce_ids(&cfg, 0),
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    );
    assert_eq!(grand_support_ce_ids(&cfg, 1), vec![20]);
    assert_eq!(grand_support_ce_ids(&cfg, 2), vec![30, 31, 77]);
}

// ── CE mismatch reason / debug_summary separation ────────────────────────────

fn artwork_check(variant: &str, score: f64, threshold: f64, passed: bool) -> SupportCeArtworkCheck {
    SupportCeArtworkCheck {
        variant: variant.to_string(),
        region_kind: "ce".to_string(),
        score,
        threshold,
        passed,
        selected: passed,
        error: None,
    }
}

fn icon_check(kind: &str, score: f64, threshold: f64, passed: bool) -> SupportCeIconCheck {
    SupportCeIconCheck {
        kind: kind.to_string(),
        template_key: format!("{kind}_template"),
        region: NormRect {
            x: 0.0,
            y: 0.0,
            w: 0.1,
            h: 0.1,
        },
        score,
        threshold,
        passed,
        error: None,
    }
}

fn ce_result() -> SupportCeVerificationResult {
    SupportCeVerificationResult {
        score: 0.0,
        passed: false,
        threshold: 0.0,
        full_gate_score: 0.0,
        full_gate_threshold: 0.80,
        full_gate_passed: true,
        error: None,
        icon_checks: vec![],
        artwork_checks: vec![],
    }
}

fn mismatch(
    label: &str,
    effective_threshold: f64,
    result: SupportCeVerificationResult,
) -> SupportCeMismatch {
    mismatch_from_ce_result(&result, effective_threshold)
        .expect("expected mismatch")
        .report(SupportCeSlot::Grand(0), label)
}

fn assert_reason_and_debug(
    mismatch: &SupportCeMismatch,
    expected_reason: &str,
    expected_debug_fragments: &[&str],
) {
    assert_eq!(mismatch.reason(), expected_reason);
    let debug = mismatch
        .debug_summary()
        .expect("debug_summary should be Some");
    for fragment in expected_debug_fragments {
        assert!(
            debug.contains(fragment),
            "debug summary should contain {fragment:?}, got {debug:?}"
        );
    }
}

#[test]
fn format_ce_verification_summary_empty_when_no_checks() {
    assert_eq!(format_ce_verification_summary(&[], &[]), "");
}

#[test]
fn format_ce_verification_summary_artwork_only() {
    let summary = format_ce_verification_summary(&[artwork_check("full", 0.85, 0.70, true)], &[]);
    assert!(summary.contains("完整匹配"), "should contain variant label");
    assert!(summary.contains("0.85"), "should contain score");
    assert!(summary.contains("0.70"), "should contain threshold");
    assert!(!summary.contains("满破"), "should not contain icon label");
}

#[test]
fn format_ce_verification_summary_includes_icon_check() {
    let summary = format_ce_verification_summary(&[], &[icon_check("mlb", 0.60, 0.75, false)]);
    assert!(summary.contains("满破图标"), "should contain mlb label");
    assert!(summary.contains("0.60"), "should contain score");
}

#[test]
fn mismatch_from_ce_result_none_when_passed() {
    let mut result = ce_result();
    result.score = 0.90;
    result.passed = true;
    assert!(mismatch_from_ce_result(&result, 0.70).is_none());
}

#[test]
fn mismatch_from_ce_result_plain_mismatch_reason_has_no_scores() {
    let mut result = ce_result();
    result.score = 0.55;
    result.artwork_checks = vec![artwork_check("full", 0.55, 0.70, false)];
    let mismatch = mismatch("礼装 1", 0.70, result);

    assert_reason_and_debug(&mismatch, "礼装 1 不匹配", &["完整匹配", "0.55"]);
}

#[test]
fn mismatch_from_ce_result_plain_mismatch_no_score_details_in_reason() {
    let mut result = ce_result();
    result.score = 0.55;
    result.artwork_checks = vec![artwork_check("full", 0.55, 0.70, false)];
    let mismatch = mismatch("礼装 1", 0.70, result);

    assert!(
        !mismatch.reason().contains("0.55"),
        "reason must not contain raw score"
    );
    assert!(
        !mismatch.reason().contains("完整匹配"),
        "reason must not contain variant label"
    );
}

#[test]
fn mismatch_from_ce_result_icon_mismatch_names_icon_kind() {
    let mut result = ce_result();
    result.score = 0.85;
    result.artwork_checks = vec![artwork_check("full", 0.85, 0.70, true)];
    result.icon_checks = vec![icon_check("mlb", 0.50, 0.75, false)];
    let mismatch = mismatch("礼装 2", 0.70, result);

    assert_reason_and_debug(&mismatch, "礼装 2 满破图标不匹配", &["满破图标"]);
    assert!(
        !mismatch.reason().contains("0.50"),
        "reason must not contain score"
    );
}

#[test]
fn mismatch_from_ce_result_full_gate_mismatch_reason_contains_scores_but_not_summary() {
    let mut result = ce_result();
    result.score = 0.90;
    result.artwork_checks = vec![
        artwork_check("full", 0.72, 0.80, false),
        artwork_check("center", 0.90, 0.70, true),
    ];
    result.full_gate_passed = false;
    result.full_gate_score = 0.72;
    result.full_gate_threshold = 0.80;

    let mismatch = mismatch("礼装 3", 0.70, result);

    assert!(
        mismatch.reason().contains("礼装 3 完整匹配不足"),
        "reason should start with label"
    );
    assert!(
        mismatch.reason().contains("0.72"),
        "reason should include gate score"
    );
    assert!(
        mismatch.reason().contains("0.80"),
        "reason should include gate threshold"
    );
    assert!(
        !mismatch.reason().contains("完整匹配（"),
        "reason must not contain variant summary"
    );
    assert_reason_and_debug(&mismatch, mismatch.reason(), &["完整匹配"]);
}

#[test]
fn ordinary_ce_reports_only_the_last_failed_candidate_and_preserves_its_diagnostics() {
    let templates = [PathBuf::from("first"), PathBuf::from("second")];
    let mut full_gate = ce_result();
    full_gate.score = 0.91;
    full_gate.full_gate_passed = false;
    full_gate.full_gate_score = 0.57;
    full_gate.full_gate_threshold = 0.65;
    full_gate.artwork_checks = vec![artwork_check("center", 0.91, 0.70, true)];
    let mut icon = ce_result();
    icon.icon_checks = vec![icon_check("mlb", 0.61, 0.75, false)];

    let run = |first: &SupportCeVerificationResult, second: &SupportCeVerificationResult| {
        let mut results = [first, second].into_iter();
        support_ce_candidates(SupportCeSlot::Ordinary, &templates, |_, _| {
            Ok(mismatch_from_ce_result(results.next().unwrap(), 0.70))
        })
        .unwrap()
        .unwrap()
    };
    let report = run(&icon, &full_gate);
    assert_reason_and_debug(
        &report,
        "礼装完整匹配不足（0.57/0.65）：当完整匹配不满足且中间匹配或右上匹配满足时，要求完整匹配至少为 0.65，可在设置调整",
        &["候选礼装 2：中间匹配（0.91/0.70）"],
    );
    let report = run(&full_gate, &icon);
    assert_reason_and_debug(
        &report,
        "礼装不匹配",
        &["候选礼装 2：满破图标（0.61/0.75）"],
    );
}

#[test]
fn grand_ce_reports_the_slot_candidate_and_specific_icon() {
    for (slot, kind, expected) in [
        (1, "grandBond", "冠位礼装 2 原始牵绊图标不匹配"),
        (1, "grandBondNp", "冠位礼装 2 冠位连接牵绊图标不匹配"),
        (2, "mlb", "冠位礼装 3 候选 2 满破图标不匹配"),
    ] {
        let mut result = ce_result();
        result.icon_checks = vec![icon_check(kind, 0.53, 0.75, false)];
        let templates = vec![PathBuf::from("template"); if slot == 1 { 1 } else { 2 }];
        let report = support_ce_candidates(SupportCeSlot::Grand(slot), &templates, |_, _| {
            Ok(mismatch_from_ce_result(&result, 0.70))
        })
        .unwrap()
        .unwrap();
        let label = if slot == 1 {
            "冠位礼装 2："
        } else {
            "冠位礼装 3 候选 2："
        };
        assert_reason_and_debug(&report, expected, &[label, "图标（0.53/0.75）"]);
    }
}

#[test]
fn ordinary_ce_classification_does_not_depend_on_diagnostic_wording() {
    for label in ["候选礼装 2", "外层说明含完整匹配不足的提示", "Candidate #2"] {
        let mut result = ce_result();
        result.artwork_checks = vec![artwork_check("full", 0.51, 0.70, false)];
        let report = mismatch_from_ce_result(&result, 0.70)
            .unwrap()
            .report(SupportCeSlot::Ordinary, label);
        assert_reason_and_debug(&report, "礼装不匹配", &[label, "完整匹配（0.51/0.70）"]);
    }
}

fn support_ce_policies() -> (SupportCePolicy, SupportCePolicy) {
    let settings = crate::commands::settings::RecognitionSettings {
        support_ce_threshold: 0.70,
        support_ce_full_gate_threshold: 0.60,
        support_mlb_icon_threshold: 0.76,
        support_bond_icon_threshold: 0.73,
        ..Default::default()
    };
    let debug = SupportCePolicy::for_debug(
        &settings,
        Some(false),
        Some([true, true, false]),
        Some("bondNp".into()),
    );
    let mut config: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    config.support_ce_threshold = 0.70;
    config.support_ce_full_gate_threshold = 0.60;
    config.support_mlb_icon_threshold = 0.76;
    config.support_bond_icon_threshold = 0.73;
    config.support_craft_essence_mlb_required = false;
    config.support_grand_craft_essence_mlb_required = [true, true, false];
    config.support_grand_bond_ce_mode = SupportGrandBondCeMode::BondNp;
    (debug, SupportCePolicy::for_run(&config))
}

#[test]
fn debug_and_live_support_ce_use_the_same_geometry_icons_and_effective_thresholds() {
    use crate::commands::debug::debug_support_ce_info;

    // Anchors for the JP event-bonus and CN Grand bond artwork in the CV suite.
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../sidecar/cv-code/tests/test_data/support");
    let (debug, live) = support_ce_policies();
    for (slot, template, anchor_y, reported, expected) in [
        (
            SupportCeSlot::Ordinary,
            "ce_1966_card.png",
            0.572,
            0.0,
            0.70,
        ),
        (
            SupportCeSlot::Grand(1),
            "ce_1893_card.png",
            509.0 / 1080.0,
            0.65,
            0.65,
        ),
    ] {
        let template = fixtures.join(template);
        let mut row = support_row(None, vec![], vec![]);
        row.score_anchor = Some(anchor_at_y(anchor_y));
        let grand = slot == SupportCeSlot::Grand(1);
        let mut response = ce_result();
        response.score = 0.68;
        response.threshold = reported;
        response.full_gate_passed = false;
        response.full_gate_score = 0.50;
        response.full_gate_threshold = 0.60;
        response.artwork_checks = vec![artwork_check("center", 0.68, expected, grand)];
        if grand {
            response.icon_checks = vec![icon_check("grandBondNp", 0.90, 0.73, true)];
        }
        let mut captured = None;
        let info = debug_support_ce_info(&debug, &row, slot, &template, |check, path| {
            assert_eq!(path, template);
            assert_eq!(check.threshold, 0.70);
            assert_eq!(check.options.mlb_required, grand);
            assert_eq!(
                check.options.grand_bond_ce_mode.as_deref(),
                grand.then_some("bondNp")
            );
            assert_eq!(check.options.full_gate_threshold, 0.60);
            assert_eq!(check.options.mlb_icon_threshold, 0.76);
            assert_eq!(check.options.bond_icon_threshold, 0.73);
            approx(
                check.region.y,
                if grand { 509.0 / 1080.0 + 0.084 } else { 0.732 },
            );
            captured = Some(serde_json::json!([
                check.region,
                check.options,
                check.threshold
            ]));
            Ok(response.clone())
        })
        .unwrap();
        let mismatch = support_ce_slot_mismatch(
            &live,
            &row,
            slot,
            std::slice::from_ref(&template),
            |check, path| {
                assert_eq!(path, template);
                assert_eq!(
                    captured,
                    Some(serde_json::json!([
                        check.region,
                        check.options,
                        check.threshold
                    ]))
                );
                Ok(response.clone())
            },
        )
        .unwrap()
        .unwrap();
        let wire = serde_json::to_value(&info).unwrap();
        assert_eq!(wire["templatePath"], template.to_str().unwrap());
        assert_eq!(wire["threshold"], expected);
        assert_eq!(wire["artworkChecks"][0]["score"], 0.68);
        assert_eq!(wire.get("iconChecks").is_some(), grand);
        assert!(wire.get("error").is_none());
        assert!(!info.passed);
        assert_eq!(mismatch.reason().contains("完整匹配不足"), grand);
    }
}

#[test]
fn portrait_matches_still_need_their_own_mlb_icon_in_debug_and_live_search() {
    use crate::commands::debug::debug_support_ce_info;

    let (debug, live) = support_ce_policies();
    let slot = SupportCeSlot::Grand(0);
    let template = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../sidecar/cv-code/tests/test_data/support/ce_1966_card.png");
    let rows = [portrait_support_row(0.33), portrait_support_row(0.61)];
    let verify = |check: &SupportCeCheck, _: &Path| {
        assert!(check.options.mlb_required);
        // Both artworks match. Only the lower row has a limit-break star.
        let passed = check.region.y > 0.5;
        Ok(SupportCeVerificationResult {
            score: 0.98,
            passed,
            icon_checks: vec![icon_check(
                "mlb",
                if passed { 0.98 } else { 0.4 },
                0.76,
                passed,
            )],
            ..ce_result()
        })
    };
    let eligible = rows.iter().position(|row| {
        let info = debug_support_ce_info(&debug, row, slot, &template, verify).unwrap();
        let mismatch =
            support_ce_slot_mismatch(&live, row, slot, std::slice::from_ref(&template), verify)
                .unwrap();
        assert_eq!(info.passed, mismatch.is_none());
        info.passed
    });
    assert_eq!(eligible, Some(1));
}

#[test]
fn support_ce_modes_are_scoped_to_the_middle_grand_slot_and_current_account() {
    use crate::commands::settings::RecognitionSettings;
    let mut row = support_row(None, vec![], vec![]);
    row.score_anchor = Some(anchor_at_y(0.40));
    let (debug, live) = support_ce_policies();
    let other = SupportCePolicy::for_debug(
        &RecognitionSettings {
            support_ce_threshold: 0.82,
            ..Default::default()
        },
        None,
        None,
        Some("any".into()),
    );
    let default_debug =
        SupportCePolicy::for_debug(&RecognitionSettings::default(), None, None, None);
    let config: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    let default_live = SupportCePolicy::for_run(&config);
    for policy in [&other, &default_debug, &default_live] {
        for (slot, mode) in [
            (SupportCeSlot::Ordinary, None),
            (SupportCeSlot::Grand(0), None),
            (SupportCeSlot::Grand(1), Some("any")),
            (SupportCeSlot::Grand(2), None),
        ] {
            let check = policy.check(&row, slot).unwrap();
            assert_eq!(check.options.grand_bond_ce_mode.as_deref(), mode);
        }
    }
    for index in 0..3 {
        let slot = SupportCeSlot::Grand(index);
        for policy in [&debug, &live] {
            let check = policy.check(&row, slot).unwrap();
            assert_eq!(check.options.mlb_required, index != 2);
            assert_eq!(
                check.options.grand_bond_ce_mode.as_deref(),
                (index == 1).then_some("bondNp")
            );
            assert_eq!(check.threshold, 0.70);
        }
        let other_check = other.check(&row, slot).unwrap();
        assert!(other_check.options.mlb_required);
        assert_eq!(other_check.threshold, 0.82);
    }
}

#[test]
fn support_ce_missing_templates_and_anchors_preserve_debug_and_live_fallbacks() {
    use crate::commands::catalog::{ce_card_path, pick_ce_card_in};
    use crate::commands::debug::debug_support_ce_info;
    let assets = tempfile::tempdir().unwrap();
    let missing = ce_card_path(assets.path(), 42);
    let available = ce_card_path(assets.path(), 43);
    std::fs::create_dir_all(available.parent().unwrap()).unwrap();
    std::fs::write(&available, []).unwrap();
    let available = pick_ce_card_in(assets.path(), 43).unwrap();
    let ordinary: Vec<_> = pick_ce_card_in(assets.path(), 42).into_iter().collect();
    assert!(ordinary.is_empty());
    let row = support_row(None, vec![], vec![]);
    let (debug, live) = support_ce_policies();
    let grand = SupportCeSlot::Grand(2);
    assert!(debug_support_ce_info(
        &debug,
        &row,
        SupportCeSlot::Ordinary,
        &available,
        |_, _| unreachable!()
    )
    .is_none());
    let info = debug_support_ce_info(&debug, &row, grand, &missing, |_, _| unreachable!()).unwrap();
    assert_eq!(info.error.as_deref(), Some("礼装模板不存在"));
    approx(
        info.region.y,
        row.row_region.y + row.row_region.h + 0.13 - SUPPORT_GRAND_CE_H / 2.0,
    );
    for (slot, reason) in [
        (
            SupportCeSlot::Ordinary,
            "助战编队确认锚点未识别，无法定位礼装",
        ),
        (grand, "确认按钮未完整显示"),
    ] {
        assert!(
            support_ce_slot_mismatch(&live, &row, slot, &ordinary, |_, _| unreachable!())
                .unwrap()
                .is_none()
        );
        let mismatch = support_ce_slot_mismatch(
            &live,
            &row,
            slot,
            std::slice::from_ref(&available),
            |_, _| unreachable!(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(mismatch.reason(), reason);
    }
}

#[test]
fn support_ce_recoverable_errors_keep_debug_details_and_continue_in_candidate_order() {
    use crate::commands::debug::debug_support_ce_info;
    use crate::screen::CvError;
    let (debug, live) = support_ce_policies();
    let mut row = support_row(None, vec![], vec![]);
    row.score_anchor = Some(anchor_at_y(0.40));
    let assets = tempfile::tempdir().unwrap();
    let paths = ["first", "second", "third"].map(|name| assets.path().join(name));
    for path in &paths {
        std::fs::write(path, []).unwrap();
    }
    for slot in [SupportCeSlot::Ordinary, SupportCeSlot::Grand(0)] {
        let info = debug_support_ce_info(&debug, &row, slot, &paths[0], |_, _| {
            Err(CvError::Other("识别未完成".into()))
        })
        .unwrap();
        assert_eq!(info.error.as_deref(), Some("识别未完成"));
        assert!(!info.passed);
        assert_eq!(info.threshold, 0.70);
        assert_eq!(info.score, 0.0);

        let mut calls = Vec::new();
        let mismatch = support_ce_slot_mismatch(&live, &row, slot, &paths, |_, path| {
            calls.push(path.to_owned());
            if path == paths[0] {
                return Err(CvError::Other("识别未完成".into()));
            }
            Ok(SupportCeVerificationResult {
                passed: true,
                score: 0.92,
                ..ce_result()
            })
        })
        .unwrap();
        assert!(mismatch.is_none());
        assert_eq!(calls, paths[..2]);

        let mismatch = support_ce_slot_mismatch(&live, &row, slot, &paths, |_, _| {
            Err(CvError::Other("识别未完成".into()))
        })
        .unwrap()
        .unwrap();
        assert_eq!(
            mismatch.reason(),
            if slot == SupportCeSlot::Ordinary {
                "礼装不匹配"
            } else {
                "冠位礼装 1 候选 3 校验失败"
            }
        );
        assert!(mismatch.debug_summary().is_none());

        let mut calls = 0;
        let error = support_ce_slot_mismatch(&live, &row, slot, &paths, |_, _| {
            calls += 1;
            Err(CvError::TemplateLoad {
                message: "必需模板不可读".to_string(),
                key: None,
                path: None,
            })
        })
        .unwrap_err();
        assert_eq!(calls, 1);
        assert!(error.to_string().contains("必需模板不可读"));
    }
}
