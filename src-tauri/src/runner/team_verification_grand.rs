//! Read-only navigation of the CN owned-grand CE dialog during the formation gate.

use super::prebattle::{slot_x_position, team_confirmation_visible};
use super::team_verification::{
    wait_for_team_verification, GrandCeSlot, OwnedGrandCheckTarget, TeamCheckKind, TeamCheckResult,
    TeamConfirmationIo,
};
use super::*;
use crate::screen::{GrandCeArtwork, GrandCeObservation, OwnedGrandCeFrame};

const SCREEN: &str = "TeamConfirm";
const PAGE_WAIT: Duration = Duration::from_secs(3);
const FRAME_POLL: Duration = Duration::from_millis(180);
const CE_STRIP_Y: f64 = 0.665;

#[derive(Default)]
struct GrandCeReturn {
    cancelled_popup: bool,
}

enum ReturnPage {
    Popup(Option<Point>),
    Confirmation,
    Formation,
    Unknown,
}

enum ReturnAction {
    CancelPopup(Point),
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
                ReturnAction::CancelPopup(cancel)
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
        let slot_index = member.servant.slot_index;
        if identity_passed(issues, slot_index) {
            match check(member, issues) {
                MemberCheck::Done => {}
                MemberCheck::NeedsConfirmation => return Some(slot_index),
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
    let expected_id = expected.id?;
    match observation.observed {
        MatchedArtwork if observation.matched_id == Some(expected_id) => None,
        Empty => Some("已确认不符：该位置为空"),
        MatchedArtwork if observation.matched_id.is_some() => {
            Some("已确认不符：该位置装备了其他礼装")
        }
        DifferentArtwork => Some("已确认不符：该位置装备了其他礼装"),
        _ if !observation.template_available => Some("无法验证：缺少礼装识别图片，请更新资源"),
        _ => Some("无法验证：该位置的礼装画面无法可靠识别"),
    }
}

fn grand_ce_popup_ready(member: &OwnedGrandCheckTarget, slots: &[GrandCeObservation; 3]) -> bool {
    member
        .slots
        .iter()
        .zip(slots)
        .all(|(expected, slot)| expected.id.is_none() || slot.observed != GrandCeArtwork::Unknown)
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
                slot_index: Some(target.servant.slot_index),
                kind: TeamCheckKind::CraftEssence,
                grand_ce_slot: Some(slot),
                expected_name: expected.name.clone(),
                reason: reason.into(),
            })
        })
        .collect()
}

fn grand_popup_issue(slot_index: Option<u32>, message: impl std::fmt::Display) -> TeamCheckIssue {
    TeamCheckIssue {
        slot_index,
        kind: TeamCheckKind::CraftEssence,
        grand_ce_slot: None,
        expected_name: "冠位礼装弹窗".into(),
        reason: format!("无法验证：{message}"),
    }
}

fn restore_grand_ce_issue(slot_index: Option<u32>) -> TeamCheckIssue {
    grand_popup_issue(slot_index, "请在游戏中关闭礼装弹窗并回到「队伍确认」")
}

pub(super) fn wait_for_grand_ce_confirmation(
    io: &mut impl TeamConfirmationIo,
    slot_index: Option<u32>,
) -> AutomationResult<()> {
    while !io.team_run().control.is_cancelled() && !team_confirmation_visible(io.team_client()) {
        wait_for_team_verification(io, vec![restore_grand_ce_issue(slot_index)])?;
    }
    Ok(())
}

impl Runner {
    pub(super) fn handle_owned_grand_ce_popup(&mut self) -> AutomationResult<()> {
        let restored = match tempfile::tempdir() {
            Ok(directory) => {
                self.restore_grand_ce_confirmation(&directory.path().join("grand-ce.png"))
            }
            Err(error) => {
                self.emit_debug(SCREEN, &format!("创建冠位礼装弹窗截图目录：{error}"));
                false
            }
        };
        if !restored {
            wait_for_grand_ce_confirmation(self, None)?;
        }
        Ok(())
    }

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
        let members = self.resources.team_check_targets.owned_grand.clone();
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
        let slot_index = member.servant.slot_index;
        if self.is_cancelled() {
            return MemberCheck::Cancelled;
        }
        match self.verify_grand_member_on_confirmation(member, image_path) {
            Ok(identity_issues) if !identity_issues.is_empty() => {
                issues.extend(identity_issues);
                return MemberCheck::Done;
            }
            Err(error) => {
                issues.push(grand_popup_issue(Some(slot_index), error));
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
            Err(error) => issues.push(grand_popup_issue(Some(slot_index), error)),
        }
        if self.is_cancelled() {
            return MemberCheck::Cancelled;
        }
        if !self.restore_grand_ce_confirmation(image_path) {
            issues.push(restore_grand_ce_issue(Some(slot_index)));
            return MemberCheck::NeedsConfirmation;
        }
        MemberCheck::Done
    }

    fn verify_grand_member_on_confirmation(
        &mut self,
        member: &OwnedGrandCheckTarget,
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
        self.sidecar()
            .verify_team_slots(image_path, std::slice::from_ref(&member.servant))
            .map(|(issues, _)| issues)
            .map_err(|error| error.to_string())
    }

    fn read_grand_ce_popup(
        &mut self,
        member: &OwnedGrandCheckTarget,
        image_path: &Path,
    ) -> Result<[GrandCeObservation; 3], String> {
        let deadline = self.now() + PAGE_WAIT;
        let mut last_slots = None;
        let mut last_error = None;
        while !self.is_cancelled() && self.now() < deadline {
            thread::sleep(FRAME_POLL);
            if self.is_cancelled() {
                break;
            }
            let frame = self.probe_grand_ce_frame(image_path, Some(&member.slots));
            match frame {
                Ok(OwnedGrandCeFrame {
                    slots: Some(slots), ..
                }) => {
                    if grand_ce_popup_ready(member, &slots) {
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
        let mut deadline = self.now() + PAGE_WAIT;
        while !self.is_cancelled() && self.now() < deadline {
            thread::sleep(FRAME_POLL);
            if self.is_cancelled() {
                break;
            }
            let page = self.grand_ce_return_page(image_path);
            match progress.observe(page) {
                ReturnAction::Restored => return true,
                ReturnAction::CancelPopup(point) => {
                    if self.is_cancelled() {
                        break;
                    }
                    if let Err(error) = self.try_tap_at(point) {
                        self.emit_debug(SCREEN, &format!("关闭冠位礼装弹窗：{error}"));
                    }
                    deadline = self.now() + PAGE_WAIT;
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
            // A formation frame can arrive while confirmation already handles
            // input. The upper-left Close and Back hitboxes overlap.
            Ok(Screen::TeamChange) => ReturnPage::Formation,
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
