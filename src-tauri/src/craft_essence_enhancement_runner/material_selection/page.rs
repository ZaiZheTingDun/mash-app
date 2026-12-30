//! List configuration, reset, grid stability, and end-of-page handling.

use super::*;
use crate::screen::ReadCraftEssenceGridResult;

pub(super) enum GridRead {
    Ready(Vec<CraftEssenceGridCell>),
    Wait,
    Finished,
}

#[derive(Debug, PartialEq)]
pub(super) enum GridStep {
    Reset(f64),
    Retry,
    Ready,
}

impl MaterialSelection {
    fn request_reset(&mut self) {
        self.reset_needed = true;
        self.reset_attempts = 0;
    }

    pub(super) fn observe_grid(
        &mut self,
        grid: &ReadCraftEssenceGridResult,
    ) -> Result<GridStep, String> {
        if self.reset_needed {
            let diagnostics = &grid.diagnostics;
            let drag = scrollbar_reset_drag_y(
                diagnostics.scrollbar_thumb_y,
                diagnostics.scrollbar_thumb_top_y,
                diagnostics.visible_cell_count,
                diagnostics.grid_cell_count,
                self.reset_attempts,
            )
            .map_err(|message| format!("{message}，拒绝继续选择素材"))?;
            if let Some(thumb_y) = drag {
                self.reset_attempts = self.reset_attempts.saturating_add(1);
                return Ok(GridStep::Reset(thumb_y));
            }
            self.reset_needed = false;
            self.reset_attempts = 0;
            self.scrolls = 0;
        }
        if !grid.found || grid.cells.iter().any(|cell| !cell.valid) {
            self.grid_failures = self.grid_failures.saturating_add(1);
            if self.grid_failures < GRID_READ_MAX_FAILURES {
                return Ok(GridStep::Retry);
            }
            return Err(format!(
                "素材列表存在无法安全识别的礼装（无效 {} 张）",
                grid.diagnostics.invalid_cell_count
            ));
        }
        self.grid_failures = 0;
        Ok(GridStep::Ready)
    }
}

impl CraftEssenceEnhancementRunner<'_> {
    pub(super) fn prepare_material_grid(&mut self) -> AutomationResult<GridRead> {
        if self.filter_two_star_enabled != Some(false) {
            self.filter_two_star_desired = false;
            self.filter_configured = false;
            self.materials.request_reset();
            self.emit(
                "MaterialSelect",
                "打开素材筛选，只显示 1 星以选择唯一同名副本",
            );
            return self.open_material_setting(FILTER_BUTTON);
        }
        if !self.order_configured {
            self.emit("MaterialSelect", "打开素材排序设置");
            return self.open_material_setting(ORDER_BUTTON);
        }
        let descending = self.probe("button_enhancement_ce_select_ce_desc")?;
        if descending != material_selection_descending(self.strategy_stage) {
            self.emit("MaterialSelect", "切换为等级升序，从顶部开始选择强化素材");
            self.tap_at("MaterialSelect", ORDER_DIRECTION_BUTTON)?;
            self.materials.request_reset();
            self.wait_ms(650)?;
            return Ok(GridRead::Wait);
        }
        let grid = self
            .read_grid()
            .recoverable()?
            .context("读取礼装素材列表失败")?;
        match self.materials.observe_grid(&grid)? {
            GridStep::Reset(thumb_y) => {
                self.emit("MaterialSelect", "将素材列表复位到顶部");
                self.swipe_at(
                    "MaterialSelect",
                    Point::new(LIST_SCROLLBAR_X, thumb_y),
                    Point::new(LIST_SCROLLBAR_X, LIST_SCROLLBAR_OVERSHOOT_Y),
                    520,
                )?;
                self.wait_ms(700)?;
                return Ok(GridRead::Wait);
            }
            GridStep::Retry => {
                self.emit(
                    "MaterialSelect",
                    &format!(
                        "素材列表识别不稳定（无效 {} 张），原地重试",
                        grid.diagnostics.invalid_cell_count
                    ),
                );
                self.wait_ms(450)?;
                return Ok(GridRead::Wait);
            }
            GridStep::Ready => {}
        }

        if self.mode == CraftEssenceEnhancementMode::QpEfficient
            && self.strategy_stage == StrategyStage::SelectBomb
            && !self.initial_bombs_counted
        {
            self.completed_bombs = u8::try_from(
                grid.cells
                    .iter()
                    .filter(|cell| is_complete_locked_bomb(cell))
                    .count(),
            )
            .unwrap_or(TARGET_BOMB_COUNT)
            .min(TARGET_BOMB_COUNT);
            self.initial_bombs_counted = true;
            if self.completed_bombs >= TARGET_BOMB_COUNT {
                self.strategy_stage = StrategyStage::QpEfficientComplete;
                return Ok(GridRead::Finished);
            }
            if self.completed_bombs > 0 {
                self.emit(
                    "CraftEssenceSelect",
                    &format!(
                        "已识别到 {} 个现成的 50 级丸子，继续补足到 {} 个",
                        self.completed_bombs, TARGET_BOMB_COUNT
                    ),
                );
            }
        }
        Ok(GridRead::Ready(grid.cells))
    }

    fn open_material_setting(&mut self, point: Point) -> AutomationResult<GridRead> {
        self.tap_at("MaterialSelect", point)?;
        self.wait_ms(800)?;
        Ok(GridRead::Wait)
    }
}

pub(super) fn advance(
    io: &mut impl MaterialIo,
    batch: Batch,
    at_bottom: bool,
) -> AutomationResult<Step> {
    let state = io.selection();
    state.scrolls = next_page_scan_count(state.scrolls, MATERIAL_PAGE_MAX_SCROLLS, at_bottom);
    let selected = state.selected;
    let required = batch.required;
    if state.scrolls > MATERIAL_PAGE_MAX_SCROLLS {
        if at_bottom {
            io.status("已识别到礼装列表底部，不再继续滚动");
        }
        if batch.stage == StrategyStage::BombSelectedForFeed && batch.inventory && selected == 0 {
            return Ok(Step::Finished {
                screen: "MaterialSelect",
                message: "没有可用的未锁定、已升级 1 星礼装；一星和二星素材均已消耗完".into(),
            });
        }
        let reason = match batch.stage {
            StrategyStage::BombBaseSelected => {
                format!("只找到 {selected} / 4 张同名未锁定 1 星礼装，无法制作满破底卡")
            }
            StrategyStage::PacketSelected => {
                format!("找不到同名未锁定 1 星副本：已选 {selected} / 1")
            }
            StrategyStage::BombSelectedForFeed if batch.inventory => {
                format!("只找到 {selected} 个未锁定、已升级的 1 星经验包")
            }
            StrategyStage::BombSelectedForFeed => {
                format!("只找到 {selected} / {required} 个本批刚制作的至少 1 破 1 星经验包")
            }
            _ => unreachable!("material stage checked before selecting"),
        };
        return Err(reason.into());
    }
    io.status(&format!(
        "当前已选 {selected} / {required}，向下查找更多素材"
    ));
    io.input(Input::Scroll)?;
    io.wait(700)?;
    Ok(Step::Continue)
}
