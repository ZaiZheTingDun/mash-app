//! Backend-owned formation expectations and the recoverable prebattle gate.
use super::*;
use crate::commands::catalog::{
    ce_card_path, craft_essences_for_server, list_portraits_in, servants_data_for_server,
};
use crate::models::Project;
use crate::screen::CvError;

pub(crate) const TEAM_VERIFICATION_EVENT: &str = "team-verification-updated";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TeamCheckKind {
    Servant,
    CraftEssence,
    MysticCode,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamCheckIssue {
    pub slot_index: Option<u32>,
    pub kind: TeamCheckKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grand_ce_slot: Option<GrandCeSlot>,
    pub expected_name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GrandCeSlot {
    Normal,
    Bond,
    RewardBonus,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamVerificationReport {
    pub run_id: String,
    pub check_id: u64,
    pub issues: Vec<TeamCheckIssue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TeamVerificationDecision {
    Retry,
    Skip,
}

pub struct TeamVerificationControl {
    run_id: String,
    check_id: u64,
    pub report: Option<TeamVerificationReport>,
    decision: Option<TeamVerificationDecision>,
    skipped: bool,
}

impl Default for TeamVerificationControl {
    fn default() -> Self {
        Self::new(uuid::Uuid::new_v4())
    }
}

impl BattleRunHandle {
    fn block_for_team_check(&self, issues: Vec<TeamCheckIssue>) -> Option<TeamVerificationReport> {
        let mut check = self.team_verification.lock().unwrap();
        self.transition_lifecycle(RunnerLifecycleEvent::VerificationBlocked)
            .accepted
            .then(|| check.block(issues))
    }

    fn take_team_decision(&self) -> Option<TeamVerificationDecision> {
        let mut check = self.team_verification.lock().unwrap();
        check.decision?;
        if !self
            .transition_lifecycle(RunnerLifecycleEvent::VerificationResolved)
            .accepted
        {
            return None;
        }
        check.take_decision()
    }
}

/// The two confirmation loops share report handling and the first frame after
/// a decision. Only the UI, polling and sidecar depend on the running app.
pub(super) trait TeamConfirmationIo {
    fn team_run(&self) -> &BattleRunHandle;
    fn team_client(&mut self) -> &mut SidecarClient;
    fn show_report(&self, report: &TeamVerificationReport);
    fn close_report(&mut self, decision: Option<TeamVerificationDecision>);
    fn poll_decision(&mut self);
    fn team_boundary(&mut self) -> AutomationResult<()>;
}

pub(super) fn wait_for_team_verification(
    io: &mut impl TeamConfirmationIo,
    issues: Vec<TeamCheckIssue>,
) -> AutomationResult<()> {
    let Some(report) = io.team_run().block_for_team_check(issues) else {
        return io.team_run().check_stop();
    };
    io.show_report(&report);
    while !io.team_run().control.is_cancelled() {
        if let Some(decision) = io.team_run().take_team_decision() {
            // The report lock has been released. Neither confirmation loop
            // may request another frame until the device hold is cleared.
            io.close_report(Some(decision));
            return io.team_boundary();
        }
        io.poll_decision();
    }
    io.team_run().team_verification.lock().unwrap().clear();
    io.close_report(None);
    Err(AutomationError::Cancelled)
}

impl TeamVerificationControl {
    pub(crate) fn new(run_id: uuid::Uuid) -> Self {
        Self {
            run_id: run_id.to_string(),
            check_id: 0,
            report: None,
            decision: None,
            skipped: false,
        }
    }
    pub(crate) fn run_id(&self) -> &str {
        &self.run_id
    }

    fn block(&mut self, issues: Vec<TeamCheckIssue>) -> TeamVerificationReport {
        self.check_id += 1;
        self.decision = None;
        let report = TeamVerificationReport {
            run_id: self.run_id.clone(),
            check_id: self.check_id,
            issues,
        };
        self.report = Some(report.clone());
        report
    }

    pub fn resolve(
        &mut self,
        run_id: &str,
        check_id: u64,
        decision: TeamVerificationDecision,
    ) -> Result<(), String> {
        let valid = self
            .report
            .as_ref()
            .is_some_and(|report| report.run_id == run_id && report.check_id == check_id);
        if !valid || self.decision.is_some() {
            return Err("编队检查已更新或处理，请等待当前结果".into());
        }
        self.decision = Some(decision);
        Ok(())
    }

    fn clear(&mut self) {
        self.report = None;
        self.decision = None;
    }

    fn take_decision(&mut self) -> Option<TeamVerificationDecision> {
        let decision = self.decision.take()?;
        if matches!(decision, TeamVerificationDecision::Skip) {
            self.skipped = true;
        }
        self.report = None;
        Some(decision)
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TeamCheckTarget {
    pub slot_index: u32,
    pub kind: TeamCheckKind,
    pub expected_name: String,
    pub template_paths: Vec<PathBuf>,
}

pub(crate) struct TeamCheckPlan {
    pub(super) formation: Vec<TeamCheckTarget>,
    pub(super) owned_grand: Vec<OwnedGrandCheckTarget>,
}

#[derive(Debug, Clone)]
pub(super) struct OwnedGrandCheckTarget {
    pub(super) servant: TeamCheckTarget,
    pub(super) slots: [GrandCeExpectation; 3],
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GrandCeExpectation {
    pub(super) id: Option<u32>,
    pub(super) name: String,
    pub(super) template_path: Option<PathBuf>,
}

/// Snapshot the saved formation. Support and empty servant slots do not create
/// any targets, even when they retain a CE id. Grand CE names can fall back to
/// their ids, so a missing display name still permits artwork verification.
pub(crate) fn build_team_check_targets(
    project: &Project,
    servants_root: Option<&Path>,
    ce_root: Option<&Path>,
    server: Server,
) -> Result<TeamCheckPlan, String> {
    let mut targets = Vec::new();
    let mut owned_grand = Vec::new();
    for (index, slot) in project.slots.iter().enumerate().take(6) {
        let Some(id) = slot.servant_id.filter(|_| slot.kind == "servant") else {
            continue;
        };
        let servants = servants_data_for_server(server)?;
        let servant = servants.iter().find(|s| {
            s.id == id
                && slot
                    .servant_variant_key
                    .as_ref()
                    .is_none_or(|key| s.variant_key == *key)
        });
        let servant_target = TeamCheckTarget {
            slot_index: index as u32,
            kind: TeamCheckKind::Servant,
            expected_name: servant
                .map(|s| s.ui_name(server).to_owned())
                .unwrap_or_else(|| format!("从者 {id}")),
            // Every ascension/costume is valid, regardless of the UI portrait.
            template_paths: servants_root
                .map(|root| {
                    list_portraits_in(&root.join(id.to_string()))
                        .into_iter()
                        .map(|(_, path)| path)
                        .collect()
                })
                .unwrap_or_default(),
        };
        let grand_ce_ids = [
            slot.craft_essence_id,
            slot.owned_grand_bond_craft_essence_id,
            slot.owned_grand_craft_essence_id,
        ];
        if slot.owned_grand_mode && server == Server::Cn && grand_ce_ids.iter().any(Option::is_some)
        {
            let ces = craft_essences_for_server(server).ok();
            owned_grand.push(OwnedGrandCheckTarget {
                servant: servant_target.clone(),
                slots: grand_ce_ids.map(|id| GrandCeExpectation {
                    id,
                    name: id.map_or_else(
                        || "空位".to_string(),
                        |id| {
                            ces.as_ref()
                                .and_then(|ces| ces.iter().find(|ce| ce.id == id))
                                .map(|ce| ce.name.clone())
                                .unwrap_or_else(|| format!("概念礼装 {id}"))
                        },
                    ),
                    template_path: id
                        .zip(ce_root)
                        .map(|(id, root)| ce_card_path(root, id))
                        .filter(|path| path.is_file()),
                }),
            });
        }
        targets.push(servant_target);
        let is_grand = slot.owned_grand_mode
            || (project.advanced_mode
                && project.grand_servants.iter().any(|member| {
                    !member.is_support
                        && member.servant_id == Some(id)
                        && match member.member_id.as_deref() {
                            Some(member_id) => member_id == slot.id,
                            None => member.slot_index == index as u32,
                        }
                }));
        if let Some(ce_id) = slot.craft_essence_id.filter(|_| !is_grand) {
            let ces = craft_essences_for_server(server)?;
            targets.push(TeamCheckTarget {
                slot_index: index as u32,
                kind: TeamCheckKind::CraftEssence,
                expected_name: ces
                    .iter()
                    .find(|ce| ce.id == ce_id)
                    .map(|ce| ce.name.clone())
                    .unwrap_or_else(|| format!("概念礼装 {ce_id}")),
                template_paths: ce_root
                    .map(|root| ce_card_path(root, ce_id))
                    .filter(|path| path.is_file())
                    .into_iter()
                    .collect(),
            });
        }
    }
    Ok(TeamCheckPlan {
        formation: targets,
        owned_grand,
    })
}

/// Keep a single bounded failure record. This is the exact immutable frame used
/// for verification, not a later live frame after the warning dialog appears.
fn save_team_check_evidence(
    directory: &Path,
    frame: &Path,
    evidence: &serde_json::Value,
) -> std::io::Result<()> {
    std::fs::create_dir_all(directory)?;
    std::fs::copy(frame, directory.join("last.png"))?;
    std::fs::write(
        directory.join("last.json"),
        serde_json::to_vec_pretty(evidence)?,
    )
}

const TEAM_ARTWORK_LOAD_TIMEOUT: Duration = Duration::from_secs(3);
pub(super) const TEAM_ARTWORK_LOAD_POLL: Duration = Duration::from_millis(300);

#[derive(Debug, PartialEq, Eq)]
pub(super) enum TeamArtworkLoadGate {
    Ready,
    Waiting,
    Blocked,
}

#[derive(Default)]
pub(super) struct TeamArtworkLoadWait {
    first_failure: Option<Instant>,
}

impl TeamArtworkLoadWait {
    pub(super) fn observe(&mut self, has_issues: bool, at: Instant) -> TeamArtworkLoadGate {
        if !has_issues {
            self.first_failure = None;
            return TeamArtworkLoadGate::Ready;
        }
        let first_failure = *self.first_failure.get_or_insert(at);
        if at.duration_since(first_failure) >= TEAM_ARTWORK_LOAD_TIMEOUT {
            TeamArtworkLoadGate::Blocked
        } else {
            TeamArtworkLoadGate::Waiting
        }
    }
}

pub(super) struct TeamCheckResult {
    pub(super) issues: Vec<TeamCheckIssue>,
    pub(super) evidence: serde_json::Value,
}

fn mystic_code_check_failure(
    templates: &[PathBuf],
    mut match_template: impl FnMut(&Path) -> Result<bool, CvError>,
) -> Option<String> {
    if templates.is_empty() {
        return Some("缺少御主礼装图片，请更新资源".to_string());
    }

    let mut match_error = None;
    for path in templates {
        match match_template(path) {
            Ok(true) => return None,
            Ok(false) => {}
            Err(error) => match_error = Some(error),
        }
    }
    Some(match match_error {
        Some(error) => format!("无法识别：{error}"),
        None => "未匹配到预期御主礼装".to_string(),
    })
}

impl Runner {
    pub(super) fn team_check_skipped(&self) -> bool {
        self.run.team_verification.lock().unwrap().skipped
    }

    /// The caller owns the screenshot and the start tap. Collect every problem
    /// first, including the outfit, so one dialog covers the complete operation.
    pub(super) fn check_team(&mut self, image_path: &Path) -> TeamCheckResult {
        if self.team_check_skipped() {
            return TeamCheckResult {
                issues: Vec::new(),
                evidence: serde_json::Value::Null,
            };
        }
        let targets = self.resources.team_check_targets.formation.clone();
        let mut recognition = serde_json::json!({});
        let mut issues = if targets.is_empty() {
            Vec::new()
        } else {
            match self.sidecar().verify_team_slots(image_path, &targets) {
                Ok((issues, diagnostics)) => {
                    self.emit_debug("TeamConfirm", &format!("编队检查匹配详情：{diagnostics}"));
                    recognition = diagnostics;
                    issues
                }
                Err(err) => targets
                    .iter()
                    .map(|target| TeamCheckIssue {
                        slot_index: Some(target.slot_index),
                        kind: target.kind.clone(),
                        grand_ce_slot: None,
                        expected_name: target.expected_name.clone(),
                        reason: format!("无法识别：{err}"),
                    })
                    .collect(),
            }
        };
        if let Some(id) = self.config.mystic_code_id {
            let size = super::prebattle::mystic_code_item_template_size(self.frame_w, self.frame_h);
            let templates = self.resources.mystic_code_item_templates.clone();
            let reason = mystic_code_check_failure(&templates, |path| {
                self.sidecar()
                    .find_region_with_template_size(
                        Some(image_path),
                        path,
                        super::prebattle::MYSTIC_CODE_ITEM_REGION,
                        super::prebattle::MYSTIC_CODE_ITEM_THRESHOLD,
                        size,
                    )
                    .map(|result| result.found)
            });
            if let Some(reason) = reason {
                issues.push(TeamCheckIssue {
                    slot_index: None,
                    kind: TeamCheckKind::MysticCode,
                    grand_ce_slot: None,
                    expected_name: self
                        .resources
                        .mystic_code_name
                        .clone()
                        .unwrap_or_else(|| format!("御主礼装 {id}")),
                    reason,
                });
            }
        }
        let evidence = serde_json::json!({
            "schemaVersion": 1,
            "server": self.server.to_string(),
            "issues": &issues,
            "recognition": recognition,
            "targets": targets.iter().map(|target| serde_json::json!({
                "slotIndex": target.slot_index,
                "kind": target.kind,
                "expectedName": target.expected_name,
                "templates": target.template_paths.iter().filter_map(|path| path.file_name()).collect::<Vec<_>>()
            })).collect::<Vec<_>>()
        });
        TeamCheckResult { issues, evidence }
    }

    pub(super) fn save_team_verification_failure(
        &self,
        image_path: &Path,
        evidence: &serde_json::Value,
    ) {
        let directory = crate::profile_data_dir(&self.app_handle)
            .join("debug")
            .join("team-verification");
        match save_team_check_evidence(&directory, image_path, evidence) {
            Ok(()) => self.emit_debug(
                "TeamConfirm",
                &format!("编队检查失败现场：{}", directory.display()),
            ),
            Err(error) => {
                self.emit_debug("TeamConfirm", &format!("保存编队检查失败现场失败：{error}"))
            }
        }
    }

    pub(super) fn clear_team_verification_report(&mut self) {
        self.run.team_verification.lock().unwrap().clear();
        self.close_report(None);
    }
}

impl TeamConfirmationIo for Runner {
    fn team_run(&self) -> &BattleRunHandle {
        &self.run
    }

    fn team_client(&mut self) -> &mut SidecarClient {
        self.sidecar()
    }

    fn show_report(&self, report: &TeamVerificationReport) {
        self.emit_warn("TeamConfirm", "编队检查未通过，已暂停，等待处理");
        let _ = self.app_handle.emit(TEAM_VERIFICATION_EVENT, Some(report));
    }

    fn close_report(&mut self, decision: Option<TeamVerificationDecision>) {
        if let Some(decision) = decision {
            self.battle.resume_after_team_verification(self.now());
            let message = match decision {
                TeamVerificationDecision::Retry => "重新检查编队",
                TeamVerificationDecision::Skip => "本次运行已跳过编队检查",
            };
            self.emit("TeamConfirm", message);
        }
        let _ = self.app_handle.emit(
            TEAM_VERIFICATION_EVENT,
            Option::<TeamVerificationReport>::None,
        );
    }

    fn poll_decision(&mut self) {
        self.wait_for_decision_poll();
    }

    fn team_boundary(&mut self) -> AutomationResult<()> {
        self.wait_at_boundary(Duration::ZERO).map(drop)
    }
}

#[cfg(test)]
#[path = "team_verification_tests.rs"]
pub(super) mod tests;
