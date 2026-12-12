use super::*;
use crate::touch::DragPath;

#[derive(Clone, Copy)]
pub(super) struct Filter {
    servants: bool,
    stars: [bool; 5],
}

impl Filter {
    pub(super) fn servants() -> Self {
        Self {
            servants: true,
            stars: [true, true, true, false, false],
        }
    }

    pub(super) fn embers(stars: &[u8]) -> Self {
        Self {
            servants: false,
            stars: std::array::from_fn(|i| stars.contains(&(i as u8 + 1))),
        }
    }

    fn matches_top(self, view: &FriendInventory) -> bool {
        view.page == "filter"
            && view.stars == Some(self.stars)
            && view.classes == Some(std::array::from_fn(|i| self.servants && i < 7))
    }

    fn matches_kind(self, view: &FriendInventory) -> bool {
        view.page == "filter" && view.kinds == Some([self.servants, !self.servants, false])
    }

    fn permits(self, view: &FriendInventory) -> bool {
        view.page == "confirm"
            && view.warning == Some(false)
            && match view.gold {
                Some(false) => true,
                Some(true) => !self.servants && (self.stars[3] || self.stars[4]),
                None => false,
            }
    }
}

// Anchor the first and last columns to the game HUD, which is capped at
// 2160 logical pixels even on wider displays. The action panel is on the right.
fn selection_path(width: u32, height: u32) -> DragPath {
    let scale = f64::from(height) / 1080.;
    let hud = (f64::from(width) / scale).min(2160.);
    let left = (f64::from(width) - hud * scale) / 2.;
    let pixel = |x: f64, y: f64| {
        (
            (left + x * scale).round() as u32,
            (y * scale).round() as u32,
        )
    };
    let first = pixel(199., 367.);
    let mut path = DragPath::new(first, 50);
    path.push(first, 1500);
    for i in 1..=14 {
        let t = f64::from(i) / 14.;
        path.push(pixel(199. + t, 367. + 683. * t), 20);
    }
    // Keep the same contact at the bottom edge for auto-scroll, then
    // include the rest of the last row before lifting the finger.
    path.push(pixel(200., 1050.), 8500);
    for i in 1..=24 {
        let t = f64::from(i) / 24.;
        path.push(pixel(200. + (hud - 529. - 200.) * t, 1050. - 95. * t), 20);
    }
    path
}

fn batch_decision(view: &FriendInventory) -> Option<Point> {
    view.decide
        .filter(|_| view.page == "sale" && view.filtered && view.selected && !view.clear)
}

impl FriendPointSummonRunner {
    fn drag(&mut self, start: Point, end: Point) -> AutomationResult<()> {
        self.guard()?;
        self.touch.swipe_with_settle(
            start.to_physical(self.screen_w, self.screen_h),
            end.to_physical(self.screen_w, self.screen_h),
            600,
            180,
        )?;
        thread::sleep(POLL_INTERVAL);
        self.guard()
    }

    fn set_sale_filter(&mut self, filter: Filter) -> AutomationResult<FriendInventory> {
        let list = self.wait_inventory("从者变还列表", |v| v.page == "sale")?;
        if !list.clear {
            return Err("请先清空灵基变还中已选的卡，再启动清理".into());
        }
        self.press(list.button.ok_or("未能定位筛选按钮")?, 550)?;
        let view =
            self.wait_inventory("筛选设置", |v| v.page == "filter" && v.thumb.is_some())?;
        self.press(self.centered(-624., 950.), 400)?;
        if view.stars.is_none() {
            self.drag(
                self.centered(743., view.thumb.unwrap() * 1080.),
                self.centered(743., 115.),
            )?;
        }
        self.wait_inventory("筛选重置", |v| {
            v.page == "filter" && v.stars == Some([false; 5]) && v.classes == Some([false; 15])
        })?;
        for (i, enabled) in filter.stars.iter().enumerate() {
            if *enabled {
                self.press(self.centered((2. - i as f64) * 281., 367.), 160)?;
            }
        }
        if filter.servants {
            for i in 0..7 {
                self.press(
                    self.centered(
                        ((i % 5) as f64 - 2.) * 281.,
                        if i < 5 { 600. } else { 718. },
                    ),
                    160,
                )?;
            }
        }
        let top = self.wait_inventory("星级与职阶筛选", |v| {
            filter.matches_top(v) && v.thumb.is_some()
        })?;
        self.drag(
            self.centered(743., top.thumb.unwrap() * 1080.),
            self.centered(743., 392.),
        )?;
        let kinds = self.wait_inventory("种类筛选初始状态", |v| {
            v.page == "filter" && v.kinds == Some([false; 3]) && v.kind_y.is_some()
        })?;
        self.press(
            self.centered(
                if filter.servants { -318. } else { 0. },
                kinds.kind_y.unwrap() * 1080.,
            ),
            400,
        )?;
        self.wait_inventory("种类筛选（排除芙芙）", |v| filter.matches_kind(v))?;
        self.press(self.centered(620., 950.), 750)?;
        self.wait_inventory("已应用筛选且无已选卡的变还列表", |v| {
            v.page == "sale" && v.clear && v.filtered
        })
    }

    fn after_sale(&mut self) -> AutomationResult<()> {
        // A submitted sale is never retried from the dialog, even on a network delay.
        let mut dismissed = false;
        for i in 0..40 {
            self.guard()?;
            thread::sleep(POLL_INTERVAL);
            if let Ok(view) = self.sidecar().read_friend_inventory().recoverable()? {
                if view.page == "sale" && view.clear {
                    return Ok(());
                }
                if view.page == "confirm" {
                    continue;
                }
            }
            if !dismissed && i % 4 == 3 {
                if let Ok(text) = self.dialog_text().recoverable()? {
                    if text.full_text.contains("变还") || text.full_text.contains("获得") {
                        if let Some(close) = button(&text, &["关闭"]) {
                            self.press(close, 650)?;
                            dismissed = true;
                        }
                    }
                }
            }
        }
        Err("已提交变还但无法确认列表已清空，请手动检查结果".into())
    }

    pub(super) fn sell(&mut self, filter: Filter) -> AutomationResult<u32> {
        let name = if filter.servants {
            "从者"
        } else {
            "经验值卡"
        };
        let mut batches = 0;
        loop {
            self.emit(
                "InventorySale",
                &format!("正在核对{name}的星级、职阶和种类"),
            );
            let view = self.set_sale_filter(filter)?;
            if view.empty {
                self.emit("InventorySale", &format!("没有符合条件的{name}"));
                break;
            }
            self.emit("InventorySale", &format!("正在长按下拉，批量选择{name}"));
            self.guard()?;
            self.touch
                .drag_path(selection_path(self.screen_w, self.screen_h))?;
            self.guard()?;
            // The counter stays at zero while dragging, even with highlighted cards.
            thread::sleep(Duration::from_millis(550));
            let batch = self.wait_inventory("变还选卡状态", |v| {
                v.page == "sale" && v.filtered && (v.clear != v.selected)
            })?;
            let Some(decide) = batch_decision(&batch) else {
                self.emit("InventorySale", &format!("未选中{name}，未提交变还"));
                break;
            };
            self.press(decide, 600)?;
            for check in 0..2 {
                if check > 0 {
                    thread::sleep(Duration::from_millis(180));
                }
                let dialog = self.wait_inventory("最终变还弹窗", |v| v.page == "confirm")?;
                if !filter.permits(&dialog) {
                    self.press(self.centered(-300., 936.), 500)?;
                    return Err("变还警告与本次出售范围不符，已取消，请检查并清空选择".into());
                }
            }
            self.press(self.centered(300., 936.), 500)?;
            self.after_sale()?;
            batches += 1;
            self.emit("InventorySale", &format!("已完成第 {batches} 批{name}变还"));
        }
        Ok(batches)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sale_view(selected: bool) -> FriendInventory {
        FriendInventory {
            page: "sale".into(),
            filtered: true,
            clear: !selected,
            selected,
            decide: Some(Point::new(0.902, 0.928)),
            ..Default::default()
        }
    }

    #[test]
    fn batch_drag_holds_first_card_scrolls_and_sweeps_inside_the_grid() {
        for (w, h, first, edge, last) in [
            (1920, 1080, (199, 367), (200, 1050), (1391, 955)),
            (1280, 720, (133, 245), (133, 700), (927, 637)),
            (2400, 1080, (319, 367), (320, 1050), (1751, 955)),
        ] {
            let path = selection_path(w, h);
            assert_eq!(path.start, first);
            let mut events = path.moves.iter();
            let press = events.next().unwrap();
            assert_eq!(press.point, first);
            assert!(press.after_ms >= 1500);
            let scroll = events.find(|step| step.after_ms >= 8000).unwrap();
            assert_eq!(scroll.point, edge);
            assert!(events.all(|step| step.point.0 <= last.0 && step.point.1 >= last.1));
            assert_eq!(path.moves.last().unwrap().point, last);
            assert!(path.release_after_ms > 0);
        }
    }

    #[test]
    fn batch_decision_requires_active_filter_and_a_nonempty_selection() {
        assert!(batch_decision(&sale_view(true)).is_some());
        for view in [
            sale_view(false),
            FriendInventory {
                filtered: false,
                ..sale_view(true)
            },
            FriendInventory {
                clear: true,
                ..sale_view(true)
            },
            FriendInventory {
                page: "otherTab".into(),
                ..sale_view(true)
            },
        ] {
            assert!(batch_decision(&view).is_none());
        }
    }

    #[test]
    fn sale_needs_the_exact_stars_class_set_and_card_type() {
        let servants = Filter::servants();
        let mut view = FriendInventory {
            page: "filter".into(),
            stars: Some([true, true, true, false, false]),
            classes: Some(std::array::from_fn(|i| i < 7)),
            kinds: Some([true, false, false]),
            ..Default::default()
        };
        assert!(servants.matches_top(&view) && servants.matches_kind(&view));
        view.classes.as_mut().unwrap()[7] = true;
        assert!(!servants.matches_top(&view));
        view.kinds = Some([true, false, true]);
        assert!(!servants.matches_kind(&view));
        let ember = Filter::embers(&[2, 4]);
        view.classes = Some([false; 15]);
        view.stars = Some([false, true, false, true, false]);
        view.kinds = Some([false, true, false]);
        assert!(ember.matches_top(&view) && ember.matches_kind(&view));
        view.stars.as_mut().unwrap()[4] = true;
        assert!(!ember.matches_top(&view));
    }

    #[test]
    fn only_requested_gold_embers_can_pass_a_known_gold_warning() {
        let mut dialog = FriendInventory {
            page: "confirm".into(),
            warning: Some(false),
            gold: Some(true),
            ..Default::default()
        };
        assert!(!Filter::servants().permits(&dialog));
        assert!(!Filter::embers(&[2, 3]).permits(&dialog));
        assert!(Filter::embers(&[4]).permits(&dialog));
        dialog.warning = Some(true);
        assert!(!Filter::embers(&[4, 5]).permits(&dialog));
        dialog.warning = None;
        assert!(!Filter::embers(&[4, 5]).permits(&dialog));
        dialog.warning = Some(false);
        dialog.gold = Some(false);
        assert!(Filter::servants().permits(&dialog));
        dialog.page = "sale".into();
        assert!(!Filter::servants().permits(&dialog));
    }
}
