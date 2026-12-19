//! Battle card, result, and scene recognition operations.

use super::*;

impl SidecarClient {
    /// Locate ally portraits in the live skill-target dialog, left to right.
    pub(crate) fn find_skill_targets(&mut self) -> Result<Vec<Point>, CvError> {
        let req = request(SidecarCommand::FindSkillTargets, serde_json::json!({}))?;
        let mut resp = self.send_recv(&req)?;
        if let Some(error) = resp["error"].as_str() {
            return Err(CvError::Other(error.to_string()));
        }
        serde_json::from_value(resp["targets"].take())
            .map_err(|error| format!("invalid find_skill_targets response: {error}").into())
    }

    /// Identify the suit and (optionally) servant occupying each fixed
    /// command-card slot on the attack screen.
    ///
    /// ``card_regions`` overrides the sidecar's built-in five-slot layout
    /// — pass ``None`` to use the defaults. ``assets_dir`` must contain
    /// ``{servant_id}/card_servant_*.png`` for identification to succeed;
    /// when missing or empty, only suit + slot position are returned.
    /// ``include_critical_chance`` enables the per-card crit-percentage read,
    /// which is the single most expensive sub-step after face identification;
    /// only ask for it when the caller actually consumes crit chances.
    pub fn find_command_cards(
        &mut self,
        image_path: Option<&Path>,
        card_regions: Option<&[NormRect]>,
        servant_ids: &[u32],
        assets_dir: Option<&Path>,
        await_card_presentation: bool,
        include_critical_chance: bool,
    ) -> Result<Vec<CommandCardMatch>, CvError> {
        self.find_command_cards_with_codes(
            image_path,
            card_regions,
            servant_ids,
            assets_dir,
            await_card_presentation,
            include_critical_chance,
            None,
        )
        .map(|result| result.cards)
    }

    pub(crate) fn find_command_cards_with_codes(
        &mut self,
        image_path: Option<&Path>,
        card_regions: Option<&[NormRect]>,
        servant_ids: &[u32],
        assets_dir: Option<&Path>,
        await_card_presentation: bool,
        include_critical_chance: bool,
        command_codes: Option<&CommandCodeTemplates>,
    ) -> Result<CommandCardRead, CvError> {
        let mut req = request(
            SidecarCommand::FindCommandCards,
            serde_json::json!({
                "servantIds": servant_ids,
                "awaitCardPresentation": await_card_presentation,
                "includeCriticalChance": include_critical_chance,
            }),
        )?;
        if let Some(regions) = card_regions {
            if let Some(obj) = req.as_object_mut() {
                obj.insert(
                    "cardRegions".into(),
                    serde_json::Value::Array(
                        regions
                            .iter()
                            .map(|region| {
                                serde_json::json!({
                                    "x": region.x,
                                    "y": region.y,
                                    "w": region.w,
                                    "h": region.h,
                                })
                            })
                            .collect(),
                    ),
                );
            }
        }
        if let Some(dir) = assets_dir {
            if let Some(obj) = req.as_object_mut() {
                obj.insert(
                    "assetsDir".into(),
                    serde_json::Value::String(dir.to_string_lossy().into_owned()),
                );
            }
        }
        if let Some(command_codes) = command_codes {
            req["commandCodes"] = serde_json::to_value(command_codes)
                .map_err(|error| format!("invalid command-code templates: {error}"))?;
        }
        Self::add_image_path(&mut req, image_path);

        let resp = self.send_recv(&req)?;
        if let Some(err) = resp.get("error").and_then(|value| value.as_str()) {
            // Sidecar reports a missing frame / bad path here. Surface it.
            return Err(CvError::Other(err.to_string()));
        }
        serde_json::from_value(resp)
            .map_err(|error| format!("invalid command-card response: {error}").into())
    }

    /// Report NP readiness from the bottom gauge percentages. ``np_regions``
    /// still provides the upper NP-card tap regions — pass ``None`` to use
    /// the defaults.
    pub fn find_noble_phantasms(
        &mut self,
        image_path: Option<&Path>,
        np_regions: Option<&[NormRect]>,
    ) -> Result<Vec<NoblePhantasmMatch>, CvError> {
        self.find_noble_phantasms_with_options(image_path, np_regions, false, false)
    }

    /// Battle HUD gauge read, using full percentages with a fixed-digit
    /// fallback. Complete-number regions do not align with the Attack screen.
    pub fn find_battle_noble_phantasms(
        &mut self,
        image_path: Option<&Path>,
        np_regions: Option<&[NormRect]>,
    ) -> Result<Vec<NoblePhantasmMatch>, CvError> {
        self.find_noble_phantasms_with_options(image_path, np_regions, false, true)
    }

    /// Return digit and sequence measurements for the debug overlay without
    /// applying the battle HUD readiness rule to its input.
    pub fn find_noble_phantasms_with_digit_debug(
        &mut self,
        image_path: Option<&Path>,
        np_regions: Option<&[NormRect]>,
        include_digit_model_debug: bool,
    ) -> Result<Vec<NoblePhantasmMatch>, CvError> {
        self.find_noble_phantasms_with_options(
            image_path,
            np_regions,
            include_digit_model_debug,
            false,
        )
    }

    fn find_noble_phantasms_with_options(
        &mut self,
        image_path: Option<&Path>,
        np_regions: Option<&[NormRect]>,
        include_digit_model_debug: bool,
        include_sequence_recognition: bool,
    ) -> Result<Vec<NoblePhantasmMatch>, CvError> {
        let mut req = request(
            SidecarCommand::FindNoblePhantasms,
            serde_json::json!({
                "includeDigitModelDebug": include_digit_model_debug,
                "includeSequenceRecognition": include_sequence_recognition,
            }),
        )?;
        if let Some(regions) = np_regions {
            if let Some(obj) = req.as_object_mut() {
                obj.insert(
                    "npRegions".into(),
                    serde_json::Value::Array(
                        regions
                            .iter()
                            .map(|region| {
                                serde_json::json!({
                                    "x": region.x,
                                    "y": region.y,
                                    "w": region.w,
                                    "h": region.h,
                                })
                            })
                            .collect(),
                    ),
                );
            }
        }
        Self::add_image_path(&mut req, image_path);

        let resp = self.send_recv(&req)?;
        if let Some(err) = resp.get("error").and_then(|value| value.as_str()) {
            return Err(CvError::Other(err.to_string()));
        }
        let slots = resp
            .get("slots")
            .ok_or_else(|| "find_noble_phantasms: response missing 'slots'".to_string())?;
        Ok(
            serde_json::from_value::<Vec<NoblePhantasmMatch>>(slots.clone())
                .map_err(|error| format!("invalid noble-phantasm response: {error}"))?,
        )
    }

    /// Read the bond level-up result overlay and return the post-upgrade
    /// bond level when the sidecar can resolve it.
    pub fn read_bond_level_up(
        &mut self,
        image_path: Option<&Path>,
        debug: bool,
    ) -> Result<BondLevelUpReadResult, CvError> {
        let mut req = request(
            SidecarCommand::ReadBondLevelUp,
            serde_json::json!({
                "debug": debug,
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv_with_timeout(&req, Duration::from_secs(30))?;
        if let Some(err) = resp.get("error").and_then(|value| value.as_str()) {
            return Err(CvError::Other(err.to_string()));
        }
        Ok(serde_json::from_value::<BondLevelUpReadResult>(resp)
            .map_err(|error| format!("invalid read_bond_level_up response: {error}"))?)
    }

    /// Send a `read_battle_scene` request to the sidecar and return the
    /// raw JSON response. Shared by both the lean (`read_battle_scene`)
    /// and diagnostic (`read_battle_scene_debug`) variants so the
    /// request shape stays in one place.
    fn send_read_battle_scene(
        &mut self,
        image_path: Option<&Path>,
        region: NormRect,
        debug: bool,
    ) -> Result<serde_json::Value, CvError> {
        let mut req = request(
            SidecarCommand::ReadBattleScene,
            serde_json::json!({
                "region": {
                    "x": region.x,
                    "y": region.y,
                    "w": region.w,
                    "h": region.h,
                },
            }),
        )?;
        if debug {
            req["debug"] = serde_json::Value::Bool(true);
        }
        Self::add_image_path(&mut req, image_path);
        self.send_recv(&req)
    }

    /// Read the current battle-scene indicator (`m` of `n`) drawn next to
    /// the BATTLE label in the top-right HUD. Returns `None` when the
    /// sidecar cannot resolve both numbers (anchor missing, NP overlay
    /// covering the strip, etc.).
    pub fn read_battle_scene(
        &mut self,
        image_path: Option<&Path>,
        region: NormRect,
    ) -> Result<Option<(u32, u32)>, CvError> {
        let resp = self.send_read_battle_scene(image_path, region, false)?;
        if let Some(error) = resp.get("error").and_then(|value| value.as_str()) {
            return Err(CvError::Other(error.to_string()));
        }
        let scene = resp["scene"].as_u64().map(|number| number as u32);
        let total = resp["total"].as_u64().map(|number| number as u32);
        Ok(scene.zip(total))
    }

    /// Diagnostic variant of [`Self::read_battle_scene`] that asks the
    /// sidecar for the full intermediate state (anchor score & box,
    /// strip, every above-threshold digit candidate, the kept set after
    /// NMS, the chosen split + best gap, and a `failReason` enum). Used
    /// only by the `debug_read_battle_scene` Tauri command — the runner
    /// stays on the lean variant.
    /// Detect which of the nine front-line skill buttons exist in the skill
    /// bar by scanning each button's white top frame edge. Empty (locked)
    /// slots show the battle background instead. Used by the CV debug tool
    /// first; the battle runner can consume it once validated.
    pub fn find_skill_slots(
        &mut self,
        image_path: Option<&Path>,
        points: &[Point],
        region: NormRect,
        threshold: f64,
        min_fraction: f64,
    ) -> Result<serde_json::Value, CvError> {
        let mut req = request(
            SidecarCommand::FindSkillSlots,
            serde_json::json!({
                "points": points
                    .iter()
                    .map(|point| serde_json::json!({"x": point.x, "y": point.y}))
                    .collect::<Vec<_>>(),
                "region": {
                    "x": region.x,
                    "y": region.y,
                    "w": region.w,
                    "h": region.h,
                },
                "threshold": threshold,
                "minFraction": min_fraction,
            }),
        )?;
        Self::add_image_path(&mut req, image_path);
        let resp = self.send_recv(&req)?;
        if let Some(err) = resp.get("error").and_then(|value| value.as_str()) {
            if resp
                .get("slots")
                .and_then(|value| value.as_array())
                .is_none()
            {
                return Err(CvError::Other(err.to_string()));
            }
        }
        Ok(resp)
    }

    pub fn read_battle_scene_debug(
        &mut self,
        image_path: Option<&Path>,
        region: NormRect,
    ) -> Result<serde_json::Value, CvError> {
        self.send_read_battle_scene(image_path, region, true)
    }
}
