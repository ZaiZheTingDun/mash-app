//! Read-only navigation of the CN owned-grand CE dialog during the formation gate.

use super::prebattle::slot_x_position;
use super::team_verification::{
    GrandCeSlot, OwnedGrandCheckTarget, TeamCheckKind, TeamCheckResult,
};
use super::*;
use crate::screen::{GrandCeArtwork, GrandCeObservation, OwnedGrandCeFrame};

const SCREEN: &str = "TeamConfirm";
const PAGE_WAIT: Duration = Duration::from_secs(3);
const FRAME_POLL: Duration = Duration::from_millis(180);
const CE_STRIP_Y: f64 = 0.665;
const FORMATION_CLOSE_REGION: NormRect = NormRect {
    x: 0.0,
    y: 0.0,
    w: 0.155,
    h: 0.13,
};

#[derive(Default)]
struct GrandCeReturn {
    cancelled_popup: bool,
    closed_formation: bool,
}

enum ReturnPage {
    Popup(Option<Point>),
    Confirmation,
    Formation(Option<Point>),
    Unknown,
}

enum ReturnAction {
    Tap(Point),
    Restored,
    Wait,
}

enum MemberCheck {
    Done,
    NeedsConfirmation,
    Cancelled,
}

impl GrandCeReturn {
    fn observe(&mut self, page: ReturnPage) -> ReturnAction {
        match page {
            ReturnPage::Confirmation => ReturnAction::Restored,
            ReturnPage::Popup(Some(cancel)) if !self.cancelled_popup => {
                self.cancelled_popup = true;
                ReturnAction::Tap(cancel)
            }
            ReturnPage::Formation(Some(close)) if !self.closed_formation => {
                self.closed_formation = true;
                ReturnAction::Tap(close)
            }
            _ => ReturnAction::Wait,
        }
    }
}

fn identity_passed(issues: &[TeamCheckIssue], slot_index: u32) -> bool {
    !issues
        .iter()
        .any(|issue| issue.slot_index == Some(slot_index) && issue.kind == TeamCheckKind::Servant)
}

fn check_grand_members(
    members: &[OwnedGrandCheckTarget],
    issues: &mut Vec<TeamCheckIssue>,
    mut check: impl FnMut(&OwnedGrandCheckTarget, &mut Vec<TeamCheckIssue>) -> MemberCheck,
) -> Option<u32> {
    for member in members {
        if identity_passed(issues, member.slot_index) {
            match check(member, issues) {
                MemberCheck::Done => {}
                MemberCheck::NeedsConfirmation => return Some(member.slot_index),
                MemberCheck::Cancelled => break,
            }
        }
    }
    None
}

fn grand_ce_reason(
    expected: &GrandCeExpectation,
    observation: &GrandCeObservation,
) -> Option<&'static str> {
    use GrandCeArtwork::*;
    if !observation.template_available {
        return Some("无法验证：缺少礼装识别图片，请更新资源");
    }
    match (expected.id, observation.observed) {
        (None, Empty) => None,
        (Some(id), MatchedArtwork) if observation.matched_id == Some(id) => None,
        (None, MatchedArtwork | Occupied | DifferentArtwork) => {
            Some("已确认不符：该位置已装备礼装")
        }
        (Some(_), Empty) => Some("已确认不符：该位置为空"),
        (Some(_), MatchedArtwork | DifferentArtwork) => Some("已确认不符：该位置装备了其他礼装"),
        _ => Some("无法验证：该位置的礼装画面无法可靠识别"),
    }
}

fn grand_ce_issues(
    target: &OwnedGrandCheckTarget,
    slots: &[GrandCeObservation; 3],
) -> Vec<TeamCheckIssue> {
    target
        .slots
        .iter()
        .zip(slots)
        .zip([
            GrandCeSlot::Normal,
            GrandCeSlot::Bond,
            GrandCeSlot::RewardBonus,
        ])
        .filter_map(|((expected, observation), slot)| {
            let reason = grand_ce_reason(expected, observation)?;
            Some(TeamCheckIssue {
                slot_index: Some(target.slot_index),
                kind: TeamCheckKind::CraftEssence,
                grand_ce_slot: Some(slot),
                expected_name: expected.name.clone(),
                reason: reason.into(),
            })
        })
        .collect()
}

fn grand_popup_issue(slot_index: u32, message: impl std::fmt::Display) -> TeamCheckIssue {
    TeamCheckIssue {
        slot_index: Some(slot_index),
        kind: TeamCheckKind::CraftEssence,
        grand_ce_slot: None,
        expected_name: "冠位礼装弹窗".into(),
        reason: format!("无法验证：{message}"),
    }
}

pub(super) fn restore_grand_ce_issue(slot_index: u32) -> TeamCheckIssue {
    grand_popup_issue(slot_index, "请在游戏中关闭礼装弹窗并回到「队伍确认」")
}

impl Runner {
    /// Returns the member that needs manual page recovery, if any. This stays
    /// inside the start flow so the generic TeamChange handler cannot act here.
    pub(super) fn check_owned_grand_ces(
        &mut self,
        result: &mut TeamCheckResult,
        directory: &Path,
    ) -> Option<u32> {
        if self.team_check_skipped() {
            return None;
        }
        let members = self.team_check_targets.owned_grand.clone();
        let image_path = directory.join("grand-ce.png");
        check_grand_members(&members, &mut result.issues, |member, issues| {
            self.check_one_grand_member(member, &image_path, issues)
        })
    }

    fn check_one_grand_member(
        &mut self,
        member: &OwnedGrandCheckTarget,
        image_path: &Path,
        issues: &mut Vec<TeamCheckIssue>,
    ) -> MemberCheck {
        let slot_index = member.slot_index;
        if self.is_cancelled() {
            return MemberCheck::Cancelled;
        }
        match self.verify_grand_member_on_confirmation(slot_index, image_path) {
            Ok(identity_issues) if !identity_issues.is_empty() => {
                issues.extend(identity_issues);
                return MemberCheck::Done;
            }
            Err(error) => {
                issues.push(grand_popup_issue(slot_index, error));
                return MemberCheck::NeedsConfirmation;
            }
            Ok(_) => {}
        }
        let point = Point::new(slot_x_position(slot_index), CE_STRIP_Y);
        if self.is_cancelled() {
            return MemberCheck::Cancelled;
        }
        match self
            .try_tap_at(point)
            .and_then(|()| self.read_grand_ce_popup(member, image_path))
        {
            Ok(slots) => issues.extend(grand_ce_issues(member, &slots)),
            Err(error) => issues.push(grand_popup_issue(slot_index, error)),
        }
        if self.is_cancelled() {
            return MemberCheck::Cancelled;
        }
        if !self.restore_grand_ce_confirmation(image_path) {
            issues.push(restore_grand_ce_issue(slot_index));
            return MemberCheck::NeedsConfirmation;
        }
        MemberCheck::Done
    }

    fn verify_grand_member_on_confirmation(
        &mut self,
        slot_index: u32,
        image_path: &Path,
    ) -> Result<Vec<TeamCheckIssue>, String> {
        self.capture_grand_ce_frame(image_path)?;
        let page = self
            .sidecar()
            .detect(Some(image_path))
            .map_err(|error| error.to_string())?;
        if page != Screen::TeamConfirm {
            return Err("请回到「队伍确认」后重新检查".into());
        }
        self.grand_member_identity_issues(slot_index, image_path)
    }

    fn grand_member_identity_issues(
        &mut self,
        slot_index: u32,
        image_path: &Path,
    ) -> Result<Vec<TeamCheckIssue>, String> {
        let target = self
            .team_check_targets
            .formation
            .iter()
            .find(|target| target.slot_index == slot_index && target.kind == TeamCheckKind::Servant)
            .cloned()
            .ok_or_else(|| "缺少该编队槽位的从者校验目标".to_string())?;
        self.sidecar()
            .verify_team_slots(image_path, &[target])
            .map(|(issues, _)| issues)
            .map_err(|error| error.to_string())
    }

    fn read_grand_ce_popup(
        &mut self,
        member: &OwnedGrandCheckTarget,
        image_path: &Path,
    ) -> Result<[GrandCeObservation; 3], String> {
        let deadline = Instant::now() + PAGE_WAIT;
        let mut last_slots = None;
        let mut last_error = None;
        while !self.is_cancelled() && Instant::now() < deadline {
            thread::sleep(FRAME_POLL);
            if self.is_cancelled() {
                break;
            }
            let frame = self.probe_grand_ce_frame(image_path, Some(&member.slots));
            match frame {
                Ok(OwnedGrandCeFrame {
                    slots: Some(slots), ..
                }) => {
                    if slots.iter().all(|slot| {
                        !slot.template_available || slot.observed != GrandCeArtwork::Unknown
                    }) {
                        return Ok(slots);
                    }
                    last_slots = Some(slots);
                }
                Ok(_) => {}
                Err(error) => last_error = Some(error),
            }
        }
        last_slots
            .ok_or_else(|| last_error.unwrap_or_else(|| "未识别到「概念礼装选择」弹窗".into()))
    }

    fn restore_grand_ce_confirmation(&mut self, image_path: &Path) -> bool {
        let mut progress = GrandCeReturn::default();
        let mut deadline = Instant::now() + PAGE_WAIT;
        while !self.is_cancelled() && Instant::now() < deadline {
            thread::sleep(FRAME_POLL);
            if self.is_cancelled() {
                break;
            }
            let page = self.grand_ce_return_page(image_path);
            match progress.observe(page) {
                ReturnAction::Restored => return true,
                ReturnAction::Tap(point) => {
                    if self.is_cancelled() {
                        break;
                    }
                    if let Err(error) = self.try_tap_at(point) {
                        self.emit_debug(SCREEN, &format!("关闭冠位礼装弹窗或编制页：{error}"));
                    }
                    deadline = Instant::now() + PAGE_WAIT;
                }
                ReturnAction::Wait => {}
            }
        }
        false
    }

    fn grand_ce_return_page(&mut self, image_path: &Path) -> ReturnPage {
        let Ok(frame) = self.probe_grand_ce_frame(image_path, None) else {
            return ReturnPage::Unknown;
        };
        if frame.popup_present {
            return ReturnPage::Popup(frame.cancel);
        }
        match self.sidecar().detect(Some(image_path)) {
            Ok(Screen::TeamConfirm) => ReturnPage::Confirmation,
            Ok(Screen::TeamChange) => ReturnPage::Formation(
                self.sidecar()
                    .find_element(
                        Some(image_path),
                        "button_close",
                        FORMATION_CLOSE_REGION,
                        0.8,
                    )
                    .ok()
                    .flatten(),
            ),
            _ => ReturnPage::Unknown,
        }
    }

    fn probe_grand_ce_frame(
        &mut self,
        image_path: &Path,
        slots: Option<&[GrandCeExpectation; 3]>,
    ) -> Result<OwnedGrandCeFrame, String> {
        self.capture_grand_ce_frame(image_path)?;
        self.sidecar()
            .recognize_owned_grand_ce(image_path, slots)
            .map_err(|error| error.to_string())
    }

    fn capture_grand_ce_frame(&mut self, image_path: &Path) -> Result<(), String> {
        let png = self
            .sidecar()
            .get_frame_png(0.0)
            .map_err(|error| error.to_string())?;
        std::fs::write(image_path, png).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
#[path = "team_verification_grand_tests.rs"]
mod tests;
