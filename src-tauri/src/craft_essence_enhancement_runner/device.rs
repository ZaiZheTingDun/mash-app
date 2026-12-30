//! Device probes, input primitives, and progress callbacks.

use super::*;

impl CraftEssenceEnhancementRunner<'_> {
    pub(super) fn detect_screen(&mut self) -> AutomationResult<Screen> {
        // Never combine pre-pause animation probes with a later frame.
        'observe: loop {
            let mut snapshot = ProbeSnapshot::default();
            for probe in PROBES {
                if self.control.wait_observed(Duration::ZERO, |_| None)? {
                    continue 'observe;
                }
                if self.probe_after_checkpoint(probe.element)? {
                    snapshot.found.push(probe.key);
                }
            }
            return Ok(classify_screen(&snapshot));
        }
    }

    pub(super) fn probe(&mut self, element: &str) -> AutomationResult<bool> {
        self.control.checkpoint()?;
        self.probe_after_checkpoint(element)
    }

    fn probe_after_checkpoint(&mut self, element: &str) -> AutomationResult<bool> {
        Ok(self
            .sidecar
            .find_element_by_name(None, SCREEN_NAME, element)
            .recoverable()?
            .map(|result| result.found)
            .unwrap_or(false))
    }

    pub(super) fn probe_score(&mut self, element: &str) -> AutomationResult<f64> {
        Ok(self
            .sidecar()?
            .find_element_by_name(None, SCREEN_NAME, element)
            .recoverable()?
            .map(|result| result.score)
            .unwrap_or(0.0))
    }

    pub(super) fn tap_probe_or_point(
        &mut self,
        screen: &'static str,
        element: &str,
        fallback: Point,
    ) -> AutomationResult<()> {
        let point = self
            .sidecar()?
            .find_element_by_name(None, SCREEN_NAME, element)
            .recoverable()?
            .ok()
            .and_then(|result| result.found.then_some(Point::new(result.x, result.y)))
            .unwrap_or(fallback);
        self.tap_at(screen, point)
    }

    pub(super) fn tap_at(&mut self, screen: &'static str, point: Point) -> AutomationResult<()> {
        self.control.checkpoint()?;
        self.tap_after_checkpoint(screen, point)
    }

    /// The final observation check also releases this input. Another checkpoint
    /// inside the touch helper could allow a stale animation tap after resume.
    pub(super) fn tap_animation(&mut self, point: Point) -> AutomationResult<bool> {
        if self.control.wait_observed(Duration::ZERO, |_| None)? {
            return Ok(false);
        }
        self.tap_after_checkpoint("EnhancementAnimation", point)?;
        Ok(true)
    }

    fn tap_after_checkpoint(&mut self, screen: &'static str, point: Point) -> AutomationResult<()> {
        let (px, py) = point.to_physical(self.screen_w, self.screen_h);
        self.touch
            .tap(px, py)
            .context("点击失败")
            .map_err(|error| AutomationError::at(screen, error))
    }

    pub(super) fn swipe_at(
        &mut self,
        screen: &'static str,
        from: Point,
        to: Point,
        duration_ms: u32,
    ) -> AutomationResult<()> {
        self.control.checkpoint()?;
        let (from_x, from_y) = from.to_physical(self.screen_w, self.screen_h);
        let (to_x, to_y) = to.to_physical(self.screen_w, self.screen_h);
        self.touch
            .swipe_with_settle((from_x, from_y), (to_x, to_y), duration_ms, 180)
            .context("滑动失败")
            .map_err(|error| AutomationError::at(screen, error))
    }

    pub(super) fn sidecar(&mut self) -> AutomationResult<&mut SidecarClient> {
        self.control.checkpoint()?;
        Ok(self.sidecar)
    }

    pub(super) fn wait_ms(&self, ms: u64) -> AutomationResult<()> {
        self.control.wait(Duration::from_millis(ms))?;
        Ok(())
    }

    pub(super) fn read_grid(
        &mut self,
    ) -> AutomationResult<crate::screen::ReadCraftEssenceGridResult> {
        Ok(self.sidecar()?.read_craft_essence_grid(
            None,
            "enhancement_ce/item_ce_bar_bronze",
            1920.0,
            ITEM_GRID_REGION,
            1.2,
        )?)
    }

    pub(super) fn enhancement_button_ready(&mut self, label: &str) -> AutomationResult<bool> {
        let button = self
            .sidecar()?
            .find_element_by_name(None, SCREEN_NAME, "button_enhancement_ready")
            .recoverable()?
            .map_err(|error| {
                AutomationError::at(SCREEN_NAME, error.context(format!("识别{label}失败")))
            })?;
        let luma = self
            .sidecar()?
            .read_region_luma(None, ENHANCE_BUTTON_REGION)
            .recoverable()?
            .map_err(|error| {
                AutomationError::at(SCREEN_NAME, error.context(format!("读取{label}亮度失败")))
            })?;
        Ok(matches!(
            classify_enhancement_button(button.score, luma),
            EnhancementReadyState::Ready
        ))
    }

    pub(super) fn read_material_selected_count(&mut self) -> AutomationResult<u8> {
        let ocr = self
            .sidecar()?
            .ocr_region(None, MATERIAL_COUNTER_REGION)
            .context("读取页面素材计数失败")?;
        let selected = parse_selected_count(&ocr.full_text)
            .ok_or_else(|| format!("无法安全识别页面素材计数: {:?}", ocr.full_text))?;
        Ok(u8::try_from(selected)
            .ok()
            .filter(|count| *count <= PACKET_BATCH_SIZE)
            .ok_or_else(|| format!("页面素材计数超出安全范围: {selected}/20"))?)
    }

    pub(super) fn read_material_level_max_reached(&mut self) -> AutomationResult<bool> {
        let ocr = self
            .sidecar()?
            .ocr_region(None, ITEM_GRID_REGION)
            .context("确认素材选择是否达到等级上限失败")?;
        Ok(material_level_max_text_detected(&ocr.full_text))
    }

    pub(super) fn emit(&self, screen: &str, message: &str) {
        (self.progress)(screen, message);
    }
}
