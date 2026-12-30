//! Support-list recognition and Craft Essence verification operations.

use super::*;

impl SidecarClient {
    fn find_supports_request(
        image_path: Option<&Path>,
        servant: Option<&crate::ServantMetadata>,
        include_support_details: bool,
        support_full_list_ocr_fallback: bool,
    ) -> Result<serde_json::Value, CvError> {
        let mut options = match servant {
            Some(meta) => serde_json::json!({
                // The display label may be translated from a different region.
                "expectedName": meta.names.first().map(String::as_str).unwrap_or_default(),
                "expectedNames": meta.names,
                "excludedNames": meta.excluded_names,
                "expectedNpNames": meta.np_names,
                "requireNpMatch": meta.require_np_match,
                "supportFaces": meta.support_faces,
            }),
            None => serde_json::json!({"matchAnyServant": true}),
        };
        options["includeSupportDetails"] = include_support_details.into();
        options["supportFullListOcrFallback"] = support_full_list_ocr_fallback.into();
        let mut req = request(SidecarCommand::FindSupports, options)?;
        Self::add_image_path(&mut req, image_path);
        Ok(req)
    }

    /// Runner and debug searches use the same localized identity checks.
    /// Without a servant, return all anchor-backed rows for CE-only selection.
    pub fn find_supports(
        &mut self,
        image_path: Option<&Path>,
        servant: Option<&crate::ServantMetadata>,
        include_support_details: bool,
        support_full_list_ocr_fallback: bool,
    ) -> Result<FindSupportsResult, CvError> {
        let req = Self::find_supports_request(
            image_path,
            servant,
            include_support_details,
            support_full_list_ocr_fallback,
        )?;

        // The worker may be recycled and retried once. Keep this outer timeout
        // longer than both 15-second worker attempts plus startup/cleanup.
        let resp = self.send_recv_with_timeout(&req, RECOVERABLE_OCR_COMMAND_TIMEOUT)?;
        if let Some(err) = resp.get("error").and_then(|value| value.as_str()) {
            return Err(CvError::Other(err.to_string()));
        }
        Ok(serde_json::from_value::<FindSupportsResult>(resp)
            .map_err(|error| format!("invalid find_supports response: {error}"))?)
    }

    /// Score a support row's CE icon against the bundled template.
    ///
    /// The runner calls this once per OCR-matched support row when a CE
    /// is pinned on the team-builder support slot. ``region`` is the
    /// search window in absolute normalized coordinates (computed from
    /// the row's right-side confirm-button anchor).
    /// ``template_path`` points at ``assets/ces/{id}/card_ce.png``.
    ///
    /// Returns ``(score, passed)``; both are ``(0.0, false)`` if the
    /// template can't be read or the crop is empty so the caller can
    /// treat read failures the same as score failures.
    pub fn verify_support_ce(
        &mut self,
        image_path: Option<&Path>,
        region: NormRect,
        template_path: &Path,
        threshold: f64,
        options: SupportCeVerificationOptions,
    ) -> Result<SupportCeVerificationResult, CvError> {
        let mut req = request(
            SidecarCommand::VerifySupportCe,
            serde_json::json!({
                "region": {
                    "x": region.x,
                    "y": region.y,
                    "w": region.w,
                    "h": region.h,
                },
                "templatePath": template_path.to_string_lossy(),
                "threshold": threshold,
                "mlbRequired": options.mlb_required,
                "grandBondCeMode": options.grand_bond_ce_mode,
                "fullGateThreshold": options.full_gate_threshold,
                "mlbIconThreshold": options.mlb_icon_threshold,
                "bondIconThreshold": options.bond_icon_threshold,
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        if let Some(err) = resp.get("error").and_then(|value| value.as_str()) {
            return Err(CvError::Other(err.to_string()));
        }
        Ok(serde_json::from_value::<SupportCeVerificationResult>(resp)
            .map_err(|error| format!("invalid verify_support_ce response: {error}"))?)
    }
}

impl SidecarClient {
    pub(crate) fn capture_support_candidates(
        &mut self,
        image_path: Option<&Path>,
    ) -> Result<Vec<SupportCaptureRow>, CvError> {
        let mut req = request(
            SidecarCommand::CaptureSupportCandidates,
            serde_json::json!({}),
        )?;
        Self::add_image_path(&mut req, image_path);
        let mut response = self.send_recv_with_timeout(&req, RECOVERABLE_OCR_COMMAND_TIMEOUT)?;
        if response["error"].is_string() {
            return Err("无法读取助战画面，请检查设备连接并重新截图".into());
        }
        if response["screen"] != "SupportSelect" {
            return Err("未识别到助战选择页面，请在游戏中打开助战列表后重新截图".into());
        }
        let rows: Vec<SupportCaptureRow> = serde_json::from_value(response["rows"].take())
            .map_err(|_| CvError::from("助战截图数据不完整，请重新截图"))?;
        if rows.is_empty() {
            return Err("未识别到助战，请调整游戏列表后重新截图".into());
        }
        Ok(rows)
    }

    pub(crate) fn compare_pinned_support_assets(
        &mut self,
        row: &SupportCaptureRow,
        faces: &[PathBuf],
        classes: &[PathBuf],
    ) -> Result<SupportAssetScores, CvError> {
        let req = request(
            SidecarCommand::ComparePinnedSupportAssets,
            serde_json::json!({
                "avatarPng": row.avatar_png.as_deref().unwrap_or_default(),
                "classPng": row.class_png.as_deref().unwrap_or_default(),
                "faces": faces, "classes": classes,
            }),
        )?;
        let response = self.send_recv(&req)?;
        serde_json::from_value(response).map_err(|_| "无法核对助战头像和职阶".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::catalog::{ServantMetadata, SupportFaces, SupportVariant};
    use serde_json::json;

    #[test]
    fn find_supports_request_keeps_grouped_paths_and_variant_checks_internal() {
        let meta = ServantMetadata {
            id: 394,
            name: "托勒密".into(),
            names: vec!["托勒密".into()],
            excluded_names: vec![],
            np_names: vec!["王之书库".into()],
            require_np_match: true,
            class_name: "archer".into(),
            support_faces: SupportFaces {
                expected: vec!["资源/头像/目标.png".into()],
                excluded: vec!["资源/头像/同名.png".into()],
                competitor_sizes: vec![1, 0],
                variant: Some(SupportVariant {
                    np_names: vec!["王之书库".into()],
                    excluded_np_names: vec!["月所未知，久远之光".into()],
                    ..Default::default()
                }),
            },
        };
        let req = SidecarClient::find_supports_request(
            Some(Path::new("调试/画面.png")),
            Some(&meta),
            true,
            true,
        )
        .unwrap();
        assert_eq!(req["cmd"], "find_supports");
        assert_eq!(req["imagePath"], "调试/画面.png");
        assert_eq!(req["requireNpMatch"], true);
        assert_eq!(
            req["supportFaces"],
            json!({
                "expected": ["资源/头像/目标.png"],
                "excluded": ["资源/头像/同名.png"],
                "competitorSizes": [1, 0],
                "variant": {
                    "names": [], "npNames": ["王之书库"],
                    "excludedNames": [], "excludedNpNames": ["月所未知，久远之光"],
                },
            })
        );
        assert_eq!(
            serde_json::to_value(meta).unwrap(),
            json!({
                "id": 394, "name": "托勒密", "names": ["托勒密"],
                "npNames": ["王之书库"], "className": "archer",
            })
        );
    }

    #[test]
    fn missing_ocr_labels_do_not_turn_a_target_into_an_unfiltered_search() {
        let meta = ServantMetadata {
            id: 444,
            name: "奥尔加玛丽·阿尼姆斯菲亚".into(),
            names: vec![],
            excluded_names: vec![],
            np_names: vec![],
            require_np_match: false,
            class_name: "unbeast".into(),
            support_faces: SupportFaces {
                variant: Some(SupportVariant::default()),
                ..Default::default()
            },
        };
        for image in [None, Some(Path::new("debug.png"))] {
            let req = SidecarClient::find_supports_request(image, Some(&meta), false, true).unwrap();
            assert_eq!(req["expectedName"], "");
            assert_eq!(req["expectedNames"], json!([]));
            assert_eq!(req["expectedNpNames"], json!([]));
            assert!(req["supportFaces"]["variant"].is_object());
            assert!(req.get("matchAnyServant").is_none());
        }
    }

    #[test]
    fn find_supports_request_without_servant_only_requests_anchor_rows() {
        let req = SidecarClient::find_supports_request(None, None, false, true).unwrap();
        assert_eq!(
            req,
            json!({
                "cmd": "find_supports",
                "matchAnyServant": true,
                "includeSupportDetails": false,
                "supportFullListOcrFallback": true,
            })
        );
    }
}
