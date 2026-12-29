use super::*;
use crate::screen::{InterludeIdentity, InterludeRow, InterludeRowKind, InterludeRows};

const SCROLL_UPPER: Point = Point::new(0.77, 0.31);
const SCROLL_LOWER: Point = Point::new(0.77, 0.78);
const MAP_ROWS_LOAD_POLLS: u32 = 3;
const LIST_RETURN_RETRY_POLLS: u32 = 4;
const QUEST_ENTRY_RETRY_INTERVAL: Duration = Duration::from_secs(1);
const BATCH_START_GUIDANCE: &str = "请从幕间物语总列表启动批量执行";

#[derive(Debug, Clone, Copy)]
enum InterludePhase {
    Starting,
    CurrentBattle {
        battle_seen: bool,
        result_seen: bool,
    },
    List,
    OpeningMap,
    LoadingMapRows,
    Map,
    Quest,
    ReturningToList,
}

#[derive(Debug, PartialEq, Eq)]
enum BattleTakeoverAction {
    Continue,
    Finish,
    GuideToList,
}

#[derive(Debug, PartialEq, Eq)]
enum MapReturnAction {
    Wait,
    RetryReturn,
    ContinueQuest,
}

#[derive(Debug, PartialEq, Eq)]
enum InterludeWait {
    Pending,
    TimedOut,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnlockSample {
    Candidate,
    Confirmed,
    Unrecognized,
}

impl UnlockSample {
    fn from_matches(notice: bool, button: bool) -> Option<Self> {
        match (notice, button) {
            (true, true) => Some(Self::Confirmed),
            (false, false) => None,
            _ => Some(Self::Candidate),
        }
    }

    fn save(self, app_data: &Path, frame: &Path) -> std::io::Result<PathBuf> {
        let name = match self {
            Self::Candidate => "candidate",
            Self::Confirmed => "confirmed",
            Self::Unrecognized => "unrecognized",
        };
        let dir = app_data.join("debug/interlude/cn-unlock-notices");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{name}-{}.png", uuid::Uuid::new_v4()));
        std::fs::copy(frame, &path)?;
        Ok(path)
    }
}

#[derive(Default)]
struct UnlockSamples {
    candidate_recorded: bool,
    confirmed_recorded: bool,
}

impl UnlockSamples {
    fn should_save(&mut self, sample: UnlockSample) -> bool {
        match sample {
            UnlockSample::Candidate => !std::mem::replace(&mut self.candidate_recorded, true),
            UnlockSample::Confirmed => !std::mem::replace(&mut self.confirmed_recorded, true),
            UnlockSample::Unrecognized => true,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct QuestEntryRetry {
    screen: Screen,
    due_at: Instant,
}

#[derive(Debug, Clone, Copy)]
struct Attempt {
    before: u8,
    entry_retry: Option<QuestEntryRetry>,
    start_confirmed: bool,
    story_seen: bool,
    battle_seen: bool,
    result_seen: bool,
    quest_cleared: bool,
}

impl Attempt {
    fn new(before: u8) -> Self {
        Self {
            before,
            entry_retry: None,
            start_confirmed: false,
            story_seen: false,
            battle_seen: false,
            result_seen: false,
            quest_cleared: false,
        }
    }

    fn schedule_entry_retry(&mut self, screen: Screen, now: Instant) {
        self.entry_retry = Some(QuestEntryRetry {
            screen,
            due_at: now + QUEST_ENTRY_RETRY_INTERVAL,
        });
    }

    fn entry_retry_due(self, screen: Screen, now: Instant) -> bool {
        self.entry_retry
            .is_some_and(|retry| retry.screen == screen && now >= retry.due_at)
    }

    fn observe_entry_screen(&mut self, screen: Screen) {
        if !matches!(
            screen,
            Screen::InterludeList | Screen::InterludeMap | Screen::Unknown
        ) {
            self.entry_retry = None;
        }
    }

    fn entry_retry_row(
        self,
        rows: &[InterludeRow],
        identity: InterludeIdentity,
    ) -> Option<&InterludeRow> {
        unique_target(rows, identity).filter(|row| {
            row.kind == InterludeRowKind::Quest
                && row.actionable
                && !row.restricted
                && row.progress == Some(self.before)
        })
    }

    fn can_verify_progress(self) -> bool {
        self.result_seen || (self.story_seen && !self.battle_seen)
    }

    fn progressed(self, current: Option<u8>) -> bool {
        self.can_verify_progress() && current.is_some_and(|value| value > self.before)
    }

    fn completed_battle(self) -> bool {
        self.result_seen || (self.quest_cleared && self.battle_seen)
    }

    fn can_continue_unclassified_settlement(self) -> bool {
        self.result_seen || self.quest_cleared
    }

    fn can_probe_localized_completion(self, server: Server) -> bool {
        server == Server::Cn && (self.can_verify_progress() || self.quest_cleared)
    }
}

pub(crate) struct InterludeRuntime {
    config: InterludeWorkflowConfig,
    phase: InterludePhase,
    active: Option<InterludeIdentity>,
    attempt: Option<Attempt>,
    skipped: Vec<InterludeIdentity>,
    seek_top: bool,
    scanned_from_top: bool,
    empty_map_checked: bool,
    last_row: Option<InterludeRow>,
    waited: u32,
    scroll_page: Vec<(InterludeIdentity, i32)>,
    unchanged_swipes: u32,
    skip_confirm_sent: bool,
    ap_recovery_before: Option<BattleRunApRecoveryUsage>,
    unlock_samples: UnlockSamples,
}

impl InterludeRuntime {
    pub(crate) fn new(config: InterludeWorkflowConfig) -> Self {
        Self {
            config,
            phase: InterludePhase::Starting,
            active: None,
            attempt: None,
            skipped: Vec::new(),
            seek_top: matches!(config, InterludeWorkflowConfig::All),
            scanned_from_top: false,
            empty_map_checked: false,
            last_row: None,
            waited: 0,
            scroll_page: Vec::new(),
            unchanged_swipes: 0,
            skip_confirm_sent: false,
            ap_recovery_before: None,
            unlock_samples: UnlockSamples::default(),
        }
    }

    fn transition(&mut self, phase: InterludePhase) {
        self.phase = phase;
        self.last_row = None;
        self.waited = 0;
        self.scroll_page.clear();
        self.unchanged_swipes = 0;
    }

    fn start_at(&mut self, screen: Screen) -> bool {
        let phase = match (self.config, screen) {
            (_, Screen::InterludeList) => InterludePhase::List,
            (InterludeWorkflowConfig::Single(identity), Screen::InterludeMap) => {
                self.active = Some(identity);
                InterludePhase::Map
            }
            (InterludeWorkflowConfig::All, screen) if is_battle_takeover_entry(screen) => {
                InterludePhase::CurrentBattle {
                    battle_seen: false,
                    result_seen: false,
                }
            }
            _ => return false,
        };
        self.transition(phase);
        true
    }

    pub(super) fn is_battle_takeover(&self) -> bool {
        matches!(self.phase, InterludePhase::CurrentBattle { .. })
    }

    fn observe_battle_takeover(&mut self, screen: Screen) -> Option<BattleTakeoverAction> {
        let InterludePhase::CurrentBattle {
            battle_seen,
            result_seen,
        } = &mut self.phase
        else {
            return None;
        };

        let action = if is_battle_result_screen(screen) {
            *result_seen |= proves_battle_settlement(screen);
            BattleTakeoverAction::Continue
        } else if screen == Screen::Unknown {
            BattleTakeoverAction::Continue
        } else if *result_seen || (*battle_seen && screen == Screen::InterludeCompletion) {
            BattleTakeoverAction::Finish
        } else if is_battle_takeover_entry(screen)
            || matches!(
                screen,
                Screen::Attack | Screen::ServantSelect | Screen::APRecovery
            )
        {
            *battle_seen |= matches!(screen, Screen::Battle | Screen::Attack);
            BattleTakeoverAction::Continue
        } else {
            BattleTakeoverAction::GuideToList
        };
        Some(action)
    }

    fn start_guidance(&self) -> &'static str {
        match self.config {
            InterludeWorkflowConfig::All => BATCH_START_GUIDANCE,
            InterludeWorkflowConfig::Single(_) => "请从幕间物语总列表或所选关卡所在地图启动",
        }
    }

    pub(super) fn pending_start_guidance(&self) -> Option<&'static str> {
        matches!(self.phase, InterludePhase::Starting).then(|| self.start_guidance())
    }

    fn stable(&mut self, row: &InterludeRow) -> bool {
        let stable = self.last_row.as_ref().is_some_and(|previous| {
            same_interlude(previous.identity, row.identity)
                && (previous.region.y - row.region.y).abs() < 0.005
                && previous.progress == row.progress
                && previous.kind == row.kind
                && previous.actionable == row.actionable
                && previous.restricted == row.restricted
        });
        self.last_row = Some(row.clone());
        stable
    }

    fn selected_target(&self) -> Option<InterludeIdentity> {
        self.active.or(match self.config {
            InterludeWorkflowConfig::Single(identity) => Some(identity),
            InterludeWorkflowConfig::All => None,
        })
    }

    fn poll_wait(&mut self, run: &BattleRunHandle, limit: u32) -> InterludeWait {
        // A refused tap can mean stop or an already reported touch failure.
        // Leave either outcome to the main loop, without counting or retrying.
        let failed = matches!(*run.state.lock().unwrap(), RunnerState::Error { .. });
        if failed || run.control.is_cancelled() {
            return InterludeWait::Stopped;
        }
        self.waited += 1;
        if self.waited >= limit {
            InterludeWait::TimedOut
        } else {
            InterludeWait::Pending
        }
    }

    fn wait_for_map_rows(&self, view: &InterludeRows) -> bool {
        matches!(self.phase, InterludePhase::LoadingMapRows)
            && self.waited < MAP_ROWS_LOAD_POLLS
            && self
                .active
                .and_then(|identity| unique_target(&view.rows, identity))
                .is_none()
    }

    fn retry_list_return_due(&self) -> bool {
        self.waited > 0 && self.waited % LIST_RETURN_RETRY_POLLS == 0
    }

    fn check_map_return(&mut self, view: &InterludeRows) -> MapReturnAction {
        if self.empty_map_checked {
            if let Some(row) = self
                .active
                .and_then(|identity| unique_target(&view.rows, identity))
            {
                if self.stable(row) && self.waited >= LIST_RETURN_RETRY_POLLS {
                    self.empty_map_checked = false;
                    self.transition(InterludePhase::Map);
                    return MapReturnAction::ContinueQuest;
                }
                return MapReturnAction::Wait;
            }
            self.last_row = None;
        }
        if self.retry_list_return_due() {
            MapReturnAction::RetryReturn
        } else {
            MapReturnAction::Wait
        }
    }

    fn start_list_scan(&mut self, finished: Option<InterludeIdentity>) {
        self.skipped.extend(finished);
        self.active = None;
        self.attempt = None;
        self.unlock_samples = UnlockSamples::default();
        self.empty_map_checked = false;
        self.seek_top = true;
        self.scanned_from_top = false;
        self.transition(InterludePhase::List);
    }

    fn list_candidate<'a>(&self, rows: &'a [InterludeRow]) -> Option<&'a InterludeRow> {
        if let Some(identity) = self.selected_target() {
            return unique_target(rows, identity);
        }
        rows.iter().find(|row| {
            row.actionable
                && !row.restricted
                && !self
                    .skipped
                    .iter()
                    .any(|identity| same_interlude(*identity, row.identity))
        })
    }
}

fn signature_distance(left: [u32; 4], right: [u32; 4]) -> u32 {
    left.into_iter()
        .zip(right)
        .map(|(a, b)| (a ^ b).count_ones())
        .sum()
}

fn same_interlude(left: InterludeIdentity, right: InterludeIdentity) -> bool {
    signature_distance(left.portrait, right.portrait) <= 20
        && signature_distance(left.title, right.title) <= 23
}

fn unique_target(rows: &[InterludeRow], target: InterludeIdentity) -> Option<&InterludeRow> {
    let mut candidates = rows
        .iter()
        .filter(|row| same_interlude(row.identity, target));
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

fn is_battle_takeover_entry(screen: Screen) -> bool {
    matches!(
        screen,
        Screen::SupportSelect
            | Screen::TeamConfirm
            | Screen::TeamChange
            | Screen::OwnedGrandCePopup
            | Screen::Battle
    ) || is_battle_result_screen(screen)
}

impl Runner {
    pub(crate) fn handle_interlude_screen(&mut self, screen: Screen) -> AutomationResult<bool> {
        let Some(mut runtime) = self.interlude.take() else {
            return Ok(false);
        };
        let result = self.route_interlude_screen(&mut runtime, screen);
        self.interlude = Some(runtime);
        result
    }

    fn route_interlude_screen(
        &mut self,
        runtime: &mut InterludeRuntime,
        screen: Screen,
    ) -> AutomationResult<bool> {
        if matches!(runtime.phase, InterludePhase::Starting)
            && !matches!(screen, Screen::InterludeList | Screen::InterludeMap)
        {
            if screen == Screen::Unknown {
                return Ok(false);
            }
            if screen == Screen::Attack && matches!(runtime.config, InterludeWorkflowConfig::All) {
                // Discard manual card picks and let the normal Battle route read the wave HUD.
                if self.sidecar().detect(None)? == Screen::Attack {
                    let _ = self.tap_at("Attack", ATTACK_SCREEN_RETURN);
                }
                self.wait_for_interlude(runtime, "Attack", "返回战斗画面以接续当前场次");
                return Ok(true);
            }
            if !runtime.start_at(screen) {
                self.fail_action(
                    "InterludeList",
                    "启动幕间物语",
                    runtime.start_guidance().into(),
                );
                return Ok(true);
            }
            self.emit(
                &screen.to_string(),
                &format!("仅接手当前战斗，结算后停止。{BATCH_START_GUIDANCE}"),
            );
        }
        if let Some(action) = runtime.observe_battle_takeover(screen) {
            match action {
                BattleTakeoverAction::Continue => return Ok(false),
                BattleTakeoverAction::Finish => self.finish_current_interlude_battle(screen),
                BattleTakeoverAction::GuideToList => self.fail_action(
                    &screen.to_string(),
                    "接手当前战斗",
                    BATCH_START_GUIDANCE.into(),
                ),
            }
            return Ok(true);
        }
        if !matches!(screen, Screen::InterludeStory | Screen::Unknown) {
            runtime.skip_confirm_sent = false;
        }
        if let Some(attempt) = runtime.attempt.as_mut() {
            attempt.observe_entry_screen(screen);
        }
        match screen {
            Screen::InterludeList | Screen::InterludeMap => {
                self.handle_interlude_page(runtime, screen)?;
                Ok(true)
            }
            Screen::InterludeStory if runtime.attempt.is_some() => {
                self.handle_interlude_story(runtime)?;
                Ok(true)
            }
            Screen::InterludeCompletion if runtime.attempt.is_some() => {
                self.handle_interlude_completion(runtime)?;
                Ok(true)
            }
            Screen::Unknown => Ok(false),
            _ if matches!(runtime.phase, InterludePhase::Quest) => {
                let Some(attempt) = runtime.attempt.as_mut() else {
                    return Ok(false);
                };
                attempt.battle_seen |= matches!(screen, Screen::Battle | Screen::Attack);
                attempt.result_seen |= proves_battle_settlement(screen);
                if screen == Screen::APRecovery {
                    runtime
                        .ap_recovery_before
                        .get_or_insert_with(|| self.run.progress_snapshot().ap_recovery_usage);
                }
                runtime.waited = 0;
                Ok(false)
            }
            _ => {
                self.fail_action(
                    "InterludeList",
                    "识别幕间物语",
                    "无法从当前画面继续幕间任务".into(),
                );
                Ok(true)
            }
        }
    }

    pub(super) fn finish_interlude_takeover_after_settlement(&mut self) {
        if self
            .interlude
            .as_ref()
            .is_some_and(InterludeRuntime::is_battle_takeover)
        {
            self.finish_current_interlude_battle(Screen::BattleResultContinue);
        }
    }

    fn finish_current_interlude_battle(&mut self, screen: Screen) {
        self.record_quest_battle_completion();
        self.emit(
            &screen.to_string(),
            &format!("当前战斗已结束，自动化已停止。{BATCH_START_GUIDANCE}"),
        );
        self.run
            .finish_after_settlement(self.should_stop_after_current());
    }

    fn handle_interlude_page(
        &mut self,
        runtime: &mut InterludeRuntime,
        screen: Screen,
    ) -> AutomationResult<()> {
        let label = screen.to_string();
        let frame = self.capture_interlude_frame()?;
        let path = frame.path().join("interlude.png");
        if self.sidecar().detect(Some(&path))? != screen {
            return Ok(());
        }

        let starting = matches!(runtime.phase, InterludePhase::Starting);
        if starting && !runtime.start_at(screen) {
            self.fail_action(&label, "启动幕间物语", runtime.start_guidance().into());
            return Ok(());
        }

        if runtime.attempt.is_some_and(|attempt| attempt.quest_cleared) {
            return self.return_after_interlude_completion(runtime, screen, &path);
        }

        if matches!(runtime.phase, InterludePhase::Quest) {
            let Some(attempt) = runtime.attempt else {
                return Ok(());
            };
            let ap_recovered = runtime
                .ap_recovery_before
                .take()
                .is_some_and(|before| before != self.run.progress_snapshot().ap_recovery_usage);
            if !attempt.can_verify_progress() && !ap_recovered {
                return self.wait_for_interlude_quest(runtime, screen, &path);
            }
            if ap_recovered {
                runtime.attempt = None;
            }
            // The arrival frame can still be the original list during the entry
            // animation. Require a changed quest row before opening the next phase.
            runtime.transition(if screen == Screen::InterludeMap {
                InterludePhase::Map
            } else {
                InterludePhase::List
            });
            runtime.seek_top = false;
            runtime.scanned_from_top = false;
        }

        if self
            .sidecar()
            .find_element_by_name(Some(&path), &label, "start_confirm")?
            .found
        {
            if starting {
                self.fail_action(
                    &label,
                    "启动幕间物语",
                    format!("请先在游戏内关闭任务确认框。{}", runtime.start_guidance()),
                );
            } else {
                self.wait_for_interlude(runtime, &label, "等待关闭幕间任务确认框");
            }
            return Ok(());
        }
        let view = self.sidecar().find_interlude_rows(Some(&path), screen)?;
        match (runtime.phase, screen) {
            (InterludePhase::List | InterludePhase::ReturningToList, Screen::InterludeList) => {
                if matches!(runtime.phase, InterludePhase::ReturningToList) {
                    runtime.transition(InterludePhase::List);
                }
                self.scan_interlude_list(runtime, &view)
            }
            (
                InterludePhase::OpeningMap | InterludePhase::LoadingMapRows | InterludePhase::Map,
                Screen::InterludeMap,
            ) => {
                if matches!(runtime.phase, InterludePhase::OpeningMap) {
                    runtime.transition(InterludePhase::LoadingMapRows);
                }
                if runtime.wait_for_map_rows(&view) {
                    self.wait_for_interlude(runtime, &label, "等待幕间地图关卡加载");
                    return Ok(());
                }
                if matches!(runtime.phase, InterludePhase::LoadingMapRows) {
                    runtime.transition(InterludePhase::Map);
                }
                self.scan_interlude_map(runtime, &view, &path)
            }
            (
                InterludePhase::OpeningMap | InterludePhase::LoadingMapRows,
                Screen::InterludeList,
            ) => {
                self.wait_for_interlude(runtime, &label, "等待地图跳转");
                Ok(())
            }
            (InterludePhase::ReturningToList, Screen::InterludeMap) => {
                match runtime.check_map_return(&view) {
                    MapReturnAction::ContinueQuest => {
                        self.emit(&label, "已重新找到地图上的幕间关卡，继续处理");
                        self.scan_interlude_map(runtime, &view, &path)
                    }
                    MapReturnAction::RetryReturn => self.wait_for_list_return(runtime, &path, true),
                    MapReturnAction::Wait => self.wait_for_list_return(runtime, &path, false),
                }
            }
            _ => {
                self.fail_action(&label, "识别幕间物语", "幕间任务页面切换异常".into());
                Ok(())
            }
        }
    }

    fn wait_for_interlude_quest(
        &mut self,
        runtime: &mut InterludeRuntime,
        screen: Screen,
        frame: &Path,
    ) -> AutomationResult<()> {
        let label = screen.to_string();
        let attempt = runtime.attempt.as_mut().unwrap();
        if !attempt.start_confirmed
            && self
                .sidecar()
                .find_element_by_name(Some(frame), &label, "start_confirm")?
                .found
        {
            attempt.entry_retry = None;
            if self.tap_interlude_element(frame, &label, "start_button")? {
                attempt.start_confirmed = true;
                runtime.waited = 0;
                return Ok(());
            }
        }

        let message = if attempt.entry_retry.is_some() {
            "等待幕间关卡打开"
        } else {
            "等待幕间关卡打开或结算"
        };
        if self.wait_for_interlude(runtime, &label, message) {
            self.retry_interlude_quest_entry(runtime, screen, frame)?;
        }
        Ok(())
    }

    fn retry_interlude_quest_entry(
        &mut self,
        runtime: &mut InterludeRuntime,
        screen: Screen,
        frame: &Path,
    ) -> AutomationResult<()> {
        let (Some(attempt), Some(identity)) = (runtime.attempt.as_mut(), runtime.active) else {
            return Ok(());
        };
        if !attempt.entry_retry_due(screen, self.now()) {
            return Ok(());
        }
        let label = screen.to_string();
        match self
            .sidecar()
            .find_interlude_rows(Some(frame), screen)
            .recoverable()?
        {
            Ok(view) => {
                if let Some(row) = attempt.entry_retry_row(&view.rows, identity) {
                    self.tap_interlude_row(&label, row);
                }
            }
            Err(error) => self.emit_debug(&label, &format!("暂时无法确认幕间关卡位置: {error}")),
        }
        attempt.schedule_entry_retry(screen, self.now());
        Ok(())
    }

    fn scan_interlude_list(
        &mut self,
        runtime: &mut InterludeRuntime,
        view: &InterludeRows,
    ) -> AutomationResult<()> {
        let screen = "InterludeList";
        runtime.scanned_from_top |= view.at_top;
        if runtime.seek_top {
            if !view.at_top {
                self.scroll_interlude(runtime, screen, view, true);
                return Ok(());
            }
            runtime.seek_top = false;
            runtime.scroll_page.clear();
            runtime.unchanged_swipes = 0;
        }
        let selected = runtime.selected_target();
        if let Some(row) = runtime.list_candidate(&view.rows) {
            if !runtime.stable(row) {
                return Ok(());
            }
            if row.restricted || !row.actionable {
                if runtime.attempt.is_some_and(|attempt| {
                    attempt.progressed(row.progress)
                        || (!row.restricted && attempt.can_verify_progress())
                }) {
                    self.record_interlude_progress(runtime);
                }
                self.finish_interlude_target(runtime, row.restricted, Some(row.identity));
            } else if row.kind == InterludeRowKind::QuickLink {
                if runtime.empty_map_checked {
                    match runtime.config {
                        InterludeWorkflowConfig::Single(_) => {
                            self.fail_action(
                                screen,
                                "确认幕间进度",
                                "地图关卡未找到，但快捷入口仍在".into(),
                            );
                        }
                        InterludeWorkflowConfig::All => {
                            self.emit_warn(screen, "地图关卡未找到，已暂时跳过该任务");
                            self.finish_interlude_target(runtime, false, Some(row.identity));
                        }
                    }
                } else if self.tap_interlude_row(screen, row) {
                    runtime.active = Some(row.identity);
                    runtime.transition(InterludePhase::OpeningMap);
                }
            } else {
                self.open_interlude_quest(runtime, Screen::InterludeList, row);
            }
            return Ok(());
        }

        runtime.last_row = None;
        if selected.is_some() && !runtime.scanned_from_top {
            runtime.seek_top = true;
            self.scroll_interlude(runtime, screen, view, true);
        } else if view.at_bottom || (view.at_top && view.rows.is_empty()) {
            if let Some(identity) = selected {
                if runtime.attempt.is_some_and(Attempt::can_verify_progress) {
                    self.record_interlude_progress(runtime);
                    self.finish_interlude_target(runtime, false, Some(identity));
                } else {
                    self.fail_action(screen, "定位幕间物语", "列表中未找到所选任务".into());
                }
            } else {
                self.emit(screen, "可执行的幕间物语已处理");
                self.transition_lifecycle(RunnerLifecycleEvent::Finished);
            }
        } else {
            self.scroll_interlude(runtime, screen, view, false);
        }
        Ok(())
    }

    fn scan_interlude_map(
        &mut self,
        runtime: &mut InterludeRuntime,
        view: &InterludeRows,
        frame: &Path,
    ) -> AutomationResult<()> {
        let screen = "InterludeMap";
        let Some(identity) = runtime.active else {
            if self.tap_interlude_element(frame, screen, "return_to_list")? {
                runtime.transition(InterludePhase::ReturningToList);
            } else {
                self.wait_for_interlude(runtime, screen, "等待返回幕间物语总列表");
            }
            return Ok(());
        };
        if let Some(row) = unique_target(&view.rows, identity) {
            if !runtime.stable(row) {
                return Ok(());
            }
            if row.restricted || !row.actionable {
                let restricted = row.restricted;
                // A disabled row can be the completed quest shown after its last phase.
                if runtime.attempt.is_some_and(|attempt| {
                    attempt.progressed(row.progress)
                        || (!restricted && attempt.can_verify_progress())
                }) {
                    self.record_interlude_progress(runtime);
                }
                if self.tap_interlude_element(frame, screen, "return_to_list")? {
                    self.finish_interlude_target(runtime, restricted, Some(identity));
                    runtime.transition(InterludePhase::ReturningToList);
                }
            } else {
                self.open_interlude_quest(runtime, Screen::InterludeMap, row);
            }
        } else if view.at_bottom || runtime.unchanged_swipes >= 2 {
            if self.tap_interlude_element(frame, screen, "return_to_list")? {
                self.emit(screen, "当前地图未找到目标幕间关卡，尝试返回总列表");
                runtime.empty_map_checked = true;
                runtime.seek_top = true;
                runtime.transition(InterludePhase::ReturningToList);
            } else {
                self.wait_for_interlude(runtime, screen, "等待地图的返回幕间物语按钮");
            }
        } else {
            self.scroll_interlude(runtime, screen, view, false);
        }
        Ok(())
    }

    fn open_interlude_quest(
        &mut self,
        runtime: &mut InterludeRuntime,
        screen: Screen,
        row: &InterludeRow,
    ) {
        let Some(progress) = row.progress else {
            return;
        };
        let label = screen.to_string();
        if let Some(attempt) = runtime.attempt {
            if !attempt.progressed(Some(progress)) {
                self.wait_for_interlude(runtime, &label, "等待确认幕间关卡进度变化");
                return;
            }
            self.record_interlude_progress(runtime);
            if self.should_stop_after_current() {
                self.run.finish_after_settlement(true);
                return;
            }
        }
        if self.tap_interlude_row(&label, row) {
            let mut attempt = Attempt::new(progress);
            attempt.schedule_entry_retry(screen, self.now());
            runtime.active = Some(row.identity);
            runtime.attempt = Some(attempt);
            runtime.unlock_samples = UnlockSamples::default();
            runtime.empty_map_checked = false;
            runtime.transition(InterludePhase::Quest);
        }
    }

    fn finish_interlude_target(
        &mut self,
        runtime: &mut InterludeRuntime,
        restricted: bool,
        identity: Option<InterludeIdentity>,
    ) {
        if restricted {
            self.emit("InterludeList", "已跳过有编成条件的幕间关卡");
        }
        runtime.start_list_scan(identity);
        let stop_requested = self.should_stop_after_current();
        if !matches!(runtime.config, InterludeWorkflowConfig::All) || stop_requested {
            self.run.finish_after_settlement(stop_requested);
        }
    }

    fn record_interlude_progress(&mut self, runtime: &mut InterludeRuntime) {
        if runtime
            .attempt
            .take()
            .is_some_and(Attempt::completed_battle)
        {
            self.record_quest_battle_completion();
        }
    }

    fn handle_interlude_completion(
        &mut self,
        runtime: &mut InterludeRuntime,
    ) -> AutomationResult<()> {
        let screen = "InterludeCompletion";
        let frame = self.capture_interlude_frame()?;
        let path = frame.path().join("interlude.png");
        if self.sidecar().detect(Some(&path))? != Screen::InterludeCompletion {
            return Ok(());
        }

        if self.advance_interlude_completion(runtime, &path)? {
            if let Some(attempt) = runtime.attempt.as_mut() {
                attempt.quest_cleared = true;
            }
        }
        self.wait_for_interlude(runtime, screen, "处理幕间通关奖励与通知");
        Ok(())
    }

    fn advance_interlude_completion(
        &mut self,
        runtime: &mut InterludeRuntime,
        path: &Path,
    ) -> AutomationResult<bool> {
        let screen = "InterludeCompletion";
        if self.server == Server::Cn
            && self
                .sidecar()
                .find_element_by_name(Some(path), screen, "rank_up_unlock_title")?
                .found
        {
            let closed = self
                .sidecar()
                .find_element_by_name(Some(path), screen, "rank_up_unlock_open")?
                .found
                && self.tap_interlude_element(path, screen, "rank_up_unlock_close")?;
            if closed {
                self.emit(screen, "已关闭强化关卡开放通知");
            }
            return Ok(closed);
        }
        for (title, button, message) in [
            ("profile_update", "profile_close", "已关闭从者资料更新通知"),
            ("reward_title", "reward_continue", "已继续幕间通关奖励"),
            ("power_up_title", "reward_continue", "已关闭宝具强化展示"),
        ] {
            if self
                .sidecar()
                .find_element_by_name(Some(path), screen, title)?
                .found
            {
                let advanced = self.tap_interlude_element(path, screen, button)?;
                if advanced {
                    self.emit(screen, message);
                }
                return Ok(advanced);
            }
        }
        self.advance_interlude_unlock(runtime, path)
    }

    fn advance_interlude_unlock(
        &mut self,
        runtime: &mut InterludeRuntime,
        path: &Path,
    ) -> AutomationResult<bool> {
        let screen = "InterludeCompletion";
        let notice = self
            .sidecar()
            .find_element_by_name(Some(path), screen, "unlock_notice")?
            .found;
        if !self.collect_interlude_unlock_samples() {
            return Ok(notice && self.tap_interlude_element(path, screen, "unlock_return")?);
        }

        let button = self
            .sidecar()
            .find_element_by_name(Some(path), screen, "unlock_return");
        let button_found = button.as_ref().is_ok_and(|element| element.found);
        if let Some(sample) = UnlockSample::from_matches(notice, button_found) {
            if runtime.unlock_samples.should_save(sample) {
                self.save_interlude_unlock_sample(path, sample);
            }
        }
        if !notice {
            return Ok(false);
        }
        let button = button?;
        Ok(button.found && self.tap_at(screen, Point::new(button.x, button.y)))
    }

    // Temporary dev-only captures for diagnosing CN unlock recognition.
    // Remove the sample collection once recognition is verified.
    fn collect_interlude_unlock_samples(&self) -> bool {
        cfg!(debug_assertions) && tauri::is_dev() && self.server == Server::Cn
    }

    fn save_interlude_unlock_sample(&self, path: &Path, sample: UnlockSample) {
        let saved = sample.save(&crate::paths::profile_data_dir(&self.app_handle), path);
        match saved {
            Ok(path) => self.emit(
                "InterludeCompletion",
                &format!("已留存幕间解锁截图：{}", path.display()),
            ),
            Err(error) => self.emit_warn(
                "InterludeCompletion",
                &format!("幕间解锁截图保存失败：{error}"),
            ),
        }
    }

    pub(super) fn save_interlude_settlement_timeout_sample(&mut self) {
        if !self.collect_interlude_unlock_samples()
            || !self
                .interlude
                .as_ref()
                .and_then(|runtime| runtime.attempt)
                .is_some_and(|attempt| attempt.can_probe_localized_completion(self.server))
        {
            return;
        }
        match self.capture_interlude_frame() {
            Ok(frame) => self.save_interlude_unlock_sample(
                &frame.path().join("interlude.png"),
                UnlockSample::Unrecognized,
            ),
            Err(error) => self.emit_warn(
                "InterludeCompletion",
                &format!("幕间结算超时截图保存失败：{error:#}"),
            ),
        }
    }

    pub(crate) fn try_continue_interlude_settlement(&mut self) -> AutomationResult<bool> {
        let Some(mut runtime) = self.interlude.take() else {
            return Ok(false);
        };
        let result = self.continue_interlude_settlement(&mut runtime);
        self.interlude = Some(runtime);
        result
    }

    fn continue_interlude_settlement(
        &mut self,
        runtime: &mut InterludeRuntime,
    ) -> AutomationResult<bool> {
        let Some(attempt) = runtime.attempt else {
            return Ok(false);
        };
        let allow_prompt = attempt.can_continue_unclassified_settlement();
        let probe_completion = attempt.can_probe_localized_completion(self.server);
        if !allow_prompt && !probe_completion {
            return Ok(false);
        }

        let frame = self.capture_interlude_frame()?;
        let path = frame.path().join("interlude.png");
        if self.sidecar().detect(Some(&path))? != Screen::Unknown {
            return Ok(false);
        }
        let screen = "InterludeCompletion";
        if allow_prompt && self.tap_interlude_element(&path, screen, "reward_continue")? {
            self.emit(screen, "按结算继续提示推进");
            return Ok(true);
        }
        if !probe_completion || !self.advance_interlude_unlock(runtime, &path)? {
            return Ok(false);
        }
        if let Some(attempt) = runtime.attempt.as_mut() {
            attempt.quest_cleared = true;
        }
        self.emit(screen, "已处理幕间通关通知");
        Ok(true)
    }

    fn return_after_interlude_completion(
        &mut self,
        runtime: &mut InterludeRuntime,
        screen: Screen,
        frame: &Path,
    ) -> AutomationResult<()> {
        if screen == Screen::InterludeList {
            self.record_interlude_progress(runtime);
            self.emit("InterludeList", "已确认幕间任务通关并返回总列表");
            let finished = runtime.active;
            self.finish_interlude_target(runtime, false, finished);
        } else if !matches!(runtime.phase, InterludePhase::ReturningToList)
            && self.tap_interlude_element(frame, "InterludeMap", "return_to_list")?
        {
            runtime.transition(InterludePhase::ReturningToList);
        } else {
            let retry = matches!(runtime.phase, InterludePhase::ReturningToList)
                && runtime.retry_list_return_due();
            return self.wait_for_list_return(runtime, frame, retry);
        }
        Ok(())
    }

    fn wait_for_list_return(
        &mut self,
        runtime: &mut InterludeRuntime,
        frame: &Path,
        retry: bool,
    ) -> AutomationResult<()> {
        let screen = "InterludeMap";
        if retry && self.tap_interlude_element(frame, screen, "return_to_list")? {
            self.emit(screen, "地图仍在显示，重试返回幕间物语总列表");
        }
        self.wait_for_interlude(runtime, screen, "等待返回幕间物语总列表");
        Ok(())
    }

    fn handle_interlude_story(&mut self, runtime: &mut InterludeRuntime) -> AutomationResult<()> {
        let screen = "InterludeStory";
        let frame = self.capture_interlude_frame()?;
        let path = frame.path().join("interlude.png");
        if self.sidecar().detect(Some(&path))? != Screen::InterludeStory {
            return Ok(());
        }
        runtime.attempt.as_mut().unwrap().story_seen = true;
        if self
            .sidecar()
            .find_element_by_name(Some(&path), screen, "skip_confirm")?
            .found
        {
            if !runtime.skip_confirm_sent
                && self.tap_interlude_element(&path, screen, "skip_yes")?
            {
                runtime.skip_confirm_sent = true;
                runtime.waited = 0;
                self.emit(screen, "已确认跳过剧情");
                return Ok(());
            }
        } else {
            runtime.skip_confirm_sent = false;
            if self.tap_interlude_element(&path, screen, "skip")? {
                self.emit(screen, "跳过剧情");
            }
        }
        self.wait_for_interlude(runtime, screen, "等待剧情切换");
        Ok(())
    }

    fn capture_interlude_frame(&mut self) -> AutomationResult<tempfile::TempDir> {
        let frame = tempfile::tempdir().context("创建幕间识别截图目录")?;
        std::fs::write(
            frame.path().join("interlude.png"),
            self.sidecar().get_frame_png(0.0)?,
        )
        .context("写入幕间识别截图")?;
        Ok(frame)
    }

    fn tap_interlude_element(
        &mut self,
        frame: &Path,
        screen: &str,
        name: &str,
    ) -> AutomationResult<bool> {
        let element = self
            .sidecar()
            .find_element_by_name(Some(frame), screen, name)?;
        Ok(element.found && self.tap_at(screen, Point::new(element.x, element.y)))
    }

    fn tap_interlude_row(&mut self, screen: &str, row: &InterludeRow) -> bool {
        self.emit(
            screen,
            if row.kind == InterludeRowKind::QuickLink {
                "前往幕间关卡所在地图"
            } else {
                "进入幕间关卡"
            },
        );
        self.tap_at(
            screen,
            Point::new(
                row.region.x + row.region.w * 0.54,
                row.region.y + row.region.h * 0.42,
            ),
        )
    }

    fn wait_for_interlude(
        &self,
        runtime: &mut InterludeRuntime,
        screen: &str,
        message: &str,
    ) -> bool {
        match runtime.poll_wait(&self.run, self.config.unknown_screen_timeout_count) {
            InterludeWait::Stopped => false,
            InterludeWait::TimedOut => {
                self.fail_action(screen, message, "等待画面切换超时".into());
                false
            }
            InterludeWait::Pending => {
                self.emit(screen, message);
                true
            }
        }
    }

    fn scroll_interlude(
        &mut self,
        runtime: &mut InterludeRuntime,
        screen: &str,
        view: &InterludeRows,
        to_top: bool,
    ) {
        let page: Vec<_> = view
            .rows
            .iter()
            .map(|row| (row.identity, (row.region.y * 1000.0).round() as i32))
            .collect();
        if page.len() == runtime.scroll_page.len()
            && page
                .iter()
                .zip(&runtime.scroll_page)
                .all(|((id, y), (prev, prev_y))| {
                    (y - prev_y).abs() < 4 && same_interlude(*id, *prev)
                })
        {
            runtime.unchanged_swipes += 1;
        } else {
            runtime.unchanged_swipes = 0;
        }
        runtime.scroll_page = page;
        if runtime.unchanged_swipes >= 3 {
            self.fail_action(screen, "扫描幕间列表", "未能确认滚动到列表边缘".into());
            return;
        }
        let (from, to) = if to_top {
            (SCROLL_UPPER, SCROLL_LOWER)
        } else {
            (SCROLL_LOWER, SCROLL_UPPER)
        };
        let _ = self.swipe_with_settle_at(screen, from, to, 500, 250);
    }
}

#[cfg(test)]
mod tests;
