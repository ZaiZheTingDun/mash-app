//! Raises the bond cap of selected servants, one lantern at a time up to the
//! level chosen for each, and re-enters the same quest afterwards.
//!
//! "Repeat" on the result page skips TeamConfirm, so a servant that reached its
//! cap closes the results instead, reopens the last-played quest from the list
//! and is released from the servant detail page before the next start. The
//! detail page is the only authority on identity and level: every earlier hint
//! merely schedules that check, so a wrong hint costs a detour, never an item.

use super::*;
use crate::commands::catalog::{load_servant_metadata, servant_id_to_names_index};
use crate::screen::{BondColumn, BondColumnState, BondLimitPage};

const SCREEN: &str = "TeamConfirm";
const LIST_SCREEN: &str = "QuestList";
/// Portrait centers of the six TeamConfirm cards.
const PORTRAIT_X: [f64; 6] = [0.104, 0.260, 0.417, 0.584, 0.741, 0.897];
const PORTRAIT_Y: f64 = 0.389;
const PORTRAIT_PRESS_MS: u32 = 1200;
const RELEASE_BACK: Point = Point::new(0.073, 0.060);
const DETAIL_CLOSE: Point = Point::new(0.030, 0.057);
const BASE_BOND_CAP: u32 = 10;
/// The bond result page shows everyone but the support.
const RESULT_COLUMNS: u32 = 5;
const PAGE_POLL: Duration = Duration::from_millis(400);
/// Opening and leaving the release page passes through a black loading screen.
const PAGE_TIMEOUT: Duration = Duration::from_secs(20);
const DETAIL_OPEN_TIMEOUT: Duration = Duration::from_secs(5);
const DETAIL_CLOSE_TIMEOUT: Duration = Duration::from_secs(8);
/// A press right after the party page appears is swallowed by its transition.
const PARTY_SETTLE: Duration = Duration::from_millis(1200);
/// Includes the animation between the confirmation and the raised cap.
const RELEASE_TIMEOUT: Duration = Duration::from_secs(40);
const NAVIGATION_ATTEMPTS: u32 = 3;
const COLUMN_READ_ATTEMPTS: u32 = 3;
/// The artwork of a leveled-up servant slides in before its overlay opens.
const OVERLAY_OPEN_TIMEOUT: Duration = Duration::from_secs(2);

const LAST_PLAYED_TEMPLATE: &str = "quest/text_last_played";
const LAST_PLAYED_REGION: NormRect = NormRect {
    x: 0.30,
    y: 0.10,
    w: 0.65,
    h: 0.80,
};
const LAST_PLAYED_THRESHOLD: f64 = 0.8;
/// From the corner ribbon to the body of its quest card.
const LAST_PLAYED_CARD_OFFSET: (f64, f64) = (0.20, 0.06);
const RETURN_TIMEOUT: Duration = Duration::from_secs(60);
const RETURN_TAP_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BondLimitCheck {
    None,
    /// The run just started, so the cap and any earlier backlog are unknown.
    Initial,
    /// Settlement showed the servant at its cap.
    AtCap,
}

#[derive(Debug, Clone)]
struct BondLimitTarget {
    slot_index: u32,
    /// Position on the bond result page, which leaves the support out.
    column: u32,
    servant_id: u32,
    /// Bond cap the user wants. Nothing is spent once it is open.
    goal: u32,
    cap: Option<u32>,
    check: BondLimitCheck,
    /// The detail page contradicted this column once; stop trusting it.
    ignore_column: bool,
    /// What the column showed after the current battle.
    state: Option<BondColumnState>,
}

impl BondLimitTarget {
    fn reached_goal(&self) -> bool {
        self.cap.is_some_and(|cap| cap >= self.goal)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NamesakeHistory {
    Unknown,
    /// Still short of its cap after an earlier battle of this run.
    Gaining,
    /// At its cap after the battle following `Gaining`.
    Filled,
}

/// A position without a goal that the overlay may mean when it names a target:
/// a servant sharing the name, or whoever stands in a slot left empty in Mash.
#[derive(Debug, Clone)]
struct Namesake {
    slot_index: u32,
    column: u32,
    /// Mash knows the servant, so the column must be there.
    occupied: bool,
    round: BondColumn,
    history: NamesakeHistory,
}

struct QuestReturn {
    deadline: Instant,
    badge: Option<Point>,
    last_tap: Option<Instant>,
}

#[derive(Default)]
pub(crate) struct BondLimitRuntime {
    targets: Vec<BondLimitTarget>,
    /// Only tracked when the run stops at a full bond.
    namesakes: Vec<Namesake>,
    returning: Option<QuestReturn>,
}

/// Everyone in the catalog sharing a name with one of the targets.
fn namesakes_of(targets: &[BondLimitTarget]) -> HashSet<u32> {
    let Ok(names) = servant_id_to_names_index(Server::Cn) else {
        return HashSet::new();
    };
    let mut namesakes = HashSet::new();
    for target in targets {
        let Some(own) = names.get(&target.servant_id) else {
            continue;
        };
        namesakes.extend(
            names
                .iter()
                .filter(|(id, theirs)| {
                    **id != target.servant_id && theirs.iter().any(|name| own.contains(name))
                })
                .map(|(id, _)| *id),
        );
    }
    namesakes
}

impl BondLimitRuntime {
    pub(crate) fn new(config: &RunConfig, server: Server) -> Self {
        // Only the CN pages are recognized, and the special quest workflows
        // own their navigation between rounds.
        if server != Server::Cn || config.rank_up_quest.is_some() || config.interlude.is_some() {
            return Self::default();
        }
        let column = |slot_index: u32| {
            slot_index
                - u32::from(
                    config
                        .support_slot_index
                        .is_some_and(|support| support < slot_index),
                )
        };
        let targets: Vec<_> = config
            .servant_selections
            .iter()
            .filter(|slot| slot.slot_index < 6)
            .filter_map(|slot| Some((slot, slot.bond_limit_target?)))
            .map(|(slot, goal)| BondLimitTarget {
                slot_index: slot.slot_index,
                column: column(slot.slot_index),
                servant_id: slot.servant_id,
                goal,
                cap: None,
                check: BondLimitCheck::Initial,
                ignore_column: false,
                state: None,
            })
            .collect();
        let namesake_ids = if config.stop_on_bond_max_level {
            namesakes_of(&targets)
        } else {
            HashSet::new()
        };
        let namesakes = (0..6)
            .filter(|slot| !namesake_ids.is_empty() && config.support_slot_index != Some(*slot))
            .filter(|slot| column(*slot) < RESULT_COLUMNS)
            .filter_map(|slot_index| {
                let servant = config
                    .servant_selections
                    .iter()
                    .find(|slot| slot.slot_index == slot_index);
                let may_be_meant = servant.is_none_or(|servant| {
                    servant.bond_limit_target.is_none()
                        && namesake_ids.contains(&servant.servant_id)
                });
                may_be_meant.then(|| Namesake {
                    slot_index,
                    column: column(slot_index),
                    occupied: servant.is_some(),
                    round: BondColumn::default(),
                    history: NamesakeHistory::Unknown,
                })
            })
            .collect();
        Self {
            targets,
            namesakes,
            returning: None,
        }
    }

    /// Columns whose cap state can still change what happens next.
    fn columns_to_read(&self) -> Vec<u32> {
        self.targets
            .iter()
            .filter(|target| {
                target.check != BondLimitCheck::AtCap
                    && !target.ignore_column
                    && !target.reached_goal()
            })
            .map(|target| target.column)
            .chain(self.namesakes.iter().map(|namesake| namesake.column))
            .collect()
    }

    fn observe_columns(&mut self, columns: &[u32], reads: &[BondColumn]) {
        for (column, read) in columns.iter().zip(reads) {
            if let Some(target) = self.targets.iter_mut().find(|t| t.column == *column) {
                target.state = read.state.or(target.state);
                if read.state == Some(BondColumnState::Max) {
                    target.check = BondLimitCheck::AtCap;
                }
            }
            if let Some(namesake) = self.namesakes.iter_mut().find(|n| n.column == *column) {
                // The marks and totals appear one after another.
                if read.state == Some(BondColumnState::Max) || namesake.round.state.is_none() {
                    namesake.round.state = read.state;
                }
                namesake.round.leveled_up |= read.leveled_up;
                namesake.round.above_base_cap |= read.above_base_cap;
            }
        }
    }

    /// Whether every column was legible. A position left empty in Mash may be
    /// empty in the game too, so it does not hold up the settlement.
    fn columns_complete(&self, columns: &[u32], reads: &[BondColumn]) -> bool {
        reads.len() == columns.len()
            && reads.iter().any(|read| read.state.is_some())
            && columns.iter().zip(reads).all(|(column, read)| {
                read.state.is_some()
                    || self
                        .namesakes
                        .iter()
                        .any(|namesake| namesake.column == *column && !namesake.occupied)
            })
    }

    /// Position of a servant without a goal that reached level 10 or more in
    /// this battle, judged while a level-up overlay is up.
    pub(crate) fn full_namesake(&self) -> Option<u32> {
        self.namesakes
            .iter()
            .find(|namesake| {
                let at_cap = namesake.round.state == Some(BondColumnState::Max);
                // The artwork may cover the mark before it is complete, but a
                // servant that was short of its cap a battle ago leveled up too.
                let leveled_up = namesake.round.leveled_up
                    || (at_cap && namesake.history == NamesakeHistory::Gaining);
                leveled_up && (namesake.round.above_base_cap || at_cap)
            })
            .map(|namesake| namesake.slot_index)
    }

    /// Position of a servant without a goal whose bond filled up during this
    /// run without its level-up being noticed.
    fn overlooked_namesake(&self) -> Option<u32> {
        self.namesakes
            .iter()
            .find(|namesake| {
                namesake.round.state == Some(BondColumnState::Max)
                    && namesake.history == NamesakeHistory::Filled
            })
            .map(|namesake| namesake.slot_index)
    }

    /// Whether a servant without a goal shares the name on the overlay and its
    /// column could not be read, so a full bond may have gone unnoticed.
    fn unread_namesake(&self, read: &BondLevelUpReadResult) -> Option<u32> {
        let named_target = self
            .targets
            .iter()
            .any(|target| read.servant_collection_nos.contains(&target.servant_id));
        self.namesakes
            .iter()
            .find(|namesake| {
                named_target
                    && read.bond_level_after >= Some(BASE_BOND_CAP)
                    && namesake.occupied
                    && namesake.round.state.is_none()
            })
            .map(|namesake| namesake.slot_index)
    }

    /// Settle what this battle showed before the next one starts.
    pub(crate) fn finish_round(&mut self) {
        for target in &mut self.targets {
            target.state = None;
        }
        for namesake in &mut self.namesakes {
            let round = std::mem::take(&mut namesake.round);
            namesake.history = match (round.state, namesake.history) {
                (Some(BondColumnState::Gaining), _) => NamesakeHistory::Gaining,
                (Some(BondColumnState::Max), NamesakeHistory::Gaining) => NamesakeHistory::Filled,
                (_, history) => history,
            };
        }
    }

    /// The party can be changed by hand on its page, so earlier rounds no
    /// longer say anything about these positions.
    pub(crate) fn forget_namesakes(&mut self) {
        for namesake in &mut self.namesakes {
            namesake.round = BondColumn::default();
            namesake.history = NamesakeHistory::Unknown;
        }
    }

    /// Returns whether this level-up may belong to a servant with a lantern
    /// goal, which keeps farming at its cap instead of stopping the run. The
    /// overlay omits the class, so servants sharing the name are told apart by
    /// their columns: see `full_namesake`.
    pub(crate) fn observe_level_up(&mut self, read: &BondLevelUpReadResult) -> bool {
        let Some(level) = read.bond_level_after else {
            return false;
        };
        let named = if read.servant_collection_nos.is_empty() {
            read.servant_collection_no.as_slice()
        } else {
            read.servant_collection_nos.as_slice()
        };
        let mut selected = false;
        for target in &mut self.targets {
            let at_cap = if named.is_empty() {
                // The name row can still be animating. A level equal to a known
                // cap is enough to schedule the detail check.
                target.cap == Some(level)
            } else if !named.contains(&target.servant_id) {
                false
            } else {
                selected = true;
                if named.len() == 1 && level >= target.goal {
                    // The cap is never below the level, so this also settles a
                    // goal opened before the run.
                    target.cap = target.cap.max(Some(level));
                }
                let namesake_leveled_up = named.len() > 1
                    && !target.ignore_column
                    && target.state == Some(BondColumnState::Gaining);
                !namesake_leveled_up && level >= target.cap.unwrap_or(BASE_BOND_CAP)
            };
            if at_cap {
                selected = true;
                if !target.reached_goal() {
                    target.check = BondLimitCheck::AtCap;
                }
            }
        }
        selected
    }

    /// Whether the next round must pass through TeamConfirm.
    pub(crate) fn release_pending(&self) -> bool {
        self.targets
            .iter()
            .any(|target| target.check == BondLimitCheck::AtCap)
    }

    fn next_check(&self) -> Option<BondLimitTarget> {
        self.targets
            .iter()
            .find(|target| target.check != BondLimitCheck::None)
            .cloned()
    }

    fn resolve(&mut self, slot_index: u32, cap: Option<u32>, below_cap: bool) {
        if let Some(target) = self.targets.iter_mut().find(|t| t.slot_index == slot_index) {
            target.ignore_column |= below_cap && target.check == BondLimitCheck::AtCap;
            target.check = BondLimitCheck::None;
            target.cap = cap.or(target.cap);
        }
    }

    pub(crate) fn begin_quest_return(&mut self, now: Instant) {
        self.returning = Some(QuestReturn {
            deadline: now + RETURN_TIMEOUT,
            badge: None,
            last_tap: Some(now),
        });
    }
}

/// What the detail page allows for a servant that is due for a check.
#[derive(Debug, PartialEq, Eq)]
enum DetailDecision {
    ReachedGoal,
    BelowCap,
    OpenRelease,
    Unavailable(&'static str),
}

fn detail_decision(page: &BondLimitPage, goal: u32) -> Option<DetailDecision> {
    let (level, cap) = (page.level?, page.cap?);
    Some(if cap >= goal {
        DetailDecision::ReachedGoal
    } else if level < cap {
        DetailDecision::BelowCap
    } else if page.button.is_some() {
        DetailDecision::OpenRelease
    } else {
        DetailDecision::Unavailable("当前无法开放羁绊上限")
    })
}

/// Why the lantern must not be spent on the page as read, if any.
fn release_blocker(page: &BondLimitPage, cap: u32) -> Option<&'static str> {
    let expected = page.level == Some(cap)
        && page.cap == Some(cap)
        && page.next_cap == Some(cap + 1)
        && page.required == Some(1)
        && page.button.is_some();
    let (Some(owned), Some(qp_owned), Some(qp_required)) =
        (page.owned, page.qp_owned, page.qp_required)
    else {
        return Some("开放页内容无法确认");
    };
    if !expected {
        Some("开放页内容无法确认")
    } else if owned < 1 {
        Some("梦火不足")
    } else if qp_owned < qp_required {
        Some("量子不足")
    } else {
        None
    }
}

impl Runner {
    /// Read the result columns, again behind the level-up overlay: the marks on
    /// the page may appear later than its totals.
    /// Read the columns behind the level-up overlay, where the marks still show.
    pub(crate) fn read_bond_overlay_columns(&mut self) -> AutomationResult<()> {
        if self.bond_limit.namesakes.is_empty() {
            return Ok(());
        }
        let columns = self.bond_limit.columns_to_read();
        match self
            .sidecar()
            .read_bond_columns(&columns, true)
            .recoverable()?
        {
            Ok(reads) => self.bond_limit.observe_columns(&columns, &reads),
            Err(error) => self.warn_about_unread_columns(&error),
        }
        Ok(())
    }

    /// Read the columns of the bond result page. Returns whether the page is
    /// still up: a level-up opens its overlay by itself in the meantime, and a
    /// tap meant for the page would close that overlay unread.
    pub(crate) fn read_bond_result_columns(&mut self, page: &str) -> AutomationResult<bool> {
        let columns = self.bond_limit.columns_to_read();
        if columns.is_empty() {
            return Ok(true);
        }
        for attempt in 1..=COLUMN_READ_ATTEMPTS {
            match self
                .sidecar()
                .read_bond_columns(&columns, false)
                .recoverable()?
            {
                Ok(reads) => {
                    self.bond_limit.observe_columns(&columns, &reads);
                    let page_left = self.bond_page_left(page)?;
                    if page_left || self.bond_limit.columns_complete(&columns, &reads) {
                        return Ok(!page_left);
                    }
                }
                Err(error) => {
                    self.warn_about_unread_columns(&error);
                    return Ok(!self.bond_page_left(page)?);
                }
            }
            if attempt < COLUMN_READ_ATTEMPTS && !self.is_cancelled() {
                thread::sleep(PAGE_POLL);
            }
        }
        self.emit_debug("BattleResultBond", "部分从者的羁绊上限状态未读出");
        Ok(true)
    }

    /// Waits for the overlay once the artwork of a level-up covers `page`.
    fn bond_page_left(&mut self, page: &str) -> AutomationResult<bool> {
        let deadline = self.now() + OVERLAY_OPEN_TIMEOUT;
        loop {
            let label = self
                .sidecar()
                .detect_label_full(None)
                .recoverable()?
                .map(|(label, _)| label)
                .unwrap_or_else(|_| page.to_string());
            let covered = label == Screen::Unknown.to_string();
            if !covered || self.is_cancelled() || self.now() >= deadline {
                return Ok(label != page);
            }
            thread::sleep(PAGE_POLL);
        }
    }

    fn warn_about_unread_columns(&self, error: &impl std::fmt::Display) {
        self.emit_warn(
            "BattleResultBond",
            &format!("羁绊上限读取失败，继续结算流程: {error}"),
        );
    }

    /// Stop when a servant without a goal filled its bond in an earlier battle
    /// but the level-up went unnoticed.
    pub(crate) fn stop_for_overlooked_full_bond(&mut self) -> bool {
        let Some(slot_index) = self.bond_limit.overlooked_namesake() else {
            return false;
        };
        self.emit(
            "BattleResultBond",
            &format!("第 {} 位从者的牵绊已满级，自动停止", slot_index + 1),
        );
        self.run.finish_with_reason(BattleStopReason::BondLevel);
        true
    }

    pub(crate) fn warn_about_unread_namesake(&self, read: &BondLevelUpReadResult) {
        if let Some(slot_index) = self.bond_limit.unread_namesake(read) {
            self.emit_warn(
                "BattleResultBond",
                &format!(
                    "未能读出第 {} 位同名从者的牵绊状态，暂不停止",
                    slot_index + 1
                ),
            );
        }
    }

    /// Check every due servant and release its cap before the quest starts.
    /// Returns false when the run stopped or was cancelled on the way.
    pub(crate) fn release_due_bond_limits(&mut self) -> AutomationResult<bool> {
        while let Some(target) = self.bond_limit.next_check() {
            let name = load_servant_metadata(&self.app_handle, target.servant_id, self.server)
                .map(|meta| meta.name)
                .unwrap_or_else(|_| format!("第 {} 位从者", target.slot_index + 1));
            self.emit(SCREEN, &format!("检查 {name} 的羁绊上限"));
            let Some(page) = self.open_bond_detail(&target, &name)? else {
                return Ok(false);
            };
            if !page.servant_matched {
                let message = format!(
                    "第 {} 位从者与编队不符，未对 {name} 使用梦火",
                    target.slot_index + 1
                );
                if target.check == BondLimitCheck::AtCap {
                    self.stop_for_bond_limit(&message);
                    return Ok(false);
                }
                self.emit_warn(SCREEN, &message);
                self.bond_limit.resolve(target.slot_index, None, false);
            } else {
                match detail_decision(&page, target.goal) {
                    Some(DetailDecision::ReachedGoal) => {
                        let cap = page.cap.unwrap_or_default();
                        self.emit(
                            SCREEN,
                            &format!("{name} 羁绊上限 {cap}，已达到目标 {}", target.goal),
                        );
                        self.bond_limit.resolve(target.slot_index, page.cap, false);
                    }
                    Some(DetailDecision::BelowCap) => {
                        self.emit(
                            SCREEN,
                            &format!(
                                "{name} 羁绊 {}/{}，未到上限",
                                page.level.unwrap_or_default(),
                                page.cap.unwrap_or_default()
                            ),
                        );
                        self.bond_limit.resolve(target.slot_index, page.cap, true);
                    }
                    Some(DetailDecision::OpenRelease) => {
                        let cap = page.cap.unwrap_or_default();
                        if !self.release_bond_limit(&target, &name, cap)? {
                            return Ok(false);
                        }
                        self.bond_limit
                            .resolve(target.slot_index, Some(cap + 1), false);
                    }
                    Some(DetailDecision::Unavailable(reason)) => {
                        self.stop_for_bond_limit(&format!("{name}：{reason}"));
                        return Ok(false);
                    }
                    None => {
                        self.fail_bond_limit(&name, "羁绊等级无法识别");
                        return Ok(false);
                    }
                }
            }
            if !self.close_bond_detail(&name)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn open_bond_detail(
        &mut self,
        target: &BondLimitTarget,
        name: &str,
    ) -> AutomationResult<Option<BondLimitPage>> {
        let portrait = Point::new(PORTRAIT_X[target.slot_index as usize], PORTRAIT_Y);
        for _ in 0..NAVIGATION_ATTEMPTS {
            // Only press the party page itself: after a slow read the detail
            // page may already be open underneath the same coordinates.
            thread::sleep(PARTY_SETTLE);
            let on_party = matches!(
                self.sidecar().detect(None).recoverable()?,
                Ok(Screen::TeamConfirm)
            );
            if self.is_cancelled()
                || (on_party && !self.press_at(SCREEN, portrait, PORTRAIT_PRESS_MS))
            {
                return Ok(None);
            }
            let page = self.wait_for_bond_page(target.servant_id, DETAIL_OPEN_TIMEOUT, |page| {
                page.page == "detail" && page.level.is_some()
            })?;
            if page.is_some() || self.is_cancelled() {
                return Ok(page);
            }
        }
        self.fail_bond_limit(name, "未能打开或识别从者详情");
        Ok(None)
    }

    fn close_bond_detail(&mut self, name: &str) -> AutomationResult<bool> {
        for _ in 0..NAVIGATION_ATTEMPTS {
            if self.is_cancelled() || !self.tap_at(SCREEN, DETAIL_CLOSE) {
                return Ok(false);
            }
            let deadline = self.now() + DETAIL_CLOSE_TIMEOUT;
            while self.now() < deadline && !self.is_cancelled() {
                thread::sleep(PAGE_POLL);
                if matches!(
                    self.sidecar().detect(None).recoverable()?,
                    Ok(Screen::TeamConfirm)
                ) {
                    return Ok(true);
                }
            }
        }
        if !self.is_cancelled() {
            self.fail_bond_limit(name, "未能返回队伍确认页");
        }
        Ok(false)
    }

    /// Poll until `accept` sees the same page contents twice in a row.
    fn wait_for_bond_page(
        &mut self,
        servant_id: u32,
        timeout: Duration,
        accept: impl Fn(&BondLimitPage) -> bool,
    ) -> AutomationResult<Option<BondLimitPage>> {
        let deadline = self.now() + timeout;
        let mut previous: Option<BondLimitPage> = None;
        while self.now() < deadline {
            self.run.control.wait_for_stop(PAGE_POLL)?;
            let reading = self
                .sidecar()
                .read_bond_limit_page(None, servant_id)
                .recoverable()?;
            self.check_stop()?;
            match reading {
                Ok(page) if accept(&page) => {
                    if previous
                        .as_ref()
                        .is_some_and(|seen| seen.same_contents(&page))
                    {
                        return Ok(Some(page));
                    }
                    previous = Some(page);
                }
                Ok(_) => previous = None,
                Err(error) => {
                    self.emit_debug(SCREEN, &format!("羁绊上限页面读取失败: {error}"));
                    previous = None;
                }
            }
        }
        // A cancelled read must never fall back to an earlier incomplete page.
        self.check_stop()?;
        Ok(None)
    }

    fn release_bond_limit(
        &mut self,
        target: &BondLimitTarget,
        name: &str,
        cap: u32,
    ) -> AutomationResult<bool> {
        let Some(page) = self.open_release_page(target, name)? else {
            return Ok(false);
        };
        if let Some(reason) = release_blocker(&page, cap) {
            self.stop_for_bond_limit(&format!("{name}：{reason}"));
            return Ok(false);
        }
        self.emit(
            SCREEN,
            &format!(
                "{name} 使用 1 个梦火，羁绊上限 {cap} → {}（持有 {}）",
                cap + 1,
                page.owned.unwrap_or_default()
            ),
        );
        self.confirm_bond_release(target, name, cap, &page)
    }

    fn open_release_page(
        &mut self,
        target: &BondLimitTarget,
        name: &str,
    ) -> AutomationResult<Option<BondLimitPage>> {
        for _ in 0..NAVIGATION_ATTEMPTS {
            // Re-read the button each time: a late tap must not land on a page
            // that has already changed.
            let detail = self.wait_for_bond_page(target.servant_id, PAGE_TIMEOUT, |page| {
                page.page == "release" || (page.page == "detail" && page.button.is_some())
            })?;
            match detail {
                Some(page) if page.page == "release" => {
                    // The first frames can miss single values.
                    let complete =
                        self.wait_for_bond_page(target.servant_id, DETAIL_OPEN_TIMEOUT, |page| {
                            page.page == "release" && page.is_complete_release()
                        })?;
                    return Ok(Some(complete.unwrap_or(page)));
                }
                Some(BondLimitPage {
                    button: Some(button),
                    ..
                }) => {
                    if !self.tap_at(SCREEN, button) {
                        return Ok(None);
                    }
                    self.wait_for_bond_page(target.servant_id, PAGE_TIMEOUT, |page| {
                        page.page == "release"
                    })?;
                }
                _ => break,
            }
        }
        if !self.is_cancelled() {
            self.fail_bond_limit(name, "未能打开牵绊上限开放页");
        }
        Ok(None)
    }

    /// Open the confirmation and accept it. Reopening is free, but the accept
    /// button is tapped a single time: an unclear result stops the run instead
    /// of risking a second lantern.
    fn confirm_bond_release(
        &mut self,
        target: &BondLimitTarget,
        name: &str,
        cap: u32,
        release: &BondLimitPage,
    ) -> AutomationResult<bool> {
        let Some(accept) = self.open_release_confirmation(target, release)? else {
            if !self.is_cancelled() {
                self.fail_bond_limit(name, "未识别到开放确认框，未使用梦火");
            }
            return Ok(false);
        };
        if self.is_cancelled() || !self.tap_at(SCREEN, accept) {
            return Ok(false);
        }
        let mut raised = None;
        for _ in 0..NAVIGATION_ATTEMPTS {
            raised = self.wait_for_bond_page(target.servant_id, RELEASE_TIMEOUT, |page| {
                page.cap == Some(cap + 1)
            })?;
            // The animation ends on a page that only waits for a tap.
            match raised.as_ref().filter(|page| page.page == "result") {
                Some(BondLimitPage {
                    button: Some(prompt),
                    ..
                }) => {
                    if self.is_cancelled() || !self.tap_at(SCREEN, *prompt) {
                        return Ok(false);
                    }
                }
                _ => break,
            }
        }
        let Some(raised) = raised else {
            if !self.is_cancelled() {
                self.fail_bond_limit(name, "已确认开放，但未能核对结果，请在游戏内检查");
            }
            return Ok(false);
        };
        self.emit(SCREEN, &format!("{name} 羁绊上限已开放至 {}", cap + 1));
        if raised.page == "release" {
            return self.return_to_bond_detail(target, name);
        }
        Ok(true)
    }

    fn open_release_confirmation(
        &mut self,
        target: &BondLimitTarget,
        release: &BondLimitPage,
    ) -> AutomationResult<Option<Point>> {
        for _ in 0..NAVIGATION_ATTEMPTS {
            let Some(open) = release.button else {
                break;
            };
            if self.is_cancelled() || !self.tap_at(SCREEN, open) {
                return Ok(None);
            }
            let page = self.wait_for_bond_page(target.servant_id, DETAIL_OPEN_TIMEOUT, |page| {
                page.page == "confirm"
                    && page.qp_required == release.qp_required
                    && page.button.is_some()
            })?;
            if let Some(page) = page {
                return Ok(page.button);
            }
            // Tap again only when the page is plainly still waiting for it.
            let waiting =
                self.wait_for_bond_page(target.servant_id, DETAIL_OPEN_TIMEOUT, |page| {
                    page.page == "release" && page.same_contents(release)
                })?;
            if waiting.is_none() {
                break;
            }
        }
        Ok(None)
    }

    fn return_to_bond_detail(
        &mut self,
        target: &BondLimitTarget,
        name: &str,
    ) -> AutomationResult<bool> {
        for _ in 0..NAVIGATION_ATTEMPTS {
            if self.is_cancelled() || !self.tap_at(SCREEN, RELEASE_BACK) {
                return Ok(false);
            }
            let page = self.wait_for_bond_page(target.servant_id, PAGE_TIMEOUT, |page| {
                page.page == "detail"
            })?;
            if page.is_some() {
                return Ok(true);
            }
        }
        if !self.is_cancelled() {
            self.fail_bond_limit(name, "未能返回从者详情");
        }
        Ok(false)
    }

    /// Drive the quest list between closing the results and the support list.
    /// Returns true when this observation was consumed.
    pub(crate) fn handle_quest_return(&mut self, screen: Screen) -> AutomationResult<bool> {
        let Some(mut state) = self.bond_limit.returning.take() else {
            return Ok(false);
        };
        let now = self.now();
        match screen {
            Screen::Unknown => {}
            Screen::BattleResultContinue => {
                if state
                    .last_tap
                    .is_none_or(|tap| now.duration_since(tap) >= RETURN_TAP_INTERVAL)
                {
                    self.tap_at("BattleResultContinue", BATTLE_RESULT_CONTINUE_STOP);
                    state.last_tap = Some(now);
                }
                self.bond_limit.returning = Some(state);
                return Ok(true);
            }
            // The next round is reachable from here through the ordinary flow.
            Screen::SupportSelect | Screen::TeamConfirm | Screen::Battle | Screen::Attack => {
                return Ok(false)
            }
            // Recovery may drop back to the list, and a leftover result frame
            // is not an arrival either. Their ordinary handlers still apply.
            _ => {
                state.deadline = now + RETURN_TIMEOUT;
                self.bond_limit.returning = Some(state);
                return Ok(false);
            }
        }

        if now >= state.deadline {
            self.save_recognition_failure("未找到上次执行的关卡");
            self.stop_for_bond_limit("未找到「上次执行」的关卡，请手动进入关卡后重新开始");
            return Ok(true);
        }
        let badge = self
            .sidecar()
            .find_element_with_reference_width(
                None,
                LAST_PLAYED_TEMPLATE,
                LAST_PLAYED_REGION,
                LAST_PLAYED_THRESHOLD,
                1920.0,
            )
            .recoverable()?
            .unwrap_or(None);
        let settled = matches!((state.badge, badge), (Some(a), Some(b))
            if (a.x - b.x).abs() < 0.005 && (a.y - b.y).abs() < 0.005);
        state.badge = badge;
        if settled
            && state
                .last_tap
                .is_none_or(|tap| now.duration_since(tap) >= RETURN_TAP_INTERVAL)
        {
            let badge = badge.expect("settled badge");
            self.emit(LIST_SCREEN, "重新进入上次执行的关卡");
            let card = Point::new(
                (badge.x + LAST_PLAYED_CARD_OFFSET.0).min(0.95),
                badge.y + LAST_PLAYED_CARD_OFFSET.1,
            );
            self.tap_at(LIST_SCREEN, card);
            state.last_tap = Some(self.now());
            state.badge = None;
        }
        self.bond_limit.returning = Some(state);
        Ok(true)
    }

    fn stop_for_bond_limit(&mut self, message: &str) {
        self.emit_warn(SCREEN, &format!("{message}，已停止"));
        self.run
            .finish_with_reason(BattleStopReason::BondLimit(message.into()));
    }

    fn fail_bond_limit(&mut self, name: &str, reason: &str) {
        self.fail_action(SCREEN, &format!("为 {name} 喂梦火"), reason.into());
        self.save_recognition_failure(reason);
    }
}

#[cfg(test)]
mod tests;
