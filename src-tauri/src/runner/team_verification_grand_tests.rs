use super::*;
use crate::runner::team_verification::TeamCheckTarget;

#[test]
fn grand_ce_recovery_cannot_report_the_same_popup_before_another_frame() {
    use crate::runner::team_verification::tests::{check_next_frame_after_decision, Confirmation};
    check_next_frame_after_decision(Confirmation::GrandPopup, TeamVerificationDecision::Retry);
}

#[test]
fn failed_formation_waits_before_probing_grand_ce_and_recapturing_the_team() {
    use crate::runner::team_verification::tests::{check_next_frame_after_decision, Confirmation};
    check_next_frame_after_decision(
        Confirmation::FormationWithPopup,
        TeamVerificationDecision::Retry,
    );
}

fn member(slot_index: u32) -> OwnedGrandCheckTarget {
    OwnedGrandCheckTarget {
        servant: TeamCheckTarget {
            slot_index,
            kind: TeamCheckKind::Servant,
            expected_name: "预期从者".into(),
            template_paths: Vec::new(),
        },
        slots: [Some(2052), None, Some(910)].map(|id| GrandCeExpectation {
            id,
            name: id.map(|id| id.to_string()).unwrap_or_else(|| "空位".into()),
            template_path: None,
        }),
    }
}

fn observation(observed: GrandCeArtwork, matched_id: Option<u32>) -> GrandCeObservation {
    GrandCeObservation {
        template_available: true,
        observed,
        matched_id,
    }
}

#[test]
fn checks_actual_candidates_in_formation_order_and_skips_failed_identities() {
    let members = [member(0), member(2), member(3)];
    let mut issues = vec![TeamCheckIssue {
        slot_index: Some(0),
        kind: TeamCheckKind::Servant,
        grand_ce_slot: None,
        expected_name: "预期从者".into(),
        reason: "从者校验未通过".into(),
    }];
    let mut visited = Vec::new();
    assert_eq!(
        check_grand_members(&members, &mut issues, |target, _| {
            visited.push(target.servant.slot_index);
            MemberCheck::Done
        }),
        None
    );
    assert_eq!(visited, [2, 3]);
    assert_eq!(
        check_grand_members(&[], &mut issues, |_, _| {
            panic!("a plan without owned-grand targets must not inspect a popup")
        }),
        None
    );
}

#[test]
fn cannot_advance_to_the_next_member_after_page_recovery_failure_or_cancel() {
    let members = [member(2), member(3)];
    let mut issues = Vec::new();
    assert_eq!(
        check_grand_members(&members, &mut issues, |target, issues| {
            assert_eq!(target.servant.slot_index, 2);
            issues.push(restore_grand_ce_issue(Some(target.servant.slot_index)));
            MemberCheck::NeedsConfirmation
        }),
        Some(2)
    );
    assert!(issues[0].reason.contains("回到「队伍确认」"));
    assert_eq!(
        check_grand_members(&members, &mut issues, |target, _| {
            assert_eq!(target.servant.slot_index, 2);
            MemberCheck::Cancelled
        }),
        None
    );
}

#[test]
fn stale_formation_frame_after_cancel_does_not_authorize_another_tap() {
    let cancel = Point::new(0.344, 0.782);
    let mut direct = GrandCeReturn::default();
    assert!(matches!(
        direct.observe(ReturnPage::Popup(None)),
        ReturnAction::Wait
    ));
    assert!(
        matches!(direct.observe(ReturnPage::Popup(Some(cancel))), ReturnAction::CancelPopup(point) if point.x == cancel.x)
    );
    assert!(matches!(
        direct.observe(ReturnPage::Popup(Some(cancel))),
        ReturnAction::Wait
    ));
    assert!(matches!(
        direct.observe(ReturnPage::Confirmation),
        ReturnAction::Restored
    ));

    let mut via_formation = GrandCeReturn::default();
    assert!(matches!(
        via_formation.observe(ReturnPage::Formation),
        ReturnAction::Wait
    ));
    assert!(matches!(
        via_formation.observe(ReturnPage::Popup(Some(cancel))),
        ReturnAction::CancelPopup(_)
    ));
    assert!(matches!(
        via_formation.observe(ReturnPage::Unknown),
        ReturnAction::Wait
    ));
    assert!(matches!(
        via_formation.observe(ReturnPage::Formation),
        ReturnAction::Wait
    ));
    assert!(matches!(
        via_formation.observe(ReturnPage::Formation),
        ReturnAction::Wait
    ));
    assert!(matches!(
        via_formation.observe(ReturnPage::Confirmation),
        ReturnAction::Restored
    ));
}

#[test]
fn report_identifies_the_actual_column_and_keeps_mismatch_distinct_from_unknown() {
    let target = member(3);
    let issues = grand_ce_issues(
        &target,
        &[
            observation(GrandCeArtwork::MatchedArtwork, Some(910)),
            observation(GrandCeArtwork::Unknown, None),
            GrandCeObservation {
                template_available: false,
                ..observation(GrandCeArtwork::Unknown, None)
            },
        ],
    );
    assert_eq!(issues.len(), 2);
    assert!(issues.iter().all(|issue| issue.slot_index == Some(3)));
    assert_eq!(issues[0].grand_ce_slot, Some(GrandCeSlot::Normal));
    assert_eq!(issues[0].expected_name, "2052");
    assert!(issues[0].reason.starts_with("已确认不符"));
    assert_eq!(issues[1].grand_ce_slot, Some(GrandCeSlot::RewardBonus));
    assert!(issues[1].reason.starts_with("无法验证"));
    assert!(issues[1].reason.contains("缺少礼装识别图片"));
    assert_eq!(
        serde_json::to_value(&issues[1]).unwrap()["grandCeSlot"],
        "rewardBonus"
    );
    assert!(grand_ce_issues(
        &target,
        &[
            observation(GrandCeArtwork::MatchedArtwork, Some(2052)),
            observation(GrandCeArtwork::Empty, None),
            observation(GrandCeArtwork::MatchedArtwork, Some(910)),
        ]
    )
    .is_empty());
}

#[test]
fn recognized_empty_is_a_mismatch_for_a_configured_ce() {
    let target = member(3);
    let issues = grand_ce_issues(
        &target,
        &[
            observation(GrandCeArtwork::Empty, None),
            observation(GrandCeArtwork::Empty, None),
            observation(GrandCeArtwork::MatchedArtwork, Some(910)),
        ],
    );
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].grand_ce_slot, Some(GrandCeSlot::Normal));
    assert_eq!(issues[0].reason, "已确认不符：该位置为空");
}

#[test]
fn confirmed_empty_takes_precedence_over_a_missing_card_template() {
    let mut target = member(3);
    target.slots[1] = GrandCeExpectation {
        id: Some(411),
        name: "预期羁绊礼装".into(),
        template_path: None,
    };
    let mut slots = [
        observation(GrandCeArtwork::MatchedArtwork, Some(2052)),
        GrandCeObservation {
            template_available: false,
            ..observation(GrandCeArtwork::Unknown, None)
        },
        observation(GrandCeArtwork::MatchedArtwork, Some(910)),
    ];
    assert!(!grand_ce_popup_ready(&target, &slots));
    slots[1].observed = GrandCeArtwork::Empty;
    assert!(grand_ce_popup_ready(&target, &slots));
    let issues = grand_ce_issues(&target, &slots);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].grand_ce_slot, Some(GrandCeSlot::Bond));
    assert_eq!(issues[0].reason, "已确认不符：该位置为空");
}

#[test]
fn unconfigured_grand_ce_slot_ignores_all_game_states() {
    let target = member(3);
    for ignored in [
        observation(GrandCeArtwork::Occupied, None),
        observation(GrandCeArtwork::MatchedArtwork, Some(2052)),
        observation(GrandCeArtwork::Empty, None),
        observation(GrandCeArtwork::Unknown, None),
    ] {
        let slots = [
            observation(GrandCeArtwork::MatchedArtwork, Some(2052)),
            ignored,
            observation(GrandCeArtwork::MatchedArtwork, Some(910)),
        ];
        assert!(grand_ce_popup_ready(&target, &slots));
        assert!(grand_ce_issues(&target, &slots).is_empty());
    }
    let slots = [
        observation(GrandCeArtwork::Unknown, None),
        observation(GrandCeArtwork::Occupied, None),
        observation(GrandCeArtwork::MatchedArtwork, Some(910)),
    ];
    assert!(!grand_ce_popup_ready(&target, &slots));
}

#[test]
fn the_normalized_taps_stay_inside_the_recorded_ce_strips_at_both_sizes() {
    let ce_strips = [
        (60, 340),
        (360, 640),
        (660, 940),
        (982, 1264),
        (1282, 1563),
        (1583, 1864),
    ];
    for (width, height) in [(1920, 1080), (2560, 1440)] {
        for (slot, (left, right)) in ce_strips.into_iter().enumerate() {
            let (x, y) =
                Point::new(slot_x_position(slot as u32), CE_STRIP_Y).to_physical(width, height);
            assert!(x > left * width / 1920 + 5 && x < right * width / 1920 - 5);
            assert!(y > 653 * height / 1080 + 5 && y < 779 * height / 1080 - 5);
        }
    }
}
