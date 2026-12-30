//! Enhancement confirmation, warning, and result-return flow.

use super::*;

impl CraftEssenceEnhancementRunner<'_> {
    pub(super) fn handle_enhancement_confirm_dialog(&mut self) -> AutomationResult<Step> {
        if self.pending_enhancement_stage.is_some() {
            self.awaiting_enhancement_return = true;
            self.enhancement_return_waits = 0;
            self.enhancement_main_return_checks = 0;
            self.wait_ms(500)?;
            return Ok(Step::Continue);
        }
        confirm_enhancement(self.strategy_stage, self.materials.committed, |point| {
            self.emit("EnhancementConfirmDialog", "确认执行概念礼装强化");
            self.tap_at("EnhancementConfirmDialog", point)
        })?;
        self.pending_enhancement_stage = Some(self.strategy_stage);
        self.pending_exp_overflow = false;
        self.awaiting_enhancement_return = true;
        self.enhancement_left_main = false;
        self.enhancement_return_waits = 0;
        self.enhancement_main_return_checks = 0;
        self.post_enhancement_target_read_failures = 0;
        self.wait_ms(900)?;
        Ok(Step::Continue)
    }

    pub(super) fn handle_enhanced_material_warning_dialog(&mut self) -> AutomationResult<Step> {
        if self.pending_enhancement_stage.is_some()
            || !enhancement_confirm_can_arm(self.strategy_stage, self.materials.committed)
        {
            return Err(AutomationError::at(
                "EnhancedMaterialWarningDialog",
                format!(
                    "当前策略阶段或素材提交状态不允许确认已强化素材: {:?}",
                    self.strategy_stage
                ),
            ));
        }
        self.emit(
            "EnhancedMaterialWarningDialog",
            "确认本批只包含已登记的经验包，滑动解锁本次决定按钮",
        );
        self.swipe_at(
            "EnhancedMaterialWarningDialog",
            ENHANCED_MATERIAL_WARNING_SLIDER_FROM,
            ENHANCED_MATERIAL_WARNING_SLIDER_TO,
            900,
        )?;
        self.wait_ms(450)?;
        self.tap_at(
            "EnhancedMaterialWarningDialog",
            ENHANCED_MATERIAL_WARNING_DECIDE_BUTTON,
        )?;
        self.wait_ms(800)?;
        Ok(Step::Continue)
    }

    fn record_completed_enhancement(&mut self) {
        self.pending_exp_overflow = false;
        self.awaiting_enhancement_return = false;
        self.enhancement_left_main = false;
        self.enhancement_return_waits = 0;
        self.enhancement_main_return_checks = 0;
        self.post_enhancement_target_read_failures = 0;
        self.enhance_open_attempts = 0;
        self.completed_enhancements += 1;
        self.materials.committed = false;
        self.materials.seen.clear();
    }

    pub(super) fn handle_enhancement_return(&mut self, screen: Screen) -> AutomationResult<Step> {
        Ok(
            match enhancement_return_action(screen, self.enhancement_left_main) {
                EnhancementReturnAction::ObserveReturnedMain => {
                    self.enhancement_main_return_checks =
                        self.enhancement_main_return_checks.saturating_add(1);
                    self.emit("EnhancementAnimation", "确认已返回概念礼装强化页面");
                    if !self.tap_animation(ENHANCEMENT_SKIP_BUTTON)? {
                        return Ok(Step::Continue);
                    }
                    self.wait_ms(700)?;
                    if !enhancement_main_return_confirmed(self.enhancement_main_return_checks) {
                        return Ok(Step::Continue);
                    }
                    let target = match self
                        .sidecar()?
                        .read_craft_essence_main_target(None)
                        .recoverable()?
                    {
                        Ok(target) => target,
                        Err(err) => {
                            self.post_enhancement_target_read_failures =
                                self.post_enhancement_target_read_failures.saturating_add(1);
                            if self.post_enhancement_target_read_failures >= GRID_READ_MAX_FAILURES
                            {
                                return Err(AutomationError::at(
                                    "CraftEssenceEnhancement",
                                    err.context("强化后读取目标等级上限失败"),
                                ));
                            }
                            self.emit(
                                "CraftEssenceEnhancement",
                                "强化后目标等级上限读取不稳定，原地重试",
                            );
                            return Ok(Step::Continue);
                        }
                    };
                    let evidence = if self.pending_exp_overflow {
                        FastReturnEvidence::ExpOverflow
                    } else if self.pending_enhancement_stage
                        == Some(StrategyStage::FastAutoFeedPending)
                        && screen == EMPTY_TARGET_MAIN
                        && !target.found
                    {
                        // Confirm the positive empty-slot marker again after the OCR delay.
                        FastReturnEvidence::RecheckedSlot(screen, self.detect_screen()?)
                    } else {
                        FastReturnEvidence::LevelOnly
                    };
                    if let Some(next) = advance_completed_fast_bomb(
                        &mut self.pending_enhancement_stage,
                        evidence,
                        &target,
                    ) {
                        self.record_completed_enhancement();
                        self.strategy_stage = next;
                        self.current_bomb_fingerprint.clear();
                        self.current_bomb_level = 0;
                        // On a cleared main screen the next tick taps the empty slot
                        // directly, bypassing the usual reselect button.
                        self.reset_target_selection();
                        self.emit(
                            "CraftEssenceEnhancement",
                            if target.found {
                                "当前丸子已达到 50 级，继续查找下一个丸子"
                            } else if evidence == FastReturnEvidence::ExpOverflow {
                                "本次强化经验溢出，未读到等级，重新检查丸子列表"
                            } else {
                                "强化后已两次确认目标槽为空，重新检查丸子列表"
                            },
                        );
                        return Ok(Step::Continue);
                    }
                    let completed_stage = match complete_pending_enhancement(
                        &mut self.pending_enhancement_stage,
                        &target,
                    ) {
                        Ok(stage) => stage,
                        Err(EnhancementCompletionError::TargetUnreadable) => {
                            self.post_enhancement_target_read_failures =
                                self.post_enhancement_target_read_failures.saturating_add(1);
                            if self.post_enhancement_target_read_failures >= GRID_READ_MAX_FAILURES
                            {
                                return Err(AutomationError::at(
                                    "CraftEssenceEnhancement",
                                    format!("强化后无法确认目标等级上限（OCR：{}）", target.text),
                                ));
                            }
                            let failures = self.post_enhancement_target_read_failures;
                            let text = &target.text;
                            self.emit(
                                "CraftEssenceEnhancement",
                                &format!("强化后暂未识别到目标等级上限，原地重试（{failures}/{GRID_READ_MAX_FAILURES}，OCR：{text}）"),
                            );
                            return Ok(Step::Continue);
                        }
                        Err(EnhancementCompletionError::CapMismatch { expected, actual }) => {
                            let expected_label = if self.pending_enhancement_stage
                                == Some(StrategyStage::PacketAutoFeedPending)
                            {
                                "20/30/40/50".to_string()
                            } else {
                                expected.to_string()
                            };
                            let level = target.level.unwrap_or(0);
                            let cap = actual.unwrap_or(0);
                            return Err(AutomationError::at(
                                "CraftEssenceEnhancement",
                                format!("强化后目标等级上限校验失败：识别为 {level}/{cap}，当前阶段要求上限 {expected_label}；不会登记本次产物"),
                            ));
                        }
                        Err(EnhancementCompletionError::MissingPending) => {
                            return Err(AutomationError::at(
                                "CraftEssenceEnhancement",
                                "强化返回时没有待结算记录，拒绝重复结算",
                            ));
                        }
                        Err(EnhancementCompletionError::IllegalStage(stage)) => {
                            return Err(AutomationError::at(
                                "CraftEssenceEnhancement",
                                format!("强化返回记录包含非法策略阶段: {stage:?}"),
                            ));
                        }
                    };
                    if !target.found {
                        self.emit(
                            "CraftEssenceEnhancement",
                            &format!(
                                "强化后当前等级读取不完整，已由独立上限证据确认上限 {}",
                                target.level_cap.unwrap_or(0)
                            ),
                        );
                    }
                    self.record_completed_enhancement();
                    match completed_stage {
                        StrategyStage::BombBaseSelected => {
                            self.strategy_stage = StrategyStage::FindBombBaseToLock;
                        }
                        StrategyStage::PacketSelected => {
                            self.strategy_stage = next_packet_stage_after_enhancement(
                                completed_stage,
                                self.packet_fingerprints.len(),
                            )
                            .expect("packet break stage must advance to automatic feed");
                            self.recommend_ready_waits = 0;
                            self.recommend_executed_for_target = false;
                            self.enhance_open_attempts = 0;
                            self.emit(
                                "CraftEssenceEnhancement",
                                "同名礼装强化完成，经验包已 1 破；等待游戏自动配置下一次素材",
                            );
                        }
                        StrategyStage::PacketAutoFeedPending => {
                            self.packet_fingerprints
                                .push(self.packet_fingerprint.clone());
                            self.packet_fingerprint.clear();
                            self.strategy_stage = next_packet_stage_after_enhancement(
                                completed_stage,
                                self.packet_fingerprints.len(),
                            )
                            .expect(
                                "packet automatic feed stage must advance after one enhancement",
                            );
                        }
                        StrategyStage::FastAutoFeedPending => {
                            self.current_bomb_level = target
                                .level
                                .expect("fast strategy requires a readable level");
                            self.recommend_ready_waits = 0;
                            self.enhance_open_attempts = 0;
                            self.emit(
                                "CraftEssenceEnhancement",
                                &format!(
                                    "当前丸子已强化至 {}/50，等待自动配置下一批素材",
                                    self.current_bomb_level
                                ),
                            );
                        }
                        StrategyStage::BombSelectedForFeed => {
                            self.packet_fingerprints.clear();
                            self.materials.remaining.clear();
                            self.feed_inventory_packets = false;
                            self.strategy_stage = StrategyStage::InspectBomb;
                        }
                        _ => unreachable!("completed stage was validated before state transition"),
                    }
                    self.emit(
                        "CraftEssenceEnhancement",
                        &format!(
                            "第 {} 次强化完成，检查下一轮素材",
                            self.completed_enhancements
                        ),
                    );
                    Step::Continue
                }
                EnhancementReturnAction::WaitForConfirmationClose => {
                    self.enhancement_main_return_checks = 0;
                    self.enhancement_return_waits = self.enhancement_return_waits.saturating_add(1);
                    if self.enhancement_return_waits >= ENHANCEMENT_RETURN_MAX_WAITS {
                        return Err(AutomationError::at(
                            "EnhancementConfirmDialog",
                            "点击决定后，强化确认对话框仍未关闭",
                        ));
                    }
                    self.wait_ms(500)?;
                    Step::Continue
                }
                EnhancementReturnAction::CloseExpOverflow => {
                    self.enhancement_main_return_checks = 0;
                    self.enhancement_left_main = true;
                    self.enhancement_return_waits = self.enhancement_return_waits.saturating_add(1);
                    if self.enhancement_return_waits >= ENHANCEMENT_RETURN_MAX_WAITS {
                        return Err(AutomationError::at(
                            "EnhancementAnimation",
                            "经验值溢出提示持续未关闭，等待概念礼装强化结束超时",
                        ));
                    }
                    self.emit(
                        "EnhancementAnimation",
                        "检测到大成功或极大成功导致经验值溢出，关闭未使用素材提示",
                    );
                    if !self.tap_animation(EXP_OVERFLOW_CLOSE_BUTTON)? {
                        return Ok(Step::Continue);
                    }
                    self.pending_exp_overflow = true;
                    self.wait_ms(700)?;
                    Step::Continue
                }
                EnhancementReturnAction::TapSkip { mark_left_main } => {
                    self.enhancement_main_return_checks = 0;
                    self.enhancement_left_main |= mark_left_main;
                    self.enhancement_return_waits = self.enhancement_return_waits.saturating_add(1);
                    if self.enhancement_return_waits >= ENHANCEMENT_RETURN_MAX_WAITS {
                        return Err(AutomationError::at(
                            "EnhancementAnimation",
                            if self.enhancement_left_main {
                                "等待概念礼装强化结束超时"
                            } else {
                                "点击决定后未能确认进入强化动画"
                            },
                        ));
                    }
                    self.emit(
                        "EnhancementAnimation",
                        if self.enhancement_left_main {
                            "点击页面顶部跳过强化动画"
                        } else {
                            "等待进入强化动画"
                        },
                    );
                    if !self.tap_animation(ENHANCEMENT_SKIP_BUTTON)? {
                        return Ok(Step::Continue);
                    }
                    self.wait_ms(700)?;
                    Step::Continue
                }
                EnhancementReturnAction::Unexpected => {
                    return Err(AutomationError::at(
                        "EnhancementAnimation",
                        format!("强化动画期间进入了意外页面: {screen:?}"),
                    ));
                }
            },
        )
    }
}

pub(super) fn confirm_enhancement(
    stage: StrategyStage,
    committed: bool,
    tap: impl FnOnce(Point) -> AutomationResult<()>,
) -> AutomationResult<()> {
    if !enhancement_confirm_can_arm(stage, committed) {
        return Err(AutomationError::at(
            "EnhancementConfirmDialog",
            format!("当前策略阶段或素材提交状态不允许执行强化: {stage:?}"),
        ));
    }
    tap(ENHANCE_CONFIRM_BUTTON)
}
