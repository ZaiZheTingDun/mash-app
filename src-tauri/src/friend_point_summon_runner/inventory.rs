//! Inventory work shares the summon session, execution control and pool reference.
use super::*;
use crate::craft_essence_enhancement_runner::{
    CraftEssenceEnhancementMode, CraftEssenceEnhancementRunner,
};
use crate::screen::{FriendInventory, NormRect, OcrRegionResult};

#[cfg(test)]
mod execution_tests;
mod sale;

const NAVIGATION_TIMEOUT: Duration = Duration::from_secs(90);
const INVENTORY_POLL_INTERVAL: Duration = Duration::from_millis(300);

#[derive(Clone, Copy)]
enum InventoryWait {
    Navigation { deadline: Duration },
    SaleCheck,
}

impl InventoryWait {
    fn can_poll(self, checks: usize, now: Duration) -> bool {
        match self {
            Self::Navigation { deadline } => now < deadline,
            Self::SaleCheck => checks < 15,
        }
    }
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SummonOptions {
    pub(super) cleanup_only: bool,
    batch_limit: Option<u32>,
    sell_servants: bool,
    ember_stars: Vec<u8>,
    craft_mode: Option<CraftEssenceEnhancementMode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Capacity {
    Servants,
    CraftEssences,
}

impl SummonOptions {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if !self.cleanup_only && self.batch_limit == Some(0) {
            return Err("请填写正整数批次，或选择持续召唤".into());
        }
        if self.ember_stars.iter().any(|star| !(2..=5).contains(star)) {
            return Err("出售狗粮仅支持选择 2 至 5 星".into());
        }
        if self.cleanup_only
            && !self.enabled(Capacity::Servants)
            && !self.enabled(Capacity::CraftEssences)
        {
            return Err("单独清理时请至少选择一项清理操作".into());
        }
        Ok(())
    }

    pub(super) fn reached(&self, batches: u32) -> bool {
        self.batch_limit.is_some_and(|limit| batches >= limit)
    }

    fn enabled(&self, kind: Capacity) -> bool {
        match kind {
            Capacity::Servants => self.sell_servants || !self.ember_stars.is_empty(),
            Capacity::CraftEssences => self.craft_mode.is_some(),
        }
    }
}

fn capacity(text: &str) -> Option<Capacity> {
    // Navigation labels such as "从者强化" can occur below an unrelated limit.
    let message = text
        .lines()
        .take_while(|line| {
            !matches!(
                line.trim(),
                "关闭" | "取消" | "灵基变还" | "从者强化" | "概念礼装强化" | "强化" | "变还"
            )
        })
        .collect::<String>();
    let compact = message.split_whitespace().collect::<String>();
    let body = compact.split("前往").next()?;
    if !["上限", "已满", "空间不足", "容量不足"]
        .iter()
        .any(|s| body.contains(s))
        || body.contains("指令纹章")
        || body.contains("友情点上限")
    {
        return None;
    }
    match (
        body.contains("从者"),
        body.contains("概念礼装") || body.contains("礼装持有"),
    ) {
        (true, false) => Some(Capacity::Servants),
        (false, true) => Some(Capacity::CraftEssences),
        _ => None,
    }
}

fn button(ocr: &OcrRegionResult, labels: &[&str]) -> Option<Point> {
    labels.iter().find_map(|label| {
        ocr.fragments.iter().find_map(|f| {
            let r = f.region;
            let center = Point::new(r.x + r.w / 2., r.y + r.h / 2.);
            (f.ocr_confidence >= 0.8
                && center.y > 0.48
                && center.y < 0.94
                && f.text.split_whitespace().collect::<String>() == *label)
                .then_some(center)
        })
    })
}

fn navigation_ready(view: &FriendInventory) -> bool {
    // The sale title can match before the active tab and selection mode light up.
    !matches!(view.page.as_str(), "unknown" | "otherTab")
}

#[derive(Debug)]
enum PoolReturnAction {
    Arrived,
    Wait,
    Previous(Point),
}

fn pool_return_action(screen: ObservedScreen, previous: Option<Point>) -> PoolReturnAction {
    match (screen, previous) {
        (ObservedScreen::Main, _) => PoolReturnAction::Arrived,
        (ObservedScreen::SummonShell, Some(arrow)) => PoolReturnAction::Previous(arrow),
        _ => PoolReturnAction::Wait,
    }
}

impl FriendPointSummonRunner<'_> {
    pub(super) fn read_inventory(&mut self) -> AutomationResult<FriendInventory> {
        self.checkpoint()?;
        Ok(self.sidecar().read_friend_inventory()?)
    }

    // Dialog positions use a centered 1080-high coordinate system.
    pub(super) fn centered(&self, dx: f64, y: f64) -> Point {
        Point::new(
            0.5 + dx * self.screen_h as f64 / (1080. * self.screen_w as f64),
            y / 1080.,
        )
    }

    fn press(&mut self, point: Point, settle_ms: u64) -> AutomationResult<()> {
        self.checkpoint()?;
        self.press_after_checkpoint(point, Duration::from_millis(settle_ms))
    }

    fn press_after_checkpoint(&mut self, point: Point, settle: Duration) -> AutomationResult<()> {
        let (x, y) = point.to_physical(self.screen_w, self.screen_h);
        self.touch.tap(x, y)?;
        self.wait(settle)
    }

    fn wait_inventory(
        &mut self,
        description: &str,
        accept: impl Fn(&FriendInventory) -> bool,
    ) -> AutomationResult<FriendInventory> {
        self.poll_inventory(description, InventoryWait::SaleCheck, accept)
    }

    fn poll_inventory(
        &mut self,
        description: &str,
        wait: InventoryWait,
        accept: impl Fn(&FriendInventory) -> bool,
    ) -> AutomationResult<FriendInventory> {
        let mut last_page = None;
        let mut checks = 0;
        let mut last_update = self.now();
        while wait.can_poll(checks, self.now()) {
            checks += 1;
            if let Ok(view) = self.read_inventory().recoverable()? {
                if accept(&view) {
                    return Ok(view);
                }
                if view.page != "unknown" {
                    last_page = Some(view.page);
                }
            }
            let mut delay = INVENTORY_POLL_INTERVAL;
            if let InventoryWait::Navigation { deadline } = wait {
                let remaining = deadline.saturating_sub(self.now());
                if remaining.is_zero() {
                    break;
                }
                if self.now().saturating_sub(last_update) >= Duration::from_secs(10) {
                    self.emit("Inventory", &format!("{description}，仍在等待页面加载"));
                    last_update = self.now();
                }
                delay = delay.min(remaining);
            }
            self.wait(delay)?;
        }
        if last_page.as_deref() == Some("otherTab") {
            return Err("未能确认灵基变还的从者页、选择对象模式和筛选按钮，请检查后重试".into());
        }
        Err(format!("未能确认{description}，请检查游戏画面后重试").into())
    }

    fn dialog_text(&mut self) -> AutomationResult<OcrRegionResult> {
        self.checkpoint()?;
        Ok(self.sidecar().ocr_region(
            None,
            NormRect {
                x: 0.12,
                y: 0.08,
                w: 0.76,
                h: 0.86,
            },
        )?)
    }

    pub(super) fn handle_capacity(&mut self) -> AutomationResult<Option<WorkflowState>> {
        if (!self.options.enabled(Capacity::Servants)
            && !self.options.enabled(Capacity::CraftEssences))
            || self.now() < self.next_capacity_check
        {
            return Ok(None);
        }
        self.next_capacity_check = self.now() + Duration::from_secs(3);
        let Ok(first) = self.dialog_text().recoverable()? else {
            return Ok(None);
        };
        let Some(kind) = capacity(&first.full_text) else {
            return Ok(None);
        };
        self.wait(POLL_INTERVAL)?;
        let Ok(second) = self.dialog_text().recoverable()? else {
            return Ok(None);
        };
        if capacity(&second.full_text) != Some(kind) {
            return Ok(None);
        }
        if !self.options.enabled(kind) {
            return Err("本次未启用对应满仓类别的清理，请手动整理后再启动".into());
        }
        if self.cleaned.contains(&kind) {
            return Err("清理后同一仓库仍然已满，请手动整理后重试".into());
        }
        let actions: &[&str] = match kind {
            Capacity::Servants => &["灵基变还", "变还", "出售", "关闭", "取消"],
            Capacity::CraftEssences => &["概念礼装强化", "强化", "关闭", "取消"],
        };
        let target = button(&first, actions)
            .zip(button(&second, actions))
            .filter(|(a, b)| (a.x - b.x).abs() < 0.025 && (a.y - b.y).abs() < 0.025)
            .map(|(_, second)| second)
            .ok_or("已识别满仓，未能定位清理入口，请手动进入后使用单独清理")?;
        self.emit("Inventory", "已确认满仓，开始处理对应库存");
        self.press(target, 1100)?;
        self.cleaned.push(kind);
        self.cleanup(Some(kind))?;
        self.navigate("pool")?;
        self.next_capacity_check = self.now();
        Ok(Some(WorkflowState::VerifyStart {
            checks: 0,
            stable_matches: 0,
        }))
    }

    pub(super) fn cleanup(&mut self, full: Option<Capacity>) -> AutomationResult<()> {
        if full != Some(Capacity::CraftEssences) && self.options.enabled(Capacity::Servants) {
            self.navigate("sale")?;
            let mut sales = 0;
            if self.options.sell_servants {
                sales += self.sell(sale::Filter::servants())?;
            }
            if !self.options.ember_stars.is_empty() {
                sales += self.sell(sale::Filter::embers(&self.options.ember_stars))?;
            }
            if full.is_some() && sales == 0 {
                return Err("未能出售符合条件的卡，请检查锁定状态和筛选范围".into());
            }
        }
        if full != Some(Capacity::Servants) {
            if let Some(mode) = self.options.craft_mode {
                self.navigate("ce")?;
                self.checkpoint()?;
                let progress = self.progress;
                let completed_batches = self.completed_batches;
                let report = |message: &str| progress("Crafting", message, completed_batches);
                report(mode.start_message());
                let result = CraftEssenceEnhancementRunner::new(
                    self.touch,
                    self.sidecar,
                    self.control.clone(),
                    (self.screen_w, self.screen_h),
                    mode,
                    &|_, message| report(message),
                )
                .run()?;
                self.checkpoint()?;
                report(&result.message);
                if full.is_some() && result.enhancements == 0 {
                    return Err("未能消耗礼装，请手动整理后重试".into());
                }
            }
        }
        self.checkpoint()
    }

    fn navigate(&mut self, target: &str) -> AutomationResult<()> {
        let (dx, message) = match target {
            "sale" => (252., "前往灵基变还"),
            "ce" => (-252., "前往概念礼装强化"),
            "pool" => (0., "返回本次启动的友情池"),
            _ => unreachable!(),
        };
        self.emit("Inventory", message);
        let mut previous = String::new();
        let mut repeats = 0;
        let mut waiting_for_arrow = false;
        // All transitions in this route share one budget, including unrecognized frames.
        let deadline = self.now() + NAVIGATION_TIMEOUT;
        loop {
            self.checkpoint()?;
            if repeats >= 3 {
                return Err(format!("{message}未成功，请手动定位后重试").into());
            }
            let view = self.poll_inventory(
                message,
                InventoryWait::Navigation { deadline },
                navigation_ready,
            )?;
            if self.now() >= deadline {
                return Err(format!("{message}未成功，请手动定位后重试").into());
            }
            if view.page == target && target != "pool" {
                return Ok(());
            }
            if view.page == previous {
                repeats += 1;
            } else {
                repeats = 0;
            }
            previous = view.page.clone();
            let observed = self.pause_epoch;
            let point = match view.page.as_str() {
                "pool" if target == "pool" => {
                    // The animated chevrons can clip at the edge. Recheck the banner
                    // before every attempt, without reusing positions from older frames.
                    repeats = 0;
                    let Some(screen) = self.observe_start_once(false)? else {
                        // Recheck the route deadline and obtain a fresh arrow.
                        continue;
                    };
                    match pool_return_action(screen, view.button) {
                        PoolReturnAction::Arrived => {
                            self.emit("FriendPointSummonMain", "已返回原卡池，重新核对主页");
                            return Ok(());
                        }
                        PoolReturnAction::Wait => {
                            if !waiting_for_arrow {
                                self.emit("Inventory", "等待卡池画面和左侧切换箭头，重新核对原池");
                                waiting_for_arrow = true;
                            }
                            self.wait(POLL_INTERVAL.min(deadline.saturating_sub(self.now())))?;
                            continue;
                        }
                        PoolReturnAction::Previous(arrow) => {
                            waiting_for_arrow = false;
                            Some(arrow)
                        }
                    }
                }
                "notice" => view.button,
                "sale" if !view.clear => {
                    return Err("已有选卡或无法确认选择为空，请清空后重试".into())
                }
                "sale" | "ce" => view.close,
                "navigation" => Some(self.centered(dx, 907.)),
                "shop" if target == "sale" => view.button,
                "enhance" if target == "ce" => view.button,
                _ => view.menu,
            };
            self.checkpoint()?;
            if view.page == "pool" && target == "pool" && self.pause_epoch != observed {
                // A pause during banner matching can also invalidate the animated arrow.
                continue;
            }
            let remaining = deadline.saturating_sub(self.now());
            if remaining.is_zero() {
                return Err(format!("{message}未成功，请手动定位后重试").into());
            }
            self.press_after_checkpoint(
                point.ok_or("未找到安全的页面跳转按钮，请手动切换页面")?,
                Duration::from_millis(1200).min(remaining),
            )?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returning_from_sale_waits_for_the_animated_arrow_then_stops_on_the_original_pool() {
        use PoolReturnAction::*;
        let arrow = Point::new(76.5 / 1920., 539.5 / 1080.);
        assert!(matches!(
            pool_return_action(ObservedScreen::SummonShell, None),
            Wait
        ));
        assert!(matches!(
            pool_return_action(ObservedScreen::SummonShell, Some(arrow)),
            Previous(point) if point.x == arrow.x && point.y == arrow.y
        ));
        for button in [None, Some(arrow)] {
            assert!(matches!(
                pool_return_action(ObservedScreen::Main, button),
                Arrived
            ));
        }
    }

    #[test]
    fn returning_to_pool_never_uses_a_stale_arrow_during_a_transition_or_dialog() {
        for screen in [
            ObservedScreen::Unknown,
            ObservedScreen::Confirmation,
            ObservedScreen::ResultContinue100,
        ] {
            assert!(matches!(
                pool_return_action(screen, Some(Point::new(0.04, 0.5))),
                PoolReturnAction::Wait
            ));
        }
    }

    #[test]
    fn sale_entry_waits_for_the_lit_tab_instead_of_stopping_on_a_transition() {
        let frames =
            ["unknown", "otherTab", "otherTab", "unknown", "sale"].map(|page| FriendInventory {
                page: page.into(),
                ..Default::default()
            });
        let first = frames.into_iter().find(navigation_ready).unwrap();
        assert_eq!(first.page, "sale");
    }

    #[test]
    fn slow_sale_entry_can_outlast_fifteen_checks_without_extending_navigation() {
        let start = Duration::ZERO;
        let wait = InventoryWait::Navigation {
            deadline: start + NAVIGATION_TIMEOUT,
        };
        // At 300 ms per poll a slow load can legitimately need more than 15 frames.
        let ready = (0..=40).find(|&check| {
            let now = start + INVENTORY_POLL_INTERVAL * check;
            assert!(wait.can_poll(check as usize, now));
            navigation_ready(&FriendInventory {
                page: match check {
                    0..=29 => "unknown",
                    30..=39 => "otherTab",
                    _ => "sale",
                }
                .into(),
                ..Default::default()
            })
        });
        assert_eq!(ready, Some(40));
        // The next hop gets the remaining time, not another 90 seconds.
        assert!(wait.can_poll(0, start + Duration::from_secs(89)));
        assert!(!wait.can_poll(0, start + Duration::from_secs(90)));
        assert!(InventoryWait::SaleCheck.can_poll(14, start));
        assert!(!InventoryWait::SaleCheck.can_poll(15, start));
    }

    #[test]
    fn unconfirmed_sale_mode_never_supplies_a_navigation_action() {
        let view = FriendInventory {
            page: "otherTab".into(),
            close: Some(Point::new(0.08, 0.06)),
            ..Default::default()
        };
        assert!(!navigation_ready(&view));
    }

    #[test]
    fn legacy_start_never_cleans_or_limits_summons() {
        let options: SummonOptions = serde_json::from_str("{}").unwrap();
        assert!(!options.cleanup_only && !options.reached(100));
        assert!(!options.enabled(Capacity::Servants));
        assert!(!options.enabled(Capacity::CraftEssences));
    }

    #[test]
    fn only_enabled_capacity_is_processed_and_limit_is_in_batches() {
        let options: SummonOptions =
            serde_json::from_str(r#"{"craftMode":"fast","batchLimit":2}"#).unwrap();
        options.validate().unwrap();
        assert!(!options.enabled(Capacity::Servants));
        assert!(options.enabled(Capacity::CraftEssences));
        assert!(!options.reached(1));
        assert!(options.reached(2));
        let embers: SummonOptions =
            serde_json::from_str(r#"{"cleanupOnly":true,"emberStars":[2,5]}"#).unwrap();
        embers.validate().unwrap();
        assert!(embers.enabled(Capacity::Servants) && !embers.sell_servants);
        assert!(!embers.enabled(Capacity::CraftEssences));
        for invalid in [
            r#"{"cleanupOnly":true}"#,
            r#"{"batchLimit":0}"#,
            r#"{"emberStars":[1]}"#,
        ] {
            assert!(serde_json::from_str::<SummonOptions>(invalid)
                .unwrap()
                .validate()
                .is_err());
        }
    }

    #[test]
    fn full_dialog_must_identify_a_single_category() {
        assert_eq!(
            capacity("从者持有数已达到上限。\n前往灵基变还"),
            Some(Capacity::Servants)
        );
        assert_eq!(
            capacity("概念礼装\n持有数量将超出上限"),
            Some(Capacity::CraftEssences)
        );
        for other in [
            "友情点不足",
            "概念礼装强化",
            "指令纹章已满\n从者强化",
            "从者及概念礼装持有数已满",
            "已达上限\n灵基变还\n概念礼装强化",
        ] {
            assert_eq!(capacity(other), None);
        }
    }
}
