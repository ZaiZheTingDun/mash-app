//! Strategy-stage handling for craft essence enhancement.

use super::*;

impl CraftEssenceEnhancementRunner<'_> {
    pub(super) fn handle_strategy_main(&mut self, template_ready: bool) -> AutomationResult<Step> {
        Ok(match self.strategy_stage {
            StrategyStage::BombSelected => {
                self.strategy_stage = StrategyStage::SelectPacketBase;
                self.open_target_select("准备制作 1 破 1 星经验包")?
            }
            StrategyStage::FindBombBaseToLock => {
                self.open_target_select("查找刚制作的 1 星满破底卡，准备上锁")?
            }
            StrategyStage::SelectBombForTransfer => {
                self.open_target_select("经验包制作完成，重新选择丸子")?
            }
            StrategyStage::InspectBomb => self.open_target_select("检查丸子当前等级")?,
            StrategyStage::SelectBomb
            | StrategyStage::SelectBombBase
            | StrategyStage::SelectPacketBase => self.open_target_select("重新识别目标概念礼装")?,
            StrategyStage::PacketAutoFeedPending => {
                self.handle_auto_feed_main(template_ready, AutoFeedStrategy::QpEfficientPacket)?
            }
            StrategyStage::FastAutoFeedPending => {
                self.handle_auto_feed_main(template_ready, AutoFeedStrategy::FastBomb)?
            }
            StrategyStage::BombBaseSelected
            | StrategyStage::PacketSelected
            | StrategyStage::BombSelectedForFeed => {
                if !self.materials.committed {
                    self.reset_material_selection();
                    self.emit(
                        "CraftEssenceEnhancement",
                        match self.strategy_stage {
                            StrategyStage::BombBaseSelected => {
                                "打开素材列表：只选择 4 张同名未锁定 1 星，制作满破底卡"
                            }
                            StrategyStage::PacketSelected => {
                                "打开素材列表：只选择 1 张同名未锁定 1 星，先完成 1 破"
                            }
                            StrategyStage::BombSelectedForFeed => {
                                if self.feed_inventory_packets {
                                    "打开素材列表：选择库存中未锁定、已升级的 1 星礼装喂给丸子"
                                } else {
                                    "打开素材列表：丸子只吃本批刚制作的至少 1 破 1 星经验包"
                                }
                            }
                            _ => unreachable!(),
                        },
                    );
                    self.tap_at("CraftEssenceEnhancement", MATERIAL_SELECT_BUTTON)?;
                    self.wait_ms(850)?;
                    return Ok(Step::Continue);
                }

                let ready = template_ready || self.enhancement_button_ready("强化按钮")?;

                if !ready {
                    self.recommend_ready_waits = self.recommend_ready_waits.saturating_add(1);
                    if self.recommend_ready_waits >= RECOMMEND_READY_MAX_WAITS {
                        return Err(AutomationError::at(
                            "CraftEssenceEnhancement",
                            "素材已决定，但强化按钮连续多次未就绪",
                        ));
                    }
                    self.wait_ms(600)?;
                    return Ok(Step::Continue);
                }

                self.recommend_ready_waits = 0;
                self.emit(
                    "CraftEssenceEnhancement",
                    match self.strategy_stage {
                        StrategyStage::BombBaseSelected => "制作 1 星满破丸子底卡",
                        StrategyStage::PacketSelected => "只喂 1 张同名礼装，完成经验包 1 破",
                        StrategyStage::BombSelectedForFeed => {
                            "将未锁定、已升级的 1 星经验包喂给丸子"
                        }
                        _ => unreachable!(),
                    },
                );
                if self.enhance_open_attempts >= ENHANCE_OPEN_MAX_ATTEMPTS {
                    return Err(AutomationError::at(
                        "CraftEssenceEnhancement",
                        "多次点击强化按钮后，确认对话框仍未打开",
                    ));
                }
                self.tap_probe_or_point(
                    "CraftEssenceEnhancement",
                    "button_enhancement_ready",
                    ENHANCE_BUTTON,
                )?;
                self.enhance_open_attempts = self.enhance_open_attempts.saturating_add(1);
                self.wait_ms(800)?;
                Step::Continue
            }
            StrategyStage::LockBombBaseActive
            | StrategyStage::VerifyBombBaseLock
            | StrategyStage::ExitBombBaseLockMode
            | StrategyStage::RecheckLockedBombBase
            | StrategyStage::QpEfficientComplete => {
                return Err(AutomationError::at(
                    "CraftEssenceEnhancement",
                    format!("强化主页与当前策略阶段不符: {:?}", self.strategy_stage),
                ))
            }
        })
    }

    fn handle_auto_feed_main(
        &mut self,
        template_ready: bool,
        strategy: AutoFeedStrategy,
    ) -> AutomationResult<Step> {
        if recommendation_needs_execution(
            self.recommend_executed_for_target,
            self.recommend_configured_profile,
            self.recommend_profile,
        ) {
            if self.recommend_open_attempts >= RECOMMEND_OPEN_MAX_ATTEMPTS {
                return Err(AutomationError::at(
                    "CraftEssenceEnhancement",
                    "多次点击推荐选择后，对话框仍未打开",
                ));
            }
            self.recommend_reset_done =
                self.recommend_configured_profile == Some(self.recommend_profile);
            self.recommend_execute_tapped = false;
            self.emit(
                "CraftEssenceEnhancement",
                &format!("打开推荐选择，设置为{}", self.recommend_profile.label()),
            );
            self.tap_at("CraftEssenceEnhancement", RECOMMEND_MATERIAL_BUTTON)?;
            self.recommend_open_attempts = self.recommend_open_attempts.saturating_add(1);
            self.wait_ms(800)?;
            return Ok(Step::Continue);
        }

        let ready = template_ready || self.enhancement_button_ready("自动配置后的强化按钮")?;

        if !ready {
            self.recommend_ready_waits = self.recommend_ready_waits.saturating_add(1);
            if self.recommend_ready_waits < RECOMMEND_READY_MAX_WAITS {
                self.emit(
                    "CraftEssenceEnhancement",
                    &format!(
                        "等待游戏用{}自动配置强化素材（{}/{RECOMMEND_READY_MAX_WAITS}）",
                        self.recommend_profile.label(),
                        self.recommend_ready_waits
                    ),
                );
                self.wait_ms(650)?;
                return Ok(Step::Continue);
            }
            self.recommend_ready_waits = 0;
            if strategy == AutoFeedStrategy::QpEfficientPacket
                && self.recommend_profile == RecommendMaterialProfile::TwoStarOnly
            {
                self.recommend_profile = RecommendMaterialProfile::OneStarOnly;
                self.recommend_executed_for_target = false;
                self.recommend_open_attempts = 0;
                self.emit(
                    "CraftEssenceEnhancement",
                    "仅二星推荐配置没有可用素材，切换为仅一星",
                );
                return Ok(Step::Continue);
            }
            return self.finish_cleanup(
                Screen::Main {
                    target_selected: true,
                    ready: false,
                },
                "没有可用的 1 星、2 星未强化素材",
            );
        }

        self.recommend_ready_waits = 0;
        self.materials.committed = true;
        self.emit(
            "CraftEssenceEnhancement",
            if strategy == AutoFeedStrategy::FastBomb {
                "游戏已为当前丸子自动配置 1 星、2 星未强化素材，继续强化"
            } else {
                "游戏已自动配置当前经验包素材，本经验包只执行这一次自动配置强化"
            },
        );
        if self.enhance_open_attempts >= ENHANCE_OPEN_MAX_ATTEMPTS {
            return Err(AutomationError::at(
                "CraftEssenceEnhancement",
                "多次点击自动配置强化按钮后，确认对话框仍未打开",
            ));
        }
        self.tap_probe_or_point(
            "CraftEssenceEnhancement",
            "button_enhancement_ready",
            ENHANCE_BUTTON,
        )?;
        self.enhance_open_attempts = self.enhance_open_attempts.saturating_add(1);
        self.wait_ms(800)?;
        Ok(Step::Continue)
    }

    pub(super) fn finish_cleanup(
        &mut self,
        screen: Screen,
        reason: &str,
    ) -> AutomationResult<Step> {
        if let Some(close) = cleanup_close_button(screen) {
            self.emit(
                "CraftEssenceEnhancement",
                "关闭当前列表或推荐窗口，返回强化主页",
            );
            self.tap_at("CraftEssenceEnhancement", close)?;
            self.wait_ms(850)?;
        }
        Ok(Step::Finished {
            screen: "CraftEssenceEnhancement",
            message: format!(
                "{reason}，丸子制作结束（共完成 {} 次强化）",
                self.completed_enhancements
            ),
        })
    }

    pub(super) fn reset_target_selection(&mut self) {
        self.target_tapped = false;
        self.target_return_waits = 0;
        self.target_scrolls = 0;
        self.target_scroll_reset_needed = true;
        self.target_scroll_reset_attempts = 0;
        self.target_grid_read_failures = 0;
        self.filter_two_star_enabled = None;
        self.filter_configured = false;
    }

    pub(super) fn open_target_select(&mut self, message: &str) -> AutomationResult<Step> {
        self.emit("CraftEssenceEnhancement", message);
        self.reset_target_selection();
        self.tap_at("CraftEssenceEnhancement", TARGET_RESELECT_BUTTON)?;
        self.wait_ms(850)?;
        Ok(Step::Continue)
    }

    pub(super) fn reset_material_selection(&mut self) {
        self.filter_two_star_enabled = None;
        self.filter_configured = false;
        let remaining = if self.strategy_stage == StrategyStage::BombSelectedForFeed {
            self.packet_fingerprints.clone()
        } else {
            Vec::new()
        };
        self.materials = MaterialSelection::new(remaining);
    }

    pub(super) fn handle_lock_exit(&mut self, action: LockExitAction) -> AutomationResult<Step> {
        match action {
            LockExitAction::Wait => {
                self.target_return_waits += 1;
                self.wait_ms(450)?;
            }
            LockExitAction::Reopen { target_selected } => {
                self.emit(
                    "CraftEssenceEnhancement",
                    "重新打开目标列表，复核新底卡锁定状态",
                );
                if target_selected {
                    self.tap_at("CraftEssenceEnhancement", TARGET_RESELECT_BUTTON)?;
                } else {
                    self.tap_probe_or_point(
                        "CraftEssenceEnhancement",
                        "element_enhancement_new",
                        TARGET_SELECT_BUTTON,
                    )?;
                }
                if self.strategy_stage == StrategyStage::ExitBombBaseLockMode {
                    self.target_return_waits = 0;
                } else {
                    self.target_return_waits += 1;
                }
                self.strategy_stage = StrategyStage::RecheckLockedBombBase;
                self.wait_ms(850)?;
            }
            LockExitAction::Stop => {
                return Err(AutomationError::at(
                    "CraftEssenceLockMode",
                    "新底卡已上锁，但未能返回并重新打开目标列表。请回到概念礼装强化主页后重试",
                ));
            }
        }
        Ok(Step::Continue)
    }

    pub(super) fn handle_craft_essence_lock_mode(&mut self) -> AutomationResult<Step> {
        Ok(match self.strategy_stage {
            StrategyStage::LockBombBaseActive => {
                let Some(point) = self.lock_candidate_point else {
                    return Err(AutomationError::at(
                        "CraftEssenceLockMode",
                        "缺少刚确认未锁定的满破底卡坐标，拒绝执行锁定",
                    ));
                };
                self.emit(
                    "CraftEssenceLockMode",
                    "只锁定刚制作且进入模式前已确认未锁定的 1 星满破底卡",
                );
                self.tap_at("CraftEssenceLockMode", point)?;
                self.strategy_stage = StrategyStage::VerifyBombBaseLock;
                self.target_return_waits = 0;
                self.wait_ms(650)?;
                Step::Continue
            }
            StrategyStage::VerifyBombBaseLock => {
                let grid = self
                    .read_grid()
                    .recoverable()?
                    .context("锁定后读取礼装网格失败")
                    .map_err(|error| AutomationError::at("CraftEssenceLockMode", error))?;
                if !grid.found || grid.cells.iter().any(|cell| !cell.valid) {
                    return Err(AutomationError::at(
                        "CraftEssenceLockMode",
                        "锁定后存在无法安全识别的礼装，已停止且不会再次点击卡片",
                    ));
                }
                if let Some(close) = verified_lock_close_button(
                    &grid.cells,
                    self.lock_candidate_row,
                    self.lock_candidate_col,
                ) {
                    self.emit(
                        "CraftEssenceLockMode",
                        "已确认新满破底卡上锁，关闭列表返回强化主页",
                    );
                    self.tap_at("CraftEssenceLockMode", close)?;
                    self.strategy_stage = StrategyStage::ExitBombBaseLockMode;
                    self.reset_target_selection();
                    self.wait_ms(700)?;
                    return Ok(Step::Continue);
                }
                self.target_return_waits = self.target_return_waits.saturating_add(1);
                if self.target_return_waits >= 5 {
                    return Err(AutomationError::at(
                        "CraftEssenceLockMode",
                        "未确认新满破底卡出现锁图标；为避免反向解锁，不会再次点击",
                    ));
                }
                self.wait_ms(450)?;
                Step::Continue
            }
            _ => {
                return Err(AutomationError::at(
                    "CraftEssenceLockMode",
                    "检测到非预期的“统一锁定/锁定解除”操作模式。为避免改变既有锁定状态，自动化已停止；请先切回“选择对象”模式",
                ));
            }
        })
    }
}
