//! One material-list observation. Device reads and taps are kept at the edge.

use super::*;
use std::collections::HashSet;

mod batch;
mod page;
use batch::{Batch, CounterStep, Submit};
use page::GridRead;

#[derive(Default)]
pub(super) struct MaterialSelection {
    pub(super) committed: bool,
    pub(super) remaining: Vec<String>,
    pub(super) seen: HashSet<String>,
    density_checked: bool,
    selected: u8,
    same_copy: bool,
    pending: bool,
    pending_waits: u8,
    scrolls: u8,
    reset_needed: bool,
    reset_attempts: u8,
    grid_failures: u8,
}

impl MaterialSelection {
    pub(super) fn new(remaining: Vec<String>) -> Self {
        Self {
            remaining,
            reset_needed: true,
            ..Self::default()
        }
    }
}

enum Input<'a> {
    Clear,
    Card(&'a CraftEssenceGridCell),
    Decide,
    Scroll,
}

trait MaterialIo {
    fn selection(&mut self) -> &mut MaterialSelection;
    fn count(&mut self) -> AutomationResult<u8>;
    fn level_max(&mut self) -> AutomationResult<bool>;
    fn grid(&mut self) -> AutomationResult<GridRead>;
    fn at_bottom(&mut self) -> AutomationResult<bool>;
    fn input(&mut self, action: Input<'_>) -> AutomationResult<()>;
    fn status(&self, message: &str);
    fn wait(&mut self, ms: u64) -> AutomationResult<()>;
}

impl CraftEssenceEnhancementRunner<'_> {
    pub(super) fn handle_strategy_material_select(&mut self) -> AutomationResult<Step> {
        if self.materials.committed
            || !matches!(
                self.strategy_stage,
                StrategyStage::BombBaseSelected
                    | StrategyStage::PacketSelected
                    | StrategyStage::BombSelectedForFeed
            )
        {
            self.unexpected_material_checks = self.unexpected_material_checks.saturating_add(1);
            if self.unexpected_material_checks < GRID_READ_MAX_FAILURES {
                self.emit(
                    "MaterialSelect",
                    "页面信号与当前策略冲突，等待下一帧复核且不点击卡片",
                );
                self.wait_ms(500)?;
                return Ok(Step::Continue);
            }
            let reason = if self.materials.committed {
                "素材已提交，但仍停在素材列表。请检查游戏画面后重试".to_string()
            } else {
                format!("当前策略阶段不应进入素材列表: {:?}", self.strategy_stage)
            };
            return Err(AutomationError::at("MaterialSelect", reason));
        }
        self.unexpected_material_checks = 0;

        if !self.materials.density_checked {
            self.ensure_max_density("MaterialSelect")?;
            self.materials.density_checked = true;
        }
        let batch = Batch::new(
            self.strategy_stage,
            self.feed_inventory_packets,
            self.packet_fingerprints.len(),
        );
        select_materials(self, batch)
            .recoverable()?
            .map_err(|error| AutomationError::at("MaterialSelect", error))
    }
}

fn select_materials(io: &mut impl MaterialIo, batch: Batch) -> AutomationResult<Step> {
    let displayed = io.count()?;
    let at_cap = material_accepts_level_max(batch.stage)
        && io.selection().selected > displayed
        && displayed > 0
        && io.level_max()?;
    match io.selection().reconcile(displayed, at_cap)? {
        CounterStep::Waiting(attempt) => {
            io.status(&format!(
                "同名副本点击后的页面计数仍为 {displayed}/20，等待游戏更新（{attempt}/{MATERIAL_PENDING_COUNTER_MAX_WAITS}）"
            ));
            io.wait(500)?;
            return Ok(Step::Continue);
        }
        CounterStep::Clear => {
            io.status(&format!(
                "检测到自动配置已预选 {displayed}/20 张素材，先清除后按丸子策略重新选择"
            ));
            io.input(Input::Clear)?;
            io.wait(700)?;
            return Ok(Step::Continue);
        }
        CounterStep::AtCap => return submit(io, batch, Submit::LevelMax),
        CounterStep::SameCopyConfirmed => io.status("页面计数已确认同名 1 星副本选择成功"),
        CounterStep::Ready => {}
    }

    let cells = match io.grid()? {
        GridRead::Ready(cells) => cells,
        GridRead::Wait => return Ok(Step::Continue),
        GridRead::Finished => {
            return Ok(Step::Finished {
                screen: "QpEfficientComplete",
                message: "已识别到 8 个锁定的 50 级丸子，节省 QP 策略完成；程序不会解锁任何礼装"
                    .into(),
            })
        }
    };
    let signature = grid_signature(&cells);
    let choices = batch.choices(io.selection(), &cells, &signature);
    for cell in &choices {
        io.input(Input::Card(cell))?;
        io.selection()
            .seen
            .insert(batch::cell_key(&signature, cell));
        io.selection().record_tap(batch, cell)?;
        io.wait(180)?;
    }
    if io.selection().pending {
        io.status("已点击同名 1 星副本，等待下一帧页面计数确认");
        return Ok(Step::Continue);
    }
    let state = io.selection();
    if material_selection_ready_to_commit(state.selected, batch.required, state.pending) {
        return submit(io, batch, Submit::Full);
    }
    if !choices.is_empty() {
        return Ok(Step::Continue);
    }
    let at_bottom = io.at_bottom()?;
    if inventory_feed_ready_at_bottom(batch.inventory, io.selection().selected, at_bottom) {
        return submit(io, batch, Submit::InventoryBottom);
    }
    page::advance(io, batch, at_bottom)
}

fn submit(io: &mut impl MaterialIo, batch: Batch, reason: Submit) -> AutomationResult<Step> {
    // At level max the just-read count is authoritative. Both ordinary
    // completion and inventory exhaustion require a fresh counter read.
    let displayed = match reason {
        Submit::LevelMax => io.selection().selected,
        Submit::Full | Submit::InventoryBottom => io.count()?,
    };
    let message = reason.validate(batch, io.selection(), displayed)?;
    io.status(&message);
    io.input(Input::Decide)?;
    io.selection().committed = true;
    io.wait(850)?;
    Ok(Step::Continue)
}

impl MaterialIo for CraftEssenceEnhancementRunner<'_> {
    fn selection(&mut self) -> &mut MaterialSelection {
        &mut self.materials
    }

    fn count(&mut self) -> AutomationResult<u8> {
        self.read_material_selected_count()
    }

    fn level_max(&mut self) -> AutomationResult<bool> {
        self.read_material_level_max_reached()
    }

    fn grid(&mut self) -> AutomationResult<GridRead> {
        self.prepare_material_grid()
    }

    fn at_bottom(&mut self) -> AutomationResult<bool> {
        self.probe("element_enhancement_ce_scroll_end")
    }

    fn input(&mut self, action: Input<'_>) -> AutomationResult<()> {
        match action {
            Input::Clear => self.tap_probe_or_point(
                "MaterialSelect",
                "button_enhancement_ce_clean_all_select_ready",
                MATERIAL_CLEAR_ALL_BUTTON,
            ),
            Input::Decide => self.tap_probe_or_point(
                "MaterialSelect",
                "button_enhancement_ce_select_exp_decide",
                MATERIAL_DECIDE_BUTTON,
            ),
            Input::Card(cell) => self.tap_at("MaterialSelect", batch::cell_center(cell)),
            Input::Scroll => self.swipe_at("MaterialSelect", LIST_SWIPE_FROM, LIST_SWIPE_TO, 520),
        }
    }

    fn status(&self, message: &str) {
        self.emit("MaterialSelect", message);
    }

    fn wait(&mut self, ms: u64) -> AutomationResult<()> {
        self.wait_ms(ms)
    }
}

#[cfg(test)]
mod tests;
