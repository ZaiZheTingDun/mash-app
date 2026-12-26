//! Typed CV operations implemented over the shared sidecar transport.

use super::client::SidecarClient;
use super::error::CvError;
use super::protocol::{request, SidecarCommand};
use super::types::*;
use std::path::{Path, PathBuf};
use std::time::Duration;

const RECOVERABLE_OCR_COMMAND_TIMEOUT: Duration = Duration::from_secs(60);

pub(super) fn parse_detect_response(resp: &serde_json::Value) -> Result<(String, f64), CvError> {
    if let Some(error) = resp.get("error").and_then(|value| value.as_str()) {
        return Err(format!("detect: {error}").into());
    }
    let screen = resp["screen"].as_str().unwrap_or("Unknown");
    let score = resp["score"].as_f64().unwrap_or(0.0);
    Ok((screen.to_string(), score))
}

impl SidecarClient {
    pub(crate) fn read_friend_inventory(&mut self) -> Result<FriendInventory, CvError> {
        let req = request(SidecarCommand::ReadFriendInventory, serde_json::json!({}))?;
        let resp = self.send_recv(&req)?;
        if let Some(error) = resp["error"].as_str() {
            return Err(error.into());
        }
        Ok(serde_json::from_value(resp)
            .map_err(|error| format!("invalid read_friend_inventory response: {error}"))?)
    }

    /// Detect which screen is shown. Pass `None` to use the live scrcpy frame.
    pub fn detect(&mut self, image_path: Option<&Path>) -> Result<Screen, CvError> {
        let (screen, _) = self.detect_full(image_path)?;
        Ok(screen)
    }

    /// Like `detect` but also returns the classifier score.
    pub fn detect_full(&mut self, image_path: Option<&Path>) -> Result<(Screen, f64), CvError> {
        let (screen_str, score) = self.detect_label_full(image_path)?;
        let screen = screen_str.parse::<Screen>().unwrap_or(Screen::Unknown);
        Ok((screen, score))
    }

    /// Like `detect_full`, but preserves the raw configured screen name.
    pub fn detect_label_full(
        &mut self,
        image_path: Option<&Path>,
    ) -> Result<(String, f64), CvError> {
        let mut req = request(
            SidecarCommand::Detect,
            serde_json::json!({"diagnostics": self.diagnostic_enabled}),
        )?;
        // Unscoped debug classification remains best-effort. Automation
        // supplies its own screen scope and treats missing templates as fatal.
        if let Some(screens) = &self.detection_screens {
            req["screenNames"] = serde_json::json!(screens);
        }
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        parse_detect_response(&resp)
    }

    /// Search for a template element within a region. Pass `None` to use the
    /// live scrcpy frame.
    pub fn find_element(
        &mut self,
        image_path: Option<&Path>,
        template_key: &str,
        region: NormRect,
        threshold: f64,
    ) -> Result<Option<Point>, CvError> {
        self.find_element_with_optional_reference_width(
            image_path,
            template_key,
            region,
            threshold,
            None,
        )
    }

    /// Search for a template extracted from a frame with a known reference
    /// width. This keeps newer 1080p captures from being scaled as if they
    /// came from the default 2560px template set.
    pub fn find_element_with_reference_width(
        &mut self,
        image_path: Option<&Path>,
        template_key: &str,
        region: NormRect,
        threshold: f64,
        template_reference_width: f64,
    ) -> Result<Option<Point>, CvError> {
        self.find_element_with_optional_reference_width(
            image_path,
            template_key,
            region,
            threshold,
            Some(template_reference_width),
        )
    }

    fn find_element_with_optional_reference_width(
        &mut self,
        image_path: Option<&Path>,
        template_key: &str,
        region: NormRect,
        threshold: f64,
        template_reference_width: Option<f64>,
    ) -> Result<Option<Point>, CvError> {
        let mut req = request(
            SidecarCommand::FindElement,
            serde_json::json!({
                "templateKey": template_key,
                "region": {
                    "x": region.x,
                    "y": region.y,
                    "w": region.w,
                    "h": region.h,
                },
                "threshold": threshold,
            }),
        )?;
        if let Some(reference_width) = template_reference_width {
            req["templateReferenceWidth"] = serde_json::json!(reference_width);
        }
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        // Sidecar surfaces hard errors through a stable errorCode with
        // details in the ``error`` field. Treat those as Err so callers don't
        // silently degrade to "not found" — historically this masked a
        // missing-template bug for hours during the support-select work.
        if let Some(err) = resp.get("error").and_then(|v| v.as_str()) {
            return Err(format!("find_element({template_key}): {err}").into());
        }
        if resp["found"].as_bool().unwrap_or(false) {
            let x = resp["x"].as_f64().unwrap_or(0.0);
            let y = resp["y"].as_f64().unwrap_or(0.0);
            Ok(Some(Point::new(x, y)))
        } else {
            Ok(None)
        }
    }

    /// Search for an AP recovery item icon, but only accept it when the
    /// surrounding row is enabled. Depleted rows keep the item icon visible
    /// under a dark overlay, so plain template matching is not enough.
    pub fn find_enabled_ap_recovery_item(
        &mut self,
        image_path: Option<&Path>,
        template_key: &str,
        region: NormRect,
        threshold: f64,
    ) -> Result<Option<Point>, CvError> {
        let mut req = request(
            SidecarCommand::FindElement,
            serde_json::json!({
                "templateKey": template_key,
                "region": {
                    "x": region.x,
                    "y": region.y,
                    "w": region.w,
                    "h": region.h,
                },
                "threshold": threshold,
                "requireApRecoveryEnabled": true,
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        if let Some(err) = resp.get("error").and_then(|v| v.as_str()) {
            return Err(format!("find_element({template_key}): {err}").into());
        }
        if resp["found"].as_bool().unwrap_or(false) {
            let x = resp["x"].as_f64().unwrap_or(0.0);
            let y = resp["y"].as_f64().unwrap_or(0.0);
            Ok(Some(Point::new(x, y)))
        } else {
            Ok(None)
        }
    }

    /// Like `find_element`, but returns the full match (score + bounding box)
    /// for debug/visualization purposes.
    pub fn find_element_full(
        &mut self,
        image_path: Option<&Path>,
        template_key: &str,
        region: NormRect,
        threshold: f64,
    ) -> Result<ElementMatch, CvError> {
        let mut req = request(
            SidecarCommand::FindElement,
            serde_json::json!({
                "templateKey": template_key,
                "region": {
                    "x": region.x,
                    "y": region.y,
                    "w": region.w,
                    "h": region.h,
                },
                "threshold": threshold,
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        if let Some(err) = resp.get("error").and_then(|v| v.as_str()) {
            return Err(format!("find_element({template_key}): {err}").into());
        }
        let found = resp["found"].as_bool().unwrap_or(false);
        let score = resp["score"].as_f64().unwrap_or(0.0);
        let x = resp["x"].as_f64().unwrap_or(0.0);
        let y = resp["y"].as_f64().unwrap_or(0.0);
        let region = resp.get("region").and_then(|r| {
            Some(NormRect {
                x: r.get("x")?.as_f64()?,
                y: r.get("y")?.as_f64()?,
                w: r.get("w")?.as_f64()?,
                h: r.get("h")?.as_f64()?,
            })
        });
        Ok(ElementMatch {
            found,
            x,
            y,
            score,
            region,
        })
    }

    /// Look up an element by `(screen, element)` name in the loaded cv.json
    /// and run template matching for it.
    pub fn find_element_by_name(
        &mut self,
        image_path: Option<&Path>,
        screen: &str,
        element: &str,
    ) -> Result<ElementMatch, CvError> {
        let mut req = request(
            SidecarCommand::FindElementByName,
            serde_json::json!({
                "screen": screen,
                "element": element,
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        if let Some(err) = resp.get("error").and_then(|v| v.as_str()) {
            if !resp.get("found").and_then(|v| v.as_bool()).unwrap_or(false) {
                return Err(CvError::Other(err.to_string()));
            }
        }
        let found = resp["found"].as_bool().unwrap_or(false);
        let score = resp["score"].as_f64().unwrap_or(0.0);
        let x = resp["x"].as_f64().unwrap_or(0.0);
        let y = resp["y"].as_f64().unwrap_or(0.0);
        let region = resp.get("region").and_then(|r| {
            Some(NormRect {
                x: r.get("x")?.as_f64()?,
                y: r.get("y")?.as_f64()?,
                w: r.get("w")?.as_f64()?,
                h: r.get("h")?.as_f64()?,
            })
        });
        Ok(ElementMatch {
            found,
            x,
            y,
            score,
            region,
        })
    }

    /// Return the mean grayscale luma for a normalized region.
    pub fn read_region_luma(
        &mut self,
        image_path: Option<&Path>,
        region: NormRect,
    ) -> Result<f64, CvError> {
        let mut req = request(
            SidecarCommand::ReadRegionLuma,
            serde_json::json!({
                "region": {
                    "x": region.x,
                    "y": region.y,
                    "w": region.w,
                    "h": region.h,
                },
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        if let Some(err) = resp.get("error").and_then(|value| value.as_str()) {
            return Err(CvError::Other(err.to_string()));
        }
        if !resp["ok"].as_bool().unwrap_or(false) {
            return Err("read_region_luma failed".into());
        }
        Ok(resp["meanLuma"]
            .as_f64()
            .ok_or_else(|| "read_region_luma response missing meanLuma".to_string())?)
    }

    /// Check the bright selection marker above one in-battle Order Change slot.
    /// The sidecar samples all marker points from one frame without template
    /// matching, so a successful probe means it is safe to leave the slot alone.
    pub fn probe_order_change_selection(
        &mut self,
        image_path: Option<&Path>,
        slot_x: f64,
        slot_y: f64,
        server: crate::Server,
    ) -> Result<OrderChangeSelectionProbe, CvError> {
        let mut req = request(
            SidecarCommand::ProbeOrderChangeSelection,
            serde_json::json!({
                "slotX": slot_x,
                "slotY": slot_y,
                "server": server.to_string(),
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        if let Some(err) = resp.get("error").and_then(|value| value.as_str()) {
            return Err(CvError::Other(err.to_string()));
        }
        if !resp["ok"].as_bool().unwrap_or(false) {
            return Err("probe_order_change_selection failed".into());
        }
        Ok(serde_json::from_value(resp)
            .map_err(|err| format!("invalid order-change selection probe: {err}"))?)
    }

    /// Return mean grayscale luma and HSV saturation/value for a normalized region.
    #[allow(dead_code)] // Retained as a generic sidecar primitive for other automation flows.
    pub fn read_region_color(
        &mut self,
        image_path: Option<&Path>,
        region: NormRect,
    ) -> Result<RegionColorStats, CvError> {
        let mut req = request(
            SidecarCommand::ReadRegionLuma,
            serde_json::json!({
                "region": {
                    "x": region.x,
                    "y": region.y,
                    "w": region.w,
                    "h": region.h,
                },
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        if let Some(err) = resp.get("error").and_then(|value| value.as_str()) {
            return Err(CvError::Other(err.to_string()));
        }
        if !resp["ok"].as_bool().unwrap_or(false) {
            return Err("read_region_luma failed".into());
        }
        let mean_luma = resp["meanLuma"]
            .as_f64()
            .ok_or_else(|| "read_region_luma response missing meanLuma".to_string())?;
        let mean_saturation = resp["meanSaturation"]
            .as_f64()
            .ok_or_else(|| "read_region_luma response missing meanSaturation".to_string())?;
        let mean_value = resp["meanValue"]
            .as_f64()
            .ok_or_else(|| "read_region_luma response missing meanValue".to_string())?;
        Ok(RegionColorStats {
            mean_luma,
            mean_saturation,
            mean_value,
        })
    }

    pub(crate) fn probe_master_skill(
        &mut self,
        template_key: &str,
        dialog_region: NormRect,
        dialog_threshold: f64,
        confirm_region: NormRect,
        remaining: Duration,
    ) -> Result<MasterSkillFrame, CvError> {
        let req = request(
            SidecarCommand::ProbeSkillUseDialog,
            serde_json::json!({
                "masterSkill": true,
                "templateKey": template_key,
                "dialogRegion": dialog_region,
                "dialogThreshold": dialog_threshold,
                "confirmRegion": confirm_region,
            }),
        )?;
        let resp =
            self.send_recv_with_timeout(&req, remaining.min(Self::DEFAULT_REQUEST_TIMEOUT))?;
        if let Some(error) = resp["error"].as_str() {
            return Err(error.into());
        }
        Ok(serde_json::from_value(resp)
            .map_err(|error| format!("invalid master skill response: {error}"))?)
    }

    /// Match a skill-use dialog and return the confirm button luma.
    pub fn probe_skill_use_dialog(
        &mut self,
        image_path: Option<&Path>,
        template_key: &str,
        dialog_region: NormRect,
        dialog_threshold: f64,
        confirm_region: NormRect,
    ) -> Result<SkillUseDialogProbe, CvError> {
        let mut req = request(
            SidecarCommand::ProbeSkillUseDialog,
            serde_json::json!({
                "templateKey": template_key,
                "dialogRegion": {
                    "x": dialog_region.x,
                    "y": dialog_region.y,
                    "w": dialog_region.w,
                    "h": dialog_region.h,
                },
                "dialogThreshold": dialog_threshold,
                "confirmRegion": {
                    "x": confirm_region.x,
                    "y": confirm_region.y,
                    "w": confirm_region.w,
                    "h": confirm_region.h,
                },
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        let found = resp["found"].as_bool().unwrap_or(false);
        let score = resp["score"].as_f64().unwrap_or(0.0);
        let mean_luma = resp["meanLuma"].as_f64().unwrap_or(0.0);
        let region = resp.get("region").and_then(|r| {
            Some(NormRect {
                x: r.get("x")?.as_f64()?,
                y: r.get("y")?.as_f64()?,
                w: r.get("w")?.as_f64()?,
                h: r.get("h")?.as_f64()?,
            })
        });
        let error = resp
            .get("error")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        Ok(SkillUseDialogProbe {
            found,
            score,
            mean_luma,
            region,
            error,
        })
    }

    /// Run OCR inside the given normalized region and return raw
    /// fragments plus a joined text blob.
    pub fn ocr_region(
        &mut self,
        image_path: Option<&Path>,
        region: NormRect,
    ) -> Result<OcrRegionResult, CvError> {
        let mut req = request(
            SidecarCommand::OcrRegion,
            serde_json::json!({
                "region": {
                    "x": region.x,
                    "y": region.y,
                    "w": region.w,
                    "h": region.h,
                },
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv_with_timeout(&req, RECOVERABLE_OCR_COMMAND_TIMEOUT)?;
        if let Some(err) = resp.get("error").and_then(|v| v.as_str()) {
            return Err(CvError::Other(err.to_string()));
        }
        Ok(serde_json::from_value::<OcrRegionResult>(resp)
            .map_err(|e| format!("invalid ocr_region response: {e}"))?)
    }

    /// Read the servant-enhancement level pair (``current/max``) using the
    /// sidecar's digit-template mapper.
    pub fn read_level_digits(
        &mut self,
        image_path: Option<&Path>,
        region: NormRect,
    ) -> Result<LevelDigitsResult, CvError> {
        let mut req = request(
            SidecarCommand::ReadLevelDigits,
            serde_json::json!({
                "region": {
                    "x": region.x,
                    "y": region.y,
                    "w": region.w,
                    "h": region.h,
                },
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        if let Some(err) = resp.get("error").and_then(|v| v.as_str()) {
            return Err(CvError::Other(err.to_string()));
        }
        Ok(serde_json::from_value::<LevelDigitsResult>(resp)
            .map_err(|e| format!("invalid read_level_digits response: {e}"))?)
    }
}

mod battle;
mod enhancement;
mod interlude;
pub(crate) mod pinned_match;
mod rank_up_quest;
mod support;
mod team_verification;
pub(crate) use team_verification::{GrandCeArtwork, GrandCeObservation, OwnedGrandCeFrame};
mod template_matching;
