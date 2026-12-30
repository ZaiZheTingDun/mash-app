//! Battle-result screen constants and handlers.
//!
//! This module owns the post-battle settlement flow: dismissing bond/EXP/loot
//! pages, skipping friend requests, and deciding whether to repeat a quest.

use super::*;
use crate::commands::runtime::resolve_resource_image_path;
use crate::paths::profile_data_dir;

mod friend_request;
pub(crate) use friend_request::FriendRequestProgress;

// ---------------------------------------------------------------------------
// Battle-result tap targets. Each post-battle page has a single forward
// button; constants are kept here so the debug page (and future overlay)
// can introspect them without crawling the match arm.
// ---------------------------------------------------------------------------

/// "Next" arrow on the bond-points result page.
pub(crate) const BATTLE_RESULT_BOND_NEXT: Point = Point::new(0.041, 0.945);
/// "Close" on the Craft Essence page that follows reaching bond level 10.
pub(crate) const BATTLE_RESULT_BOND_CE_CLOSE: Point = Point::new(0.030, 0.057);
/// "Next" arrow on the EXP-gain result page (same physical button as bond).
pub(crate) const BATTLE_RESULT_EXP_NEXT: Point = Point::new(0.041, 0.945);
/// "Next" button on the loot/drops summary page.
pub(crate) const BATTLE_RESULT_LOOT_NEXT: Point = Point::new(0.874, 0.890);
/// "Skip / Close" on the optional friend-request prompt that appears
/// after using a non-friend support.
pub(crate) const BATTLE_RESULT_FRIEND_SKIP: Point = Point::new(0.254, 0.854);
pub(crate) const BATTLE_RESULT_FRIEND_REQUEST: Point = Point::new(0.746, 0.854);
/// "Continue / Repeat" button on the final continue page — taps this when
/// `RunConfig::repeat_mission` is true.
pub(crate) const BATTLE_RESULT_CONTINUE_REPEAT: Point = Point::new(0.657, 0.809);
/// "Close / Stop" button on the final continue page — taps this when
/// `RunConfig::repeat_mission` is false. The runner finishes after.
pub(crate) const BATTLE_RESULT_CONTINUE_STOP: Point = Point::new(0.348, 0.809);
/// Generic skip/close target for transient battle-result popups that can
/// obscure the settlement page and make screen detection return Unknown.
/// Same physical position as the battle animation-skip button, but kept as
/// a separate semantic constant so result-popup behavior can be tuned alone.
pub(crate) const BATTLE_RESULT_POPUP_SKIP: Point = Point::new(0.685, 0.095);

/// Cadence used by `tap_until_screen_changes` when dismissing post-battle
/// result pages. Slow enough for the device to register each tap and for
/// `detect()` to read a fresh frame, fast enough that a 3–5 s bond /
/// EXP animation only absorbs a few wasted taps before the page actually
/// transitions.
pub(crate) const BATTLE_RESULT_TAP_INTERVAL: Duration = Duration::from_millis(300);
/// Hard ceiling for how long any single result page is allowed to absorb
/// taps before the runner emits a timeout warning. Comfortably above the
/// longest measured bond / EXP animation (~5 s for a multi-servant
/// level-up cascade).
pub(crate) const BATTLE_RESULT_TAP_TIMEOUT: Duration = Duration::from_secs(10);
const BATTLE_RESULT_BOND_LEVEL_UP_LABEL: &str = "BattleResultBondLevelUp";
const FIVE_STAR_CE_TEMPLATE_FILE_NAME: &str = "stars_5.png";
const FIVE_STAR_CE_THRESHOLD: f64 = 0.55;
const FIVE_STAR_CE_REFERENCE_W: f64 = 1920.0;
const FIVE_STAR_CE_REFERENCE_H: f64 = 1080.0;
const FIVE_STAR_CE_GRID_COLS: usize = 7;
const FIVE_STAR_CE_GRID_ROWS_TO_CHECK: usize = 2;
const FIVE_STAR_CE_CELL_W: f64 = 177.0;
const FIVE_STAR_CE_CELL_H: f64 = 194.0;
const FIVE_STAR_CE_GRID_X0: f64 = 232.0;
const FIVE_STAR_CE_GRID_Y0: f64 = 131.0;
const FIVE_STAR_CE_GRID_X_GAPS: [f64; 6] = [29.0, 29.0, 30.0, 29.0, 29.0, 29.0];
const FIVE_STAR_CE_GRID_Y_GAP: f64 = 19.0;
const FIVE_STAR_CE_SEARCH_IN_CELL: NormRect = NormRect {
    x: 0.435,
    y: 0.737,
    w: 0.548,
    h: 0.160,
};
const FIVE_STAR_CE_TEMPLATE_REFERENCE_SIZE: (u32, u32) = (88, 20);
const FULL_TEMPLATE_CROP: NormRect = NormRect {
    x: 0.0,
    y: 0.0,
    w: 1.0,
    h: 1.0,
};
const LOOT_SCREENSHOT_WAIT_SECONDS: f64 = 0.2;

/// A takeover settles only when its final exit tap actually changes the screen.
/// The first observation belongs to that tap. A stop still forbids any retry.
pub(super) fn confirm_result_tap(
    run: &BattleRunHandle,
    from: Screen,
    is_takeover: bool,
    interval: Duration,
    detect: impl FnOnce() -> Result<Screen, crate::screen::CvError>,
) -> AutomationResult<bool> {
    if is_takeover && from == Screen::BattleResultContinue {
        thread::sleep(interval);
    } else {
        run.control.wait_for_stop(interval)?;
    }
    // Keep recoverable detection failures equivalent to an unchanged page.
    if detect().recoverable()?.is_ok_and(|screen| screen != from) {
        return Ok(true);
    }
    run.check_stop()?;
    Ok(false)
}

impl BattleRunHandle {
    pub(crate) fn count_settled_round(&self) -> u32 {
        self.count_settled_round_at(crate::battle_statistics::unix_timestamp_ms())
    }

    pub(super) fn count_settled_round_at(&self, completed_at_ms: i64) -> u32 {
        let mut progress = self.progress.lock().unwrap();
        progress.completed_runs += 1;
        self.progress_changed(Some(completed_at_ms));
        progress.completed_runs
    }

    /// Check for a stop after publishing progress. Only advance or finish
    /// after a successful exit, returning true when another round can start.
    pub(crate) fn advance_after_settlement(
        &self,
        repeat: bool,
        advance: impl FnOnce(bool) -> bool,
    ) -> bool {
        let progress = self.progress.lock().unwrap().clone();
        let should_repeat = progress
            .max_runs
            .map_or(repeat, |max| progress.completed_runs < max);
        let stop_requested = self.stop_after_current.load(Ordering::Relaxed);
        let continue_quest = !stop_requested && should_repeat;
        if self.control.is_cancelled() || !advance(continue_quest) {
            return false;
        }
        if !continue_quest {
            self.finish_after_settlement(stop_requested);
        }
        continue_quest
    }

    /// A player who returned to setup manually has already left the results UI.
    pub(super) fn next_battle_after_settlement(
        &self,
        screen: Screen,
        repeat: bool,
        tap_result_button: impl FnOnce(bool) -> bool,
    ) -> Option<BattleState> {
        self.advance_after_settlement(repeat, |continue_quest| {
            screen != Screen::BattleResultContinue || tap_result_button(continue_quest)
        })
        .then(BattleState::new)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FiveStarCeDropStopAction {
    Continue,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BondResultStopAction {
    Continue,
    StopOnLevelUp,
    StopOnMaxLevel,
}

pub(crate) fn bond_result_stop_action(
    is_level_up_overlay: bool,
    read: Option<&BondLevelUpReadResult>,
    stop_on_bond_level_up: bool,
    stop_on_bond_max_level: bool,
    releases_bond_limit: bool,
    full_namesake: bool,
) -> BondResultStopAction {
    if !is_level_up_overlay {
        return BondResultStopAction::Continue;
    }
    if stop_on_bond_level_up {
        return BondResultStopAction::StopOnLevelUp;
    }
    let full_bond = read
        .and_then(|result| result.bond_level_after)
        .is_some_and(|level| level >= 10);
    if stop_on_bond_max_level && (full_namesake || (full_bond && !releases_bond_limit)) {
        return BondResultStopAction::StopOnMaxLevel;
    }
    BondResultStopAction::Continue
}

pub(crate) fn five_star_ce_drop_target_count(value: u32) -> u32 {
    value.max(1)
}

pub(crate) fn five_star_ce_drop_stop_action(
    current_total: u32,
    new_drops: u32,
    target_count: u32,
) -> (u32, FiveStarCeDropStopAction) {
    let next_total = current_total.saturating_add(new_drops);
    let action = if next_total >= five_star_ce_drop_target_count(target_count) {
        FiveStarCeDropStopAction::Stop
    } else {
        FiveStarCeDropStopAction::Continue
    };
    (next_total, action)
}

pub(crate) fn five_star_ce_drop_regions() -> Vec<NormRect> {
    let mut regions = Vec::with_capacity(FIVE_STAR_CE_GRID_COLS * FIVE_STAR_CE_GRID_ROWS_TO_CHECK);
    let mut col_x = [0.0; FIVE_STAR_CE_GRID_COLS];
    col_x[0] = FIVE_STAR_CE_GRID_X0;
    for col in 1..FIVE_STAR_CE_GRID_COLS {
        col_x[col] = col_x[col - 1] + FIVE_STAR_CE_CELL_W + FIVE_STAR_CE_GRID_X_GAPS[col - 1];
    }

    for row in 0..FIVE_STAR_CE_GRID_ROWS_TO_CHECK {
        let cell_y =
            FIVE_STAR_CE_GRID_Y0 + row as f64 * (FIVE_STAR_CE_CELL_H + FIVE_STAR_CE_GRID_Y_GAP);
        for cell_x in col_x {
            let x = cell_x + FIVE_STAR_CE_CELL_W * FIVE_STAR_CE_SEARCH_IN_CELL.x;
            let y = cell_y + FIVE_STAR_CE_CELL_H * FIVE_STAR_CE_SEARCH_IN_CELL.y;
            let w = FIVE_STAR_CE_CELL_W * FIVE_STAR_CE_SEARCH_IN_CELL.w;
            let h = FIVE_STAR_CE_CELL_H * FIVE_STAR_CE_SEARCH_IN_CELL.h;
            regions.push(NormRect {
                x: x / FIVE_STAR_CE_REFERENCE_W,
                y: y / FIVE_STAR_CE_REFERENCE_H,
                w: w / FIVE_STAR_CE_REFERENCE_W,
                h: h / FIVE_STAR_CE_REFERENCE_H,
            });
        }
    }
    regions
}

pub(crate) fn five_star_ce_template_size(screen_w: u32, screen_h: u32) -> (u32, u32) {
    let width_scale = screen_w as f64 / FIVE_STAR_CE_REFERENCE_W;
    let height_scale = screen_h as f64 / FIVE_STAR_CE_REFERENCE_H;
    (
        ((FIVE_STAR_CE_TEMPLATE_REFERENCE_SIZE.0 as f64 * width_scale).round() as u32).max(1),
        ((FIVE_STAR_CE_TEMPLATE_REFERENCE_SIZE.1 as f64 * height_scale).round() as u32).max(1),
    )
}

pub(crate) fn battle_result_loot_screenshot_dir(app: &crate::ProfileApp) -> PathBuf {
    battle_result_loot_screenshot_dir_in_root(&profile_data_dir(app))
}

pub(crate) fn battle_result_loot_screenshot_dir_in_root(root: &Path) -> PathBuf {
    root.join("debug").join("loot-screenshots")
}

pub(crate) fn battle_result_loot_screenshot_filename(
    timestamp: std::time::SystemTime,
    completed_mission_runs: u32,
) -> String {
    let millis = timestamp
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    format!("loot-{millis:013}-run{:04}.jpg", completed_mission_runs + 1,)
}

pub(crate) fn bond_level_up_screenshot_dir(app: &crate::ProfileApp) -> PathBuf {
    bond_level_up_screenshot_dir_in_root(&profile_data_dir(app))
}

pub(crate) fn bond_level_up_screenshot_dir_in_root(root: &Path) -> PathBuf {
    root.join("screenshots").join("bond-level-up")
}

pub(crate) fn bond_level_up_screenshot_filename(
    timestamp: std::time::SystemTime,
    completed_mission_runs: u32,
) -> String {
    let millis = timestamp
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    format!(
        "bond-level-up-{millis:013}-run{:04}.jpg",
        completed_mission_runs + 1
    )
}

pub(crate) fn is_battle_result_screen(screen: Screen) -> bool {
    matches!(
        screen,
        Screen::BattleResultBond
            | Screen::BattleResultBondCe
            | Screen::BattleResultExp
            | Screen::BattleResultLoot
            | Screen::BattleResultFriendRequest
            | Screen::BattleResultContinue
    )
}

/// The bond Craft Essence page looks like any Craft Essence detail page, which
/// the player can open without having fought.
pub(crate) fn proves_battle_settlement(screen: Screen) -> bool {
    is_battle_result_screen(screen) && screen != Screen::BattleResultBondCe
}

impl Runner {
    pub(crate) fn handle_battle_result_bond(&mut self) -> AutomationResult<()> {
        let detected_label = match self.sidecar().detect_label_full(None).recoverable()? {
            Ok((label, _score)) => label,
            Err(err) => {
                self.emit_warn(
                    "BattleResultBond",
                    &format!("牵绊结算页面识别失败，继续结算流程: {err}"),
                );
                Screen::BattleResultBond.to_string()
            }
        };
        let is_level_up_overlay = detected_label == BATTLE_RESULT_BOND_LEVEL_UP_LABEL;

        if is_level_up_overlay {
            if self.config.auto_capture_bond_level_up {
                match self.capture_bond_level_up_screenshot().recoverable()? {
                    Ok(path) => self.emit(
                        "BattleResultBond",
                        &format!("牵绊升级截图已保存: {}", path.display()),
                    ),
                    Err(err) => self.emit_warn(
                        "BattleResultBond",
                        &format!("牵绊升级截图保存失败，继续结算流程: {err}"),
                    ),
                }
            }

            // Always read and log the level. Previously this was only called
            // for the max-level stop setting, leaving ordinary level-up
            // overlays unobserved and unlogged.
            let read = match self
                .sidecar()
                .read_bond_level_up(None, false)
                .recoverable()?
            {
                Ok(result) if result.ok => Some(result),
                Ok(result) => {
                    let reason = result.reason.unwrap_or_else(|| "未知原因".into());
                    self.emit_warn(
                        "BattleResultBond",
                        &format!("牵绊等级读取失败，继续结算流程: {reason}"),
                    );
                    None
                }
                Err(err) => {
                    self.emit_warn(
                        "BattleResultBond",
                        &format!("牵绊等级读取失败，继续结算流程: {err}"),
                    );
                    None
                }
            };
            self.read_bond_overlay_columns()?;
            let full_namesake = self.bond_limit.full_namesake();
            let releases_bond_limit = read
                .as_ref()
                .is_some_and(|read| self.bond_limit.observe_level_up(read));
            match bond_result_stop_action(
                is_level_up_overlay,
                read.as_ref(),
                self.config.stop_on_bond_level_up,
                self.config.stop_on_bond_max_level,
                releases_bond_limit,
                full_namesake.is_some(),
            ) {
                BondResultStopAction::StopOnLevelUp => {
                    let level = read
                        .as_ref()
                        .and_then(|result| result.bond_level_after)
                        .map(|level| format!("至 {level}"))
                        .unwrap_or_default();
                    self.emit(
                        "BattleResultBond",
                        &format!("检测到牵绊等级提升{level}，自动停止"),
                    );
                    self.run.finish_with_reason(BattleStopReason::BondLevel);
                    return Ok(());
                }
                BondResultStopAction::StopOnMaxLevel => {
                    let message = match full_namesake {
                        Some(slot_index) => {
                            format!("检测到第 {} 位从者的牵绊已满级，自动停止", slot_index + 1)
                        }
                        None => {
                            let level = read
                                .as_ref()
                                .and_then(|result| result.bond_level_after)
                                .unwrap_or(10);
                            format!("检测到牵绊等级达到 {level}，自动停止")
                        }
                    };
                    self.emit("BattleResultBond", &message);
                    self.run.finish_with_reason(BattleStopReason::BondLevel);
                    return Ok(());
                }
                BondResultStopAction::Continue => {
                    if let Some(read) = &read {
                        self.warn_about_unread_namesake(read);
                    }
                }
            }

            if let Some(level) = read.and_then(|result| result.bond_level_after) {
                self.emit(
                    "BattleResultBond",
                    &format!("牵绊等级提升至 {level}，前往下一画面"),
                );
            } else {
                self.emit("BattleResultBond", "牵绊等级提升，前往下一画面");
            }
        } else {
            if !self.settlement.bond_handled {
                self.settlement.bond_handled = true;
                self.emit("BattleResultBond", "羁绊点数结算，前往下一画面");
            }
            if !self.read_bond_result_columns(&detected_label)?
                || self.stop_for_overlooked_full_bond()
            {
                return Ok(());
            }
        }

        self.tap_until_screen_label_changes(
            "BattleResultBond",
            &detected_label,
            BATTLE_RESULT_BOND_NEXT,
            BATTLE_RESULT_TAP_INTERVAL,
            BATTLE_RESULT_TAP_TIMEOUT,
        )?;
        Ok(())
    }

    /// Nothing but its own close button leaves this page, not even the generic
    /// popup skip.
    pub(crate) fn handle_battle_result_bond_ce(&mut self) -> AutomationResult<()> {
        self.emit("BattleResultBondCe", "获得牵绊礼装，关闭礼装页面");
        self.tap_until_screen_changes(
            "BattleResultBondCe",
            Screen::BattleResultBondCe,
            BATTLE_RESULT_BOND_CE_CLOSE,
            BATTLE_RESULT_TAP_INTERVAL,
            BATTLE_RESULT_TAP_TIMEOUT,
        )?;
        Ok(())
    }

    pub(crate) fn handle_battle_result_exp(&mut self) -> AutomationResult<()> {
        self.emit("BattleResultExp", "经验结算，前往下一画面");
        self.tap_until_screen_changes(
            "BattleResultExp",
            Screen::BattleResultExp,
            BATTLE_RESULT_EXP_NEXT,
            BATTLE_RESULT_TAP_INTERVAL,
            BATTLE_RESULT_TAP_TIMEOUT,
        )?;
        Ok(())
    }

    pub(crate) fn handle_battle_result_loot(&mut self) -> AutomationResult<()> {
        if !self.settlement.loot_handled {
            self.settlement.loot_handled = true;

            if self.config.auto_capture_battle_result_loot {
                match self.capture_battle_result_loot_screenshot().recoverable()? {
                    Ok(path) => self.emit(
                        "BattleResultLoot",
                        &format!("战利品截图已保存: {}", path.display()),
                    ),
                    Err(err) => self.emit_warn(
                        "BattleResultLoot",
                        &format!("战利品截图保存失败，继续结算流程: {err}"),
                    ),
                }
            }

            if self.config.stop_on_five_star_ce_drop {
                let target =
                    five_star_ce_drop_target_count(self.config.five_star_ce_drop_target_count);
                match self.count_visible_five_star_ce_drops().recoverable()? {
                    Ok(new_drops) => {
                        let (next_total, action) = five_star_ce_drop_stop_action(
                            self.statistics.five_star_ce_drop_count,
                            new_drops,
                            target,
                        );
                        self.statistics.five_star_ce_drop_count = next_total;
                        self.emit(
                            "BattleResultLoot",
                            &format!(
                                "本场检测到五星礼装掉落 {new_drops} 个，累计 {next_total}/{target}"
                            ),
                        );
                        if action == FiveStarCeDropStopAction::Stop {
                            self.emit(
                                "BattleResultLoot",
                                &format!("五星礼装掉落累计达到 {target} 个，自动停止"),
                            );
                            self.run
                                .finish_with_reason(BattleStopReason::CraftEssenceDrop);
                            return Ok(());
                        }
                    }
                    Err(err) => {
                        self.emit_warn(
                            "BattleResultLoot",
                            &format!("五星礼装掉落检测失败，继续结算流程: {err}"),
                        );
                    }
                }
            }

            self.emit("BattleResultLoot", "掉落结算，前往下一画面");
        } else {
            self.emit("BattleResultLoot", "掉落结算页仍未切换，重试点击");
        }

        // BattleResultLootEvent is intentionally mapped to the same public
        // Screen as BattleResultLoot. Keep the raw label here so an event
        // rewards page counts as a real transition, while a missed tap on
        // the current page gets retried instead of leaving the runner idle.
        let detected_label = self
            .sidecar()
            .detect_label_full(None)
            .recoverable()?
            .map(|(label, _score)| label)
            .unwrap_or_else(|_| Screen::BattleResultLoot.to_string());
        self.tap_until_screen_label_changes(
            "BattleResultLoot",
            &detected_label,
            BATTLE_RESULT_LOOT_NEXT,
            BATTLE_RESULT_TAP_INTERVAL,
            BATTLE_RESULT_TAP_TIMEOUT,
        )?;
        Ok(())
    }

    fn count_visible_five_star_ce_drops(&mut self) -> AutomationResult<u32> {
        let path = resolve_resource_image_path(&self.app_handle, FIVE_STAR_CE_TEMPLATE_FILE_NAME)
            .ok_or_else(|| {
            format!("未找到五星礼装星级模板: {FIVE_STAR_CE_TEMPLATE_FILE_NAME}")
        })?;

        let template_size = five_star_ce_template_size(self.frame_w, self.frame_h);
        let mut count = 0;
        for region in five_star_ce_drop_regions() {
            let found = self
                .sidecar()
                .find_region_with_template_crop(
                    None,
                    &path,
                    region,
                    FULL_TEMPLATE_CROP,
                    Some(template_size),
                    FIVE_STAR_CE_THRESHOLD,
                )?
                .is_some();
            if found {
                count += 1;
            }
        }
        Ok(count)
    }

    fn capture_battle_result_loot_screenshot(&mut self) -> AutomationResult<PathBuf> {
        let dir = battle_result_loot_screenshot_dir(&self.app_handle);
        std::fs::create_dir_all(&dir).context("创建战利品截图目录失败")?;
        let path = dir.join(battle_result_loot_screenshot_filename(
            std::time::SystemTime::now(),
            self.run.completed_runs(),
        ));
        let jpeg = self
            .sidecar()
            .get_frame_jpeg(LOOT_SCREENSHOT_WAIT_SECONDS)
            .context("获取视频帧失败")?;
        std::fs::write(&path, jpeg).context("写入截图失败")?;
        Ok(path)
    }

    fn capture_bond_level_up_screenshot(&mut self) -> AutomationResult<PathBuf> {
        let dir = bond_level_up_screenshot_dir(&self.app_handle);
        std::fs::create_dir_all(&dir).context("创建牵绊升级截图目录失败")?;
        let path = dir.join(bond_level_up_screenshot_filename(
            std::time::SystemTime::now(),
            self.run.completed_runs(),
        ));
        let jpeg = self
            .sidecar()
            .get_frame_jpeg(LOOT_SCREENSHOT_WAIT_SECONDS)
            .context("获取视频帧失败")?;
        std::fs::write(&path, jpeg).context("写入截图失败")?;
        Ok(path)
    }

    /// Handle the final result buttons independently of round accounting.
    pub(crate) fn handle_battle_result_continue(&mut self) -> AutomationResult<()> {
        if self.interlude.is_some() {
            let screen = "BattleResultContinue";
            self.emit(screen, "关闭战斗结算");
            if self.tap_until_screen_changes(
                screen,
                Screen::BattleResultContinue,
                BATTLE_RESULT_CONTINUE_STOP,
                BATTLE_RESULT_TAP_INTERVAL,
                BATTLE_RESULT_TAP_TIMEOUT,
            )? {
                self.finish_interlude_takeover_after_settlement();
            } else if !self.is_cancelled()
                && !matches!(*self.run.state.lock().unwrap(), RunnerState::Error { .. })
            {
                self.fail_action(screen, "关闭战斗结算", "请在游戏内手动关闭结算页".into());
            }
            return Ok(());
        }

        if self.settlement.continue_handled {
            self.emit("BattleResultContinue", "等待结算页切换…");
            thread::sleep(ACTION_DELAY);
            return Ok(());
        }
        self.settlement.continue_handled = true;

        if self.rank_up_quest_active() {
            self.record_quest_battle_completion();
            self.emit("BattleResultContinue", "结束当前强化关卡，返回任务列表");
            if !self.tap_at("BattleResultContinue", BATTLE_RESULT_CONTINUE_STOP) {
                return Ok(());
            }
            self.mark_rank_up_quest_return_pending();
            thread::sleep(ACTION_DELAY);
            return Ok(());
        }

        if self.advance_regular_quest(Screen::BattleResultContinue) {
            thread::sleep(ACTION_DELAY);
        }
        Ok(())
    }

    /// Returns true if the next quest can proceed with fresh battle and team state.
    pub(super) fn advance_regular_quest(&mut self, screen: Screen) -> bool {
        let run = self.run.clone();
        let next = run.next_battle_after_settlement(screen, self.config.repeat_mission, |repeat| {
            if repeat && self.bond_limit.release_pending() {
                self.emit(
                    "BattleResultContinue",
                    "从者羁绊已达上限，返回关卡列表后喂梦火",
                );
                self.bond_limit.begin_quest_return(self.now());
                self.tap_at("BattleResultContinue", BATTLE_RESULT_CONTINUE_STOP)
            } else if repeat {
                self.emit("BattleResultContinue", "继续重复任务");
                self.tap_at("BattleResultContinue", BATTLE_RESULT_CONTINUE_REPEAT)
            } else {
                self.emit(
                    "BattleResultContinue",
                    &format!("结束任务（已完成 {} 轮）", run.completed_runs()),
                );
                self.tap_at("BattleResultContinue", BATTLE_RESULT_CONTINUE_STOP)
            }
        });
        let Some(next) = next else {
            return false;
        };
        self.bond_limit.finish_round();
        self.team_changed = false;
        self.servants_placed.clear();
        self.last_attack_plan = None;
        self.battle = next;
        true
    }
}
