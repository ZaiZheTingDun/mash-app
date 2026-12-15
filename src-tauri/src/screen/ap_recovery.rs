//! AP controls and the optional next screen from the same decoder snapshot.
use super::protocol::{request, SidecarCommand};
use super::{CvError, Point, SidecarClient, SkillCursor};
use crate::runner::ApRecoveryItem;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ApRecoveryPage {
    Top,
    Bottom,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ApRow {
    pub item: ApRecoveryItem,
    #[serde(flatten)]
    pub point: Point,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "view", rename_all = "camelCase")]
pub(crate) enum ApView {
    List {
        page: ApRecoveryPage,
        rows: Vec<ApRow>,
    },
    Dialog {
        item: ApRecoveryItem,
        quantity: Option<u32>,
        ready: bool,
    },
    Obscured,
    Unknown {
        screen: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
pub(crate) struct ApFrame {
    pub frame: SkillCursor,
    #[serde(flatten)]
    pub view: ApView,
}

impl SidecarClient {
    pub(crate) fn probe_ap_recovery(
        &mut self,
        mut fields: serde_json::Value,
    ) -> Result<Option<ApFrame>, CvError> {
        if let Some(screens) = &self.detection_screens {
            fields["screenNames"] = serde_json::json!(screens);
        }
        let response = self.send_recv(&request(SidecarCommand::ProbeApRecovery, fields)?)?;
        if let Some(error) = response["error"].as_str() {
            return Err(error.into());
        }
        if response["frame"].is_null() {
            return Ok(None);
        }
        serde_json::from_value(response)
            .map(Some)
            .map_err(|e| format!("invalid AP recovery probe: {e}").into())
    }
}
