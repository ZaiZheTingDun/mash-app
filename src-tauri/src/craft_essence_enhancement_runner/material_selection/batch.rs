//! Counter reconciliation, eligible cells, and the three checks before deciding.

use super::*;

#[derive(Clone, Copy)]
pub(super) struct Batch {
    pub(super) stage: StrategyStage,
    pub(super) inventory: bool,
    pub(super) required: u8,
}

pub(super) enum CounterStep {
    Waiting(u8),
    Clear,
    AtCap,
    SameCopyConfirmed,
    Ready,
}

pub(super) enum Submit {
    LevelMax,
    Full,
    InventoryBottom,
}

pub(super) fn cell_key(signature: &str, cell: &CraftEssenceGridCell) -> String {
    format!("{signature}:{}:{}", cell.row, cell.col)
}

pub(super) fn cell_center(cell: &CraftEssenceGridCell) -> Point {
    Point::new(
        cell.region.x + cell.region.w / 2.0,
        cell.region.y + cell.region.h / 2.0,
    )
}

impl Batch {
    pub(super) fn new(stage: StrategyStage, inventory: bool, packet_count: usize) -> Self {
        let required = match stage {
            StrategyStage::BombBaseSelected => 4,
            StrategyStage::PacketSelected => 1,
            StrategyStage::BombSelectedForFeed if inventory => PACKET_BATCH_SIZE,
            StrategyStage::BombSelectedForFeed => {
                u8::try_from(packet_count).unwrap_or(PACKET_BATCH_SIZE)
            }
            _ => unreachable!("material stage checked before selecting"),
        };
        Self {
            stage,
            inventory,
            required,
        }
    }

    pub(super) fn choices<'a>(
        self,
        selection: &MaterialSelection,
        cells: &'a [CraftEssenceGridCell],
        signature: &str,
    ) -> Vec<&'a CraftEssenceGridCell> {
        let available: Vec<_> = cells
            .iter()
            .filter(|cell| !selection.seen.contains(&cell_key(signature, cell)))
            .collect();
        let mut choices = match self.stage {
            StrategyStage::BombBaseSelected => available
                .into_iter()
                .filter(|cell| is_raw_food(cell) && cell.same_as_target)
                .collect(),
            StrategyStage::PacketSelected => plan_packet_materials(&available, selection.same_copy),
            StrategyStage::BombSelectedForFeed if self.inventory => {
                plan_inventory_packet_feed(&available)
            }
            StrategyStage::BombSelectedForFeed => {
                plan_packet_feed(&available, &selection.remaining)
            }
            _ => unreachable!("material stage checked before selecting"),
        };
        choices.truncate(material_batch_click_limit(
            self.stage,
            selection.selected,
            self.required,
        ));
        choices
    }
}

impl MaterialSelection {
    pub(super) fn reconcile(
        &mut self,
        displayed: u8,
        level_max: bool,
    ) -> Result<CounterStep, String> {
        if same_copy_counter_update_pending(self.pending, self.selected, displayed) {
            self.pending_waits = self.pending_waits.saturating_add(1);
            if self.pending_waits < MATERIAL_PENDING_COUNTER_MAX_WAITS {
                return Ok(CounterStep::Waiting(self.pending_waits));
            }
            return Err(format!(
                "同名副本点击后页面计数连续未更新：页面 {displayed}/20，程序 {}/20",
                self.selected
            ));
        }
        self.pending_waits = 0;
        let decision = material_counter_decision(self.selected, displayed, level_max);
        if confirm_pending_same_copy(decision, &mut self.pending, &mut self.same_copy) {
            return Ok(CounterStep::SameCopyConfirmed);
        }
        match decision {
            MaterialCounterDecision::Confirmed => Ok(CounterStep::Ready),
            MaterialCounterDecision::ClearAutomaticSelection => Ok(CounterStep::Clear),
            MaterialCounterDecision::AcceptLevelMax => {
                self.selected = displayed;
                Ok(CounterStep::AtCap)
            }
            MaterialCounterDecision::Mismatch => Err(format!(
                "页面已选 {displayed}/20，与程序记录 {}/20 不一致，拒绝继续",
                self.selected
            )),
        }
    }

    pub(super) fn record_tap(
        &mut self,
        batch: Batch,
        cell: &CraftEssenceGridCell,
    ) -> Result<(), String> {
        if batch.stage == StrategyStage::PacketSelected && !self.same_copy && cell.same_as_target {
            self.pending = true;
        }
        if batch.stage == StrategyStage::BombSelectedForFeed && !batch.inventory {
            let index = self
                .remaining
                .iter()
                .position(|fingerprint| same_art_fingerprint(fingerprint, &cell.art_fingerprint))
                .ok_or("经验包批次记录与待选素材不一致，已停止")?;
            self.remaining.remove(index);
        }
        self.selected = self.selected.saturating_add(1);
        Ok(())
    }
}

impl Submit {
    pub(super) fn validate(
        self,
        batch: Batch,
        state: &MaterialSelection,
        displayed: u8,
    ) -> Result<String, String> {
        let needs_copy = batch.stage == StrategyStage::PacketSelected && !state.same_copy;
        match self {
            Self::LevelMax => {
                if needs_copy {
                    return Err(
                        "目标虽已达到等级上限，但没有选到同名 1 星礼装，拒绝制作经验包".into(),
                    );
                }
                Ok(format!("选择第 {} 张素材时目标已达到等级上限；以页面实际 {displayed}/20 为准，点击决定", displayed.saturating_add(1)))
            }
            Self::Full => {
                let required = batch.required;
                if displayed != required {
                    return Err(format!(
                        "点击决定前页面显示已选 {displayed}/20，预期 {required}/20，拒绝继续"
                    ));
                }
                if needs_copy {
                    return Err("没有选到同名 1 星礼装，拒绝制作经验包".into());
                }
                Ok(format!("已安全选择 {required} 张素材，点击决定"))
            }
            Self::InventoryBottom => {
                if displayed != state.selected {
                    return Err(format!(
                        "库存经验包选择结束时页面显示已选 {displayed}/20，程序记录 {}/20，拒绝继续",
                        state.selected
                    ));
                }
                Ok(format!(
                    "已到列表底部，安全选择了 {displayed} 张未锁定、已升级的 1 星礼装，点击决定"
                ))
            }
        }
    }
}
