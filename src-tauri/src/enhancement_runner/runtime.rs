//! Servant enhancement steps return one outcome to the owner of the run.
//! Only the owner publishes lifecycle events, after it has cleaned up the session.

use super::*;
use crate::automation_control::ControlError;

#[cfg(test)]
mod animation_tests;
#[cfg(test)]
mod material_tests;
#[cfg(test)]
mod tests;

#[derive(Debug)]
struct StepError {
    screen: &'static str,
    source: AutomationError,
}

type StepResult<T = ()> = Result<T, StepError>;

impl StepError {
    fn new(screen: &'static str, source: impl Into<AutomationError>) -> Self {
        Self {
            screen,
            source: source.into(),
        }
    }
}

impl From<AutomationError> for StepError {
    fn from(error: AutomationError) -> Self {
        Self::new("CV", error)
    }
}

impl From<ControlError> for StepError {
    fn from(error: ControlError) -> Self {
        AutomationError::from(error).into()
    }
}

impl EnhancementRunner {
    pub(crate) fn new(
        touch: Box<dyn TouchBackend>,
        sidecar: SidecarClient,
        control: AutomationControl,
        screen_size: (u32, u32),
        target: EnhancementTarget,
        sidecar_cache: Option<Arc<Mutex<Option<SidecarClient>>>>,
        emit: impl Fn(&str, &str) + Send + 'static,
    ) -> Self {
        Self {
            touch,
            sidecar: Some(sidecar),
            sidecar_cache,
            control,
            progress: Box::new(emit),
            screen_w: screen_size.0,
            screen_h: screen_size.1,
            target,
            pending_confirm: None,
            exp_materials_verified: false,
            servant_select_density_checked: false,
        }
    }

    pub(crate) fn run(mut self) -> EnhancementOutcome {
        match self.run_loop() {
            Ok(message) => EnhancementOutcome::Finished { message },
            Err(err) if err.source.is_cancelled() => EnhancementOutcome::Stopped,
            Err(err) => EnhancementOutcome::Failed {
                screen: err.screen,
                message: err.source.to_string(),
            },
        }
    }

    fn run_loop(&mut self) -> StepResult<String> {
        let mut unknown_count = 0_u32;
        loop {
            let (screen, ocr) = self
                .reader()
                .detect_screen()
                .recoverable()?
                .map_err(|err| StepError::new("", err.context("画面识别失败")))?;

            if screen != EnhancementScreen::ServantSelect {
                self.servant_select_density_checked = false;
            }
            if screen != EnhancementScreen::Unknown {
                unknown_count = 0;
            }

            match screen {
                EnhancementScreen::HomeMenuClosed => self.handle_home_menu_closed()?,
                EnhancementScreen::HomeMenuOpen => self.handle_home_menu_open()?,
                EnhancementScreen::EnhanceMenu => self.handle_enhance_menu()?,
                EnhancementScreen::ServantEnhance => {
                    if let Some(message) = self.handle_servant_enhance(&ocr)? {
                        return Ok(message);
                    }
                }
                EnhancementScreen::ServantSelect => self.handle_servant_select(&ocr)?,
                EnhancementScreen::FilterDialog => self.handle_filter_dialog(&ocr)?,
                EnhancementScreen::MaterialSelect => self.handle_material_select(&ocr)?,
                EnhancementScreen::ConfirmDialog => self.handle_confirm_dialog(&ocr)?,
                EnhancementScreen::Ascension => self.handle_ascension()?,
                EnhancementScreen::AscensionNotReady => {
                    return Err(StepError::new(
                        "Ascension",
                        "检测到灵基再临 not_ready 状态，停止以避免无效点击；请确认材料或补充可执行状态模板",
                    ));
                }
                EnhancementScreen::AscensionResult => self.handle_ascension_result()?,
                EnhancementScreen::ProfileUpdateDialog => {
                    self.handle_profile_update_dialog(&ocr)?
                }
                EnhancementScreen::Unknown => {
                    unknown_count += 1;
                    self.emit(
                        "Unknown",
                        &format!(
                            "未能识别当前页面，继续观察… ({unknown_count}/6) OCR={}",
                            summarize_ocr(&ocr)
                        ),
                    );
                    if unknown_count >= 6 {
                        return Err(StepError::new(
                            "Unknown",
                            format!(
                                "连续多次无法识别当前页面，请提供当前截图。最后一次 OCR={}",
                                summarize_ocr(&ocr)
                            ),
                        ));
                    }
                    self.wait(800)?;
                }
            }
        }
    }

    fn emit(&self, screen: &str, message: &str) {
        (self.progress)(screen, message);
    }

    fn wait(&self, ms: u64) -> StepResult {
        self.control.wait(Duration::from_millis(ms))?;
        Ok(())
    }

    fn reader(&mut self) -> ScreenReader<'_> {
        ScreenReader {
            control: &self.control,
            client: self.sidecar.as_mut().expect("enhancement sidecar missing"),
            paused: false,
        }
    }

    fn tap_at(&mut self, screen: &'static str, point: Point) -> StepResult {
        self.control.checkpoint()?;
        self.send_tap(screen, point)
    }

    // The caller has admitted this complete gesture at a control boundary.
    fn send_tap(&mut self, screen: &'static str, point: Point) -> StepResult {
        let (px, py) = point.to_physical(self.screen_w, self.screen_h);
        self.touch
            .tap(px, py)
            .map_err(|err| StepError::new(screen, format!("点击失败: {err}")))
    }

    fn swipe_at(
        &mut self,
        screen: &'static str,
        from: Point,
        to: Point,
        duration_ms: u32,
    ) -> StepResult {
        self.control.checkpoint()?;
        let from_px = from.to_physical(self.screen_w, self.screen_h);
        let to_px = to.to_physical(self.screen_w, self.screen_h);
        self.touch
            .swipe(from_px, to_px, duration_ms)
            .map_err(|err| StepError::new(screen, format!("滑动失败: {err}")))
    }

    fn tap_template_or_point(
        &mut self,
        screen: &'static str,
        probe: TemplateProbe,
        fallback: Point,
    ) -> StepResult {
        let result = self.reader().probe_template(probe)?;
        if let Some(center) = result.center {
            return self.tap_at(screen, center);
        }
        self.emit(
            screen,
            &format!(
                "模板 {} 未命中，使用兼容坐标点击。{}",
                probe.key,
                result.summary()
            ),
        );
        self.tap_at(screen, fallback)
    }
}

// One observation can span several sidecar requests. A pause between them
// matters only to animation polling, where the game can advance on its own.
struct ScreenReader<'a> {
    client: &'a mut SidecarClient,
    control: &'a AutomationControl,
    paused: bool,
}

impl ScreenReader<'_> {
    fn sidecar(&mut self) -> AutomationResult<&mut SidecarClient> {
        self.paused |= self.control.wait_observed(Duration::ZERO, |_| None)?;
        Ok(self.client)
    }

    fn ocr_region(&mut self, region: NormRect) -> AutomationResult<OcrRegionResult> {
        Ok(self.sidecar()?.ocr_region(None, region)?)
    }

    fn probe_template(&mut self, probe: TemplateProbe) -> AutomationResult<TemplateProbeResult> {
        Ok(
            match self
                .sidecar()?
                .find_element_by_name(None, probe.screen, probe.element)
                .recoverable()?
            {
                Ok(result) => TemplateProbeResult::from_match(probe, result),
                Err(err) => TemplateProbeResult {
                    probe,
                    found: false,
                    score: 0.0,
                    center: None,
                    region: None,
                    error: Some(err.to_string()),
                },
            },
        )
    }

    fn detect_screen(&mut self) -> AutomationResult<(EnhancementScreen, OcrRegionResult)> {
        let dialog = self.ocr_region(DIALOG_CLASSIFIER_REGION)?;
        // A pause before the first request leaves no pre-pause results to discard.
        self.paused = false;
        let dialog_text = normalize_text(&dialog.full_text);
        if dialog_text.contains("プロフィール") && dialog_text.contains("閉じる") {
            return Ok((EnhancementScreen::ProfileUpdateDialog, dialog));
        }
        if dialog_text.contains("★4以上")
            || (dialog_text.contains("決定")
                && (dialog_text.contains("キャンセル") || dialog_text.contains("取消")))
        {
            return Ok((EnhancementScreen::ConfirmDialog, dialog));
        }

        let template_results = self.collect_template_probe_results()?;
        if let Some(route) = detect_enhancement_screen(&template_results) {
            return Ok(self.route_to_screen(route, &template_results)?);
        }

        let result = self.ocr_region(ASCENSION_RESULT_REGION)?;
        let result_text = normalize_text(&result.full_text);
        if contains_servant_word(&result_text) && result_text.contains("強化へ") {
            return Ok((EnhancementScreen::AscensionResult, result));
        }

        let unknown_summary = self.collect_unknown_region_summaries(&template_results)?;
        Ok((
            EnhancementScreen::Unknown,
            merge_unknown_diagnostics(&template_results, &unknown_summary),
        ))
    }

    fn collect_template_probe_results(&mut self) -> AutomationResult<Vec<TemplateProbeResult>> {
        UNKNOWN_DIAGNOSTIC_PROBES
            .into_iter()
            .map(|probe| self.probe_template(probe))
            .collect()
    }

    fn route_to_screen(
        &mut self,
        route: EnhancementRoute,
        probes: &[TemplateProbeResult],
    ) -> AutomationResult<(EnhancementScreen, OcrRegionResult)> {
        let screen = match (route.screen, route.variant, route.status) {
            (EnhancementTopScreen::Main, EnhancementVariant::Main, EnhancementStatus::MenuOpen) => {
                EnhancementScreen::HomeMenuOpen
            }
            (EnhancementTopScreen::Main, EnhancementVariant::Main, _) => {
                EnhancementScreen::HomeMenuClosed
            }
            (EnhancementTopScreen::Enhancement, EnhancementVariant::Main, _) => {
                EnhancementScreen::EnhanceMenu
            }
            (EnhancementTopScreen::ServantEnhancement, EnhancementVariant::Main, _) => {
                EnhancementScreen::ServantEnhance
            }
            (EnhancementTopScreen::ServantEnhancement, EnhancementVariant::ServantSelect, _)
            | (EnhancementTopScreen::Ascension, EnhancementVariant::ServantSelect, _) => {
                EnhancementScreen::ServantSelect
            }
            (
                EnhancementTopScreen::ServantEnhancement,
                EnhancementVariant::MaterialSelect,
                EnhancementStatus::FilterDialogOpen,
            ) => EnhancementScreen::FilterDialog,
            (EnhancementTopScreen::ServantEnhancement, EnhancementVariant::MaterialSelect, _) => {
                EnhancementScreen::MaterialSelect
            }
            (
                EnhancementTopScreen::Ascension,
                EnhancementVariant::Main,
                EnhancementStatus::NotReady,
            ) => EnhancementScreen::AscensionNotReady,
            (EnhancementTopScreen::Ascension, EnhancementVariant::Main, _) => {
                EnhancementScreen::Ascension
            }
            _ => EnhancementScreen::Unknown,
        };

        let ocr = match screen {
            EnhancementScreen::ServantEnhance => self.ocr_region(ASCENSION_ENTRY_OCR_REGION)?,
            EnhancementScreen::ServantSelect => self.ocr_region(SERVANT_LIST_REGION)?,
            EnhancementScreen::MaterialSelect => {
                let material_list = self.ocr_region(MATERIAL_LIST_REGION)?;
                let material_counter = self.ocr_region(MATERIAL_COUNTER_REGION)?;
                merge_ocr_results(&[&material_list, &material_counter])
            }
            EnhancementScreen::FilterDialog
            | EnhancementScreen::ConfirmDialog
            | EnhancementScreen::ProfileUpdateDialog => self.ocr_region(FILTER_DIALOG_REGION)?,
            _ => probe_diagnostics_as_ocr(probes),
        };
        Ok((screen, ocr))
    }

    fn collect_unknown_region_summaries(
        &mut self,
        _template_results: &[TemplateProbeResult],
    ) -> AutomationResult<Vec<NamedOcr>> {
        Ok(vec![
            NamedOcr {
                name: "dialog",
                result: self.ocr_region(FILTER_DIALOG_REGION)?,
            },
            NamedOcr {
                name: "servantList",
                result: self.ocr_region(SERVANT_LIST_REGION)?,
            },
            NamedOcr {
                name: "materialList",
                result: self.ocr_region(MATERIAL_LIST_REGION)?,
            },
            NamedOcr {
                name: "level",
                result: self.ocr_region(LEVEL_REGION)?,
            },
        ])
    }
}

impl EnhancementRunner {
    fn handle_home_menu_closed(&mut self) -> StepResult {
        self.emit("Home", "主页 MENU 未展开，点击 MENU");
        self.tap_template_or_point("Home", PROBE_BUTTON_MENU, HOME_MENU_BUTTON)?;
        self.wait(700)
    }

    fn handle_home_menu_open(&mut self) -> StepResult {
        self.emit("HomeMenu", "进入强化菜单");
        self.tap_template_or_point("HomeMenu", PROBE_BUTTON_ENHANCEMENT, HOME_STRENGTHEN_BUTTON)?;
        self.wait(900)
    }

    fn handle_enhance_menu(&mut self) -> StepResult {
        self.emit("EnhanceMenu", "进入从者强化");
        self.tap_at("EnhanceMenu", ENHANCE_SERVANT_ENTRY_BUTTON)?;
        self.wait(900)
    }

    fn handle_servant_enhance(&mut self, ocr: &OcrRegionResult) -> StepResult<Option<String>> {
        let level = self
            .reader()
            .sidecar()?
            .read_level_digits(None, LEVEL_DIGIT_REGION)
            .recoverable()?
            .map_err(|err| StepError::new("ServantEnhance", err.context("模板读取等级失败")))?;
        if let (true, Some(current), Some(max)) = (level.found, level.current, level.max_level) {
            self.emit("ServantEnhance", &format!("level digits: {}", level.text));
            if current < max {
                if self.exp_materials_verified {
                    self.emit(
                        "ServantEnhance",
                        &format!("当前等级 {current}/{max}，执行强化"),
                    );
                    self.pending_confirm = Some(PendingConfirm::Enhancement);
                    self.exp_materials_verified = false;
                    self.tap_at("ServantEnhance", ENHANCE_CONFIRM_BUTTON)?;
                } else {
                    self.emit(
                        "ServantEnhance",
                        &format!("当前等级 {current}/{max}，进入素材页"),
                    );
                    self.tap_at("ServantEnhance", MATERIAL_SELECT_BUTTON)?;
                }
            } else if contains_keyword(&ocr.fragments, "霊基再臨") {
                self.exp_materials_verified = false;
                self.emit(
                    "ServantEnhance",
                    &format!("已满级 {current}/{max}，进入灵基再临"),
                );
                self.tap_at("ServantEnhance", ASCENSION_ENTRY_BUTTON)?;
            } else {
                return Ok(Some(format!("强化完成，当前等级 {current}/{max}")));
            }
        } else {
            self.emit(
                "ServantEnhance",
                &format!(
                    "等级数字模板未命中({})，判定当前未选中目标从者，进入从者选择",
                    level.fail_reason.as_deref().unwrap_or("unknown")
                ),
            );
            self.tap_at("ServantEnhance", SERVANT_SELECT_BUTTON)?;
        }
        self.wait(900)?;
        Ok(None)
    }

    fn handle_servant_select(&mut self, ocr: &OcrRegionResult) -> StepResult {
        if !self.servant_select_density_checked {
            self.ensure_scale_level_3("ServantSelect")?;
            self.servant_select_density_checked = true;
        }

        self.emit(
            "ServantSelect",
            &format!("查找从者头像 {}", self.target.name_jp),
        );
        let face_template_paths = self.target.face_template_paths.clone();
        let result = self
            .reader()
            .sidecar()?
            .find_enhancement_servant_grid(
                None,
                &face_template_paths,
                SERVANT_LIST_REGION,
                SERVANT_FACE_MATCH_CROP,
                Some(SERVANT_FACE_TEMPLATE_SIZE),
                0.85,
                1.2,
            )
            .recoverable()?
            .map_err(|err| StepError::new("ServantSelect", err.context("头像网格匹配失败")))?;
        self.emit(
            "ServantSelect",
            &format!(
                "网格 anchors={} cells={} best={:.3}",
                result.anchors.len(),
                result.grid_cells.len(),
                result.score
            ),
        );
        if result.found {
            self.tap_at("ServantSelect", Point::new(result.x, result.y))?;
            return self.wait(900);
        }

        for label in ["Lv.順", "降順"] {
            if let Some(center) = find_best_fragment_center(&ocr.fragments, label) {
                self.tap_at("ServantSelect", center)?;
            }
            self.wait(250)?;
        }
        self.swipe_at(
            "ServantSelect",
            SERVANT_LIST_SCROLL_FROM,
            SERVANT_LIST_SCROLL_TO,
            450,
        )?;
        self.wait(800)
    }

    fn handle_filter_dialog(&mut self, ocr: &OcrRegionResult) -> StepResult {
        self.emit("FilterDialog", "设置仅经验值素材筛选");
        let type_probe = self
            .reader()
            .probe_template(PROBE_TEXT_FILTER_SETTING_TYPE)?;
        if !type_probe.found {
            return Err(StepError::new(
                "FilterDialog",
                format!(
                    "筛选弹窗中未能确认素材种类区域，停止以避免误消耗素材。{}",
                    type_probe.summary()
                ),
            ));
        }
        let mut center = find_exp_material_filter_center(&ocr.fragments);
        for _ in 0..5 {
            if center.is_some() {
                break;
            }
            self.swipe_at("FilterDialog", FILTER_SCROLL_FROM, FILTER_SCROLL_TO, 500)?;
            self.wait(700)?;
            let refreshed = self
                .reader()
                .ocr_region(FILTER_DIALOG_REGION)
                .recoverable()?
                .map_err(|err| StepError::new("FilterDialog", err.context("刷新筛选 OCR 失败")))?;
            center = find_exp_material_filter_center(&refreshed.fragments);
        }
        let center = center.ok_or_else(|| {
            StepError::new(
                "FilterDialog",
                "未找到「サーヴァント(経験値)」筛选项，请确认素材筛选页面",
            )
        })?;
        self.tap_at("FilterDialog", center)?;
        self.wait(400)?;
        self.tap_at("FilterDialog", FILTER_CONFIRM_BUTTON)?;
        self.wait(900)
    }

    fn handle_material_select(&mut self, ocr: &OcrRegionResult) -> StepResult {
        if !self.exp_materials_look_safe(ocr) {
            self.emit("MaterialSelect", "当前素材页未确认是纯经验素材，打开筛选");
            self.tap_at("MaterialSelect", FILTER_BUTTON)?;
            return self.wait(900);
        }

        self.exp_materials_verified = true;
        self.ensure_scale_level_3("MaterialSelect")?;
        self.emit("MaterialSelect", "尝试拖选 20 个经验素材");
        self.swipe_at("MaterialSelect", MATERIAL_DRAG_FROM, MATERIAL_DRAG_TO, 1100)?;
        self.wait(1000)?;

        let selected_after_drag = self
            .read_selected_count()
            .recoverable()?
            .map_err(|err| StepError::new("MaterialSelect", err.context("读取已选数量失败")))?;
        if selected_after_drag < 20 {
            self.emit("MaterialSelect", "拖选未凑满 20，改用逐个点击回退");
            for point in MATERIAL_GRID_POINTS {
                self.tap_at("MaterialSelect", point)?;
                self.wait(140)?;
                if let Ok(20..) = self.read_selected_count().recoverable()? {
                    break;
                }
            }
        }

        let final_count = self
            .read_selected_count()
            .recoverable()?
            .map_err(|err| StepError::new("MaterialSelect", err.context("读取最终已选数量失败")))?;
        if final_count < 20 {
            return Err(StepError::new(
                "MaterialSelect",
                format!("经验素材选择不足，当前仅选择了 {final_count}/20"),
            ));
        }

        self.emit("MaterialSelect", "已选择 20 个经验素材，返回强化页");
        self.tap_at("MaterialSelect", MATERIAL_CONFIRM_BUTTON)?;
        self.wait(900)
    }

    fn handle_confirm_dialog(&mut self, ocr: &OcrRegionResult) -> StepResult {
        if normalize_text(&ocr.full_text).contains("★4以上") && !self.exp_materials_verified {
            return Err(StepError::new(
                "ConfirmDialog",
                "出现高星素材警告，但当前未能确认素材仅为经验值",
            ));
        }

        self.emit("ConfirmDialog", "确认执行强化");
        self.tap_at("ConfirmDialog", DIALOG_CONFIRM_BUTTON)?;
        self.wait(900)?;

        match self.pending_confirm.take() {
            Some(PendingConfirm::Enhancement) => self.skip_until(
                "EnhancementAnimation",
                &[EnhancementScreen::ServantEnhance],
                Duration::from_secs(30),
            ),
            Some(PendingConfirm::Ascension) => self.skip_until(
                "AscensionAnimation",
                &[
                    EnhancementScreen::AscensionResult,
                    EnhancementScreen::Ascension,
                    EnhancementScreen::AscensionNotReady,
                ],
                Duration::from_secs(90),
            ),
            None => Ok(()),
        }
    }

    fn handle_ascension(&mut self) -> StepResult {
        self.emit("Ascension", "执行灵基再临");
        self.pending_confirm = Some(PendingConfirm::Ascension);
        self.tap_at("Ascension", ENHANCE_CONFIRM_BUTTON)?;
        self.wait(900)
    }

    fn handle_ascension_result(&mut self) -> StepResult {
        self.emit("AscensionResult", "灵基再临完成，返回从者强化页");
        self.tap_template_or_point(
            "AscensionResult",
            PROBE_BUTTON_ASCENSION_TO_SERVANT,
            ASCENSION_RESULT_RETURN_BUTTON,
        )?;
        self.wait(900)
    }

    fn handle_profile_update_dialog(&mut self, ocr: &OcrRegionResult) -> StepResult {
        let point = self.profile_update_point(ocr);
        self.tap_at("ProfileDialog", point)?;
        self.wait(700)
    }

    fn profile_update_point(&self, ocr: &OcrRegionResult) -> Point {
        self.emit("ProfileDialog", "关闭资料更新弹窗");
        find_best_fragment_center(&ocr.fragments, "閉じる").unwrap_or(PAGE_CENTER_TAP)
    }

    fn exp_materials_look_safe(&self, ocr: &OcrRegionResult) -> bool {
        let normalized = normalize_text(&ocr.full_text);
        let exp_count = normalized.matches("expup").count() + normalized.matches("exp").count();
        let banned = normalized.contains("atk")
            || normalized.contains("hp")
            || normalized.contains("フォウ")
            || normalized.contains("fou");
        exp_count >= 8 && !banned
    }

    fn ensure_scale_level_3(&mut self, screen: &'static str) -> StepResult {
        self.emit(screen, "确认一屏最多显示模式");
        let mut attempt = 0;
        loop {
            let last = self.reader().probe_template(PROBE_BUTTON_SCALE_LEVEL_3)?;
            match scale_level_3_decision(attempt, last.found) {
                ScaleLevel3Decision::Done => return Ok(()),
                ScaleLevel3Decision::Fail => {
                    return Err(StepError::new(
                        screen,
                        format!(
                            "无法切换到一屏最多显示模式，button_scale_level_3 未命中。{}",
                            last.summary()
                        ),
                    ));
                }
                ScaleLevel3Decision::TapAndRetry => {
                    self.tap_at(screen, GRID_DENSITY_BUTTON)?;
                    self.wait(500)?;
                    attempt += 1;
                }
            }
        }
    }

    fn read_selected_count(&mut self) -> AutomationResult<u32> {
        let ocr = self.reader().ocr_region(MATERIAL_COUNTER_REGION)?;
        Ok(parse_selected_count(&ocr.full_text).unwrap_or(0))
    }

    fn skip_until(
        &mut self,
        label: &'static str,
        targets: &[EnhancementScreen],
        timeout: Duration,
    ) -> StepResult {
        let clock = self.control.clock();
        let start = clock.elapsed();
        let mut last_tap = None;
        loop {
            let mut reader = self.reader();
            // Timeouts and ordinary detection errors hand control back to the
            // main loop. Cancellation, broken templates and input errors escape.
            let Ok((screen, ocr)) = reader.detect_screen().recoverable()? else {
                return Ok(());
            };
            if reader.paused {
                continue;
            }
            if targets.contains(&screen) {
                return Ok(());
            }
            if screen == EnhancementScreen::ProfileUpdateDialog {
                let point = self.profile_update_point(&ocr);
                if self.tap_if_current("ProfileDialog", point)? {
                    self.wait(700)?;
                }
                continue;
            }
            let now = clock.elapsed();
            if now - start >= timeout {
                return Ok(());
            }
            if last_tap.is_none_or(|last| now - last >= Duration::from_millis(1200)) {
                self.emit(label, "点击屏幕跳过动画…");
                if !self.tap_if_current(label, PAGE_CENTER_TAP)? {
                    continue;
                }
                last_tap = Some(clock.elapsed());
            }
            self.wait(400)?;
        }
    }

    // The animation may finish while paused. Re-enter its normal observation
    // loop instead of clicking a point chosen before the pause.
    fn tap_if_current(&mut self, screen: &'static str, point: Point) -> StepResult<bool> {
        if self.control.wait_observed(Duration::ZERO, |_| None)? {
            return Ok(false);
        }
        self.send_tap(screen, point)?;
        Ok(true)
    }
}

impl Drop for EnhancementRunner {
    fn drop(&mut self) {
        if let Some(sidecar) = self.sidecar.take() {
            sidecar.return_to_cache(self.sidecar_cache.as_deref());
        }
    }
}
