//! Support-list recognition and Craft Essence verification operations.

use super::*;

impl SidecarClient {
    /// OCR the support-select screen's list region and return rows whose
    /// servant-name + NP-name fragments fuzzy-match one of ``expected_names`` and
    /// any of ``expected_np_names`` and sit close enough vertically to be
    /// part of the same row. ``excluded_names`` identifies sibling servant
    /// variants that must not win the name match. Defaults (list region,
    /// thresholds, pair_dy) are owned by the sidecar; this binding stays
    /// minimal so retuning happens on the Python side. ``match_any_servant``
    /// returns all anchor-backed rows for CE-only selection.
    pub fn find_supports(
        &mut self,
        image_path: Option<&Path>,
        expected_name: &str,
        expected_names: &[String],
        excluded_names: &[String],
        expected_np_names: &[String],
        require_np_match: bool,
        include_support_details: bool,
        support_full_list_ocr_fallback: bool,
        match_any_servant: bool,
    ) -> Result<FindSupportsResult, CvError> {
        let mut req = request(
            SidecarCommand::FindSupports,
            serde_json::json!({
                "expectedName": expected_name,
                "expectedNames": expected_names,
                "excludedNames": excluded_names,
                "expectedNpNames": expected_np_names,
                "requireNpMatch": require_np_match,
                "includeSupportDetails": include_support_details,
                "supportFullListOcrFallback": support_full_list_ocr_fallback,
                "matchAnyServant": match_any_servant,
            }),
        )?;
        Self::add_image_path(&mut req, image_path);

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
