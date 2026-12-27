//! Every observation describes one live frame. Text and catalog IDs are
//! deliberately absent: only the selected reference images travel to CV.
use super::*;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Row {
    pub anchor: NormRect,
    pub master_score: Option<f64>,
    pub portrait_score: Option<f64>,
    pub name_score: Option<f64>,
    pub np_score: Option<f64>,
    pub signature: Vec<u8>,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Scrollbar {
    pub thumb_start: Option<Point>,
    pub thumb_end: Option<Point>,
    pub at_top: bool,
    pub at_bottom: bool,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Frame {
    pub stream_id: String,
    pub frame_id: u64,
    pub screen: String,
    pub rows: Vec<Row>,
    #[serde(default)]
    pub scrollbar: Scrollbar,
    #[serde(default)]
    pub refresh_available: bool,
    #[serde(default)]
    pub refresh_confirm: bool,
}

impl SidecarClient {
    pub(crate) fn match_pinned_support(
        &mut self,
        reference: &Value,
        after: Option<(&str, u64)>,
    ) -> Result<Frame, CvError> {
        let mut req = request(SidecarCommand::MatchPinnedSupport, json!({}))?;
        req["reference"] = reference.clone();
        if let Some((stream_id, frame_id)) = after {
            req["afterStreamId"] = json!(stream_id);
            req["afterFrameId"] = json!(frame_id);
        }
        // Never echo malformed responses or diagnostics containing image data.
        let response = self.send_recv(&req).map_err(|error| match error {
            CvError::TemplateLoad { .. } => error,
            _ => CvError::from("固定助战画面读取失败"),
        })?;
        if response["error"].is_string() {
            return Err("暂时无法读取固定助战画面".into());
        }
        serde_json::from_value(response).map_err(|_| "固定助战画面数据不完整".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_survives_a_new_client_and_errors_never_echo_pixels() {
        let reference = json!({"masterPng":"secret-pixels"});
        let response = json!({
            "streamId":"live","frameId":9,"screen":"SupportSelect",
            "rows":[{"anchor":{"x":0.8,"y":0.3,"w":0.1,"h":0.04},
                "masterScore":0.93,"portraitScore":0.97,"nameScore":0.92,"npScore":0.91,
                "signature":[2,1]}],
            "scrollbar":{"thumbStart":{"x":0.97,"y":0.22},"thumbEnd":{"x":0.97,"y":0.32},
                "atTop":true,"atBottom":false},
            "refreshAvailable":true,"refreshConfirm":false
        });
        for after in [None, Some(("live", 8))] {
            let mut client = SidecarClient::scripted([
                response.clone(),
                json!({"error":"secret-pixels"}),
                json!({"rows":[]}),
            ]);
            let frame = client.match_pinned_support(&reference, after).unwrap();
            let sent = &client.scripted_requests()[0];
            assert_eq!(sent["cmd"], "match_pinned_support");
            assert_eq!(sent["reference"], reference);
            assert_eq!(sent["afterFrameId"].as_u64(), after.map(|a| a.1));
            assert_eq!(frame.rows[0].master_score, Some(0.93));
            assert!(frame.scrollbar.at_top);
            for _ in 0..2 {
                let error = client
                    .match_pinned_support(&reference, after)
                    .err()
                    .unwrap();
                assert!(!error.to_string().contains("secret-pixels"));
            }
        }
    }
}
