//! AP recovery item mapping and page candidate ordering.

use super::*;

const AP_RECOVERY_CLOSE_POLL: Duration = Duration::from_millis(300);
const AP_RECOVERY_CLOSE_TIMEOUT: Duration = Duration::from_secs(6);
const AP_RECOVERY_SCROLL_SETTLE: Duration = Duration::from_millis(500);
pub(crate) const AP_RECOVERY_TAP_SETTLE: Duration = Duration::from_millis(500);

pub(crate) fn ap_recovery_confirm_wait_duration(wait_ms: u32) -> Duration {
    Duration::from_millis(u64::from(
        wait_ms.max(crate::commands::settings::AP_RECOVERY_CONFIRM_WAIT_MS_MIN),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApRecoveryPage {
    Top,
    Bottom,
}

impl ApRecoveryPage {
    pub(super) fn scroll_point(self) -> Point {
        match self {
            Self::Top => AP_RECOVERY_SCROLLBAR_TOP,
            Self::Bottom => AP_RECOVERY_SCROLLBAR_BOTTOM,
        }
    }

    pub(super) fn after_observation(current: Option<Self>, screen: Screen) -> Option<Self> {
        match classify_ap_recovery_close_observation(screen) {
            ApRecoveryCloseObservation::Closed => Some(Self::Top),
            _ => current,
        }
    }

    // Silver is visible at both ends. Only the outermost icon can establish
    // that the first candidate's page is already in view, even if depleted.
    pub(super) fn probe_target(
        self,
        visible: impl FnOnce(ApRecoveryTemplate) -> bool,
    ) -> Option<Self> {
        let edge = match self {
            Self::Top => ApRecoveryItem::Rainbow,
            Self::Bottom => ApRecoveryItem::Copper,
        };
        visible(ap_recovery_template(edge)).then_some(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ApRecoveryTemplate {
    pub(crate) item: ApRecoveryItem,
    pub(crate) page: ApRecoveryPage,
    pub(crate) label: &'static str,
    pub(crate) template_key: &'static str,
}

pub(crate) fn ap_recovery_list_label_probes(
    server: Server,
) -> &'static [(&'static str, Option<f64>)] {
    const JP_PROBES: &[(&str, Option<f64>)] = &[(AP_RECOVERY_LIST_LABEL_TEMPLATE, None)];
    const CN_PROBES: &[(&str, Option<f64>)] = &[
        (AP_RECOVERY_LIST_LABEL_TEMPLATE, None),
        (
            AP_RECOVERY_LIST_LABEL_NEW_TEMPLATE,
            Some(AP_RECOVERY_LIST_LABEL_NEW_REFERENCE_WIDTH),
        ),
    ];

    match server {
        Server::Jp => JP_PROBES,
        Server::Cn => CN_PROBES,
        Server::Tw => &[(AP_RECOVERY_LIST_LABEL_TEMPLATE, Some(1920.0))],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApRecoveryCloseObservation {
    StillOpen,
    Closed,
    Obscured,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ApRecoveryUseOutcome {
    Confirmed,
    Pending,
    Failed,
}

pub(crate) fn resolve_pending_ap_recovery_item(
    pending: Option<ApRecoveryItem>,
    screen: Screen,
) -> (Option<ApRecoveryItem>, Option<ApRecoveryItem>) {
    let Some(item) = pending else {
        return (None, None);
    };
    match screen {
        Screen::Unknown => (Some(item), None),
        Screen::APRecovery => (None, None),
        _ => (None, Some(item)),
    }
}

pub(crate) fn classify_ap_recovery_close_observation(screen: Screen) -> ApRecoveryCloseObservation {
    match screen {
        Screen::APRecovery => ApRecoveryCloseObservation::StillOpen,
        Screen::Unknown => ApRecoveryCloseObservation::Obscured,
        _ => ApRecoveryCloseObservation::Closed,
    }
}

pub(crate) fn ap_recovery_confirm_point(item: ApRecoveryItem) -> Point {
    match item {
        ApRecoveryItem::Rainbow | ApRecoveryItem::Gold => AP_RECOVERY_CONFIRM_UPPER,
        ApRecoveryItem::Silver | ApRecoveryItem::Bronze | ApRecoveryItem::Copper => {
            AP_RECOVERY_CONFIRM_LOWER
        }
    }
}

/// The quantity dialog has no separate base screen. Selection and confirmation
/// form one action, with only an immediate stop allowed between the two taps.
pub(super) fn select_and_confirm_ap_recovery(
    run: &BattleRunHandle,
    item: ApRecoveryItem,
    point: Point,
    delay: Duration,
    mut tap: impl FnMut(Point) -> bool,
) -> AutomationResult<bool> {
    run.check_stop()?;
    if !tap(point) {
        return Ok(false);
    }
    run.control.wait_for_stop(delay)?;
    Ok(tap(ap_recovery_confirm_point(item)))
}

pub(crate) fn ap_recovery_template(item: ApRecoveryItem) -> ApRecoveryTemplate {
    match item {
        // Frontend `Rainbow` maps to the premium Saint Quartz recovery option.
        ApRecoveryItem::Rainbow => ApRecoveryTemplate {
            item,
            page: ApRecoveryPage::Top,
            label: "圣晶石",
            template_key: "items/item_saint_quartz",
        },
        ApRecoveryItem::Gold => ApRecoveryTemplate {
            item,
            page: ApRecoveryPage::Top,
            label: "黄金苹果",
            template_key: "items/item_apple_gold",
        },
        ApRecoveryItem::Silver => ApRecoveryTemplate {
            item,
            page: ApRecoveryPage::Top,
            label: "白银苹果",
            template_key: "items/item_apple_silver",
        },
        ApRecoveryItem::Bronze => ApRecoveryTemplate {
            item,
            page: ApRecoveryPage::Bottom,
            label: "青铜苹果",
            template_key: "items/item_apple_bronzed_cobalt",
        },
        ApRecoveryItem::Copper => ApRecoveryTemplate {
            item,
            page: ApRecoveryPage::Bottom,
            label: "赤铜苹果",
            template_key: "items/item_apple_bronze",
        },
    }
}

pub(crate) fn available_ap_recovery_items(
    configured: &[ApRecoveryItem],
    limits: ApRecoveryLimits,
    usage: &BattleRunApRecoveryUsage,
) -> Vec<ApRecoveryItem> {
    configured
        .iter()
        .copied()
        .filter(|item| {
            limits
                .get(*item)
                .is_none_or(|limit| usage.get(*item) < limit)
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ApRecoverySearchOutcome {
    Handled,
    NotFound,
}

pub(super) fn search_ap_recovery_pages<T>(
    context: &mut T,
    available: &[ApRecoveryItem],
    mut page: Option<ApRecoveryPage>,
    cancelled: impl Fn(&T) -> bool,
    mut try_item: impl FnMut(&mut T, ApRecoveryTemplate) -> AutomationResult<bool>,
    mut tap_scrollbar: impl FnMut(&mut T, ApRecoveryPage) -> bool,
) -> AutomationResult<ApRecoverySearchOutcome> {
    // Only adjacent candidates may share a page visit. Regrouping by page
    // could spend Saint Quartz before a higher-priority fruit.
    for item in available.iter().copied().map(ap_recovery_template) {
        if cancelled(context) {
            return Ok(ApRecoverySearchOutcome::Handled);
        }
        if Some(item.page) != page {
            if !tap_scrollbar(context, item.page) {
                return Ok(ApRecoverySearchOutcome::Handled);
            }
            page = Some(item.page);
            if cancelled(context) {
                return Ok(ApRecoverySearchOutcome::Handled);
            }
        }
        if try_item(context, item)? {
            return Ok(ApRecoverySearchOutcome::Handled);
        }
    }
    Ok(ApRecoverySearchOutcome::NotFound)
}

impl BattleRunHandle {
    pub(crate) fn prepare_ap_recovery(
        &self,
        configured: &[ApRecoveryItem],
        limits: ApRecoveryLimits,
        usage: &BattleRunApRecoveryUsage,
        emit: impl FnOnce(&str),
    ) -> Vec<ApRecoveryItem> {
        let available = available_ap_recovery_items(configured, limits, usage);
        if available.is_empty() {
            if configured.is_empty() {
                emit("行动力不足且未配置自动吃苹果，停止");
            } else {
                emit("所有已配置苹果均已达到使用上限，停止");
            }
            self.finish_with_reason(BattleStopReason::ApUnavailable);
        }
        available
    }
}

impl RunStatistics {
    pub(super) fn record_pending_ap_recovery(
        &mut self,
        screen: Screen,
        run: &BattleRunHandle,
    ) -> bool {
        let (pending, confirmed) =
            resolve_pending_ap_recovery_item(self.pending_ap_recovery_item, screen);
        self.pending_ap_recovery_item = pending;
        if let Some(item) = confirmed {
            run.record_recovery(item);
        }
        confirmed.is_some()
    }
}

impl Runner {
    pub(crate) fn find_ap_recovery_item(
        &mut self,
        item: ApRecoveryTemplate,
    ) -> AutomationResult<Option<Point>> {
        Ok(self.sidecar().find_enabled_ap_recovery_item(
            None,
            item.template_key,
            AP_RECOVERY_ITEMS_REGION,
            AP_RECOVERY_ITEM_THRESHOLD,
        )?)
    }

    pub(crate) fn ap_recovery_list_visible(&mut self) -> AutomationResult<bool> {
        for &(template_key, reference_width) in ap_recovery_list_label_probes(self.server) {
            let found = match reference_width {
                Some(reference_width) => self.sidecar().find_element_with_reference_width(
                    None,
                    template_key,
                    AP_RECOVERY_ITEMS_REGION,
                    0.8,
                    reference_width,
                )?,
                None => self.sidecar().find_element(
                    None,
                    template_key,
                    AP_RECOVERY_ITEMS_REGION,
                    0.8,
                )?,
            };
            if found.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn tap_ap_recovery_item(
        &mut self,
        item: ApRecoveryTemplate,
        point: Point,
    ) -> AutomationResult<ApRecoveryUseOutcome> {
        self.emit("APRecovery", &format!("行动力不足，使用{}", item.label));
        let delay = ap_recovery_confirm_wait_duration(self.config.ap_recovery_confirm_wait_ms);
        if !select_and_confirm_ap_recovery(&self.run.clone(), item.item, point, delay, |point| {
            self.tap_at("APRecovery", point)
        })? {
            return Ok(ApRecoveryUseOutcome::Failed);
        }
        self.run.control.wait_for_stop(AP_RECOVERY_TAP_SETTLE)?;
        self.wait_for_ap_recovery_to_close()
    }

    fn wait_for_ap_recovery_to_close(&mut self) -> AutomationResult<ApRecoveryUseOutcome> {
        let start = self.now();
        loop {
            self.check_stop()?;
            match self.sidecar().detect(None).recoverable()? {
                Ok(screen) => match classify_ap_recovery_close_observation(screen) {
                    ApRecoveryCloseObservation::StillOpen => {}
                    ApRecoveryCloseObservation::Closed => {
                        return Ok(ApRecoveryUseOutcome::Confirmed)
                    }
                    ApRecoveryCloseObservation::Obscured => {
                        self.emit_debug("APRecovery", "确认后画面暂时无法识别，交回主循环处理");
                        return Ok(ApRecoveryUseOutcome::Pending);
                    }
                },
                Err(err) => {
                    eprintln!("[runner] APRecovery close wait detect failed: {err}");
                }
            }
            self.check_stop()?;
            if self.now().duration_since(start) >= AP_RECOVERY_CLOSE_TIMEOUT {
                self.emit_warn("APRecovery", "等待行动力回复页面关闭超时，返回主循环重试");
                return Ok(ApRecoveryUseOutcome::Failed);
            }
            self.run.control.wait_for_stop(AP_RECOVERY_CLOSE_POLL)?;
        }
    }

    pub(crate) fn resolve_pending_ap_recovery(&mut self, screen: Screen) {
        self.ap_recovery_page = ApRecoveryPage::after_observation(self.ap_recovery_page, screen);
        if self
            .statistics
            .record_pending_ap_recovery(screen, &self.run)
        {
            self.emit_run_progress();
        }
    }

    fn finish_ap_recovery_attempt(&mut self, item: ApRecoveryItem, outcome: ApRecoveryUseOutcome) {
        match outcome {
            ApRecoveryUseOutcome::Confirmed => {
                self.ap_recovery_page = Some(ApRecoveryPage::Top);
                self.record_ap_recovery_usage(item);
            }
            ApRecoveryUseOutcome::Pending => self.statistics.pending_ap_recovery_item = Some(item),
            ApRecoveryUseOutcome::Failed => {}
        }
    }

    fn try_ap_recovery_item(&mut self, item: ApRecoveryTemplate) -> AutomationResult<bool> {
        let found = self.find_ap_recovery_item(item);
        if self.is_cancelled() {
            return Ok(true);
        }
        match found.recoverable()? {
            Ok(Some(point)) => {
                let outcome = self.tap_ap_recovery_item(item, point)?;
                self.finish_ap_recovery_attempt(item.item, outcome);
            }
            Ok(None) => return Ok(false),
            Err(err) => {
                self.fail_action(
                    "APRecovery",
                    &format!("识别{}", item.label),
                    err.to_string(),
                );
            }
        }
        Ok(true)
    }

    fn scroll_ap_recovery_to(&mut self, page: ApRecoveryPage) -> bool {
        let message = match page {
            ApRecoveryPage::Top => "点击滚动条顶部查找道具",
            ApRecoveryPage::Bottom => "点击滚动条底部查找道具",
        };
        self.emit("APRecovery", message);
        if self.is_cancelled() || !self.tap_at("APRecovery", page.scroll_point()) {
            return false;
        }
        if self
            .run
            .control
            .wait_for_stop(AP_RECOVERY_SCROLL_SETTLE)
            .is_err()
        {
            return false;
        }
        self.ap_recovery_page = Some(page);
        true
    }

    pub(crate) fn handle_ap_recovery(&mut self) -> AutomationResult<()> {
        let available = self.run.prepare_ap_recovery(
            &self.config.ap_recovery_items,
            self.config.ap_recovery_limits,
            &self.run.progress_snapshot().ap_recovery_usage,
            |message| self.emit("APRecovery", message),
        );
        if available.is_empty() || self.is_cancelled() {
            return Ok(());
        }

        match self.ap_recovery_list_visible().recoverable()? {
            Ok(true) => {}
            Ok(false) => {
                self.emit("APRecovery", "未定位到道具列表，等待重试…");
                thread::sleep(ACTION_DELAY);
                return Ok(());
            }
            Err(err) => {
                self.fail_action("APRecovery", "定位道具列表", err.to_string());
                return Ok(());
            }
        }

        if self.ap_recovery_page.is_none() && !self.is_cancelled() {
            let target = ap_recovery_template(available[0]).page;
            self.ap_recovery_page = target.probe_target(|edge| {
                // This probe is optional. A miss or error forces an explicit
                // scroll to the requested page, never a skip to another item.
                matches!(
                    self.sidecar().find_element(
                        None,
                        edge.template_key,
                        AP_RECOVERY_ITEMS_REGION,
                        AP_RECOVERY_ITEM_THRESHOLD,
                    ),
                    Ok(Some(_))
                )
            });
        }

        let outcome = search_ap_recovery_pages(
            self,
            &available,
            self.ap_recovery_page,
            Self::is_cancelled,
            Self::try_ap_recovery_item,
            Self::scroll_ap_recovery_to,
        )?;
        if outcome == ApRecoverySearchOutcome::NotFound {
            self.emit("APRecovery", "所有已配置道具数量不足，停止");
            self.run.finish_with_reason(BattleStopReason::ApUnavailable);
        }
        Ok(())
    }
}
