//! Standalone interlude quest automation runtime.
//!
//! The interlude flow lives outside the normal battle project model: it starts
//! from the main terminal, walks the 02/03-1 lists greedily, handles the
//! confirm/formation/dialog/failure pages, and hands the actual fight to the
//! existing battle loop with auto-battle takeover enabled.

use super::*;
use crate::screen::{InterludeQuestRow, NormRect, Point, Screen};

const NAV_ENTRY_REGION: NormRect = NormRect {
    x: 0.50,
    y: 0.13,
    w: 0.45,
    h: 0.74,
};
const LIST_REGION: NormRect = NormRect {
    x: 0.48,
    y: 0.10,
    w: 0.49,
    h: 0.86,
};
const LIST_SCROLL_X: f64 = 0.90;
const LIST_SCROLL_TOP: f64 = 0.30;
const LIST_SCROLL_BOTTOM: f64 = 0.80;
const MAIN_SCROLL_X: f64 = 0.85;
const MAIN_SCROLL_TOP: f64 = 0.30;
const MAIN_SCROLL_BOTTOM: f64 = 0.72;
const MAX_NAVIGATION_SWIPES: u8 = 8;
const MAX_NAVIGATION_TOP_SWIPES: u8 = 24;
/// Offline list captures place the scrollbar thumb's top cap at y≈0.146 when
/// the list is on its first page; a one-page scroll moves it to y≈0.213.
const NAVIGATION_SCROLL_TOP_MAX_Y: f64 = 0.17;
const MAX_NAVIGATION_ATTEMPTS: u8 = 3;
const NAVIGATION_SETTLE: Duration = Duration::from_millis(750);
const NAVIGATION_RETRY_DELAY: Duration = Duration::from_secs(3);
const NAVIGATION_SWITCH_TIMEOUT: Duration = Duration::from_secs(12);
const MAX_LIST_SWIPES: u8 = 24;
const MAX_DIALOGUE_SKIPS: u8 = 3;
const MAX_NPC_SUPPORT_TAPS: u8 = 3;
const RESULT_POPUP_TAP_INTERVAL: Duration = Duration::from_secs(3);
const STAGE_MENU_RETRY_INTERVAL: Duration = Duration::from_secs(2);
const RETURN_LIST_TAP_INTERVAL: Duration = Duration::from_secs(2);
const RETURN_LIST_TAP: Point = Point::new(0.50, 0.80);
const MAX_RESULT_POPUP_TAPS: u8 = 3;
/// A quest can end on a tap-to-continue reward page that is not one of the
/// recognized screens. Outside stage recovery the stage-wait budget does not
/// run, so cap those overlay taps separately.
const MAX_QUEST_OVERLAY_TAPS: u8 = 8;
/// The interlude list keeps the same top-left「关闭」button as the CE detail
/// page. Require the detail candidate on consecutive frames before closing,
/// so a transition frame onto the list cannot be mistaken for the detail.
const PROMPT_DETAIL_SETTLE_POLLS: u8 = 3;
/// Stop probing the prompt-opened detail page after this many frames; the
/// generic unknown-screen timeout then owns the failure.
const MAX_PROMPT_DETAIL_PROBES: u8 = 10;
const MENU_BUTTON_REGION: NormRect = NormRect { x: 0.85, y: 0.80, w: 0.15, h: 0.20 };
const STAGE_CONTINUE_PROMPT_REGION: NormRect = NormRect {
    x: 0.28,
    y: 0.80,
    w: 0.44,
    h: 0.20,
};
/// Wider OCR band for the same prompt: the new-CE reward card draws
/// 「请点击游戏界面」 on a dark overlay instead of the enhancement result
/// background, so the template probe can miss it.
const STAGE_CONTINUE_PROMPT_OCR_REGION: NormRect = NormRect {
    x: 0.18,
    y: 0.82,
    w: 0.64,
    h: 0.18,
};
/// The new-CE detail page opened by that prompt keeps its close button in
/// the top-left corner, unlike the reward popups whose buttons sit lower.
const STAGE_DETAIL_CLOSE_REGION: NormRect = NormRect {
    x: 0.00,
    y: 0.00,
    w: 0.30,
    h: 0.18,
};
const FULL_FRAME_REGION: NormRect = NormRect {
    x: 0.0,
    y: 0.0,
    w: 1.0,
    h: 1.0,
};
const OPEN_MENU_REGION: NormRect = NormRect { x: 0.0, y: 0.65, w: 1.0, h: 0.35 };
const DIALOGUE_SKIP_REGION: NormRect = NormRect {
    x: 0.86,
    y: 0.00,
    w: 0.14,
    h: 0.12,
};

const QUEST_CONFIRM_START: Point = Point::new(0.665, 0.775);
const QUEST_CONFIRM_CANCEL: Point = Point::new(0.335, 0.775);
const FORMATION_LIMIT_CLOSE: Point = Point::new(0.50, 0.840);
const AUTO_FORMATION_RIGHT: Point = Point::new(0.730, 0.830);
const AUTO_FORMATION_LEFT: Point = Point::new(0.270, 0.830);
const FORMATION_DECIDE: Point = Point::new(0.910, 0.925);
const TEAM_START: Point = Point::new(0.900, 0.930);
const EMPTY_SLOT_AUTO_FORMATION: Point = Point::new(0.235, 0.890);
const DIALOGUE_YES: Point = Point::new(0.650, 0.775);
const DIALOGUE_ADVANCE: Point = Point::new(0.500, 0.800);
const BATTLE_CONTINUE_RETREAT: Point = Point::new(0.250, 0.450);
const CHARM_CONFIRM_DECIDE: Point = Point::new(0.665, 0.610);
const RETREAT_NOTICE_CLOSE: Point = Point::new(0.500, 0.810);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InterludeQuestPhase {
    NavigateMain,
    NavigateGate,
    NeedRootList,
    AwaitingStage,
    AwaitingStageReturn,
    RecoverStageMenu,
    RecoverStageTerminal,
    NeedStageList,
    AwaitingConfirm,
    AwaitingDeparture,
    InQuest,
    AwaitingReturn,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InterludeListKind {
    Root,
    Stage,
}

#[derive(Default)]
struct InterludeNavigation {
    observed: Option<(Screen, Instant)>,
    last_attempt: Option<Instant>,
    attempts: u8,
}

/// Scroll position of one navigation list (terminal or Chaldea Gate menu).
///
/// The lists remember where the player left them, so after a stage recovery
/// the terminal can reopen at the bottom with「迦勒底之门」already scrolled out
/// of view. Reset to the top before the downward entry scan instead of
/// assuming the list starts there.
#[derive(Default)]
struct InterludeNavigationScroll {
    top_done: bool,
    top_swipes: u8,
    forward_swipes: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InterludeScrollbarProbe {
    AtTop,
    Scrolled,
    Missing,
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
enum NavigationGate {
    Ready,
    Wait,
    Retry,
    Confirmed,
    TimedOut,
}

impl InterludeNavigation {
    fn note_attempt(&mut self, at: Instant) {
        self.last_attempt = Some(at);
        self.attempts += 1;
        self.observed = None;
    }

    fn gate(&mut self, source: Screen, target: Screen, screen: Screen, at: Instant) -> NavigationGate {
        let stable = match self.observed {
            Some((previous, since)) if previous == screen => {
                at.saturating_duration_since(since) >= NAVIGATION_SETTLE
            }
            _ => {
                self.observed = Some((screen, at));
                false
            }
        };
        let Some(attempted_at) = self.last_attempt else {
            return if stable { NavigationGate::Ready } else { NavigationGate::Wait };
        };
        if stable && screen == target {
            return NavigationGate::Confirmed;
        }
        let elapsed = at.saturating_duration_since(attempted_at);
        if elapsed >= NAVIGATION_SWITCH_TIMEOUT {
            return NavigationGate::TimedOut;
        }
        if stable && screen == source && elapsed >= NAVIGATION_RETRY_DELAY {
            return if self.attempts < MAX_NAVIGATION_ATTEMPTS {
                NavigationGate::Retry
            } else {
                NavigationGate::TimedOut
            };
        }
        NavigationGate::Wait
    }
}

pub(crate) struct InterludeQuestRuntime {
    pub(crate) config: InterludeWorkflowConfig,
    pub(crate) phase: InterludeQuestPhase,
    pub(crate) current_list: InterludeListKind,
    main_scroll: InterludeNavigationScroll,
    gate_scroll: InterludeNavigationScroll,
    navigation: InterludeNavigation,
    list_swipes: u8,
    result_popup_taps: u8,
    last_result_popup_tap: Option<Instant>,
    dialogue_skips: u8,
    /// Signature of the row most recently tapped. Kept for repeat guarding
    /// and for skipping the row after a retreat.
    current_signature: Option<String>,
    repeat_attempts: u32,
    handled_signatures: Vec<String>,
    seen_signatures: Vec<String>,
    target_seen: bool,
    target_unavailable: bool,
    completed_count: u32,
    skipped_count: u32,
    unavailable_count: u32,
    pub(crate) consecutive_failures: u32,
    charm_used_this_run: bool,
    retreat_pending: bool,
    navigation_done: bool,
    stage_wait_polls: u32,
    /// Set when the bottom「请点击游戏界面」prompt was tapped, so a detail
    /// page it opens is closed instead of being waited out.
    continue_prompt_tapped: bool,
    /// Tap budget for tap-to-continue quest reward pages outside stage
    /// recovery. Reset whenever a recognized screen is observed.
    quest_overlay_taps: u8,
    /// Consecutive frames that looked like the prompt-opened detail page.
    prompt_detail_polls: u8,
    /// Frames probed for the prompt-opened detail page since the last
    /// prompt tap, so a stalled overlay cannot keep the probe running.
    prompt_detail_probes: u8,
    last_stage_menu_tap: Option<Instant>,
    saw_battle_result: bool,
    single_failed: bool,
    awaiting_battle_start: bool,
    npc_support_taps: u8,
    restricted_slot_opens: u8,
    selecting_restricted_npc: bool,
    skip_task_after_formation_dialog: bool,
    skip_task_returning_to_support: bool,
    restricted_slot_x: Option<f64>,
    restricted_slot_filled: bool,
    restricted_servant_required: bool,
    submitted_restricted_npc: bool,
    frontline_incomplete: bool,
    dialogue_skip_attempts: u8,
    dialogue_ocr_tick: u8,
    last_dialog_at: Option<Instant>,
    last_return_list_tap: Option<Instant>,
}

impl InterludeQuestRuntime {
    pub(crate) fn new(config: InterludeWorkflowConfig) -> Self {
        Self {
            config,
            phase: InterludeQuestPhase::NavigateMain,
            current_list: InterludeListKind::Root,
            main_scroll: InterludeNavigationScroll::default(),
            gate_scroll: InterludeNavigationScroll::default(),
            navigation: InterludeNavigation::default(),
            list_swipes: 0,
            result_popup_taps: 0,
            last_result_popup_tap: None,
            dialogue_skips: 0,
            current_signature: None,
            repeat_attempts: 0,
            handled_signatures: Vec::new(),
            seen_signatures: Vec::new(),
            target_seen: false,
            target_unavailable: false,
            completed_count: 0,
            skipped_count: 0,
            unavailable_count: 0,
            consecutive_failures: 0,
            charm_used_this_run: false,
            retreat_pending: false,
            navigation_done: false,
            stage_wait_polls: 0,
            continue_prompt_tapped: false,
            quest_overlay_taps: 0,
            prompt_detail_polls: 0,
            prompt_detail_probes: 0,
            last_stage_menu_tap: None,
            saw_battle_result: false,
            single_failed: false,
            awaiting_battle_start: false,
            npc_support_taps: 0,
            restricted_slot_opens: 0,
            selecting_restricted_npc: false,
            skip_task_after_formation_dialog: false,
            skip_task_returning_to_support: false,
            restricted_slot_x: None,
            restricted_slot_filled: false,
            restricted_servant_required: false,
            submitted_restricted_npc: false,
            frontline_incomplete: false,
            dialogue_skip_attempts: 0,
            dialogue_ocr_tick: 0,
            last_dialog_at: None,
            last_return_list_tap: None,
        }
    }

    fn note_dialogue(&mut self, at: Instant) {
        self.last_dialog_at = Some(at);
    }

    fn dialogue_grace_active(&self, at: Instant) -> bool {
        let grace = Duration::from_secs(self.config.task.dialogue_grace_seconds.max(5) as u64);
        self.last_dialog_at
            .is_some_and(|seen| at.saturating_duration_since(seen) < grace)
    }

    fn stage_waiting(&self, screen: Screen) -> bool {
        match screen {
            Screen::Unknown => self.current_list == InterludeListKind::Stage,
            Screen::InterludeQuest => self.phase == InterludeQuestPhase::AwaitingStage,
            Screen::InterludeStage => self.phase == InterludeQuestPhase::AwaitingStageReturn,
            _ => false,
        }
    }

    fn can_recover_stage(&self) -> bool {
        self.current_list == InterludeListKind::Stage && self.saw_battle_result
    }

    fn can_dismiss_stage_continue_prompt(&self) -> bool {
        self.can_recover_stage()
            && self.stage_waiting(Screen::Unknown)
            && self.stage_wait_polls.saturating_add(1)
                < self.config.task.stage_recovery_retry_limit.max(1)
    }

    /// Phases where a quest is still running or returning, so a
    /// tap-to-continue reward page belongs to this run rather than to an
    /// unrelated popup.
    fn quest_overlay_waiting(&self) -> bool {
        matches!(
            self.phase,
            InterludeQuestPhase::InQuest
                | InterludeQuestPhase::AwaitingStage
                | InterludeQuestPhase::AwaitingStageReturn
                | InterludeQuestPhase::AwaitingConfirm
                | InterludeQuestPhase::AwaitingDeparture
                | InterludeQuestPhase::AwaitingReturn
        )
    }

    /// No-battle quests end on a「任务完成/获得报酬」page with the same bottom
    /// prompt but without a battle result, so stage recovery never starts.
    fn can_dismiss_quest_continue_prompt(&self) -> bool {
        !self.can_recover_stage()
            && self.quest_overlay_waiting()
            && self.quest_overlay_taps < MAX_QUEST_OVERLAY_TAPS
    }

    /// Only probe a post-prompt detail page after this runtime tapped the
    /// prompt itself, and while the active wait budget still allows a tap.
    fn can_probe_prompt_detail(&self) -> bool {
        if !self.continue_prompt_tapped {
            return false;
        }
        if self.can_recover_stage() {
            return self.stage_waiting(Screen::Unknown)
                && self.stage_wait_polls.saturating_add(1)
                    < self.config.task.stage_recovery_retry_limit.max(1);
        }
        self.quest_overlay_waiting() && self.quest_overlay_taps < MAX_QUEST_OVERLAY_TAPS
    }

    fn return_list_tap_due(&self, now: Instant) -> bool {
        self.phase == InterludeQuestPhase::AwaitingReturn
            && self.last_return_list_tap.is_none_or(|last| {
                now.saturating_duration_since(last) >= RETURN_LIST_TAP_INTERVAL
            })
    }

    fn stage_menu_retry_due(&self, now: Instant) -> bool {
        self.last_stage_menu_tap.is_some_and(|last| {
            now.saturating_duration_since(last) >= STAGE_MENU_RETRY_INTERVAL
        })
    }

    fn advance_stage_wait(&mut self) -> bool {
        self.stage_wait_polls = self.stage_wait_polls.saturating_add(1);
        self.stage_wait_polls >= self.config.task.stage_recovery_retry_limit.max(1)
    }

    fn enter_selected_row(&mut self, row: &InterludeQuestRow, kind: InterludeListKind) {
        self.note_clicked(row);
        self.stage_wait_polls = 0;
        self.continue_prompt_tapped = false;
        self.quest_overlay_taps = 0;
        self.prompt_detail_polls = 0;
        self.prompt_detail_probes = 0;
        self.saw_battle_result = false;
        (self.phase, self.current_list) = if row.kind == "quickLink" {
            (InterludeQuestPhase::AwaitingStage, InterludeListKind::Stage)
        } else {
            (InterludeQuestPhase::AwaitingConfirm, kind)
        };
        self.list_swipes = 0;
        self.result_popup_taps = 0;
        self.last_result_popup_tap = None;
    }

    fn should_tap_result_popup(&mut self, previous: Screen, now: Instant) -> bool {
        if !matches!(self.phase, InterludeQuestPhase::InQuest | InterludeQuestPhase::AwaitingReturn)
            || !is_battle_result_screen(previous)
            || self.result_popup_taps >= MAX_RESULT_POPUP_TAPS
            || self.last_result_popup_tap.is_some_and(|last| {
                now.saturating_duration_since(last) < RESULT_POPUP_TAP_INTERVAL
            })
        {
            return false;
        }
        self.result_popup_taps += 1;
        self.last_result_popup_tap = Some(now);
        true
    }

    fn observe_battle_started(&mut self, screen: Screen) {
        let is_result = is_battle_result_screen(screen);
        if is_result {
            self.saw_battle_result = true;
        } else if matches!(screen, Screen::Battle | Screen::Attack | Screen::InterludeQuest) {
            self.saw_battle_result = false;
        }
        if matches!(screen, Screen::Battle | Screen::Attack) || is_result {
            self.awaiting_battle_start = false;
            if self.phase == InterludeQuestPhase::AwaitingDeparture {
                self.phase = InterludeQuestPhase::InQuest;
            }
        } else if matches!(screen, Screen::InterludeQuest | Screen::InterludeStage) {
            self.awaiting_battle_start = false;
        }
    }

    fn finish_retreat(&mut self) -> bool {
        if !std::mem::take(&mut self.retreat_pending) {
            return false;
        }
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        self.remember_handled(self.current_signature.clone());
        if self.config.task.mode == InterludeQuestMode::Single {
            self.single_failed = true;
        }
        self.consecutive_failures >= self.config.task.max_consecutive_failures
    }

    fn is_handled(&self, signature: &str) -> bool {
        self.handled_signatures.iter().any(|item| item == signature)
    }

    fn remember_handled(&mut self, signature: Option<String>) {
        if let Some(signature) = signature {
            if !self.is_handled(&signature) {
                self.handled_signatures.push(signature);
                self.skipped_count = self.skipped_count.saturating_add(1);
            }
        }
    }

    fn remember_seen(&mut self, row: &InterludeQuestRow) {
        if row.actionable
            && !self
                .seen_signatures
                .iter()
                .any(|item| item == &row.title_signature)
        {
            self.seen_signatures.push(row.title_signature.clone());
        }
    }

    fn observe_restricted_slot(&mut self, restricted: bool, npc_badge: bool, servant_required: bool) {
        self.restricted_servant_required = servant_required;
        self.restricted_slot_filled = restricted
            && if servant_required {
                self.submitted_restricted_npc
            } else {
                npc_badge
            };
        if self.restricted_slot_filled {
            self.selecting_restricted_npc = false;
            self.submitted_restricted_npc = true;
            self.frontline_incomplete = false;
        }
    }

    fn should_open_restricted_slot(&self, x: f64) -> bool {
        self.frontline_incomplete
            || !self.submitted_restricted_npc
            || !self.restricted_slot_x.is_some_and(|slot_x| (slot_x - x).abs() < 0.05)
    }

    fn can_try_npc_support(&self) -> bool {
        self.npc_support_taps < MAX_NPC_SUPPORT_TAPS
    }

    fn note_clicked(&mut self, row: &InterludeQuestRow) {
        self.npc_support_taps = 0;
        self.restricted_slot_opens = 0;
        self.selecting_restricted_npc = false;
        self.skip_task_after_formation_dialog = false;
        self.skip_task_returning_to_support = false;
        self.restricted_slot_x = None;
        self.restricted_slot_filled = false;
        self.restricted_servant_required = false;
        self.submitted_restricted_npc = false;
        self.frontline_incomplete = false;
        if self.current_signature.as_deref() == Some(row.title_signature.as_str()) {
            self.repeat_attempts = self.repeat_attempts.saturating_add(1);
        } else {
            self.current_signature = Some(row.title_signature.clone());
            self.repeat_attempts = 1;
        }
        self.remember_seen(row);
    }
}

fn interlude_navigation_label(fragments: &[crate::screen::OcrFragment], labels: &[&str]) -> Option<Point> {
    fragments.iter().find_map(|fragment| {
        let text = fragment.text.split_whitespace().collect::<String>();
        labels.iter().any(|label| text.eq_ignore_ascii_case(label)).then(|| {
            Point::new(fragment.region.x + fragment.region.w / 2.0, fragment.region.y + fragment.region.h / 2.0)
        })
    })
}

fn interlude_reward_close_point(fragments: &[crate::screen::OcrFragment]) -> Option<Point> {
    let compact = |text: &str| text.split_whitespace().collect::<String>();
    let title = fragments.iter().find(|fragment| {
        let text = compact(&fragment.text);
        text.contains("任务完成") || text.contains("获得报酬") || text.contains("任务报酬")
    })?;
    let button = fragments
        .iter()
        .filter(|fragment| {
            fragment.region.y >= 0.55
                && fragment.region.y >= title.region.y + title.region.h
                && matches!(compact(&fragment.text).as_str(), "关闭" | "确定" | "OK")
        })
        .max_by(|a, b| a.region.y.total_cmp(&b.region.y))?;
    Some(Point::new(
        button.region.x + button.region.w * 0.5,
        button.region.y + button.region.h * 0.5,
    ))
}

fn interlude_stage_continue_prompt_point(
    fragments: &[crate::screen::OcrFragment],
) -> Option<Point> {
    let compact = |text: &str| text.split_whitespace().collect::<String>();
    let joined = fragments
        .iter()
        .map(|fragment| compact(&fragment.text))
        .collect::<String>();
    if !joined.contains("请点击游戏界面") {
        return None;
    }
    fragments
        .iter()
        .find(|fragment| compact(&fragment.text).contains("游戏界面"))
        .map(|fragment| {
            Point::new(
                fragment.region.x + fragment.region.w / 2.0,
                fragment.region.y + fragment.region.h / 2.0,
            )
        })
        .or(Some(Point::new(0.50, 0.94)))
}

fn interlude_stage_detail_close_point(
    fragments: &[crate::screen::OcrFragment],
) -> Option<Point> {
    let compact = |text: &str| text.split_whitespace().collect::<String>();
    fragments
        .iter()
        .filter(|fragment| {
            let text = compact(&fragment.text);
            (text.contains("关闭") || text.eq_ignore_ascii_case("CLOSE"))
                && fragment.region.x + fragment.region.w <= 0.32
                && fragment.region.y + fragment.region.h <= 0.20
        })
        .min_by(|left, right| {
            left.region
                .y
                .total_cmp(&right.region.y)
                .then(left.region.x.total_cmp(&right.region.x))
        })
        .map(|fragment| {
            Point::new(
                fragment.region.x + fragment.region.w / 2.0,
                fragment.region.y + fragment.region.h / 2.0,
            )
        })
}

/// Anchors that only appear on the interlude / stage quest list. They guard
/// the detail-page heuristic because both screens share a top-left「关闭」.
fn interlude_list_anchor_visible(fragments: &[crate::screen::OcrFragment]) -> bool {
    const ANCHORS: [&str; 4] = ["进行度", "开放条件", "故事的舞台", "自由关卡"];
    fragments.iter().any(|fragment| {
        let text = fragment.text.split_whitespace().collect::<String>();
        ANCHORS.iter().any(|anchor| text.contains(anchor))
    })
}

/// When a quest phase suddenly observes the terminal or the Chaldea Gate
/// menu, the flow backed out of the interlude list. Return the navigation
/// phase that should re-enter it; `None` means nothing was lost.
fn interlude_lost_navigation_target(
    phase: InterludeQuestPhase,
    screen: Screen,
) -> Option<InterludeQuestPhase> {
    if matches!(
        phase,
        InterludeQuestPhase::NavigateMain
            | InterludeQuestPhase::NavigateGate
            | InterludeQuestPhase::Finished
    ) {
        return None;
    }
    match screen {
        Screen::ChaldeaGate => Some(InterludeQuestPhase::NavigateGate),
        Screen::Main => Some(InterludeQuestPhase::NavigateMain),
        _ => None,
    }
}

fn interlude_title_signature_matches(left: &str, right: &str) -> bool {    if left == right {
        return true;
    }
    match (
        u128::from_str_radix(left, 16),
        u128::from_str_radix(right, 16),
    ) {
        (Ok(left), Ok(right)) => (left ^ right).count_ones() <= 12,
        _ => false,
    }
}

/// Decide when the entry list is back on its first page. A list that fits on
/// one screen has no scrollbar thumb, so one swipe is enough to confirm it.
fn interlude_navigation_top_finished(at_top: bool, has_thumb: bool, top_swipes: u8) -> bool {
    at_top
        || (top_swipes > 0 && !has_thumb)
        || top_swipes >= MAX_NAVIGATION_TOP_SWIPES
}

/// CN shows「强化关卡 … 已开放！」after a quest clear. Require both the
/// title and the「已开放」text so the other completion notices that share
/// the `InterludeCompletion` screen keep their own handling paths.
fn interlude_rank_up_unlock_ready(
    server: Server,
    title_found: bool,
    open_found: bool,
) -> bool {
    server == Server::Cn && title_found && open_found
}

fn interlude_scrollbar_is_at_top(y: f64) -> bool {
    y <= NAVIGATION_SCROLL_TOP_MAX_Y
}

fn interlude_transition_message(phase: InterludeQuestPhase) -> Option<&'static str> {
    match phase {
        InterludeQuestPhase::NavigateMain | InterludeQuestPhase::NavigateGate => None,
        InterludeQuestPhase::AwaitingStage => Some("等待进入场景任务列表…"),
        InterludeQuestPhase::AwaitingStageReturn => Some("等待从舞台返回幕间物语列表…"),
        InterludeQuestPhase::RecoverStageMenu | InterludeQuestPhase::RecoverStageTerminal => None,
        InterludeQuestPhase::AwaitingConfirm => Some("等待任务确认…"),
        InterludeQuestPhase::AwaitingDeparture => Some("等待进入助战选择…"),
        InterludeQuestPhase::AwaitingReturn => Some("等待返回幕间物语列表…"),
        InterludeQuestPhase::NeedRootList
        | InterludeQuestPhase::NeedStageList
        | InterludeQuestPhase::InQuest
        | InterludeQuestPhase::Finished => None,
    }
}

impl Runner {
    pub(crate) fn interlude_quest_active(&self) -> bool {
        self.interlude_quest.is_some()
    }

    pub(crate) fn interlude_quest_transition_message(&self) -> Option<&'static str> {
        let runtime = self.interlude_quest.as_ref()?;
        if runtime.awaiting_battle_start {
            return Some("已点击战斗开始，等待进入战斗画面…");
        }
        interlude_transition_message(runtime.phase)
    }

    pub(crate) fn mark_interlude_return_pending(&mut self) {
        if let Some(runtime) = self.interlude_quest.as_mut() {
            runtime.phase = InterludeQuestPhase::AwaitingReturn;
            runtime.awaiting_battle_start = false;
            runtime.last_return_list_tap = None;
        }
    }

    pub(crate) fn interlude_navigation_phase(&self) -> bool {
        self.interlude_quest.as_ref().is_some_and(|runtime| {
            matches!(
                runtime.phase,
                InterludeQuestPhase::NavigateMain | InterludeQuestPhase::NavigateGate
            )
        })
    }

    pub(crate) fn interlude_dialogue_grace_active(&self) -> bool {
        self.interlude_quest
            .as_ref()
            .is_some_and(|runtime| runtime.dialogue_grace_active(Instant::now()))
    }

    pub(crate) fn interlude_completed_count(&self) -> u32 {
        self.interlude_quest
            .as_ref()
            .map(|runtime| runtime.completed_count)
            .unwrap_or(0)
    }

    pub(crate) fn interlude_finish(&mut self) {
        if let Some(runtime) = self.interlude_quest.as_mut() {
            if runtime.completed_count == 0 {
                runtime.completed_count = runtime
                    .seen_signatures
                    .iter()
                    .filter(|signature| !runtime.handled_signatures.contains(signature))
                    .count() as u32;
            }
            runtime.phase = InterludeQuestPhase::Finished;
        }
        self.emit(
            "InterludeQuest",
            &format!(
                "幕间物语已完成 {} 个任务，跳过 {} 个，剩余不可点 {} 个",
                self.interlude_completed_count(),
                self.interlude_quest
                    .as_ref()
                    .map(|runtime| runtime.skipped_count)
                    .unwrap_or(0),
                self.interlude_quest
                    .as_ref()
                    .map(|runtime| runtime.unavailable_count)
                    .unwrap_or(0)
            ),
        );
        self.run
            .finish_after_settlement(self.should_stop_after_current());
    }

    /// Recover when a quest phase suddenly observes the terminal or the
    /// Chaldea Gate menu, which means the flow backed out of the interlude
    /// list. Rebuild the navigation state instead of polling forever.
    fn reenter_interlude_list_if_lost(&mut self, screen: Screen) -> Option<&'static str> {
        let runtime = self.interlude_quest.as_mut()?;
        let target = interlude_lost_navigation_target(runtime.phase, screen)?;
        runtime.navigation = InterludeNavigation::default();
        runtime.stage_wait_polls = 0;
        runtime.continue_prompt_tapped = false;
        runtime.quest_overlay_taps = 0;
        runtime.prompt_detail_polls = 0;
        runtime.prompt_detail_probes = 0;
        match target {
            InterludeQuestPhase::NavigateMain => {
                runtime.phase = InterludeQuestPhase::NavigateMain;
                runtime.main_scroll = InterludeNavigationScroll::default();
                Some("已回到主界面，重新进入幕间物语列表")
            }
            _ => {
                runtime.phase = InterludeQuestPhase::NavigateGate;
                runtime.gate_scroll = InterludeNavigationScroll::default();
                Some("已回到迦勒底之门，重新进入幕间物语列表")
            }
        }
    }

    /// Observe the current screen while the interlude workflow owns the loop.
    /// Returns `false` if the run should stop.
    pub(crate) fn observe_interlude_quest_screen(&mut self, screen: Screen) -> bool {
        if let Some(message) = self.reenter_interlude_list_if_lost(screen) {
            self.emit("InterludeQuest", message);
        }
        let (observation, phase) = {
            let Some(runtime) = self.interlude_quest.as_mut() else {
                return true;
            };
            if screen == Screen::Unknown
                || screen == Screen::Dialog
                || screen == Screen::DialogSkipConfirm
            {
                return true;
            }
            if runtime.skip_task_after_formation_dialog && screen == Screen::InterludeQuest {
                let signature = runtime.current_signature.clone();
                runtime.remember_handled(signature);
                runtime.single_failed |= runtime.config.task.mode == InterludeQuestMode::Single;
                runtime.phase = InterludeQuestPhase::NeedRootList;
                runtime.current_list = InterludeListKind::Root;
                runtime.skip_task_after_formation_dialog = false;
                runtime.skip_task_returning_to_support = false;
                runtime.selecting_restricted_npc = false;
                runtime.submitted_restricted_npc = false;
                runtime.list_swipes = 0;
                self.battle = BattleState::new();
                return true;
            }
            let previous = runtime.phase;
            runtime.stage_wait_polls = 0;
            runtime.continue_prompt_tapped = false;
            runtime.quest_overlay_taps = 0;
            runtime.prompt_detail_polls = 0;
            runtime.prompt_detail_probes = 0;
            runtime.observe_battle_started(screen);
            match runtime.phase {
                InterludeQuestPhase::NavigateMain => {
                    if screen == Screen::Main {
                        runtime.phase = InterludeQuestPhase::NavigateMain;
                    } else if screen == Screen::ChaldeaGate {
                        runtime.phase = InterludeQuestPhase::NavigateGate;
                        runtime.gate_scroll = InterludeNavigationScroll::default();
                    } else if matches!(screen, Screen::InterludeQuest | Screen::InterludeStage) {
                        runtime.navigation_done = true;
                        if screen == Screen::InterludeStage {
                            runtime.phase = InterludeQuestPhase::NeedStageList;
                            runtime.current_list = InterludeListKind::Stage;
                        } else {
                            runtime.phase = InterludeQuestPhase::NeedRootList;
                            runtime.current_list = InterludeListKind::Root;
                        }
                    }
                }
                InterludeQuestPhase::NavigateGate => match screen {
                    Screen::ChaldeaGate => {
                        runtime.phase = InterludeQuestPhase::NavigateGate;
                    }
                    Screen::InterludeQuest => {
                        runtime.phase = InterludeQuestPhase::NeedRootList;
                        runtime.current_list = InterludeListKind::Root;
                        runtime.navigation_done = true;
                    }
                    Screen::InterludeStage => {
                        runtime.phase = InterludeQuestPhase::NeedStageList;
                        runtime.current_list = InterludeListKind::Stage;
                        runtime.navigation_done = true;
                    }
                    _ => {}
                },
                InterludeQuestPhase::AwaitingStage => {
                    if screen == Screen::InterludeStage {
                        runtime.phase = InterludeQuestPhase::NeedStageList;
                    }
                }
                InterludeQuestPhase::AwaitingStageReturn => {
                    if screen == Screen::InterludeQuest {
                        runtime.phase = InterludeQuestPhase::NeedRootList;
                        runtime.current_list = InterludeListKind::Root;
                    }
                }
                InterludeQuestPhase::RecoverStageMenu | InterludeQuestPhase::RecoverStageTerminal => {}
                InterludeQuestPhase::AwaitingConfirm => match screen {
                    Screen::SupportSelect
                    | Screen::TeamConfirm
                    | Screen::TeamConfirmInterlude
                    | Screen::FormationLimitDialog
                    | Screen::AutoFormationDialog
                    | Screen::EmptySlotAutoFormationDialog
                    | Screen::FormationEditor => {
                        runtime.phase = InterludeQuestPhase::InQuest;
                    }
                    Screen::APRecovery => {
                        runtime.phase = InterludeQuestPhase::AwaitingReturn;
                    }
                    Screen::InterludeQuest => {
                        runtime.phase = InterludeQuestPhase::NeedRootList;
                        runtime.current_list = InterludeListKind::Root;
                    }
                    Screen::InterludeStage => {
                        runtime.phase = InterludeQuestPhase::NeedStageList;
                        runtime.current_list = InterludeListKind::Stage;
                    }
                    _ => {}
                },
                InterludeQuestPhase::AwaitingDeparture => match screen {
                    Screen::SupportSelect
                    | Screen::TeamConfirm
                    | Screen::TeamConfirmInterlude
                    | Screen::FormationLimitDialog
                    | Screen::AutoFormationDialog
                    | Screen::EmptySlotAutoFormationDialog
                    | Screen::FormationEditor => {
                        runtime.phase = InterludeQuestPhase::InQuest;
                    }
                    Screen::APRecovery => {
                        runtime.phase = InterludeQuestPhase::AwaitingReturn;
                    }
                    Screen::InterludeQuest => {
                        runtime.phase = InterludeQuestPhase::NeedRootList;
                        runtime.current_list = InterludeListKind::Root;
                    }
                    Screen::InterludeStage => {
                        runtime.phase = InterludeQuestPhase::NeedStageList;
                        runtime.current_list = InterludeListKind::Stage;
                    }
                    _ => {}
                },
                InterludeQuestPhase::InQuest => {
                    if runtime.skip_task_after_formation_dialog && screen == Screen::InterludeQuest {
                        runtime.remember_handled(runtime.current_signature.clone());
                        runtime.single_failed |= runtime.config.task.mode == InterludeQuestMode::Single;
                        runtime.phase = InterludeQuestPhase::NeedRootList;
                        runtime.current_list = InterludeListKind::Root;
                        runtime.skip_task_after_formation_dialog = false;
                        runtime.skip_task_returning_to_support = false;
                        runtime.selecting_restricted_npc = false;
                        runtime.current_signature = None;
                        runtime.repeat_attempts = 0;
                        runtime.list_swipes = 0;
                        self.battle = BattleState::new();
                    } else if screen == Screen::InterludeQuest || screen == Screen::InterludeStage {
                        runtime.phase = InterludeQuestPhase::AwaitingReturn;
                    }
                }
                InterludeQuestPhase::AwaitingReturn => match screen {
                    Screen::InterludeQuest => {
                        if runtime.skip_task_after_formation_dialog {
                            runtime.remember_handled(runtime.current_signature.clone());
                            runtime.single_failed |= runtime.config.task.mode == InterludeQuestMode::Single;
                            runtime.skip_task_after_formation_dialog = false;
                            runtime.skip_task_returning_to_support = false;
                            runtime.selecting_restricted_npc = false;
                        }
                        runtime.phase = InterludeQuestPhase::NeedRootList;
                        runtime.current_list = InterludeListKind::Root;
                        runtime.current_signature = None;
                        runtime.repeat_attempts = 0;
                        runtime.list_swipes = 0;
                        self.battle = BattleState::new();
                    }
                    Screen::InterludeStage => {
                        runtime.phase = InterludeQuestPhase::NeedStageList;
                        runtime.current_list = InterludeListKind::Stage;
                        runtime.current_signature = None;
                        runtime.repeat_attempts = 0;
                        runtime.list_swipes = 0;
                        self.battle = BattleState::new();
                    }
                    _ => {}
                },
                InterludeQuestPhase::NeedRootList | InterludeQuestPhase::NeedStageList => {}
                InterludeQuestPhase::Finished => {}
            }
            (previous, runtime.phase)
        };

        if phase != observation {
            if let Some(message) = interlude_transition_message(phase) {
                self.emit("InterludeQuest", message);
            }
        }
        true
    }

    pub(crate) fn interlude_stage_recovery_active(&self) -> bool {
        self.interlude_quest.as_ref().is_some_and(|runtime| matches!(
            runtime.phase,
            InterludeQuestPhase::RecoverStageMenu | InterludeQuestPhase::RecoverStageTerminal
        ))
    }

    /// Tap the bottom「请点击游戏界面」prompt of whichever tap-to-continue
    /// reward page is showing: stage recovery after a battle, or the
    ///「任务完成/获得报酬」page of a no-battle quest.
    pub(crate) fn try_interlude_continue_prompt(&mut self) -> AutomationResult<bool> {
        if self.interlude_stage_recovery_active()
            || !self.interlude_quest.as_ref().is_some_and(|runtime| {
                runtime.can_dismiss_stage_continue_prompt()
                    || runtime.can_dismiss_quest_continue_prompt()
            })
        {
            return Ok(false);
        }
        let Some(point) = self.probe_interlude_continue_prompt()? else {
            return Ok(false);
        };
        if let Some(runtime) = self.interlude_quest.as_mut() {
            let stage_recovery = runtime.can_recover_stage();
            runtime.continue_prompt_tapped = true;
            runtime.prompt_detail_polls = 0;
            runtime.prompt_detail_probes = 0;
            if stage_recovery {
                runtime.advance_stage_wait();
            } else {
                runtime.quest_overlay_taps = runtime.quest_overlay_taps.saturating_add(1);
            }
        }
        self.emit("InterludeQuest", "检测到「请点击游戏界面」，点击提示继续");
        if self.tap_at("InterludeQuest", point) {
            thread::sleep(ACTION_DELAY);
        }
        Ok(true)
    }

    /// Probe the bottom「请点击游戏界面」prompt.
    ///
    /// The enhancement result page and the「技能获得强化」page each have their
    /// own template, while the new-CE reward card and the no-battle quest
    /// reward page render the same sentence on a dark overlay that can fall
    /// below the template threshold. OCR is the final fallback.
    fn probe_interlude_continue_prompt(&mut self) -> AutomationResult<Option<Point>> {
        for template in [
            "enhancement/result_click_prompt",
            "interlude/skill_power_up_continue_prompt",
        ] {
            let point = self
                .sidecar()
                .probe_template(None, template, STAGE_CONTINUE_PROMPT_REGION, 0.80, 1920)
                .recoverable()?
                .ok()
                .filter(|result| result.found)
                .map(|result| Point::new(result.x, result.y));
            if point.is_some() {
                return Ok(point);
            }
        }
        let Ok(ocr) = self
            .sidecar()
            .ocr_region(None, STAGE_CONTINUE_PROMPT_OCR_REGION)
            .recoverable()?
        else {
            return Ok(None);
        };
        Ok(interlude_stage_continue_prompt_point(&ocr.fragments))
    }

    /// Close the new-CE detail page opened by the prompt tap. That page is not
    /// one of the recognized screens, and its close button stays top-left
    /// instead of the lower position used by task-reward popups.
    pub(crate) fn try_interlude_prompt_detail_close(&mut self) -> AutomationResult<bool> {
        if self.interlude_stage_recovery_active()
            || !self.interlude_quest.as_ref().is_some_and(
                InterludeQuestRuntime::can_probe_prompt_detail,
            )
        {
            return Ok(false);
        }
        let exhausted = self.interlude_quest.as_mut().is_some_and(|runtime| {
            runtime.prompt_detail_probes = runtime.prompt_detail_probes.saturating_add(1);
            runtime.prompt_detail_probes > MAX_PROMPT_DETAIL_PROBES
        });
        if exhausted {
            if let Some(runtime) = self.interlude_quest.as_mut() {
                runtime.continue_prompt_tapped = false;
            }
            return Ok(false);
        }
        let Ok(ocr) = self
            .sidecar()
            .ocr_region(None, FULL_FRAME_REGION)
            .recoverable()?
        else {
            return Ok(false);
        };
        // The interlude and stage lists share the same top-left「关闭」button,
        // so list anchors always win over the detail-page heuristic.
        if interlude_list_anchor_visible(&ocr.fragments) {
            self.reset_prompt_detail_settle();
            return Ok(false);
        }
        let Some(point) = interlude_stage_detail_close_point(&ocr.fragments) else {
            self.reset_prompt_detail_settle();
            return Ok(false);
        };
        let settled = self.interlude_quest.as_mut().is_some_and(|runtime| {
            runtime.prompt_detail_polls = runtime.prompt_detail_polls.saturating_add(1);
            runtime.prompt_detail_polls >= PROMPT_DETAIL_SETTLE_POLLS
        });
        if !settled {
            return Ok(false);
        }
        if let Some(runtime) = self.interlude_quest.as_mut() {
            let stage_recovery = runtime.can_recover_stage();
            runtime.continue_prompt_tapped = false;
            runtime.prompt_detail_polls = 0;
            if stage_recovery {
                runtime.advance_stage_wait();
            } else {
                runtime.quest_overlay_taps = runtime.quest_overlay_taps.saturating_add(1);
            }
        }
        self.emit("InterludeQuest", "检测到礼装详情，点击左上角关闭");
        if self.tap_at("InterludeQuest", point) {
            thread::sleep(ACTION_DELAY);
        }
        Ok(true)
    }

    fn reset_prompt_detail_settle(&mut self) {
        if let Some(runtime) = self.interlude_quest.as_mut() {
            runtime.prompt_detail_polls = 0;
        }
    }

    pub(crate) fn try_interlude_stage_menu(&mut self, screen: Screen) -> AutomationResult<bool> {
        if screen != Screen::Unknown
            || self.interlude_stage_recovery_active()
            || !self.interlude_quest.as_ref().is_some_and(|runtime| {
                runtime.can_recover_stage() && runtime.stage_waiting(screen)
            })
        {
            return Ok(false);
        }
        let Some(point) = self.probe_interlude_stage_menu()? else {
            return Ok(false);
        };
        self.open_interlude_stage_menu(point);
        Ok(true)
    }

    fn probe_interlude_stage_menu(&mut self) -> AutomationResult<Option<Point>> {
        Ok(self.sidecar()
            .find_element_with_reference_width(
                None,
                "interlude/button_stage_menu",
                MENU_BUTTON_REGION,
                0.90,
                1920.0,
            )
            .recoverable()?
            .ok()
            .flatten())
    }

    fn open_interlude_stage_menu(&mut self, point: Point) {
        self.emit("InterludeQuest", "检测到舞台右下角菜单，尝试返回终端");
        if self.tap_at("InterludeQuest", point) {
            if let Some(runtime) = self.interlude_quest.as_mut() {
                runtime.phase = InterludeQuestPhase::RecoverStageMenu;
                runtime.stage_wait_polls = 0;
                runtime.last_stage_menu_tap = Some(Instant::now());
            }
            thread::sleep(ACTION_DELAY);
        }
    }

    /// Consume stalled stage frames before generic battle/unknown timeouts.
    pub(crate) fn handle_interlude_stage_wait(&mut self, screen: Screen) -> AutomationResult<bool> {
        let Some(runtime) = self.interlude_quest.as_mut() else {
            return Ok(false);
        };
        let phase = runtime.phase;
        if phase == InterludeQuestPhase::RecoverStageTerminal && screen == Screen::Main {
            runtime.phase = InterludeQuestPhase::NavigateMain;
            runtime.current_list = InterludeListKind::Root;
            runtime.stage_wait_polls = 0;
            runtime.navigation_done = false;
            runtime.saw_battle_result = false;
            runtime.main_scroll = InterludeNavigationScroll::default();
            runtime.gate_scroll = InterludeNavigationScroll::default();
            runtime.navigation = InterludeNavigation::default();
            runtime.list_swipes = 0;
            runtime.awaiting_battle_start = false;
            runtime.last_dialog_at = None;
            self.battle = BattleState::new();
            self.emit("InterludeQuest", "已返回终端，重新进入迦勒底之门 → 幕间物语");
            return Ok(false);
        }
        let waiting_for_menu = phase == InterludeQuestPhase::RecoverStageMenu;
        let waiting_for_main = phase == InterludeQuestPhase::RecoverStageTerminal;
        if !waiting_for_menu && !waiting_for_main && !runtime.stage_waiting(screen) {
            return Ok(false);
        }
        let exhausted = runtime.advance_stage_wait();
        if waiting_for_menu {
            if let Some(point) = self.find_interlude_navigation_label(OPEN_MENU_REGION, &["终端"])? {
                self.emit("InterludeQuest", "舞台恢复：点击终端");
                if self.tap_at("InterludeQuest", point) {
                    if let Some(runtime) = self.interlude_quest.as_mut() {
                        runtime.phase = InterludeQuestPhase::RecoverStageTerminal;
                        runtime.stage_wait_polls = 0;
                    }
                    thread::sleep(ACTION_DELAY);
                }
                return Ok(true);
            }
            if exhausted {
                return Err("舞台恢复失败：菜单未展开或未找到「终端」，已停止".into());
            }
            if self.interlude_quest.as_ref().is_some_and(|runtime| {
                runtime.stage_menu_retry_due(Instant::now())
            }) {
                let menu = match self.probe_interlude_stage_menu()? {
                    Some(point) => Some(point),
                    None => self.find_interlude_navigation_label(MENU_BUTTON_REGION, &["菜单", "MENU"])?,
                };
                if let Some(point) = menu {
                    self.emit("InterludeQuest", "舞台菜单尚未展开，重新点击菜单");
                    if self.tap_at("InterludeQuest", point) {
                        if let Some(runtime) = self.interlude_quest.as_mut() {
                            runtime.last_stage_menu_tap = Some(Instant::now());
                        }
                        thread::sleep(ACTION_DELAY);
                    }
                }
            }
        } else if waiting_for_main {
            if exhausted {
                return Err("舞台恢复失败：点击「终端」后未回到主界面，已停止".into());
            }
        } else if exhausted {
            if !runtime.can_recover_stage() {
                return Err("等待舞台画面切换超时（尚未识别到战斗结算），已停止".into());
            }
            let Some(point) = self.find_interlude_navigation_label(MENU_BUTTON_REGION, &["菜单", "MENU"])? else {
                return Err("舞台等待达到重试上限，右下角未检测到「菜单」，已停止".into());
            };
            self.open_interlude_stage_menu(point);
        } else {
            let runtime = self.interlude_quest.as_ref().unwrap();
            self.emit("InterludeQuest", &format!(
                "等待舞台画面切换… ({}/{})",
                runtime.stage_wait_polls, runtime.config.task.stage_recovery_retry_limit.max(1)
            ));
        }
        Ok(true)
    }

    fn find_interlude_navigation_label(
        &mut self, region: NormRect, labels: &[&str],
    ) -> AutomationResult<Option<Point>> {
        Ok(self.sidecar().ocr_region(None, region).recoverable()?.ok()
            .and_then(|ocr| interlude_navigation_label(&ocr.fragments, labels)))
    }

    /// Confirm the destination from fresh frames instead of assuming the touch worked.
    pub(crate) fn handle_interlude_navigation_wait(&mut self, screen: Screen) -> AutomationResult<bool> {
        let Some(runtime) = self.interlude_quest.as_mut() else {
            return Ok(false);
        };
        let (source, target, template, label) = match runtime.phase {
            InterludeQuestPhase::NavigateMain => (
                Screen::Main, Screen::ChaldeaGate, "main/main_chaldea_gate", "迦勒底之门",
            ),
            InterludeQuestPhase::NavigateGate => (
                Screen::ChaldeaGate, Screen::InterludeQuest, "main/main_interlude", "幕间物语",
            ),
            _ => return Ok(false),
        };
        let pending = runtime.navigation.last_attempt.is_some();
        let gate = runtime.navigation.gate(source, target, screen, Instant::now());
        match gate {
            NavigationGate::Ready => Ok(false),
            NavigationGate::Wait => Ok(pending || matches!(screen,
                Screen::Main | Screen::ChaldeaGate | Screen::InterludeQuest | Screen::InterludeStage
            )),
            NavigationGate::Confirmed => {
                runtime.navigation.last_attempt = None;
                runtime.navigation.attempts = 0;
                self.emit("InterludeQuest", &format!("已确认进入{label}"));
                Ok(false)
            }
            NavigationGate::Retry => {
                self.emit("InterludeQuest", &format!("仍在原页面，重新定位「{label}」入口"));
                let clicked = self.tap_named_entry(template, label, NAV_ENTRY_REGION)?;
                self.note_interlude_navigation_attempt(label, clicked);
                Ok(true)
            }
            NavigationGate::TimedOut => Err(format!("点击入口后未确认进入「{label}」，已停止").into()),
        }
    }

    fn note_interlude_navigation_attempt(&mut self, label: &str, clicked: bool) {
        if let Some(runtime) = self.interlude_quest.as_mut() {
            runtime.navigation.note_attempt(Instant::now());
        }
        if clicked {
            self.emit("InterludeQuest", &format!("等待确认进入{label}…"));
        }
    }

    pub(crate) fn handle_interlude_quest_screen(&mut self, screen: Screen) -> AutomationResult<()> {
        let Some(runtime) = self.interlude_quest.as_ref() else {
            return Ok(());
        };
        match runtime.phase {
            InterludeQuestPhase::NavigateMain if screen == Screen::Main => self.handle_interlude_navigate_main(),
            InterludeQuestPhase::NavigateGate if screen == Screen::ChaldeaGate => self.handle_interlude_navigate_gate(),
            InterludeQuestPhase::NeedRootList => {
                self.handle_interlude_list(InterludeListKind::Root)
            }
            InterludeQuestPhase::NeedStageList => {
                self.handle_interlude_list(InterludeListKind::Stage)
            }
            InterludeQuestPhase::AwaitingStage => Ok(()),
            _ => Ok(()),
        }
    }

    fn handle_interlude_navigate_main(&mut self) -> AutomationResult<()> {
        if self.tap_named_entry("main/main_chaldea_gate", "迦勒底之门", NAV_ENTRY_REGION)? {
            self.note_interlude_navigation_attempt("迦勒底之门", true);
            return Ok(());
        }
        if self.reset_interlude_navigation_top(false)? {
            return Ok(());
        }
        {
            let Some(runtime) = self.interlude_quest.as_mut() else {
                return Ok(());
            };
            if runtime.main_scroll.forward_swipes >= MAX_NAVIGATION_SWIPES {
                self.fail_action(
                    "InterludeQuest",
                    "寻找迦勒底之门入口",
                    "主界面未找到迦勒底之门入口，已停止".into(),
                );
                return Ok(());
            }
            runtime.main_scroll.forward_swipes += 1;
        }
        self.emit_debug("InterludeQuest", "主界面滚动查找迦勒底之门入口");
        self.scroll_interlude_navigation_down();
        Ok(())
    }

    fn handle_interlude_navigate_gate(&mut self) -> AutomationResult<()> {
        if self.tap_named_entry("main/main_interlude", "幕间物语", NAV_ENTRY_REGION)? {
            self.note_interlude_navigation_attempt("幕间物语", true);
            return Ok(());
        }
        if self.reset_interlude_navigation_top(true)? {
            return Ok(());
        }
        {
            let Some(runtime) = self.interlude_quest.as_mut() else {
                return Ok(());
            };
            if runtime.gate_scroll.forward_swipes >= MAX_NAVIGATION_SWIPES {
                self.fail_action(
                    "InterludeQuest",
                    "寻找幕间物语入口",
                    "迦勒底之门菜单未找到幕间物语入口，已停止".into(),
                );
                return Ok(());
            }
            runtime.gate_scroll.forward_swipes += 1;
        }
        self.emit_debug("InterludeQuest", "迦勒底之门菜单滚动查找幕间物语入口");
        self.scroll_interlude_navigation_down();
        Ok(())
    }

    /// Move the navigation list toward its first page while the caller
    /// searches each page for the entry. Returns `true` while an upward swipe
    /// was issued and the caller should re-probe on the next frame. A single
    /// tap on the scrollbar top only pages the list up, so a terminal restored
    /// at the bottom can still stop short of「迦勒底之门」and scroll past it on
    /// the downward scan.
    fn reset_interlude_navigation_top(&mut self, gate: bool) -> AutomationResult<bool> {
        let (top_done, top_swipes) = match self.interlude_quest.as_ref() {
            Some(runtime) => {
                let scroll = if gate {
                    &runtime.gate_scroll
                } else {
                    &runtime.main_scroll
                };
                (scroll.top_done, scroll.top_swipes)
            }
            None => return Ok(false),
        };
        if top_done {
            return Ok(false);
        }
        let screen_name = if gate { "ChaldeaGate" } else { "Main" };
        let (at_top, has_thumb) = match self.probe_interlude_navigation_scrollbar(screen_name)? {
            InterludeScrollbarProbe::AtTop => (true, true),
            InterludeScrollbarProbe::Scrolled => (false, true),
            InterludeScrollbarProbe::Missing => (false, false),
            // Never treat a failed probe as evidence that the terminal does
            // not scroll; the bounded swipe budget owns the fallback.
            InterludeScrollbarProbe::Failed => (false, true),
        };
        // A list that fits on one screen has no scrollbar. Only trust that
        // after one swipe, so a missed thumb match on a scrolled list does not
        // end the reset immediately.
        let finished = interlude_navigation_top_finished(at_top, has_thumb, top_swipes);
        if finished {
            if let Some(runtime) = self.interlude_quest.as_mut() {
                let scroll = if gate {
                    &mut runtime.gate_scroll
                } else {
                    &mut runtime.main_scroll
                };
                scroll.top_done = true;
                scroll.top_swipes = 0;
                scroll.forward_swipes = 0;
            }
            self.emit_debug("InterludeQuest", "入口列表已回到顶部，开始向下查找入口");
            return Ok(false);
        }
        if let Some(runtime) = self.interlude_quest.as_mut() {
            let scroll = if gate {
                &mut runtime.gate_scroll
            } else {
                &mut runtime.main_scroll
            };
            scroll.top_swipes += 1;
        }
        self.emit_debug("InterludeQuest", "入口列表向上滚动到顶部");
        self.scroll_interlude_navigation_up();
        Ok(true)
    }

    fn probe_interlude_navigation_scrollbar(
        &mut self,
        screen_name: &str,
    ) -> AutomationResult<InterludeScrollbarProbe> {
        match self
            .sidecar()
            .find_element_by_name(None, screen_name, "scroll_thumb_start")
            .recoverable()?
        {
            Ok(result) if !result.found => Ok(InterludeScrollbarProbe::Missing),
            Ok(result) if interlude_scrollbar_is_at_top(result.y) => {
                Ok(InterludeScrollbarProbe::AtTop)
            }
            Ok(_) => Ok(InterludeScrollbarProbe::Scrolled),
            Err(error) => {
                self.emit_debug(
                    "InterludeQuest",
                    &format!("探测 {screen_name} 入口列表滚动条失败: {error}"),
                );
                Ok(InterludeScrollbarProbe::Failed)
            }
        }
    }

    fn scroll_interlude_navigation_up(&mut self) {
        let _ = self.swipe_with_settle_at(
            "InterludeQuest",
            Point::new(MAIN_SCROLL_X, MAIN_SCROLL_TOP),
            Point::new(MAIN_SCROLL_X, MAIN_SCROLL_BOTTOM),
            500,
            250,
        );
        thread::sleep(ACTION_DELAY);
    }

    fn scroll_interlude_navigation_down(&mut self) {
        let _ = self.swipe_with_settle_at(
            "InterludeQuest",
            Point::new(MAIN_SCROLL_X, MAIN_SCROLL_BOTTOM),
            Point::new(MAIN_SCROLL_X, MAIN_SCROLL_TOP),
            500,
            250,
        );
        thread::sleep(ACTION_DELAY);
    }

    fn tap_named_entry(
        &mut self,
        template: &str,
        keyword: &str,
        region: NormRect,
    ) -> AutomationResult<bool> {
        let found = self
            .sidecar()
            .find_element_with_reference_width(None, template, region, 0.70, 1920.0)
            .recoverable()?
            .ok()
            .flatten();
        if let Some(point) = found {
            self.emit("InterludeQuest", &format!("点击入口 {template}"));
            return Ok(self.tap_at("InterludeQuest", point));
        }

        // Template miss fallback: OCR the entry area for the title text.
        let ocr = self.sidecar().ocr_region(None, region).recoverable()?.ok();
        if let Some(ocr) = ocr {
            if let Some(fragment) = ocr
                .fragments
                .into_iter()
                .find(|fragment| fragment.text.contains(keyword))
            {
                let point = Point::new(
                    fragment.region.x + fragment.region.w * 0.5,
                    fragment.region.y + fragment.region.h * 0.5,
                );
                self.emit("InterludeQuest", &format!("OCR 找到入口 {keyword}，点击"));
                return Ok(self.tap_at("InterludeQuest", point));
            }
        }
        Ok(false)
    }

    fn handle_interlude_list(&mut self, kind: InterludeListKind) -> AutomationResult<()> {
        if self
            .interlude_quest
            .as_ref()
            .is_some_and(|runtime| runtime.single_failed)
        {
            self.fail_action(
                "InterludeQuest",
                "完成指定幕间任务",
                "指定幕间任务未完成（已撤退或被跳过），本次运行停止".into(),
            );
            return Ok(());
        }
        let screen_name = match kind {
            InterludeListKind::Root => "InterludeQuest",
            InterludeListKind::Stage => "InterludeStage",
        };
        let rows = self
            .sidecar()
            .find_interlude_quest_rows(None)
            .recoverable()?
            .map_err(|error| error.to_string());
        let rows = match rows {
            Ok(rows) => rows.rows,
            Err(error) => {
                self.fail_action("InterludeQuest", "识别幕间物语任务列表", error);
                return Ok(());
            }
        };

        if let Some(runtime) = self.interlude_quest.as_mut() {
            let limit = runtime.config.task.max_repeat_attempts;
            let exhausted: Vec<String> = rows
                .iter()
                .filter(|row| {
                    row.actionable
                        && runtime.current_signature.as_deref()
                            == Some(row.title_signature.as_str())
                        && runtime.repeat_attempts >= limit
                })
                .map(|row| row.title_signature.clone())
                .collect();
            for signature in exhausted {
                if runtime.config.task.mode == InterludeQuestMode::Single
                    && runtime.current_signature.as_deref() == Some(signature.as_str())
                {
                    runtime.single_failed = true;
                }
                runtime.remember_handled(Some(signature));
            }
        }
        let target_match = {
            let Some(runtime) = self.interlude_quest.as_ref() else {
                return Ok(());
            };
            runtime.config.target.as_ref().map(|target| {
                rows.iter()
                    .find(|row| {
                        row.actionable
                            && interlude_title_signature_matches(
                                &row.title_signature,
                                &target.title_signature,
                            )
                    })
                    .cloned()
            })
        };
        if let Some(target) = self
            .interlude_quest
            .as_ref()
            .and_then(|runtime| runtime.config.target.as_ref())
        {
            let present = rows.iter().any(|row| {
                interlude_title_signature_matches(&row.title_signature, &target.title_signature)
            });
            let actionable = target_match.as_ref().is_some_and(|row| row.is_some());
            if let Some(runtime) = self.interlude_quest.as_mut() {
                if actionable {
                    runtime.target_seen = true;
                    runtime.target_unavailable = false;
                } else if present {
                    runtime.target_unavailable = true;
                }
            }
        }
        if let Some(Some(row)) = &target_match {
            if let Some(runtime) = self.interlude_quest.as_mut() {
                runtime.target_seen = true;
            }
            let point = Point::new(
                row.title_region.x + row.title_region.w * 0.5,
                row.title_region.y + row.title_region.h * 0.5,
            );
            self.emit("InterludeQuest", "选择指定幕间任务");
            if !self.tap_at("InterludeQuest", point) {
                return Ok(());
            }
            self.reset_interlude_support_search();
            if let Some(runtime) = self.interlude_quest.as_mut() {
                runtime.enter_selected_row(row, kind);
            }
            thread::sleep(ACTION_DELAY);
            return Ok(());
        }
        let single_target = self.interlude_quest.as_ref().and_then(|runtime| {
            runtime
                .config
                .target
                .as_ref()
                .map(|_| runtime.config.task.mode)
        });
        let selected = if single_target == Some(InterludeQuestMode::Single) {
            None
        } else {
            let Some(runtime) = self.interlude_quest.as_ref() else {
                return Ok(());
            };
            rows.iter()
                .filter(|row| row.actionable)
                .filter(|row| !runtime.is_handled(&row.title_signature))
                .filter(|row| {
                    !(runtime.current_signature.as_deref() == Some(row.title_signature.as_str())
                        && runtime.repeat_attempts >= runtime.config.task.max_repeat_attempts)
                })
                .min_by(|a, b| {
                    a.title_region
                        .y
                        .partial_cmp(&b.title_region.y)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .cloned()
        };

        let unavailable = rows.iter().filter(|row| !row.actionable).count() as u32;
        if let Some(runtime) = self.interlude_quest.as_mut() {
            runtime.unavailable_count = unavailable;
        }

        if let Some(row) = selected {
            let point = Point::new(
                row.title_region.x + row.title_region.w * 0.5,
                row.title_region.y + row.title_region.h * 0.5,
            );
            self.emit("InterludeQuest", &format!("选择幕间任务（{}）", row.kind));
            if !self.tap_at("InterludeQuest", point) {
                return Ok(());
            }
            self.reset_interlude_support_search();
            if let Some(runtime) = self.interlude_quest.as_mut() {
                runtime.enter_selected_row(&row, kind);
            }
            thread::sleep(ACTION_DELAY);
            return Ok(());
        }

        // No playable row on the visible page. Scroll further, or finish.
        let at_bottom = self
            .sidecar()
            .find_element_by_name(None, screen_name, "list_scroll_end")
            .recoverable()?
            .map(|result| result.found)
            .unwrap_or(false);
        let swipes = self
            .interlude_quest
            .as_ref()
            .map(|runtime| runtime.list_swipes)
            .unwrap_or(0);
        if at_bottom || swipes >= MAX_LIST_SWIPES {
            let single = self
                .interlude_quest
                .as_ref()
                .is_some_and(|runtime| runtime.config.task.mode == InterludeQuestMode::Single);
            if single {
                let failed = self
                    .interlude_quest
                    .as_ref()
                    .is_some_and(|runtime| runtime.single_failed);
                if failed {
                    self.fail_action(
                        "InterludeQuest",
                        "完成指定幕间任务",
                        "指定幕间任务未完成（已撤退或被跳过），本次运行停止".into(),
                    );
                    return Ok(());
                }
                let unavailable = self
                    .interlude_quest
                    .as_ref()
                    .is_some_and(|runtime| runtime.target_unavailable);
                if unavailable {
                    self.fail_action(
                        "InterludeQuest",
                        "完成指定幕间任务",
                        "指定幕间任务当前不可挑战（可能被遮罩/未开放），本次运行停止".into(),
                    );
                    return Ok(());
                }
                let seen = self
                    .interlude_quest
                    .as_ref()
                    .is_some_and(|runtime| runtime.target_seen);
                if seen {
                    if let Some(runtime) = self.interlude_quest.as_mut() {
                        runtime.completed_count = 1;
                    }
                    self.interlude_finish();
                } else {
                    self.fail_action(
                        "InterludeQuest",
                        "定位指定幕间任务",
                        "所选的幕间任务不在当前列表位置，请重新截图选择".into(),
                    );
                }
                return Ok(());
            }
            if kind == InterludeListKind::Stage {
                self.emit("InterludeQuest", "场景内没有可打幕间，返回幕间物语列表");
                if self.tap_at("InterludeQuest", Point::new(0.085, 0.178)) {
                    if let Some(runtime) = self.interlude_quest.as_mut() {
                        runtime.phase = InterludeQuestPhase::AwaitingStageReturn;
                        runtime.stage_wait_polls = 0;
                        runtime.list_swipes = 0;
                    }
                    thread::sleep(ACTION_DELAY);
                }
                return Ok(());
            }
            self.interlude_finish();
            return Ok(());
        }

        if let Some(runtime) = self.interlude_quest.as_mut() {
            runtime.list_swipes = runtime.list_swipes.saturating_add(1);
        }
        self.emit_debug("InterludeQuest", "当前页没有可打任务，向下滚动");
        let _ = self.swipe_with_settle_at(
            "InterludeQuest",
            Point::new(LIST_SCROLL_X, LIST_SCROLL_BOTTOM),
            Point::new(LIST_SCROLL_X, LIST_SCROLL_TOP),
            500,
            250,
        );
        thread::sleep(ACTION_DELAY);
        Ok(())
    }

    pub(crate) fn handle_interlude_confirm(&mut self, screen: Screen) -> AutomationResult<()> {
        match screen {
            Screen::DialogueBattleQuestConfirm => {
                let start = self
                    .sidecar()
                    .find_element_by_name(None, "DialogueBattleQuestConfirm", "start")
                    .recoverable()??;
                if start.found
                    && self.tap_at("InterludeQuest", Point::new(start.x, start.y))
                {
                    self.emit("InterludeQuest", "已确认剧情选择会影响战斗，等待任务确认");
                    thread::sleep(ACTION_DELAY);
                }
            }
            Screen::QuestConfirm => {
                self.emit("InterludeQuest", "确认任务，点击开始");
                if self.tap_at("InterludeQuest", QUEST_CONFIRM_START) {
                    if let Some(runtime) = self.interlude_quest.as_mut() {
                        runtime.phase = InterludeQuestPhase::AwaitingDeparture;
                    }
                    thread::sleep(ACTION_DELAY);
                }
            }
            Screen::TurnLimitQuestConfirm => {
                let allow = self
                    .interlude_quest
                    .as_ref()
                    .map(|runtime| runtime.config.task.allow_turn_limit_quest)
                    .unwrap_or(false);
                if allow {
                    self.emit("InterludeQuest", "允许规定回合数任务，点击开始");
                    if self.tap_at("InterludeQuest", QUEST_CONFIRM_START) {
                        if let Some(runtime) = self.interlude_quest.as_mut() {
                            runtime.phase = InterludeQuestPhase::AwaitingDeparture;
                        }
                        thread::sleep(ACTION_DELAY);
                    }
                } else {
                    self.emit("InterludeQuest", "跳过规定回合数任务");
                    let _ = self.tap_at("InterludeQuest", QUEST_CONFIRM_CANCEL);
                    if let Some(runtime) = self.interlude_quest.as_mut() {
                        let signature = runtime.current_signature.clone();
                        runtime.remember_handled(signature);
                        if runtime.config.task.mode == InterludeQuestMode::Single {
                            runtime.single_failed = true;
                        }
                        runtime.phase = InterludeQuestPhase::AwaitingConfirm;
                    }
                    thread::sleep(ACTION_DELAY);
                }
            }
            Screen::NoBattleQuestConfirm => {
                self.emit("InterludeQuest", "无战斗任务，点击任务开始");
                if self.tap_at("InterludeQuest", QUEST_CONFIRM_START) {
                    if let Some(runtime) = self.interlude_quest.as_mut() {
                        runtime.phase = InterludeQuestPhase::AwaitingReturn;
                        runtime.consecutive_failures = 0;
                    }
                    thread::sleep(ACTION_DELAY);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Consume dialogue before the main loop observes or routes the base screen.
    pub(crate) fn probe_interlude_dialogue(&mut self, screen: Screen) -> AutomationResult<bool> {
        if self.interlude_quest.is_none() {
            return Ok(false);
        }
        if screen == Screen::DialogSkipConfirm {
            self.note_interlude_dialogue(true);
            self.emit("InterludeQuest", "确认跳过剧情");
            if self.tap_at("InterludeQuest", DIALOGUE_YES) {
                thread::sleep(ACTION_DELAY);
            }
            return Ok(true);
        }

        let choices = match self.sidecar().find_interlude_dialogue_choices().recoverable()? {
            Ok(choices) => choices,
            Err(error) => {
                self.emit_debug("InterludeQuest", &format!("剧情选项识别失败: {error}"));
                // A failed probe cannot establish that skipping is safe.
                return Ok(false);
            }
        };
        if let Some(&point) = choices.first() {
            self.select_interlude_dialogue_choice(point);
            return Ok(true);
        }

        let skip = self
            .sidecar()
            .find_element_with_reference_width(
                None,
                "interlude/button_skip",
                DIALOGUE_SKIP_REGION,
                0.62,
                1920.0,
            )
            .recoverable()?
            .ok()
            .flatten();
        let controls = self
            .sidecar()
            .find_element_with_reference_width(
                None,
                "interlude/dialogue_auto_button",
                NormRect {
                    x: 0.90,
                    y: 0.78,
                    w: 0.10,
                    h: 0.18,
                },
                0.80,
                1920.0,
            )
            .recoverable()?
            .ok()
            .flatten();
        let dialogue_box = self
            .sidecar()
            .find_element_with_reference_width(
                None,
                "interlude/dialogue_box_corner",
                NormRect {
                    x: 0.0,
                    y: 0.62,
                    w: 0.35,
                    h: 0.14,
                },
                0.70,
                1920.0,
            )
            .recoverable()?
            .ok()
            .flatten();
        let choice = self
            .sidecar()
            .find_element_with_reference_width(
                None,
                "interlude/dialogue_choice_corner",
                NormRect {
                    x: 0.09,
                    y: 0.17,
                    w: 0.08,
                    h: 0.48,
                },
                0.90,
                1920.0,
            )
            .recoverable()?
            .ok()
            .flatten();
        if let Some(corner) = choice {
            self.select_interlude_dialogue_choice(Point::new(0.5, corner.y));
            return Ok(true);
        }

        let mut skip = skip;
        if skip.is_none() && matches!(screen, Screen::Unknown | Screen::Dialog) {
            if let Some(runtime) = self.interlude_quest.as_mut() {
                runtime.dialogue_ocr_tick = runtime.dialogue_ocr_tick.wrapping_add(1);
                if runtime.dialogue_ocr_tick % 2 == 1 {
                    skip = self
                        .sidecar()
                        .ocr_region(None, DIALOGUE_SKIP_REGION)
                        .recoverable()?
                        .ok()
                        .and_then(|ocr| {
                            ocr.fragments.into_iter().find(|item| item.text.contains("跳过"))
                        })
                        .map(|item| {
                            Point::new(
                                item.region.x + item.region.w * 0.5,
                                item.region.y + item.region.h * 0.5,
                            )
                        });
                }
            }
        }
        if skip.is_none() && controls.is_none() && dialogue_box.is_none() && screen != Screen::Dialog {
            if screen != Screen::Unknown {
                if let Some(runtime) = self.interlude_quest.as_mut() {
                    runtime.last_dialog_at = None;
                    runtime.dialogue_skip_attempts = 0;
                }
            }
            return Ok(false);
        }

        self.note_interlude_dialogue(false);
        if let Some(point) = skip {
            let runtime = self.interlude_quest.as_ref().unwrap();
            if runtime.dialogue_skip_attempts < MAX_DIALOGUE_SKIPS {
                self.emit_debug("InterludeQuest", "点击跳过剧情");
                if self.tap_at("InterludeQuest", point) {
                    self.interlude_quest.as_mut().unwrap().dialogue_skip_attempts += 1;
                    thread::sleep(ACTION_DELAY);
                }
                return Ok(true);
            }
        }

        let _ = self.tap_at("InterludeQuest", DIALOGUE_ADVANCE);
        thread::sleep(ACTION_DELAY);
        Ok(true)
    }

    fn note_interlude_dialogue(&mut self, reset_skip_attempts: bool) {
        if let Some(runtime) = self.interlude_quest.as_mut() {
            runtime.note_dialogue(Instant::now());
            if reset_skip_attempts {
                runtime.dialogue_skip_attempts = 0;
            }
        }
    }

    fn select_interlude_dialogue_choice(&mut self, point: Point) {
        self.note_interlude_dialogue(true);
        self.emit("InterludeQuest", "选择剧情选项");
        if self.tap_at("InterludeQuest", point) {
            thread::sleep(ACTION_DELAY);
        }
    }

    pub(crate) fn handle_interlude_formation_dialog(&mut self, screen: Screen) -> AutomationResult<()> {
        match screen {
            Screen::FormationUnsatisfiedDialog => {
                if let Some(runtime) = self.interlude_quest.as_mut() {
                    runtime.skip_task_after_formation_dialog = true;
                    runtime.skip_task_returning_to_support = false;
                    runtime.awaiting_battle_start = false;
                }
                self.battle = BattleState::new();
                self.emit("InterludeQuest", "编成条件无法满足，关闭提示并返回助战选择");
                let close = self
                    .sidecar()
                    .find_element_by_name(None, "FormationUnsatisfiedDialog", "close")
                    .recoverable()??;
                if close.found {
                    let _ = self.tap_at("InterludeQuest", Point::new(close.x, close.y));
                    thread::sleep(ACTION_DELAY);
                }
            }
            Screen::FormationSourceDialog => {
                self.reset_interlude_support_search();
                if let Some(runtime) = self.interlude_quest.as_mut() {
                    runtime.selecting_restricted_npc = true;
                    runtime.restricted_servant_required = false;
                    runtime.npc_support_taps = 0;
                }
                let button = self
                    .sidecar()
                    .find_element_by_name(None, "FormationSourceDialog", "support_formation_source")
                    .recoverable()??;
                if !button.found {
                    return Err("未找到「从助战中编队」选项，无法填入指定 NPC".into());
                }
                self.emit("InterludeQuest", "选择从助战中编队");
                if self.tap_at("InterludeQuest", Point::new(button.x, button.y)) {
                    thread::sleep(ACTION_DELAY);
                }
            }
            Screen::FormationConditionDialog => {
                self.emit("InterludeQuest", "关闭编成条件弹窗，随后重新检查受限栏位");
                let _ = self.tap_at("InterludeQuest", FORMATION_LIMIT_CLOSE);
            }
            Screen::FormationLimitDialog => {
                self.emit("InterludeQuest", "关闭编队限制提示");
                let _ = self.tap_at("InterludeQuest", FORMATION_LIMIT_CLOSE);
            }
            Screen::AutoFormationDialog => {
                let auto = self
                    .interlude_quest
                    .as_ref()
                    .map(|runtime| runtime.config.task.auto_formation)
                    .unwrap_or(true);
                let point = if auto {
                    AUTO_FORMATION_RIGHT
                } else {
                    AUTO_FORMATION_LEFT
                };
                self.emit(
                    "InterludeQuest",
                    if auto {
                        "选择自动编成"
                    } else {
                        "选择不进行自动编成"
                    },
                );
                let _ = self.tap_at("InterludeQuest", point);
            }
            Screen::EmptySlotAutoFormationDialog => {
                self.emit("InterludeQuest", "队伍有空位，选择自动编成");
                let _ = self.tap_at("InterludeQuest", AUTO_FORMATION_RIGHT);
            }
            Screen::FormationEditor => {
                self.emit("InterludeQuest", "确认自动编成队伍");
                let _ = self.tap_at("InterludeQuest", FORMATION_DECIDE);
            }
            _ => {}
        }
        thread::sleep(ACTION_DELAY);
        Ok(())
    }

    pub(crate) fn handle_interlude_battle_continue(&mut self) {
        let Some(runtime) = self.interlude_quest.as_ref() else {
            return;
        };
        let want_charm = runtime.config.task.defeat_strategy
            == InterludeDefeatStrategy::CommandSpell
            && !runtime.charm_used_this_run;
        if want_charm {
            let charm = self
                .sidecar()
                .find_element_with_reference_width(
                    None,
                    "interlude/button_command_spell",
                    NormRect {
                        x: 0.36,
                        y: 0.40,
                        w: 0.28,
                        h: 0.10,
                    },
                    0.72,
                    1920.0,
                )
                .recoverable()
                .ok()
                .and_then(|result| result.ok())
                .flatten();
            if let Some(point) = charm {
                self.emit("InterludeQuest", "使用令咒续关");
                if self.tap_at("InterludeQuest", point) {
                    if let Some(runtime) = self.interlude_quest.as_mut() {
                        runtime.charm_used_this_run = true;
                    }
                    thread::sleep(ACTION_DELAY);
                }
                return;
            }
            self.emit("InterludeQuest", "令咒不可用，改为撤退");
        } else {
            self.emit("InterludeQuest", "战斗失败，撤退");
        }
        if self.tap_at("InterludeQuest", BATTLE_CONTINUE_RETREAT) {
            if let Some(runtime) = self.interlude_quest.as_mut() {
                runtime.retreat_pending = true;
            }
            thread::sleep(ACTION_DELAY);
        }
    }

    pub(crate) fn handle_interlude_charm_confirm(&mut self) {
        self.emit("InterludeQuest", "确认使用令咒");
        if self.tap_at("InterludeQuest", CHARM_CONFIRM_DECIDE) {
            self.battle = BattleState::new();
            if let Some(runtime) = self.interlude_quest.as_mut() {
                runtime.phase = InterludeQuestPhase::InQuest;
            }
            thread::sleep(ACTION_DELAY);
        }
    }

    /// Save one live frame when the interlude flow has been stuck on Unknown
    /// for a while; makes "what screen is it waiting for" debuggable.
    pub(crate) fn capture_interlude_unknown_frame(&mut self, count: u32) {
        let result = (|| -> Result<PathBuf, String> {
            let dir = crate::paths::app_data_dir(&self.app_handle)
                .join("debug")
                .join("interlude-quest");
            std::fs::create_dir_all(&dir).map_err(|error| format!("创建目录失败: {error}"))?;
            let path = dir.join(format!(
                "unknown-{}-{count}.png",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_millis())
                    .unwrap_or(0)
            ));
            let png = self
                .sidecar()
                .get_frame_png(0.0)
                .map_err(|error| error.to_string())?;
            std::fs::write(&path, png).map_err(|error| format!("写入失败: {error}"))?;
            Ok(path)
        })();
        match result {
            Ok(path) => self.emit_warn(
                "InterludeQuest",
                &format!("未知画面截图已保存: {}", path.display()),
            ),
            Err(error) => {
                self.emit_debug("InterludeQuest", &format!("未知画面截图保存失败: {error}"))
            }
        }
    }

    pub(crate) fn tap_interlude_return_if_due(&mut self, screen: Screen) -> bool {
        if screen != Screen::Unknown || !self.interlude_quest.as_mut().is_some_and(|runtime| {
            runtime.return_list_tap_due(Instant::now())
        }) {
            return false;
        }
        self.interlude_quest.as_mut().unwrap().last_return_list_tap = Some(Instant::now());
        self.emit("InterludeQuest", "等待返回列表，点击游戏界面继续");
        if self.tap_at("InterludeQuest", RETURN_LIST_TAP) {
            thread::sleep(ACTION_DELAY);
        }
        true
    }

    pub(crate) fn tap_interlude_result_popup_if_due(&mut self, previous: Screen) -> bool {
        if !self.interlude_quest.as_mut().is_some_and(|runtime| {
            runtime.should_tap_result_popup(previous, Instant::now())
        }) {
            return false;
        }
        self.emit("InterludeQuest", "等待结算切换，尝试点击屏幕关闭报酬提示");
        if self.tap_at("InterludeQuest", BATTLE_RESULT_POPUP_SKIP) {
            thread::sleep(ACTION_DELAY);
        }
        true
    }

    /// Close one recognized reward popup. The next poll reads a fresh frame
    /// because more rewards may follow without a list frame between them.
    pub(crate) fn handle_interlude_reward_popup(&mut self) -> AutomationResult<bool> {
        if !self.interlude_quest.as_ref().is_some_and(|runtime| {
            matches!(runtime.phase, InterludeQuestPhase::InQuest | InterludeQuestPhase::AwaitingReturn)
        }) {
            return Ok(false);
        }
        let ocr = match self
            .sidecar()
            .ocr_region(
                None,
                NormRect {
                    x: 0.10,
                    y: 0.10,
                    w: 0.80,
                    h: 0.87,
                },
            )
            .recoverable()?
        {
            Ok(ocr) => ocr,
            Err(_) => return Ok(false),
        };
        let Some(point) = interlude_reward_close_point(&ocr.fragments) else {
            return Ok(false);
        };
        self.mark_interlude_return_pending();
        self.emit("InterludeQuest", "识别到任务报酬，点击关闭");
        if self.tap_at("InterludeQuest", point) {
            thread::sleep(ACTION_DELAY);
        }
        Ok(true)
    }

    pub(crate) fn handle_interlude_unlocked(&mut self) -> AutomationResult<()> {
        let button = self
            .sidecar()
            .find_element_by_name(None, "InterludeUnlocked", "go_to_interlude")
            .recoverable()?
            .ok()
            .filter(|button| button.found);
        if let Some(button) = button {
            self.emit("InterludeQuest", "检测到新幕间物语，点击前往幕间物语");
            if self.tap_at("InterludeQuest", Point::new(button.x, button.y)) {
                self.mark_interlude_return_pending();
                thread::sleep(ACTION_DELAY);
            }
        }
        Ok(())
    }

    /// Close the CN「强化关卡已开放！」notice. The game returns to the
    /// interlude list afterwards; keep the current phase so the existing
    /// return/role detection decides where to continue.
    pub(crate) fn handle_interlude_rank_up_unlock(&mut self) -> AutomationResult<bool> {
        if self.server != Server::Cn {
            return Ok(false);
        }
        let title = self
            .probe_interlude_completion_element("rank_up_unlock_title")?
            .is_some();
        let open = if title {
            self.probe_interlude_completion_element("rank_up_unlock_open")?
                .is_some()
        } else {
            false
        };
        if !interlude_rank_up_unlock_ready(self.server, title, open) {
            return Ok(false);
        }
        let Some(close) = self.probe_interlude_completion_element("rank_up_unlock_close")? else {
            return Ok(false);
        };
        self.emit("InterludeQuest", "检测到强化关卡已开放，点击关闭");
        self.tap_at("InterludeQuest", close);
        thread::sleep(ACTION_DELAY);
        Ok(true)
    }

    fn probe_interlude_completion_element(
        &mut self,
        element: &str,
    ) -> AutomationResult<Option<Point>> {
        Ok(self
            .sidecar()
            .find_element_by_name(None, "InterludeCompletion", element)
            .recoverable()?
            .ok()
            .filter(|result| result.found)
            .map(|result| Point::new(result.x, result.y)))
    }

    pub(crate) fn handle_interlude_master_mission_update(&mut self) -> AutomationResult<()> {
        let close = self
            .sidecar()
            .find_element_by_name(None, "MasterMissionUpdate", "close")
            .recoverable()??;
        if close.found {
            self.emit("InterludeQuest", "关闭御主任务更新提示");
            if self.tap_at("InterludeQuest", Point::new(close.x, close.y)) {
                thread::sleep(ACTION_DELAY);
            }
        }
        Ok(())
    }

    pub(crate) fn handle_interlude_profile_update(&mut self) {
        self.emit("InterludeQuest", "关闭从者资料更新提示");
        if self.tap_at("InterludeQuest", Point::new(0.340, 0.770)) {
            thread::sleep(ACTION_DELAY);
        }
    }

    pub(crate) fn handle_interlude_retreat_confirm(&mut self) -> AutomationResult<()> {
        let button = self
            .sidecar()
            .find_element_by_name(None, "RetreatConfirm", "confirm_retreat")
            .recoverable()??;
        if button.found {
            self.emit("InterludeQuest", "确认撤退，点击决定");
            if self.tap_at("InterludeQuest", Point::new(button.x, button.y)) {
                thread::sleep(ACTION_DELAY);
            }
        }
        Ok(())
    }

    pub(crate) fn handle_interlude_retreat_notice(&mut self) {
        let pending = self.interlude_quest.as_ref().is_some_and(|runtime| runtime.retreat_pending);
        if !pending {
            self.emit_debug("InterludeQuest", "当前没有等待确认的撤退请求，忽略撤退提示识别");
            return;
        }
        self.emit("InterludeQuest", "关闭撤退提示");
        if self.tap_at("InterludeQuest", RETREAT_NOTICE_CLOSE) {
            let reached_limit = self.interlude_quest.as_mut().is_some_and(|runtime| {
                runtime.phase = InterludeQuestPhase::AwaitingReturn;
                runtime.finish_retreat()
            });
            thread::sleep(ACTION_DELAY);
            if reached_limit {
                self.fail_action(
                    "InterludeQuest",
                    "连续战斗失败",
                    "连续战斗失败达到上限，已停止幕间物语自动化".into(),
                );
            }
        }
    }

    fn reset_interlude_support_search(&mut self) {
        self.search = SupportSearch::default();
    }

    pub(crate) fn interlude_restricted_selection_active(&self) -> bool {
        self.interlude_quest.as_ref().is_some_and(|runtime| runtime.selecting_restricted_npc)
    }

    pub(crate) fn handle_interlude_support_select(&mut self) -> AutomationResult<()> {
        if self.interlude_quest.as_ref().is_some_and(|runtime| {
            runtime.skip_task_after_formation_dialog
        }) {
            self.emit("InterludeQuest", "放弃编成条件不兼容的任务，返回幕间列表");
            if self.tap_at("SupportSelect", Point::new(0.05, 0.05)) {
                self.release_support_ocr()?;
                if let Some(runtime) = self.interlude_quest.as_mut() {
                    runtime.phase = InterludeQuestPhase::AwaitingReturn;
                }
                thread::sleep(ACTION_DELAY);
            }
            return Ok(());
        }
        if !self.search.class.tab_done
            && support_screen_needs_settle(self.search.select_settle_ticks)
        {
            self.search.select_settle_ticks += 1;
            thread::sleep(SUPPORT_SELECT_SETTLE_TICK);
            return Ok(());
        }
        if self
            .interlude_quest
            .as_ref()
            .is_some_and(InterludeQuestRuntime::can_try_npc_support)
        {
            let npc = self
                .sidecar()
                .find_element_with_reference_width(
                    None,
                    "interlude/npc_badge",
                    NormRect {
                        x: 0.85,
                        y: 0.25,
                        w: 0.15,
                        h: 0.55,
                    },
                    0.85,
                    1920.0,
                )
                .recoverable()?
                .ok()
                .flatten();
            if let Some(point) = npc {
                self.emit("InterludeQuest", "优先选择 NPC 助战");
                return self.tap_interlude_npc_support(Point::new(0.55, point.y));
            }
            // Some clients render the guest banner without the trailing
            // "NPC" badge; use the "客将从者" header as a second anchor.
            let guest = self
                .sidecar()
                .find_element_with_reference_width(
                    None,
                    "interlude/text_guest_servant",
                    NormRect {
                        x: 0.10,
                        y: 0.25,
                        w: 0.40,
                        h: 0.40,
                    },
                    0.72,
                    1920.0,
                )
                .recoverable()?
                .ok()
                .flatten();
            if let Some(point) = guest {
                self.emit("InterludeQuest", "优先选择客将从者");
                return self.tap_interlude_npc_support(Point::new(0.55, point.y + 0.045));
            }
        }
        if self.interlude_restricted_selection_active() {
            return Err("编队限制栏位未找到可选 NPC 助战，无法开始战斗".into());
        }
        self.handle_support_select()
    }

    fn tap_interlude_npc_support(&mut self, point: Point) -> AutomationResult<()> {
        if let Some(runtime) = self.interlude_quest.as_mut() {
            runtime.npc_support_taps += 1;
        }
        if self.tap_at("SupportSelect", point) {
            if let Some(runtime) = self.interlude_quest.as_mut() {
                runtime.submitted_restricted_npc |= runtime.selecting_restricted_npc;
            }
            self.search.selected = true;
            thread::sleep(ACTION_DELAY);
        }
        Ok(())
    }

    pub(crate) fn handle_interlude_frontline_incomplete(&mut self) -> AutomationResult<()> {
        if let Some(runtime) = self.interlude_quest.as_mut() {
            runtime.awaiting_battle_start = false;
            runtime.frontline_incomplete = true;
        }
        self.battle = BattleState::new();
        self.emit("InterludeQuest", "关闭先发成员不足提示，重新检查编队限制栏位");
        if self.tap_at("InterludeQuest", FORMATION_LIMIT_CLOSE) {
            thread::sleep(ACTION_DELAY);
        }
        Ok(())
    }

    pub(crate) fn handle_interlude_team_confirm(&mut self, screen: Screen) -> AutomationResult<()> {
        if self.interlude_quest.as_ref().is_some_and(|runtime| {
            runtime.skip_task_after_formation_dialog && !runtime.skip_task_returning_to_support
        }) {
            self.emit("InterludeQuest", "无法满足编成条件，返回助战选择页");
            if self.tap_at("InterludeQuest", Point::new(0.05, 0.05)) {
                if let Some(runtime) = self.interlude_quest.as_mut() {
                    runtime.skip_task_returning_to_support = true;
                }
                thread::sleep(ACTION_DELAY);
            }
            return Ok(());
        }
        let restricted = self
            .sidecar()
            .find_element_by_name(None, "TeamConfirmInterlude", "restricted_slot")
            .recoverable()??;
        let restricted_npc = self
            .sidecar()
            .find_element_by_name(None, "TeamConfirmInterlude", "restricted_slot_npc_badge")
            .recoverable()??;
        let servant_required = self
            .sidecar()
            .find_element_by_name(None, "TeamConfirmInterlude", "restricted_servant_required")
            .recoverable()??;
        if let Some(runtime) = self.interlude_quest.as_mut() {
            runtime.observe_restricted_slot(
                restricted.found,
                restricted_npc.found,
                servant_required.found,
            );
        }
        let reopen_restricted = restricted.found
            && !restricted_npc.found
            && self.interlude_quest.as_ref().is_some_and(|runtime| {
                if servant_required.found {
                    !runtime.submitted_restricted_npc
                } else {
                    runtime.should_open_restricted_slot(restricted.x)
                }
            });
        if reopen_restricted {
            let Some(runtime) = self.interlude_quest.as_mut() else {
                return Ok(());
            };
            if runtime.restricted_slot_opens >= MAX_NPC_SUPPORT_TAPS {
                return Err("编队限制栏位仍未填入 NPC，已停止重试".into());
            }
            runtime.restricted_slot_opens += 1;
            runtime.selecting_restricted_npc = true;
            runtime.restricted_slot_x = Some(restricted.x);
            runtime.submitted_restricted_npc = false;
            runtime.frontline_incomplete = false;
            runtime.restricted_slot_filled = false;
            runtime.npc_support_taps = 0;
            self.reset_interlude_support_search();
            self.emit("InterludeQuest", "检测到编队限制栏位，打开 NPC 助战选择");
            if self.tap_at("InterludeQuest", Point::new(restricted.x, restricted.y)) {
                thread::sleep(ACTION_DELAY);
            }
            return Ok(());
        }
        if let Some(runtime) = self.interlude_quest.as_mut() {
            if runtime.restricted_servant_required && !runtime.submitted_restricted_npc {
                return Err("编队限制要求指定从者，当前 NPC 尚未通过助战编队选项加入".into());
            }
            if runtime.frontline_incomplete || (runtime.selecting_restricted_npc && !runtime.submitted_restricted_npc) {
                return Err("先发成员不足或尚未选定 NPC，未找到可处理的编队限制栏位".into());
            }
            runtime.selecting_restricted_npc = false;
        }
        if screen == Screen::TeamConfirmInterlude {
            self.emit("InterludeQuest", "点击战斗开始");
            if self.tap_at("InterludeQuest", TEAM_START) {
                if let Some(runtime) = self.interlude_quest.as_mut() {
                    runtime.awaiting_battle_start = true;
                }
                thread::sleep(ACTION_DELAY);
            }
            return Ok(());
        }

        let empty = self
            .sidecar()
            .find_element_with_reference_width(
                None,
                "interlude/text_empty_slot",
                NormRect {
                    x: 0.03,
                    y: 0.20,
                    w: 0.94,
                    h: 0.62,
                },
                0.75,
                1920.0,
            )
            .recoverable()?
            .ok()
            .flatten();
        if empty.is_some() && !restricted.found {
            self.emit("InterludeQuest", "队伍有空位，点击自动编队");
            let _ = self.tap_at("InterludeQuest", EMPTY_SLOT_AUTO_FORMATION);
            thread::sleep(ACTION_DELAY);
            return Ok(());
        }
        self.handle_team_confirm()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workflow() -> InterludeWorkflowConfig {
        InterludeWorkflowConfig {
            task: InterludeTaskConfig::default(),
            target: None,
        }
    }

    #[test]
    fn runtime_starts_at_main_navigation() {
        let runtime = InterludeQuestRuntime::new(workflow());

        assert_eq!(runtime.phase, InterludeQuestPhase::NavigateMain);
        assert!(!runtime.navigation_done);
        assert!(!runtime.main_scroll.top_done);
        assert_eq!(runtime.main_scroll.forward_swipes, 0);
        assert_eq!(runtime.completed_count, 0);
    }

    #[test]
    fn title_signature_exact_and_hamming_matching() {
        let base = "0123456789abcdef0123456789abcdef";
        assert!(interlude_title_signature_matches(base, base));
        assert!(interlude_title_signature_matches(
            "00000000000000000000000000000000",
            "00000000000000000000000000000001",
        ));
        assert!(!interlude_title_signature_matches(
            "00000000000000000000000000000000",
            "ffffffffffffffffffffffffffffffff",
        ));
        assert!(!interlude_title_signature_matches("not-hex", base));
    }

    #[test]
    fn task_defaults_match_the_agreed_configuration() {
        let task = InterludeTaskConfig::default();

        assert_eq!(task.mode, InterludeQuestMode::All);
        assert!(task.auto_formation);
        assert!(!task.allow_turn_limit_quest);
        assert_eq!(task.defeat_strategy, InterludeDefeatStrategy::Retreat);
        assert_eq!(task.max_consecutive_failures, 3);
        assert_eq!(task.max_repeat_attempts, 10);
        assert_eq!(task.dialogue_grace_seconds, 15);
    }

    #[test]
    fn interlude_navigation_waits_for_stable_source_and_destination() {
        for (source, target) in [
            (Screen::Main, Screen::ChaldeaGate),
            (Screen::ChaldeaGate, Screen::InterludeQuest),
        ] {
            let mut nav = InterludeNavigation::default();
            let start = Instant::now();
            assert_eq!(nav.gate(source, target, source, start), NavigationGate::Wait);
            let tap = start + NAVIGATION_SETTLE;
            assert_eq!(nav.gate(source, target, source, tap), NavigationGate::Ready);
            nav.note_attempt(tap);

            let first_target = tap + Duration::from_secs(1);
            assert_eq!(nav.gate(source, target, target, first_target), NavigationGate::Wait);
            assert_eq!(nav.gate(source, target, Screen::Unknown, first_target + Duration::from_millis(100)), NavigationGate::Wait);
            let stable_target = tap + Duration::from_secs(2);
            assert_eq!(nav.gate(source, target, target, stable_target), NavigationGate::Wait);
            assert_eq!(nav.gate(source, target, target, stable_target + NAVIGATION_SETTLE), NavigationGate::Confirmed);
        }
    }

    #[test]
    fn interlude_navigation_retries_only_on_stable_source_and_stops_at_the_limit() {
        let mut nav = InterludeNavigation::default();
        let source = Screen::Main;
        let target = Screen::ChaldeaGate;
        let mut tap = Instant::now();
        for attempt in 1..=MAX_NAVIGATION_ATTEMPTS {
            nav.note_attempt(tap);
            let retry = tap + NAVIGATION_RETRY_DELAY;
            assert_eq!(nav.gate(source, target, Screen::Unknown, retry), NavigationGate::Wait);
            assert_eq!(nav.gate(source, target, source, retry), NavigationGate::Wait);
            tap = retry + NAVIGATION_SETTLE;
            let expected = if attempt < MAX_NAVIGATION_ATTEMPTS { NavigationGate::Retry } else { NavigationGate::TimedOut };
            assert_eq!(nav.gate(source, target, source, tap), expected);
        }

        let mut nav = InterludeNavigation::default();
        nav.note_attempt(tap);
        assert_eq!(nav.gate(source, target, Screen::Unknown, tap + NAVIGATION_SWITCH_TIMEOUT), NavigationGate::TimedOut);
    }

    #[test]
    fn navigation_resets_to_the_top_before_scanning_for_an_entry() {
        assert!(interlude_navigation_top_finished(true, true, 0));
        assert!(!interlude_navigation_top_finished(false, true, 0));
        assert!(!interlude_navigation_top_finished(
            false,
            true,
            MAX_NAVIGATION_TOP_SWIPES - 1
        ));
        assert!(interlude_navigation_top_finished(
            false,
            true,
            MAX_NAVIGATION_TOP_SWIPES
        ));
        // A terminal left at the bottom still has its scrollbar thumb, while
        // a list that fits on one screen has none.
        assert!(interlude_navigation_top_finished(false, false, 1));
        assert!(!interlude_navigation_top_finished(false, false, 0));
    }

    #[test]
    fn navigation_scroll_top_threshold_separates_top_and_scrolled_thumbs() {
        assert!(interlude_scrollbar_is_at_top(0.146));
        assert!(interlude_scrollbar_is_at_top(NAVIGATION_SCROLL_TOP_MAX_Y));
        assert!(!interlude_scrollbar_is_at_top(0.213));
        assert!(!interlude_scrollbar_is_at_top(
            NAVIGATION_SCROLL_TOP_MAX_Y + 0.001
        ));
    }

    #[test]
    fn rank_up_unlock_notice_requires_the_cn_title_and_open_text() {
        assert!(interlude_rank_up_unlock_ready(Server::Cn, true, true));
        assert!(!interlude_rank_up_unlock_ready(Server::Cn, true, false));
        assert!(!interlude_rank_up_unlock_ready(Server::Cn, false, true));
        assert!(!interlude_rank_up_unlock_ready(Server::Jp, true, true));
        assert!(!interlude_rank_up_unlock_ready(Server::Tw, true, true));
    }

    #[test]
    fn return_list_taps_are_limited_to_unknown_frames_and_spaced_out() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        let now = Instant::now();
        assert!(!runtime.return_list_tap_due(now));
        runtime.phase = InterludeQuestPhase::AwaitingReturn;
        assert!(runtime.return_list_tap_due(now));
        runtime.last_return_list_tap = Some(now);
        assert!(!runtime.return_list_tap_due(now + Duration::from_secs(1)));
        assert!(runtime.return_list_tap_due(now + RETURN_LIST_TAP_INTERVAL));
        runtime.phase = InterludeQuestPhase::InQuest;
        assert!(!runtime.return_list_tap_due(now + RETURN_LIST_TAP_INTERVAL));
    }

    #[test]
    fn result_popup_taps_are_limited_to_settlement_and_spaced_out() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        let now = Instant::now();
        let loot = Screen::BattleResultLoot;
        assert!(!runtime.should_tap_result_popup(loot, now));
        runtime.current_list = InterludeListKind::Stage;
        runtime.phase = InterludeQuestPhase::InQuest;
        assert!(!runtime.should_tap_result_popup(Screen::Battle, now));
        assert!(runtime.should_tap_result_popup(loot, now));
        assert!(!runtime.should_tap_result_popup(loot, now + Duration::from_secs(2)));
        assert!(runtime.should_tap_result_popup(loot, now + Duration::from_secs(3)));
        runtime.phase = InterludeQuestPhase::AwaitingReturn;
        assert!(runtime.should_tap_result_popup(loot, now + Duration::from_secs(6)));
        assert!(!runtime.should_tap_result_popup(loot, now + Duration::from_secs(9)));
    }

    #[test]
    fn stage_menu_retries_wait_for_input_and_do_not_reset_the_wait_budget() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        runtime.phase = InterludeQuestPhase::RecoverStageMenu;
        runtime.config.task.stage_recovery_retry_limit = 3;
        let first_tap = Instant::now();
        runtime.last_stage_menu_tap = Some(first_tap);
        assert!(!runtime.advance_stage_wait());
        assert!(!runtime.stage_menu_retry_due(first_tap + Duration::from_secs(1)));
        let retry = first_tap + STAGE_MENU_RETRY_INTERVAL;
        assert!(runtime.stage_menu_retry_due(retry));
        runtime.last_stage_menu_tap = Some(retry);
        assert!(!runtime.stage_menu_retry_due(retry));
        assert!(!runtime.advance_stage_wait());
        assert!(runtime.advance_stage_wait());
    }

    #[test]
    fn stage_continue_prompt_does_not_delay_recovery_after_the_retry_limit() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        runtime.config.task.stage_recovery_retry_limit = 2;
        assert!(!runtime.can_dismiss_stage_continue_prompt());
        runtime.current_list = InterludeListKind::Stage;
        runtime.phase = InterludeQuestPhase::AwaitingReturn;
        runtime.observe_battle_started(Screen::BattleResultLoot);
        assert!(runtime.can_dismiss_stage_continue_prompt());
        assert!(!runtime.advance_stage_wait());
        assert!(!runtime.can_dismiss_stage_continue_prompt());
        assert!(runtime.advance_stage_wait());
    }

    #[test]
    fn stage_continue_prompt_accepts_the_ce_reward_card_text() {
        assert!(interlude_stage_continue_prompt_point(&[]).is_none());
        assert!(interlude_stage_continue_prompt_point(&[
            ocr_fragment("任务完成", 0.40, 0.23),
            ocr_fragment("关闭", 0.45, 0.80),
        ])
        .is_none());
        let point = interlude_stage_continue_prompt_point(&[
            ocr_fragment("请 点 击 游 戏 界 面", 0.40, 0.92),
        ])
        .unwrap();
        assert!((point.x - 0.45).abs() < 1e-6);
        assert!((point.y - 0.94).abs() < 1e-6);
    }

    #[test]
    fn stage_detail_close_requires_a_tapped_prompt_and_a_top_left_label() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        runtime.config.task.stage_recovery_retry_limit = 3;
        runtime.current_list = InterludeListKind::Stage;
        runtime.phase = InterludeQuestPhase::AwaitingReturn;
        runtime.observe_battle_started(Screen::BattleResultLoot);
        assert!(!runtime.can_probe_prompt_detail());
        runtime.continue_prompt_tapped = true;
        assert!(runtime.can_probe_prompt_detail());

        // A dialog-style close button lower on the page is not the detail page.
        assert!(interlude_stage_detail_close_point(&[ocr_fragment("关闭", 0.46, 0.80)]).is_none());
        let point = interlude_stage_detail_close_point(&[
            ocr_fragment("菜单", 0.90, 0.90),
            ocr_fragment("关 闭", 0.03, 0.04),
        ])
        .unwrap();
        assert!((point.x - 0.08).abs() < 1e-6);
        assert!((point.y - 0.06).abs() < 1e-6);

        assert!(!runtime.advance_stage_wait());
        assert!(runtime.can_probe_prompt_detail());
        assert!(!runtime.advance_stage_wait());
        assert!(!runtime.can_probe_prompt_detail());
        assert!(runtime.advance_stage_wait());
    }

    #[test]
    fn interlude_list_anchors_are_not_mistaken_for_the_prompt_detail() {
        assert!(!interlude_list_anchor_visible(&[]));
        assert!(interlude_list_anchor_visible(&[ocr_fragment(
            "任务进行度",
            0.60,
            0.45
        )]));
        assert!(interlude_list_anchor_visible(&[ocr_fragment(
            "开放条件缓和中",
            0.70,
            0.30
        )]));
        assert!(interlude_list_anchor_visible(&[ocr_fragment(
            "前往故事的舞台",
            0.70,
            0.32
        )]));
        // The CE card/detail page keeps a top-left close button but none of
        // the list anchors, so it still counts as a detail candidate.
        assert!(!interlude_list_anchor_visible(&[
            ocr_fragment("概念礼装", 0.45, 0.85),
            ocr_fragment("请点击游戏界面", 0.40, 0.92),
            ocr_fragment("关闭", 0.03, 0.04),
        ]));
        assert!(PROMPT_DETAIL_SETTLE_POLLS >= 2);
    }

    #[test]
    fn lost_quest_phases_reenter_the_interlude_list() {
        use InterludeQuestPhase as Phase;
        for phase in [Phase::NavigateMain, Phase::NavigateGate, Phase::Finished] {
            assert!(interlude_lost_navigation_target(phase, Screen::ChaldeaGate).is_none());
            assert!(interlude_lost_navigation_target(phase, Screen::Main).is_none());
        }
        assert_eq!(
            interlude_lost_navigation_target(Phase::AwaitingReturn, Screen::ChaldeaGate),
            Some(Phase::NavigateGate)
        );
        assert_eq!(
            interlude_lost_navigation_target(Phase::AwaitingConfirm, Screen::Main),
            Some(Phase::NavigateMain)
        );
        assert_eq!(
            interlude_lost_navigation_target(Phase::InQuest, Screen::InterludeQuest),
            None
        );
    }

    #[test]
    fn no_battle_reward_page_taps_are_bounded_outside_stage_recovery() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        runtime.phase = InterludeQuestPhase::AwaitingConfirm;
        runtime.current_list = InterludeListKind::Root;
        assert!(!runtime.can_recover_stage());
        assert!(runtime.can_dismiss_quest_continue_prompt());
        assert!(!runtime.can_dismiss_stage_continue_prompt());

        runtime.quest_overlay_taps = MAX_QUEST_OVERLAY_TAPS;
        assert!(!runtime.can_dismiss_quest_continue_prompt());

        // The budget resets between quests and never fires during list
        // navigation or stage recovery.
        runtime.quest_overlay_taps = 0;
        runtime.continue_prompt_tapped = true;
        assert!(runtime.can_probe_prompt_detail());
        runtime.quest_overlay_taps = MAX_QUEST_OVERLAY_TAPS;
        assert!(!runtime.can_probe_prompt_detail());

        for phase in [
            InterludeQuestPhase::NavigateMain,
            InterludeQuestPhase::NavigateGate,
            InterludeQuestPhase::NeedRootList,
            InterludeQuestPhase::NeedStageList,
            InterludeQuestPhase::Finished,
        ] {
            runtime.phase = phase;
            assert!(!runtime.can_dismiss_quest_continue_prompt());
        }

        let mut stage = InterludeQuestRuntime::new(workflow());
        stage.current_list = InterludeListKind::Stage;
        stage.phase = InterludeQuestPhase::InQuest;
        stage.observe_battle_started(Screen::BattleResultLoot);
        assert!(!stage.can_dismiss_quest_continue_prompt());
    }

    #[test]
    fn stage_recovery_counts_only_stalled_stage_observations() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        runtime.config.task.stage_recovery_retry_limit = 2;
        assert!(!runtime.stage_waiting(Screen::Unknown));

        runtime.current_list = InterludeListKind::Stage;
        runtime.phase = InterludeQuestPhase::AwaitingStage;
        assert!(runtime.stage_waiting(Screen::InterludeQuest));
        assert!(!runtime.stage_waiting(Screen::InterludeStage));
        assert!(!runtime.advance_stage_wait());
        assert!(runtime.advance_stage_wait());

        runtime.phase = InterludeQuestPhase::InQuest;
        assert!(runtime.stage_waiting(Screen::Unknown));
        assert!(!runtime.stage_waiting(Screen::BattleResultLoot));
        assert!(!runtime.stage_waiting(Screen::Dialog));

        runtime.phase = InterludeQuestPhase::AwaitingStageReturn;
        assert!(runtime.stage_waiting(Screen::InterludeStage));
        assert!(!runtime.stage_waiting(Screen::InterludeQuest));
    }

    #[test]
    fn stage_recovery_clicks_only_recognized_navigation_labels() {
        let fragments = [
            ocr_fragment("返回终端", 0.40, 0.80),
            ocr_fragment("M E N U", 0.90, 0.88),
        ];
        assert!(interlude_navigation_label(&fragments, &["终端"]).is_none());
        let menu = interlude_navigation_label(&fragments, &["菜单", "MENU"]).unwrap();
        assert!((menu.x - 0.95).abs() < 1e-6);
        assert!((menu.y - 0.90).abs() < 1e-6);
    }

    #[test]
    fn npc_tap_budget_resets_when_the_same_interlude_advances_to_the_next_step() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        let region = NormRect { x: 0.5, y: 0.3, w: 0.4, h: 0.15 };
        let row = InterludeQuestRow {
            candidate_id: "row".into(),
            region,
            title_region: region,
            title_signature: "same-title".into(),
            kind: "normal".into(),
            actionable: true,
            anchor_score: 1.0,
            mean_luma: 1.0,
            mean_saturation: 1.0,
            mean_value: 1.0,
        };
        let mut quick_link = row.clone();
        quick_link.kind = "quickLink".into();
        runtime.current_list = InterludeListKind::Stage;
        runtime.observe_battle_started(Screen::BattleResultLoot);
        assert!(runtime.can_recover_stage());
        runtime.enter_selected_row(&quick_link, InterludeListKind::Root);
        assert_eq!(runtime.phase, InterludeQuestPhase::AwaitingStage);
        assert_eq!(runtime.current_list, InterludeListKind::Stage);
        assert!(runtime.stage_waiting(Screen::Unknown));
        assert!(!runtime.can_recover_stage());
        assert!(!runtime.can_dismiss_stage_continue_prompt());
        runtime.npc_support_taps = MAX_NPC_SUPPORT_TAPS;
        assert!(!runtime.can_try_npc_support());
        runtime.note_clicked(&row);
        assert!(runtime.can_try_npc_support());
        assert_eq!(runtime.repeat_attempts, 2);
    }

    #[test]
    fn retreat_notice_is_ignored_without_a_pending_retreat_request() {
        let runtime = InterludeQuestRuntime::new(workflow());
        assert!(!runtime.retreat_pending);
    }

    #[test]
    fn retreat_is_counted_once_when_the_notice_is_closed() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        runtime.config.task.max_consecutive_failures = 1;
        runtime.current_signature = Some("quest".into());
        runtime.retreat_pending = true;
        assert_eq!(runtime.consecutive_failures, 0);
        assert!(runtime.finish_retreat());
        assert!(runtime.is_handled("quest"));
        assert!(!runtime.finish_retreat());
        assert_eq!(runtime.consecutive_failures, 1);
    }

    #[test]
    fn formation_unsatisfied_marks_task_skipped_only_after_list_return() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        runtime.phase = InterludeQuestPhase::AwaitingReturn;
        runtime.skip_task_after_formation_dialog = true;
        runtime.current_signature = Some("blocked-task".into());
        runtime.remember_handled(runtime.current_signature.clone());
        runtime.phase = InterludeQuestPhase::NeedRootList;
        runtime.current_signature = None;
        assert!(runtime.is_handled("blocked-task"));
        assert_eq!(runtime.phase, InterludeQuestPhase::NeedRootList);
    }

    #[test]
    fn a_filled_restricted_npc_clears_selection_pending_state() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        runtime.selecting_restricted_npc = true;
        runtime.submitted_restricted_npc = false;
        runtime.frontline_incomplete = true;

        runtime.observe_restricted_slot(true, true, false);

        assert!(runtime.restricted_slot_filled);
        assert!(!runtime.selecting_restricted_npc);
        assert!(runtime.submitted_restricted_npc);
        assert!(!runtime.frontline_incomplete);
    }

    #[test]
    fn restricted_slot_rejects_npc_when_the_formation_requires_a_specific_servant() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        runtime.selecting_restricted_npc = true;
        runtime.submitted_restricted_npc = true;
        runtime.restricted_servant_required = true;
        assert!(runtime.restricted_servant_required);
        assert!(!runtime.restricted_slot_filled);
    }

    #[test]
    fn submitted_restricted_npc_allows_start_even_if_the_same_slot_label_remains() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        runtime.restricted_slot_x = Some(0.105);
        runtime.restricted_slot_opens = MAX_NPC_SUPPORT_TAPS;
        assert!(runtime.should_open_restricted_slot(0.105));

        runtime.submitted_restricted_npc = true;
        runtime.restricted_slot_filled = true;
        assert!(runtime.restricted_slot_filled);
        assert!(!runtime.should_open_restricted_slot(0.108));
        assert!(runtime.should_open_restricted_slot(0.27));

        runtime.frontline_incomplete = true;
        assert!(runtime.should_open_restricted_slot(0.108));
    }

    #[test]
    fn fixed_formation_stops_waiting_for_battle_when_battle_or_results_arrive() {
        for screen in [Screen::Battle, Screen::Attack, Screen::BattleResultLoot] {
            let mut runtime = InterludeQuestRuntime::new(workflow());
            runtime.phase = InterludeQuestPhase::AwaitingDeparture;
            runtime.awaiting_battle_start = true;
            runtime.observe_battle_started(Screen::Unknown);
            assert!(runtime.awaiting_battle_start);
            runtime.observe_battle_started(screen);
            assert!(!runtime.awaiting_battle_start);
            assert_eq!(runtime.phase, InterludeQuestPhase::InQuest);
        }
    }

    fn ocr_fragment(text: &str, x: f64, y: f64) -> crate::screen::OcrFragment {
        crate::screen::OcrFragment {
            text: text.into(),
            region: NormRect { x, y, w: 0.10, h: 0.04 },
            ocr_confidence: 1.0,
        }
    }

    #[test]
    fn consecutive_reward_popups_each_use_their_detected_button() {
        for (title, button, x, y) in [
            ("任务完成", "关闭", 0.45, 0.80),
            ("获 得 报 酬", "确定", 0.57, 0.74),
            ("任务报酬", "OK", 0.44, 0.82),
            ("获得报酬", "关闭", 0.52, 0.85),
        ] {
            let point = interlude_reward_close_point(&[
                ocr_fragment(title, 0.40, 0.23),
                ocr_fragment(button, x, y),
            ]).unwrap();
            assert!((point.x - (x + 0.05)).abs() < 1e-6);
            assert!((point.y - (y + 0.02)).abs() < 1e-6);
        }
    }

    #[test]
    fn reward_popup_requires_a_title_and_a_button_below_it() {
        assert!(interlude_reward_close_point(&[
            ocr_fragment("编制限制", 0.40, 0.23),
            ocr_fragment("关闭", 0.45, 0.82),
        ]).is_none());
        assert!(interlude_reward_close_point(&[
            ocr_fragment("关闭", 0.45, 0.61),
            ocr_fragment("获得报酬", 0.40, 0.70),
        ]).is_none());
    }

    #[test]
    fn dialogue_grace_is_extended_by_each_observation() {
        let mut runtime = InterludeQuestRuntime::new(workflow());
        let start = Instant::now();
        assert!(!runtime.dialogue_grace_active(start));
        runtime.note_dialogue(start);
        let confirm = start + Duration::from_secs(12);
        runtime.note_dialogue(confirm);
        assert!(runtime.dialogue_grace_active(confirm + Duration::from_secs(14)));
        assert!(!runtime.dialogue_grace_active(confirm + Duration::from_secs(15)));
    }

    #[test]
    fn transition_messages_cover_navigation_and_waits() {
        assert_eq!(
            interlude_transition_message(InterludeQuestPhase::NavigateMain),
            None
        );
        assert_eq!(
            interlude_transition_message(InterludeQuestPhase::AwaitingReturn),
            Some("等待返回幕间物语列表…")
        );
        assert_eq!(
            interlude_transition_message(InterludeQuestPhase::NeedRootList),
            None
        );
    }
}
