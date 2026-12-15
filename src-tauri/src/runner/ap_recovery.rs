//! AP recovery item mapping and page candidate ordering.

use super::*;

use super::feedback::{Observation, StepRetry};
pub(crate) use crate::screen::ap_recovery::ApRecoveryPage;
use crate::screen::ap_recovery::{ApFrame, ApRow, ApView};
use crate::screen::SkillCursor;

const AP_FEEDBACK_TIMEOUT: Duration = Duration::from_secs(15);
const AP_ROW_RETRY_AFTER: Duration = Duration::from_secs(3);
pub(crate) const AP_RECOVERY_TAP_SETTLE: Duration = Duration::from_millis(500);

pub(crate) fn ap_recovery_confirm_wait_duration(wait_ms: u32) -> Duration {
    Duration::from_millis(u64::from(
        wait_ms.max(crate::commands::settings::AP_RECOVERY_CONFIRM_WAIT_MS_MIN),
    ))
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

pub(crate) fn ap_recovery_confirm_point(item: ApRecoveryItem) -> Point {
    match item {
        ApRecoveryItem::Rainbow | ApRecoveryItem::Gold => AP_RECOVERY_CONFIRM_UPPER,
        ApRecoveryItem::Silver | ApRecoveryItem::Bronze | ApRecoveryItem::Copper => {
            AP_RECOVERY_CONFIRM_LOWER
        }
    }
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

pub(crate) fn ap_recovery_candidates_for_page(
    configured: &[ApRecoveryItem],
    page: ApRecoveryPage,
) -> Vec<ApRecoveryTemplate> {
    ApRecoveryItem::ordered(configured)
        .map(ap_recovery_template)
        .filter(|template| template.page == page)
        .collect()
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

/// One visit to the recovery UI. Keep the action (including attempts whose
/// result is still ambiguous) across main-loop iterations and reconnects.
pub(super) struct ApRecovery {
    available: Vec<ApRecoveryItem>,
    limits: ApRecoveryLimits,
    usage: BattleRunApRecoveryUsage,
    wait: Duration,
    phase: Phase,
    after: Option<SkillCursor>,
    since: Instant,
    last_empty_page: Option<ApRecoveryPage>,
    last_feedback: String,
    reselected: bool,
}

enum Phase {
    Scan,
    Scrolling,
    Opening {
        item: ApRecoveryItem,
        retry: StepRetry,
    },
    Cancelling,
    Pending {
        item: ApRecoveryItem,
        quantity: u32,
    },
    Done,
}

#[derive(Debug)]
enum ApAction {
    Wait,
    Scroll,
    Select(ApRecoveryItem, Point),
    Reselect(ApRecoveryItem, Point),
    Cancel(ApRecoveryItem),
    Decide(ApRecoveryItem, u32),
    Confirmed(ApRecoveryItem, u32),
    Unavailable,
    Unresolved(String),
}

impl ApRecovery {
    fn new(
        available: Vec<ApRecoveryItem>,
        limits: ApRecoveryLimits,
        usage: BattleRunApRecoveryUsage,
        wait: Duration,
        now: Instant,
    ) -> Self {
        Self {
            available,
            limits,
            usage,
            wait,
            phase: Phase::Scan,
            after: None,
            since: now,
            last_empty_page: None,
            last_feedback: "无有效反馈".into(),
            reselected: false,
        }
    }

    fn request(&self, server: Server) -> serde_json::Value {
        use ApRecoveryItem::*;
        let items: HashMap<_, _> = [Gold, Silver, Bronze, Copper, Rainbow]
            .into_iter()
            .map(|item| (item, ap_recovery_template(item).template_key))
            .collect();
        serde_json::json!({
            "after": self.after,
            "checkExit": matches!(self.phase, Phase::Pending {..}),
            "items": items,
            "itemsRegion": AP_RECOVERY_ITEMS_REGION,
            "itemThreshold": AP_RECOVERY_ITEM_THRESHOLD,
            "labelProbes": ap_recovery_list_label_probes(server),
        })
    }

    fn delay(&self) -> Duration {
        match self.phase {
            Phase::Opening { .. } => self.wait,
            Phase::Pending { .. } => AP_RECOVERY_TAP_SETTLE,
            _ => Duration::ZERO,
        }
    }

    fn timeout(&self) -> String {
        let reason = match self.phase {
            Phase::Pending { item, quantity } => format!(
                "{} × {quantity} 已尝试发送决定，消耗结果待核实，未再次提交",
                ap_recovery_template(item).label
            ),
            Phase::Opening { item, .. } => format!(
                "未确认{}的回复对话框或数量，未提交",
                ap_recovery_template(item).label
            ),
            Phase::Cancelling => "取消超额用量后未确认返回列表".into(),
            Phase::Scrolling => "未确认体力恢复道具下半页".into(),
            _ => "未确认体力恢复道具列表".into(),
        };
        let retry = if self.reselected {
            "已补选一次"
        } else {
            "未补选"
        };
        format!("{reason}。上次画面为{}，{retry}", self.last_feedback)
    }

    fn record_feedback(&mut self, view: &ApView) {
        self.last_feedback = match view {
            ApView::List {
                page: ApRecoveryPage::Top,
                ..
            } => "列表上半页".into(),
            ApView::List {
                page: ApRecoveryPage::Bottom,
                ..
            } => "列表下半页".into(),
            ApView::Dialog {
                item,
                quantity,
                ready,
            } => {
                let name = ap_recovery_template(*item).label;
                let state = match (ready, quantity) {
                    (false, _) => "按钮未就绪".to_owned(),
                    (_, None) => "数量不明".to_owned(),
                    (_, Some(count)) => format!("数量 {count}"),
                };
                format!("{name}弹框（{state}）")
            }
            ApView::Obscured => "弹框或遮挡".into(),
            ApView::Unknown { screen: Some(s) } if s != "Unknown" => s.clone(),
            ApView::Unknown { .. } => return,
        };
    }

    fn observe(&mut self, now: Instant, input: Option<ApFrame>) -> ApAction {
        if matches!(self.phase, Phase::Done) {
            return ApAction::Wait;
        }
        let elapsed = now.saturating_duration_since(self.since);
        if elapsed > self.delay() + AP_FEEDBACK_TIMEOUT {
            let msg = self.timeout();
            self.phase = Phase::Done;
            return ApAction::Unresolved(msg);
        }

        let fresh = input.filter(|f| {
            self.after.as_ref().is_none_or(|last| {
                f.frame.stream_id != last.stream_id || f.frame.frame_id > last.frame_id
            })
        });
        let Some(ApFrame { frame, view }) = fresh else {
            if let Phase::Opening { retry, .. } = &mut self.phase {
                retry.missing();
            }
            self.last_empty_page = None;
            return ApAction::Wait;
        };
        if self
            .after
            .as_ref()
            .is_some_and(|last| last.stream_id != frame.stream_id)
        {
            self.last_empty_page = None;
        }
        self.record_feedback(&view);
        self.after = Some(frame);
        let cursor = self.after.as_ref();

        match (&mut self.phase, view) {
            (Phase::Scan | Phase::Scrolling | Phase::Cancelling, ApView::List { page, rows }) => {
                if matches!(self.phase, Phase::Scrolling) && page != ApRecoveryPage::Bottom {
                    return ApAction::Wait;
                }
                self.scan(now, page, &rows)
            }
            (Phase::Opening { item, retry }, ApView::List { page, rows }) => {
                let row = rows.iter().find(|row| {
                    row.item == *item && row.enabled && page == ap_recovery_template(*item).page
                });
                let state = if row.is_some() {
                    Observation::Unchanged
                } else {
                    Observation::Unexpected
                };
                if retry.due(state, cursor, elapsed, AP_ROW_RETRY_AFTER.max(self.wait)) {
                    if let Some(row) = row {
                        self.since = now;
                        self.reselected = true;
                        return ApAction::Reselect(*item, row.point);
                    }
                }
                ApAction::Wait
            }
            (
                Phase::Opening { item, retry },
                ApView::Dialog {
                    item: actual,
                    quantity,
                    ready,
                },
            ) => {
                retry.due(
                    Observation::Progressing,
                    cursor,
                    elapsed,
                    AP_ROW_RETRY_AFTER,
                );
                if actual != *item || !ready || elapsed < self.wait {
                    return ApAction::Wait;
                }
                let Some(quantity) = quantity.filter(|q| match actual {
                    ApRecoveryItem::Gold | ApRecoveryItem::Rainbow => *q == 1,
                    _ => *q > 0,
                }) else {
                    return ApAction::Wait;
                };
                let item = *item;
                let within_limit = self
                    .limits
                    .get(item)
                    .is_none_or(|limit| quantity <= limit.saturating_sub(self.usage.get(item)));
                self.since = now;
                if !within_limit {
                    self.available.retain(|candidate| *candidate != item);
                    self.phase = Phase::Cancelling;
                    return ApAction::Cancel(item);
                }
                self.phase = Phase::Pending { item, quantity };
                ApAction::Decide(item, quantity)
            }
            (Phase::Opening { retry, .. }, view) => {
                let state = match view {
                    ApView::Obscured => Observation::Progressing,
                    _ => Observation::Unknown,
                };
                retry.due(state, cursor, elapsed, AP_ROW_RETRY_AFTER);
                ApAction::Wait
            }
            (
                Phase::Pending { item, quantity },
                ApView::Unknown {
                    screen: Some(screen),
                },
            ) if elapsed >= AP_RECOVERY_TAP_SETTLE
                && matches!(
                    screen.as_str(),
                    "SupportSelect" | "TeamConfirm" | "ServantSelect"
                ) =>
            {
                // A background Battle classification, generic dialog closure,
                // or an AP list reappearing alone cannot confirm consumption.
                let action = ApAction::Confirmed(*item, *quantity);
                self.phase = Phase::Done;
                action
            }
            _ => {
                self.last_empty_page = None;
                ApAction::Wait
            }
        }
    }

    fn scan(&mut self, now: Instant, page: ApRecoveryPage, rows: &[ApRow]) -> ApAction {
        for template in ap_recovery_candidates_for_page(&self.available, page) {
            if let Some(row) = rows.iter().find(|r| r.item == template.item && r.enabled) {
                self.reselected = false;
                self.phase = Phase::Opening {
                    item: row.item,
                    retry: StepRetry::new(self.after.as_ref()),
                };
                self.since = now;
                self.last_empty_page = None;
                return ApAction::Select(row.item, row.point);
            }
        }
        // A dim first frame can hide all enabled rows. Confirm the empty
        // result before either leaving this page or declaring exhaustion.
        if self.last_empty_page.replace(page) != Some(page) {
            return ApAction::Wait;
        }
        if page == ApRecoveryPage::Top
            && !ap_recovery_candidates_for_page(&self.available, ApRecoveryPage::Bottom).is_empty()
        {
            self.since = now;
            self.last_empty_page = None;
            self.phase = Phase::Scrolling;
            ApAction::Scroll
        } else {
            self.phase = Phase::Done;
            ApAction::Unavailable
        }
    }
}

impl Runner {
    pub(crate) fn handle_ap_recovery(&mut self) -> AutomationResult<()> {
        if self.is_cancelled() {
            return Ok(());
        }
        let request = if let Some(active) = self.statistics.ap_recovery.as_ref() {
            active.request(self.server)
        } else {
            let usage = self.run.progress_snapshot().ap_recovery_usage;
            let limits = self.config.ap_recovery_limits;
            let available = self.run.prepare_ap_recovery(
                &self.config.ap_recovery_items,
                limits,
                &usage,
                |message| self.emit("APRecovery", message),
            );
            if available.is_empty() {
                return Ok(());
            }
            let active = ApRecovery::new(
                available,
                limits,
                usage,
                ap_recovery_confirm_wait_duration(self.config.ap_recovery_confirm_wait_ms),
                Instant::now(),
            );
            let request = active.request(self.server);
            self.statistics.ap_recovery = Some(active);
            request
        };
        let frame = match self.sidecar().probe_ap_recovery(request).recoverable()? {
            Ok(view) => view,
            Err(error) => {
                self.emit_debug("APRecovery", &format!("回复道具画面暂时无法识别: {error}"));
                None
            }
        };
        if self.is_cancelled() {
            return Ok(());
        }
        // Keep ownership in this run across decoder failures and cancellation.
        let Some(recovery) = self.statistics.ap_recovery.as_mut() else {
            return Ok(());
        };
        let action = recovery.observe(Instant::now(), frame);
        if matches!(recovery.phase, Phase::Done) {
            self.statistics.ap_recovery = None;
        }
        let (point, message) = match action {
            ApAction::Wait => return Ok(()),
            ApAction::Scroll => (
                AP_RECOVERY_SCROLLBAR_BOTTOM,
                "上半页未找到可用道具，点击滚动条底部继续查找".into(),
            ),
            ApAction::Select(item, point) => (
                point,
                format!("行动力不足，选择{}", ap_recovery_template(item).label),
            ),
            ApAction::Reselect(item, point) => (
                point,
                format!("{}仍在原列表，补选一次", ap_recovery_template(item).label),
            ),
            ApAction::Cancel(item) => (
                Point::new(0.34, ap_recovery_confirm_point(item).y),
                format!(
                    "{}用量超过剩余额度，取消后查找其他道具",
                    ap_recovery_template(item).label
                ),
            ),
            ApAction::Decide(item, quantity) => (
                ap_recovery_confirm_point(item),
                format!("确认使用{} × {quantity}", ap_recovery_template(item).label),
            ),
            ApAction::Confirmed(item, quantity) => {
                self.record_ap_recovery_usage(item, quantity);
                return Ok(());
            }
            ApAction::Unavailable => {
                self.emit("APRecovery", "没有符合使用上限的可用回复道具，停止");
                self.run.finish_with_reason(BattleStopReason::ApUnavailable);
                return Ok(());
            }
            ApAction::Unresolved(message) => {
                self.fail_action("APRecovery", "核实回复道具", message);
                return Ok(());
            }
        };
        self.emit("APRecovery", &message);
        if self.is_cancelled() {
            return Ok(());
        }
        // A transport error may follow input delivery. Retain the same
        // pending decision and verify the screen before taking any action.
        if let Err(error) = self.try_tap_at(point) {
            self.emit_warn(
                "APRecovery",
                &format!("点击结果未明，继续核实画面（{error}）"),
            );
        }
        if let Some(active) = &mut self.statistics.ap_recovery {
            active.since = Instant::now();
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod replay;
