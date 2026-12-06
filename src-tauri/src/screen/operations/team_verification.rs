use super::*;
use crate::runner::{GrandCeExpectation, TeamCheckIssue, TeamCheckTarget};

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OwnedGrandCeFrame {
    pub(crate) popup_present: bool,
    pub(crate) cancel: Option<Point>,
    pub(crate) slots: Option<[GrandCeObservation; 3]>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GrandCeObservation {
    pub(crate) template_available: bool,
    pub(crate) observed: GrandCeArtwork,
    pub(crate) matched_id: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum GrandCeArtwork {
    Empty,
    MatchedArtwork,
    DifferentArtwork,
    Occupied,
    Unknown,
}

impl SidecarClient {
    pub(crate) fn recognize_owned_grand_ce(
        &mut self,
        image_path: &Path,
        slots: Option<&[GrandCeExpectation; 3]>,
    ) -> Result<OwnedGrandCeFrame, CvError> {
        let mut req = request(
            SidecarCommand::RecognizeOwnedGrandCe,
            serde_json::json!({"slots": slots}),
        )?;
        Self::add_image_path(&mut req, Some(image_path));
        let resp = self.send_recv(&req)?;
        if let Some(error) = resp.get("error").and_then(|value| value.as_str()) {
            return Err(CvError::Other(error.to_string()));
        }
        serde_json::from_value(resp)
            .map_err(|err| CvError::Other(format!("冠位礼装弹窗识别结果无效：{err}")))
    }

    pub(crate) fn verify_team_slots(
        &mut self,
        image_path: &Path,
        targets: &[TeamCheckTarget],
    ) -> Result<(Vec<TeamCheckIssue>, serde_json::Value), CvError> {
        let mut req = request(
            SidecarCommand::VerifyTeamSlots,
            serde_json::json!({"targets": targets}),
        )?;
        Self::add_image_path(&mut req, Some(image_path));
        let resp = self.send_recv(&req)?;
        if let Some(error) = resp.get("error").and_then(|value| value.as_str()) {
            return Err(CvError::Other(error.to_string()));
        }
        let issues = serde_json::from_value(
            resp.get("issues")
                .cloned()
                .ok_or_else(|| CvError::Other("编队检查结果缺少 issues".into()))?,
        )
        .map_err(|err| CvError::Other(format!("invalid verify_team_slots response: {err}")))?;
        Ok((issues, resp))
    }
}
