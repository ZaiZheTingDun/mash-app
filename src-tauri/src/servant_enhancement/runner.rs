//! CN multi-servant enhancement runner.
//!
//! Screen classification is OCR-only on purpose: the CN CV catalogue has no
//! enhancement screens/templates yet, and every transition this runner needs
//! is driven by stable Chinese labels plus the bottom-right 强化 button's
//! bright/dim state.

use super::*;
use crate::adb::Adb;
use crate::runner::LogLevel;
use crate::screen::{
    EnhancementCurrentLevelResult, FindEnhancementServantGridResult, NormRect, OcrFragment,
    OcrRegionResult, Point, SidecarClient,
};
use crate::touch::{self, TouchBackend};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::Manager;
use unicode_normalization::UnicodeNormalization;

const SCREEN_HOME_CLOSED: &str = "Home";
const SCREEN_HOME_OPEN: &str = "Menu";
const SCREEN_ENHANCE_MENU: &str = "EnhanceMenu";
const SCREEN_MAIN: &str = "ServantEnhance";
const SCREEN_SELECT: &str = "ServantSelect";
const SCREEN_GRAIL_SELECT: &str = "GrailSelect";
const SCREEN_RECOMMEND: &str = "RecommendDialog";
const SCREEN_RESULT: &str = "EnhanceResult";
const SCREEN_OVERFLOW: &str = "OverflowDialog";
const SCREEN_ASCENSION: &str = "Ascension";
const SCREEN_GRAIL: &str = "Grail";
const SCREEN_GRAIL_CONFIRM: &str = "GrailConfirm";
const SCREEN_UNKNOWN: &str = "Unknown";

const FULL_SCREEN: NormRect = NormRect {
    x: 0.0,
    y: 0.0,
    w: 1.0,
    h: 1.0,
};
// Include the complete CN level row, including the slash and digit baseline.
// The old crop ended at y=0.69 and truncated glyphs on 1920×1080 frames.
#[cfg(test)]
const LEVEL_REGION: NormRect = NormRect {
    x: 0.30,
    y: 0.61,
    w: 0.16,
    h: 0.10,
};
// Fast region probes for menu transitions: poll every 20 ms for the expected
// button and continue as soon as it appears (instead of a fixed 1 s sleep).
// Templates are cropped from CN 1920x1080 screenshots (`enhancement/...`).
const MENU_STRENGTHEN_REGION: NormRect = NormRect {
    x: 0.27,
    y: 0.70,
    w: 0.17,
    h: 0.22,
};
const ENHANCE_MENU_REGION: NormRect = NormRect {
    x: 0.50,
    y: 0.15,
    w: 0.35,
    h: 0.25,
};
// The strengthen submenu lives on the right side of the screen. Swiping at
// the screen centre (x=0.50) drags the character art outside the list, so the
// list does not scroll; keep the gesture inside the menu column.
pub(super) const ENHANCE_MENU_SCROLL_TOP_FROM: Point = Point::new(0.75, 0.34);
pub(super) const ENHANCE_MENU_SCROLL_TOP_TO: Point = Point::new(0.75, 0.82);
pub(super) const ENHANCE_MENU_SCROLL_DOWN_FROM: Point = Point::new(0.75, 0.82);
pub(super) const ENHANCE_MENU_SCROLL_DOWN_TO: Point = Point::new(0.75, 0.34);
const ENHANCE_MENU_SCROLL_SETTLE_MS: u64 = 450;
const ENHANCE_MENU_SCROLL_ATTEMPTS: u32 = 5;
const ENHANCE_MENU_TOP_ATTEMPTS: u32 = 6;
const ASCENSION_TITLE_REGION: NormRect = NormRect {
    x: 0.77,
    y: 0.0,
    w: 0.23,
    h: 0.11,
};
const GRAIL_TITLE_REGION: NormRect = NormRect {
    x: 0.77,
    y: 0.0,
    w: 0.23,
    h: 0.11,
};
// The 取消/决定 row shared by the enhance/grail/ascension confirm dialogs.
// The button template is matched instead of relying on the dialog title, so a
// second confirmation (ascension) is tapped even when its title has no anchor.
const CONFIRM_DECIDE_REGION: NormRect = NormRect {
    x: 0.56,
    y: 0.72,
    w: 0.19,
    h: 0.17,
};
const OVERFLOW_TITLE_REGION: NormRect = NormRect {
    x: 0.26,
    y: 0.08,
    w: 0.48,
    h: 0.14,
};
const GRAIL_CONFIRM_TITLE_REGION: NormRect = NormRect {
    x: 0.40,
    y: 0.08,
    w: 0.20,
    h: 0.12,
};
// Top message + result header strips on the ascension/grail screens; read with
// the recognition-only model when those screens need text. The message strip
// must hold the longest CN message: `尚未达到圣杯转临所需的等级` (14 glyphs,
// measured on a CN 1920×1080 grail page at x 0.310..0.570 / y 0.167..0.208).
// The old 0.25-wide crop ended at x 0.54, dropped the trailing 级 and left the
// whole phrase unmatched, so the post-grail page was never recognized.
pub(super) const ENHANCEMENT_MESSAGE_STRIP: NormRect = NormRect {
    x: 0.29,
    y: 0.145,
    w: 0.33,
    h: 0.068,
};
const ENHANCEMENT_HEADER_STRIP: NormRect = NormRect {
    x: 0.20,
    y: 0.205,
    w: 0.17,
    h: 0.058,
};
const SERVANT_ENHANCE_TITLE_REGION: NormRect = NormRect {
    x: 0.76,
    y: 0.0,
    w: 0.24,
    h: 0.12,
};
const PROBE_INTERVAL_MS: u64 = 20;
const PROBE_TIMEOUT_MS: u64 = 1500;

// Screen-classification anchors (cropped from CN 1920x1080 screenshots).
const RECOMMEND_TITLE_REGION: NormRect = NormRect {
    x: 0.37,
    y: 0.01,
    w: 0.27,
    h: 0.10,
};
const CONFIRM_TITLE_REGION: NormRect = NormRect {
    x: 0.37,
    y: 0.12,
    w: 0.27,
    h: 0.12,
};
const RESULT_PROMPT_REGION: NormRect = NormRect {
    x: 0.32,
    y: 0.86,
    w: 0.36,
    h: 0.10,
};
// The result page's "请点击游戏界面" prompt sits on top of the servant art, and
// the bundled template carries that art as background: it only matches the
// servant it was cropped from (measured 0.47 on a different servant's page).
// Read the strip with the recognition-only model instead, which is independent
// of the background behind the glyphs.
const RESULT_PROMPT_STRIP: NormRect = NormRect {
    x: 0.28,
    y: 0.86,
    w: 0.44,
    h: 0.10,
};
const SELECT_TITLE_REGION: NormRect = NormRect {
    x: 0.10,
    y: 0.01,
    w: 0.28,
    h: 0.10,
};
/// Grail-ascension servant picker title (top-left). The top-right title is
/// still `圣杯转临`, so this unique line identifies the picker screen.
const GRAIL_SELECT_TITLE_REGION: NormRect = NormRect {
    x: 0.11,
    y: 0.010,
    w: 0.36,
    h: 0.070,
};
/// The strengthen menu's `圣杯转临` row, searched while the menu is scrolled.
/// The row can sit anywhere in the right-hand menu column, including at the
/// bottom edge before the list reaches its end position.
pub(super) const GRAIL_MENU_ENTRY_REGION: NormRect = NormRect {
    x: 0.55,
    y: 0.10,
    w: 0.42,
    h: 0.89,
};
const GRAIL_MENU_ENTRY_TEMPLATE: &str = "enhancement/grail_menu_entry";
const GRAIL_SELECT_TITLE_TEMPLATE: &str = "enhancement/grail_select_title";
/// The grail picker can contain many eligible servants even after filtering.
/// A wrong card scored 0.644 when the target was below the first screen; the
/// real target scores about 0.97, so keep a high floor before considering a
/// hit and let the scroll loop continue when the target is not visible.
pub(super) const GRAIL_SELECT_FILTERED_THRESHOLD: f64 = 0.80;
// Text strips, relative to the matched face-template rectangle, used to read
// the top level label and the two `等级&强化 / 达到最大` banner lines. Each
// strip covers one OCR text line; a two-line crop makes the rec-only model
// return only a fragment.
pub(super) const CARD_LEVEL_STRIP: NormRect = NormRect {
    x: 0.14,
    y: 0.01,
    w: 0.86,
    h: 0.19,
};
const CARD_MAX_LINE1_STRIP: NormRect = NormRect {
    x: 0.07,
    y: 0.33,
    w: 0.88,
    h: 0.22,
};
const CARD_MAX_LINE2_STRIP: NormRect = NormRect {
    x: 0.08,
    y: 0.50,
    w: 0.84,
    h: 0.23,
};
const HOME_NOTICE_REGION: NormRect = NormRect {
    x: 0.0,
    y: 0.0,
    w: 0.16,
    h: 0.11,
};
// Text strips read with the recognition-only model when a screen needs text
// (`前往圣杯转临` / `前往灵基再临` / servant name / `自动配置关`).
const MAIN_NAME_STRIP: NormRect = NormRect {
    x: 0.07,
    y: 0.865,
    w: 0.17,
    h: 0.075,
};
const MAIN_ACTION_STRIP: NormRect = NormRect {
    x: 0.72,
    y: 0.705,
    w: 0.235,
    h: 0.12,
};
// `未发现符合条件的从者（经验值）。请变更种类、稀有度之后再度尝试。` — the
// message the game shows instead of selecting materials when the account has no
// EXP material left. It sits on top of the recommend dialog.
const RECOMMEND_EMPTY_STRIP: NormRect = NormRect {
    x: 0.24,
    y: 0.375,
    w: 0.60,
    h: 0.06,
};
const RECOMMEND_TOGGLE_STRIP: NormRect = NormRect {
    x: 0.42,
    y: 0.555,
    w: 0.25,
    h: 0.105,
};
const SETTLE_REGION: NormRect = NormRect {
    x: 0.30,
    y: 0.30,
    w: 0.40,
    h: 0.40,
};
const SETTLE_INTERVAL_MS: u64 = 25;
const SETTLE_LUMA_EPSILON: f64 = 1.2;

const BUTTON_LUMA_REGION: NormRect = NormRect {
    x: 0.833,
    y: 0.895,
    w: 0.035,
    h: 0.06,
};
/// CN servant-select list: the card grid only. The header row above the first
/// card (`持有从者` / `筛选` / `等级顺序`) and the scrollbar/right panel are
/// excluded, while the partially visible bottom row is included. Calibrated
/// from a live capture against the debug overlay's search box.
pub(crate) const SERVANT_LIST_REGION: NormRect = NormRect {
    x: 0.045,
    y: 0.22,
    w: 0.74,
    h: 0.78,
};
/// Legacy centre band, retained for the CV debug page's A/B comparison.
/// Production selection uses `UPPER_FACE_MATCH_CROP`.
pub(crate) const SERVANT_FACE_MATCH_CROP: NormRect = NormRect {
    x: 0.195,
    y: 0.265,
    w: 0.805,
    h: 0.438,
};
/// The 2EXP badge is painted across the face centre, which is exactly where
/// `SERVANT_FACE_MATCH_CROP` looks, so masking that band leaves almost nothing
/// to match. The card's bottom-left corner stays clean, so 2EXP entries compare
/// only that corner: the correct card scores 0.97 there while the runner-up
/// card stays at 0.46, versus 0.19/0.27 with the masked centre band.
pub(crate) const TWO_EXP_FACE_MATCH_CROP: NormRect = NormRect {
    x: 0.0,
    y: 0.66,
    w: 0.30,
    h: 0.34,
};
/// Face band above the CN max-level status overlay
/// (`等级&强化 / 达到最大`). The overlay covers the centre band that
/// `SERVANT_FACE_MATCH_CROP` uses, so matching only the clean upper face is
/// an occlusion-tolerant alternative. The band starts below the top
/// `等级 current/max` label and ends before the banner, so it keeps the
/// eyes/hair while excluding both UI overlays. This is the production default;
/// the debug page can still select the legacy centre band for comparison.
pub(crate) const UPPER_FACE_MATCH_CROP: NormRect = NormRect {
    x: 0.20,
    y: 0.20,
    w: 0.81,
    h: 0.20,
};

/// Bottom-left display-density button on the servant list. It cycles the list
/// through 5/6/7-column layouts; its 4×4 icon (`button_scale_level_3`) is only
/// shown for the 7-column layout that `SERVANT_FACE_MATCH_CROP` and the face
/// template size are calibrated for.
pub(crate) const LIST_SCALE_BUTTON_REGION: NormRect = NormRect {
    x: 0.0,
    y: 0.89,
    w: 0.061,
    h: 0.104,
};
pub(crate) const LIST_SCALE_BUTTON_TEMPLATE: &str = "enhancement_ce/button_scale_level_3";
pub(crate) const LIST_SCALE_BUTTON_TEMPLATE_REFERENCE_WIDTH: u32 = 2560;
pub(crate) const LIST_SCALE_BUTTON_THRESHOLD: f64 = 0.80;
/// Three layouts (5/6/7 columns): at most two taps reach the 7-column state.
const LIST_SCALE_BUTTON_MAX_TAPS: u32 = 2;

const HOME_MENU_BUTTON: Point = Point::new(0.90, 0.90);
const HOME_CLOSE_BUTTON: Point = Point::new(0.935, 0.655);
const HOME_STRENGTHEN_BUTTON: Point = Point::new(0.345, 0.87);
const ENHANCE_SERVANT_ENTRY: Point = Point::new(0.75, 0.23);
const SERVANT_SELECT_PLUS: Point = Point::new(0.15, 0.50);
const SERVANT_RESELECT_BUTTON: Point = Point::new(0.18, 0.05);
// Measured on CN 1920x1080 screenshots (dev/shots): the button centres are
// taken from OCR of `推荐选择` on the enhancement main screen and of the
// dialog's `关闭` / `执行` labels. The old (0.78, 0.21) / (0.29, 0.74) /
// (0.62, 0.74) values missed the button and hit the neighbouring rows
// (`初始化` / `解除所有选择`).
const RECOMMEND_BUTTON: Point = Point::new(0.851, 0.233);
const RECOMMEND_AUTO_SWITCH: Point = Point::new(0.625, 0.608);
const RECOMMEND_EXECUTE: Point = Point::new(0.655, 0.876);
const RECOMMEND_CLOSE: Point = Point::new(0.343, 0.876);
// The single 关闭 button of the `未发现符合条件的从者（经验值）` message.
const RECOMMEND_EMPTY_CLOSE: Point = Point::new(0.50, 0.79);
// Bottom-right 强化 button center (spans x 0.80-0.99, y 0.87-0.97);
// the old 0.833/0.833 point sat above the button and could hit the
// material/QP area instead.
const ENHANCE_BUTTON: Point = Point::new(0.89, 0.91);
// Entry buttons sit on the right side of the "level capped" panel; the old
// 0.755/0.565 point landed on the orange explanatory text, not the button.
const ASCENSION_ENTRY: Point = Point::new(0.83, 0.79);
const GRAIL_ENTRY: Point = Point::new(0.83, 0.79);
const ASCENSION_BACK_TO_SERVANT: Point = Point::new(0.78, 0.40);
const GRAIL_BACK_TO_SERVANT: Point = Point::new(0.82, 0.40);
const TOP_LEFT_BACK: Point = Point::new(0.07, 0.05);
const GRAIL_CONFIRM_DECIDE: Point = Point::new(0.676, 0.805);
const GRAIL_CONFIRM_CANCEL: Point = Point::new(0.31, 0.805);
// Confirmation shown when auto-selected EXP cards include 3-star or above.
const ENHANCE_CONFIRM_DECIDE: Point = Point::new(0.641, 0.805);
const ENHANCE_CONFIRM_CANCEL: Point = Point::new(0.36, 0.805);
const OVERFLOW_CLOSE: Point = Point::new(0.50, 0.772);
// Advance dialogue/result screens at the very bottom centre. Tapping the
// screen centre can land on a material slot after an ascension/grail
// transition and open the material picker by accident.
const BOTTOM_TAP: Point = Point::new(0.50, 0.95);
// The servant grid itself does not accept a drag on a card (the game treats
// it as a tap), so both gestures run along the scrollbar track on the right
// edge of the list. X=0.80 is the track; Y stays inside the visible list.
const LIST_SCROLL_FROM: Point = Point::new(0.50, 0.86);
const LIST_SCROLL_TO: Point = Point::new(0.50, 0.30);
const LIST_RESET_FROM: Point = Point::new(0.50, 0.30);
const LIST_RESET_TO: Point = Point::new(0.50, 0.86);

// Filter dialog opened by 筛选 on the servant list. The dialog is a fixed
// 1920x1080 layout; rarity and class are radio-like rows.
// Servant filter dialog (筛选设定), measured by OCR on a CN 1920x1080 capture
// (dev/shots/从者筛选.png): rarity row y=0.340, class rows y=0.556 / 0.669 /
// 0.781, five columns at x=0.208 / 0.354 / 0.500 / 0.646 / 0.792, and the
// bottom buttons at y=0.887. The old class rows (0.631 / 0.713) sat between
// the real rows, so bottom-row classes tapped the row above (e.g. 兽 -> 复仇者).
const FILTER_OPEN: Point = Point::new(0.772, 0.148);
const FILTER_RESET: Point = Point::new(0.175, 0.887);
const FILTER_APPLY: Point = Point::new(0.824, 0.887);
const FILTER_CANCEL: Point = Point::new(0.640, 0.887);
// The dialog content can be left scrolled from a previous session. The
// scrollbar track is narrow, so a single tap is easy to miss. Tap a small grid
// at the top of the track; the first tap that lands on the exposed track jumps
// the list to the top and the rest become harmless taps on the thumb. Rows sit
// above the thumb's fully-scrolled position (thumb top y≈0.164 on a CN capture)
// and the columns span both edges of the track to absorb the coordinate error
// seen in earlier single-point taps.
const FILTER_SCROLL_TOP_POINTS: [Point; 15] = [
    Point::new(0.870, 0.142),
    Point::new(0.876, 0.142),
    Point::new(0.882, 0.142),
    Point::new(0.888, 0.142),
    Point::new(0.894, 0.142),
    Point::new(0.870, 0.150),
    Point::new(0.876, 0.150),
    Point::new(0.882, 0.150),
    Point::new(0.888, 0.150),
    Point::new(0.894, 0.150),
    Point::new(0.870, 0.158),
    Point::new(0.876, 0.158),
    Point::new(0.882, 0.158),
    Point::new(0.888, 0.158),
    Point::new(0.894, 0.158),
];
const FILTER_RARITY_5: Point = Point::new(0.208, 0.340);
const FILTER_RARITY_4: Point = Point::new(0.354, 0.340);
const FILTER_RARITY_3: Point = Point::new(0.501, 0.340);
const FILTER_RARITY_2: Point = Point::new(0.648, 0.340);
const FILTER_RARITY_1: Point = Point::new(0.795, 0.340);
const FILTER_CLASS_SABER: Point = Point::new(0.208, 0.556);
const FILTER_CLASS_ARCHER: Point = Point::new(0.354, 0.556);
const FILTER_CLASS_LANCER: Point = Point::new(0.500, 0.556);
const FILTER_CLASS_RIDER: Point = Point::new(0.646, 0.556);
const FILTER_CLASS_CASTER: Point = Point::new(0.792, 0.556);
const FILTER_CLASS_ASSASSIN: Point = Point::new(0.208, 0.669);
const FILTER_CLASS_BERSERKER: Point = Point::new(0.354, 0.669);
const FILTER_CLASS_SHIELDER: Point = Point::new(0.500, 0.669);
const FILTER_CLASS_RULER: Point = Point::new(0.646, 0.669);
const FILTER_CLASS_AVENGER: Point = Point::new(0.792, 0.669);
const FILTER_CLASS_MOONCANCER: Point = Point::new(0.208, 0.781);
const FILTER_CLASS_ALTEREGO: Point = Point::new(0.354, 0.781);
const FILTER_CLASS_FOREIGNER: Point = Point::new(0.500, 0.781);
const FILTER_CLASS_PRETENDER: Point = Point::new(0.646, 0.781);
const FILTER_CLASS_BEAST: Point = Point::new(0.792, 0.781);

const SELECT_MAX_SCROLLS: u32 = 60;
const NAV_MAX_TICKS: u32 = 70;
const UNKNOWN_MAX_TICKS: u32 = 16;
const LEVEL_CONFIRM_INTERVAL: Duration = Duration::from_millis(250);
const ANIMATION_TIMEOUT: Duration = Duration::from_secs(75);
/// Upper bound for walking back from a transfer page to the enhancement main
/// screen after an ascension/grail. The final ascension adds result screens and
/// its post page carries no readable level message, so a fixed iteration count
/// was too short; the walk still ends by taking the standard back button.
const TRANSFER_RETURN_TIMEOUT: Duration = Duration::from_secs(30);
/// A dimmed or overlaid frame can keep the level line unreadable after an
/// enhancement. Real queue runs needed around 20-30 s between the tap and the
/// readable new level, so the stall window stays well above that and only gives
/// up when the main page has shown no level change at all for this long; the
/// caller then skips to the next servant instead of hanging until
/// `ANIMATION_TIMEOUT`.
const ENHANCE_RESULT_STALL_TIMEOUT: Duration = Duration::from_secs(45);
/// How long the main page must keep showing the same level after a completed
/// enhancement before the attempt counts as "finished without levelling up".
/// One enhancement can consume the selected EXP cards and only move the EXP
/// bar, so this is a normal outcome that must lead to another enhancement.
const ENHANCE_NO_CHANGE_SETTLE: Duration = Duration::from_secs(5);
/// Shorter settle once the wait already saw the dialog/animation/result: the
/// game is demonstrably back on the main page, so one second guards against a
/// single misclassified transition frame without keeping the runner there.
const ENHANCE_RETURN_SETTLE: Duration = Duration::from_secs(1);
/// Log every N consecutive no-level-change enhancements. The runner keeps
/// enhancing until the game reports no EXP material left (the recommend dialog
/// popup), so this is a visibility cadence, not a stop condition: high-level
/// servants fed with 1-3★ fodder legitimately need many batches per level.
const ENHANCE_NO_CHANGE_LOG_EVERY: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Screen {
    HomeClosed,
    HomeOpen,
    EnhanceMenu,
    Main,
    Select,
    GrailSelect,
    Filter,
    Recommend,
    Result,
    Overflow,
    EnhanceConfirm,
    Ascension,
    Grail,
    GrailConfirm,
    Unknown,
}

impl Screen {
    fn label(self) -> &'static str {
        match self {
            Self::HomeClosed => SCREEN_HOME_CLOSED,
            Self::HomeOpen => SCREEN_HOME_OPEN,
            Self::EnhanceMenu => SCREEN_ENHANCE_MENU,
            Self::Main => SCREEN_MAIN,
            Self::Select => SCREEN_SELECT,
            Self::GrailSelect => SCREEN_GRAIL_SELECT,
            Self::Filter => "Filter",
            Self::Recommend => SCREEN_RECOMMEND,
            Self::Result => SCREEN_RESULT,
            Self::Overflow => SCREEN_OVERFLOW,
            Self::EnhanceConfirm => "EnhanceConfirm",
            Self::Ascension => SCREEN_ASCENSION,
            Self::Grail => SCREEN_GRAIL,
            Self::GrailConfirm => SCREEN_GRAIL_CONFIRM,
            Self::Unknown => SCREEN_UNKNOWN,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum EntryOutcome {
    Completed,
    Skipped(String),
    /// A debug flow-test stage reached its boundary; the queue stops without
    /// touching the entry list.
    FlowFinished(String),
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CurrentLevelRead {
    Confirmed(u32),
    Unknown(String),
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CurrentLevelReading {
    pub current: u32,
    /// Level cap displayed right of the slash (`118/120`) when readable.
    pub max: Option<u32>,
}

/// A grail/ascension is only worth checking once the servant actually reached
/// its current cap. An unknown cap keeps the previous text-driven behaviour.
pub(super) fn level_reached_cap(current: u32, max: Option<u32>) -> bool {
    max.map_or(true, |max| current >= max)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LevelResolution {
    Confirmed(u32),
    /// The fresh frame was unreadable, so the last level confirmed for this
    /// entry stands until the next frame can be read.
    Reused { level: u32, reason: String },
    Unknown(String),
    Cancelled,
}

/// Reuse the last confirmed level before giving up on a fresh reading.
///
/// A modal dialog or a transition dims the level line often enough that a
/// single unreadable frame should not consume the retry budget; the next loop
/// iteration reads again. Only a frame that cannot be read *and* an entry
/// without any confirmed reading ends up as `Unknown`.
pub(super) fn resolve_level_reuse(read: CurrentLevelRead, cached: Option<u32>) -> LevelResolution {
    match read {
        CurrentLevelRead::Confirmed(level) => LevelResolution::Confirmed(level),
        CurrentLevelRead::Unknown(reason) => match cached {
            Some(level) => LevelResolution::Reused { level, reason },
            None => LevelResolution::Unknown(reason),
        },
        CurrentLevelRead::Cancelled => LevelResolution::Cancelled,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum EnhanceProgress {
    Advanced(u32),
    Waiting,
    /// The game left the main page and came back with the same level: the
    /// enhancement finished, but one batch of cards only moved the EXP bar.
    /// The caller enhances again instead of waiting for a level change.
    FinishedWithoutChange,
    /// The main page kept showing the pre-enhancement state for too long.
    Unverifiable(String),
    Cancelled,
}

/// What one observation of the main screen says about the pending enhancement.
///
/// `unchanged_ms` is how long the main page has shown the old level since the
/// wait last saw another screen. A batch of EXP cards can move only the EXP
/// bar, and the game can also return to the main page before this wait starts,
/// so the elapsed time alone decides when the enhancement counts as finished
/// without levelling up — waiting for a level change that this batch cannot
/// produce is what left the runner tapping the bottom of the screen.
pub(super) fn enhance_progress(
    before_level: u32,
    read: &CurrentLevelRead,
    stalled_ms: u64,
    stall_limit_ms: u64,
    unchanged_ms: u64,
    saw_other_screen: bool,
) -> EnhanceProgress {
    match read {
        CurrentLevelRead::Confirmed(current) if *current != before_level => {
            EnhanceProgress::Advanced(*current)
        }
        CurrentLevelRead::Confirmed(current) => {
            // Back on the main page after seeing the dialog/animation/result:
            // the enhancement is over. Without that evidence (fast game that
            // returned before the wait started) the longer settle window
            // decides instead.
            let settle_ms = if saw_other_screen {
                ENHANCE_RETURN_SETTLE.as_millis() as u64
            } else {
                ENHANCE_NO_CHANGE_SETTLE.as_millis() as u64
            };
            if unchanged_ms >= settle_ms {
                EnhanceProgress::FinishedWithoutChange
            } else if stalled_ms >= stall_limit_ms {
                EnhanceProgress::Unverifiable(format!(
                    "强化结果无法确认：主界面等级仍为 Lv.{current}"
                ))
            } else {
                EnhanceProgress::Waiting
            }
        }
        CurrentLevelRead::Unknown(reason) => {
            if stalled_ms >= stall_limit_ms {
                EnhanceProgress::Unverifiable(format!("强化结果无法确认：{reason}"))
            } else {
                EnhanceProgress::Waiting
            }
        }
        CurrentLevelRead::Cancelled => EnhanceProgress::Cancelled,
    }
}

/// A result wait either cannot verify the result (skip this servant and let the
/// queue continue) or hit an infrastructure failure (stop the queue).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WaitFailure {
    Unverifiable(String),
    Fatal(String),
}

pub(super) fn wait_outcome(failure: WaitFailure) -> Result<EntryOutcome, String> {
    match failure {
        WaitFailure::Unverifiable(reason) => Ok(EntryOutcome::Skipped(reason)),
        WaitFailure::Fatal(error) => Err(error),
    }
}

/// Ascension/grail result waits keep their previous failure behaviour: an
/// unverifiable result still stops the queue, matching the pre-existing flow.
fn wait_failure_message(failure: WaitFailure) -> String {
    match failure {
        WaitFailure::Unverifiable(reason) | WaitFailure::Fatal(reason) => reason,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MainAction {
    Complete,
    Enhance,
    Grail,
    Ascension,
    Recommend,
    SkipUnlitButton,
}

pub(super) fn resolve_current_level_reads(
    first: Result<u32, String>,
    second: Result<u32, String>,
) -> Result<u32, String> {
    match (first, second) {
        (Ok(first), Ok(second)) if first == second => Ok(first),
        (Ok(first), Ok(second)) => Err(format!("两次读数不一致：{first} 与 {second}")),
        (Err(first), Err(second)) => Err(format!("两次均未识别：{first}；{second}")),
        (Err(reason), Ok(level)) | (Ok(level), Err(reason)) => {
            Err(format!("读数不稳定：{reason}；另一帧为 {level}"))
        }
    }
}

pub(super) fn current_level_from_result(
    result: EnhancementCurrentLevelResult,
) -> Result<u32, String> {
    let describe_failure = |fallback: &str| {
        match (result.fail_reason.as_deref(), result.text.is_empty()) {
            (Some(reason), false) => format!("{fallback}：{reason}（识别文本：{:?}）", result.text),
            (Some(reason), true) => format!("{fallback}：{reason}"),
            (None, false) => format!("{fallback}（识别文本：{:?}）", result.text),
            (None, true) => fallback.to_string(),
        }
    };
    if !result.found {
        return Err(describe_failure("未识别当前等级"));
    }
    let Some(current) = result.current else {
        return Err(describe_failure("识别结果缺少当前等级"));
    };
    if !(1..=150).contains(&current) {
        return Err(format!("当前等级超出有效范围：{current}"));
    }
    Ok(current)
}

pub(super) fn decide_main_action(
    current: u32,
    target: u32,
    button_bright: bool,
    recommendation_attempted: bool,
    go_grail: bool,
    go_ascension: bool,
) -> MainAction {
    if current >= target {
        MainAction::Complete
    } else if button_bright {
        MainAction::Enhance
    } else if go_grail {
        MainAction::Grail
    } else if go_ascension {
        MainAction::Ascension
    } else if recommendation_attempted {
        MainAction::SkipUnlitButton
    } else {
        MainAction::Recommend
    }
}

/// Terminal state for the grail animation wait.
///
/// The grail does not always end on the `请点击游戏界面` result page: once the
/// grail is applied the servant sits below the raised cap, so the game returns
/// to the 圣杯转临 page with `尚未达到圣杯转临所需的等级` and a dim 强化 button
/// (plus `前往强化从者`). That page must end the wait so the caller can walk
/// back to the enhancement main screen; otherwise the wait keeps tapping the
/// result prompt until it fails after `ANIMATION_TIMEOUT`.
///
/// `confirm_seen` records that the `是否进行「圣杯转临」？` dialog was observed,
/// and `settled_grail` that the wait is looking at a still 圣杯转临 frame whose
/// 强化 button reads dim. Requiring both keeps a still-bright initial page and
/// a frame captured mid-animation from ending the wait early.
pub(super) fn grail_wait_done(
    screen: Screen,
    text: &str,
    confirm_seen: bool,
    settled_grail: bool,
) -> bool {
    match screen {
        Screen::Result | Screen::Main => true,
        Screen::Grail => {
            (confirm_seen && settled_grail)
                || text.contains("无法进行圣杯转临")
                || text.contains("尚未达到圣杯转临所需的等级")
        }
        _ => false,
    }
}

/// Terminal state for an ascension animation wait, shared by the direct
/// ascension flow and the enhancement-result wait.
///
/// A finished ascension does not stay on its result page: the game returns to
/// the 灵基再临 page with the raised cap, a dim 强化 button and usually
/// `未达到可灵基再临的等级` plus `前往强化从者`. That page must end the wait so
/// the caller can walk back to the enhancement main screen and keep levelling
/// the servant; otherwise the wait keeps polling until `ANIMATION_TIMEOUT`.
///
/// `action_started` records that the wait already saw the confirmation,
/// animation or a result page, and `settled_ascension` that the page is still
/// with a dim 强化 button. The two together end the wait even when the page's
/// message cannot be read, while a still pre-ascension page (bright button) or
/// a frame captured under the confirmation scrim cannot end it early.
pub(super) fn ascension_wait_done(
    screen: Screen,
    text: &str,
    action_started: bool,
    settled_ascension: bool,
) -> bool {
    match screen {
        Screen::Ascension => {
            text.contains("未达到可灵基再临的等级")
                || text.contains("无法进行灵基再临")
                || (action_started && settled_ascension)
        }
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SelectionFailure {
    ScrollLimit,
    NavigationLimit,
    UnknownLimit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SelectionOutcome {
    Selected,
    /// The target card is unselectable because its level/strengthening is maxed
    /// and the OCR-confirmed level already meets the queue target.
    TargetReached { current: u32 },
    /// The target needs the grail path, but that path could not be completed.
    Failed(String),
    NotFound { reason: SelectionFailure, scrolls: u32 },
    Cancelled,
}

impl SelectionOutcome {
    pub(super) fn entry_outcome(self, name: &str) -> Option<EntryOutcome> {
        match self {
            Self::Selected => None,
            Self::TargetReached { .. } => None,
            Self::Failed(reason) => Some(EntryOutcome::Skipped(reason)),
            Self::Cancelled => Some(EntryOutcome::Cancelled),
            Self::NotFound { reason, scrolls } => {
                let reason = match reason {
                    SelectionFailure::ScrollLimit => "达到列表滑动上限",
                    SelectionFailure::NavigationLimit => "达到选择页面导航上限",
                    SelectionFailure::UnknownLimit => "连续多次无法识别选择画面",
                };
                Some(EntryOutcome::Skipped(format!(
                    "未在从者列表中找到{name}（{reason}，实际滑动 {scrolls} 次）"
                )))
            }
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct SelectionProgress {
    pub(super) scrolls: u32,
    consecutive_unknown: u32,
}

impl SelectionProgress {
    pub(super) fn observe_screen(&mut self, screen: Screen) -> Option<SelectionOutcome> {
        if screen == Screen::Unknown {
            self.consecutive_unknown += 1;
        } else {
            self.consecutive_unknown = 0;
        }
        (self.consecutive_unknown > UNKNOWN_MAX_TICKS)
            .then(|| self.failure(SelectionFailure::UnknownLimit))
    }

    pub(super) fn next_scroll(&self) -> Option<u32> {
        (self.scrolls < SELECT_MAX_SCROLLS).then_some(self.scrolls + 1)
    }

    pub(super) fn record_scroll(&mut self) {
        self.scrolls += 1;
    }

    pub(super) fn failure(&self, reason: SelectionFailure) -> SelectionOutcome {
        SelectionOutcome::NotFound { reason, scrolls: self.scrolls }
    }
}

/// Result of searching the enhancement servant list for the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListLookup {
    /// Target matched and the card was tapped.
    Selected,
    /// The target card's status overlay says it cannot be selected for normal
    /// enhancement. `current_level` comes from the card's top level label when
    /// the OCR read it.
    MaxLevel { current_level: Option<u32> },
    /// The target card is not in the current viewport.
    NotFound,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct CardLevelStatus {
    pub(super) maxed: bool,
    pub(super) current: Option<u32>,
}

pub struct ServantEnhancementRunner {
    touch: Box<dyn TouchBackend>,
    sidecar: Option<SidecarClient>,
    sidecar_cache: Option<Arc<Mutex<Option<SidecarClient>>>>,
    app: crate::ProfileApp,
    state: Arc<Mutex<ServantEnhancementRunnerState>>,
    entries: Arc<Mutex<Vec<ServantEnhancementEntryState>>>,
    current_entry_id: Arc<Mutex<Option<String>>>,
    cancel: Arc<AtomicBool>,
    screen_w: u32,
    screen_h: u32,
    targets: Vec<ServantEnhancementTarget>,
    /// Debug flow-test boundary; `Full` keeps the normal queue behaviour.
    flow_stage: ServantEnhancementFlowStage,
    /// True for debug flow-test runs: the queue entries are never modified
    /// (reaching the target stops with a message instead of completing).
    flow_test: bool,
    template_size: (u32, u32),
    last_level_emit: Option<(String, u32)>,
    last_level_failure_emit: Option<String>,
    /// Last level confirmed for the current entry. A dimmed or overlaid frame
    /// reuses it instead of consuming the retry budget; the next loop iteration
    /// reads the live frame again.
    last_confirmed_level: Option<(String, u32)>,
    last_reuse_emit: Option<String>,
    /// Cap agreed by the last fresh two-frame reading.
    last_read_max: Option<u32>,
    /// Cap confirmed for the current entry; grail/ascension need `level >= cap`.
    entry_max_level: Option<u32>,
    /// Times the grail page was left because its button was dim without a
    /// readable reason; bounded so a broken return cannot loop forever.
    grail_returns: u32,
    /// Consecutive enhancements that finished without raising the level; reset
    /// as soon as a level change is observed.
    no_change_enhances: u32,
    /// Screen confirmed by a fast probe; the next loop iteration can skip the
    /// full-frame OCR and use this directly.
    known_screen: Option<Screen>,
}

impl ServantEnhancementRunner {
    pub fn new(
        adb: Adb,
        sidecar: SidecarClient,
        app: crate::ProfileApp,
        state: Arc<Mutex<ServantEnhancementRunnerState>>,
        entries: Arc<Mutex<Vec<ServantEnhancementEntryState>>>,
        current_entry_id: Arc<Mutex<Option<String>>>,
        cancel: Arc<AtomicBool>,
        screen_size: (u32, u32),
        targets: Vec<ServantEnhancementTarget>,
        flow_stage: ServantEnhancementFlowStage,
        flow_test: bool,
        sidecar_cache: Option<Arc<Mutex<Option<SidecarClient>>>>,
    ) -> Self {
        let touch = touch::build(&adb, &sidecar, &app, screen_size);
        let template_size = (
            ((screen_size.0 as f64 * 223.0 / 2560.0).round() as u32).max(64),
            ((screen_size.1 as f64 * 223.0 / 1440.0).round() as u32).max(64),
        );
        Self {
            touch,
            sidecar: Some(sidecar),
            sidecar_cache,
            app,
            state,
            entries,
            current_entry_id,
            cancel,
            screen_w: screen_size.0,
            screen_h: screen_size.1,
            targets,
            flow_stage,
            flow_test,
            template_size,
            last_level_emit: None,
            last_level_failure_emit: None,
            last_confirmed_level: None,
            last_reuse_emit: None,
            last_read_max: None,
            entry_max_level: None,
            grail_returns: 0,
            no_change_enhances: 0,
            known_screen: None,
        }
    }

    pub fn run(mut self) {
        self.transition(ServantEnhancementLifecycleEvent::WorkerStarted);
        if self.flow_stage == ServantEnhancementFlowStage::Full {
            self.emit("", "从者强化队列已启动", LogLevel::Info);
        } else {
            self.emit(
                "",
                &format!(
                    "流程测试已启动：{}（单从者，阶段结束停在当前画面）",
                    self.flow_stage.label()
                ),
                LogLevel::Info,
            );
        }
        self.trace_begin("启动队列", "misc");
        if self.flow_stage != ServantEnhancementFlowStage::Full {
            self.trace_begin(
                &format!("流程测试阶段：{}", self.flow_stage.label()),
                "misc",
            );
        }

        for index in 0..self.targets.len() {
            if self.is_cancelled() {
                self.transition(ServantEnhancementLifecycleEvent::StopRequested);
                self.emit("", "已停止从者强化队列", LogLevel::Info);
                return;
            }
            match self.run_entry(index) {
                Ok(EntryOutcome::Cancelled) => {
                    self.transition(ServantEnhancementLifecycleEvent::StopRequested);
                    self.emit("", "已停止从者强化队列", LogLevel::Info);
                    return;
                }
                Ok(EntryOutcome::FlowFinished(reason)) => {
                    self.transition(ServantEnhancementLifecycleEvent::Finished);
                    self.emit("", &format!("流程测试完成：{reason}"), LogLevel::Info);
                    return;
                }
                Ok(_) => {}
                Err(message) => {
                    self.fail(&message);
                    return;
                }
            }
        }
        if self.is_cancelled() {
            self.transition(ServantEnhancementLifecycleEvent::StopRequested);
            self.emit("", "已停止从者强化队列", LogLevel::Info);
            return;
        }

        let (done, skipped) = {
            let entries = self.entries.lock().unwrap();
            (
                entries
                    .iter()
                    .filter(|entry| entry.status == EntryStatus::Completed)
                    .count(),
                entries
                    .iter()
                    .filter(|entry| entry.status == EntryStatus::Skipped)
                    .count(),
            )
        };
        if let Err(message) = self.return_to_home() {
            self.emit("", &format!("强化完成，但返回主页失败: {message}"), LogLevel::Warn);
        }
        if self.is_cancelled() {
            self.transition(ServantEnhancementLifecycleEvent::StopRequested);
            self.emit("", "已停止从者强化队列", LogLevel::Info);
            return;
        }
        self.transition(ServantEnhancementLifecycleEvent::Finished);
        self.emit(
            "",
            &format!("从者强化队列处理完成：完成 {done}，跳过 {skipped}"),
            LogLevel::Info,
        );
    }

    /// Back out of the enhancement flow so the game is left on the home screen
    /// after the queue finishes, matching where the task started.
    fn return_to_home(&mut self) -> Result<(), String> {
        for _ in 0..NAV_MAX_TICKS {
            if self.is_cancelled() {
                return Ok(());
            }
            let (screen, _) = self.detect()?;
            match screen {
                Screen::HomeClosed => return Ok(()),
                Screen::HomeOpen => self.navigate(HOME_CLOSE_BUTTON, "关闭菜单")?,
                Screen::EnhanceMenu => self.navigate(TOP_LEFT_BACK, "关闭强化菜单")?,
                Screen::Main => self.navigate(TOP_LEFT_BACK, "返回强化菜单")?,
                Screen::Ascension | Screen::Grail => {
                    self.navigate(TOP_LEFT_BACK, "返回强化菜单")?
                }
                Screen::Select | Screen::GrailSelect => {
                    self.navigate(TOP_LEFT_BACK, "关闭从者选择")?
                }
                Screen::Recommend => self.navigate(RECOMMEND_CLOSE, "关闭推荐选择")?,
                Screen::Result | Screen::Overflow => self.handle_result_screen(screen)?,
                Screen::GrailConfirm => {
                    self.navigate(GRAIL_CONFIRM_CANCEL, "取消圣杯转临")?
                }
                Screen::EnhanceConfirm => {
                    self.navigate(ENHANCE_CONFIRM_CANCEL, "取消强化确认")?
                }
                Screen::Filter => self.navigate(FILTER_CANCEL, "关闭筛选")?,
                Screen::Unknown => self.settle(500),
            }
        }
        Ok(())
    }

    fn run_entry(&mut self, index: usize) -> Result<EntryOutcome, String> {
        let target = self.targets[index].clone();
        // A reused level must never leak from the previous servant, and neither
        // should the warning that announced it.
        self.last_confirmed_level = None;
        self.last_reuse_emit = None;
        self.last_read_max = None;
        self.entry_max_level = None;
        self.grail_returns = 0;
        self.no_change_enhances = 0;
        self.set_current_entry(&target.entry_id, Some(&target.name_cn));
        self.update_entry(&target.entry_id, |entry| {
            entry.status = EntryStatus::Running;
            entry.message = "准备选择从者".into();
        });
        self.emit(
            SCREEN_SELECT,
            &format!("开始处理 {}（目标 Lv.{}）", target.name_cn, target.target_level),
            LogLevel::Info,
        );

        let selection = self.select_target(&target);
        let outcome = if self.is_cancelled() {
            EntryOutcome::Cancelled
        } else {
            match selection? {
                SelectionOutcome::Selected => {
                    let result = self.drive_entry(&target);
                    if self.is_cancelled() {
                        EntryOutcome::Cancelled
                    } else {
                        result?
                    }
                }
                SelectionOutcome::TargetReached { current } => {
                    if self.flow_test {
                        EntryOutcome::FlowFinished(format!(
                            "{} 已达到目标 Lv.{}（卡面 Lv.{current}）",
                            target.name_cn, target.target_level
                        ))
                    } else {
                        EntryOutcome::Completed
                    }
                }
                other => other
                    .entry_outcome(&target.name_cn)
                    .unwrap_or(EntryOutcome::Cancelled),
            }
        };
        match &outcome {
            EntryOutcome::Completed => self.complete_entry(&target),
            EntryOutcome::Skipped(reason) => self.skip_entry(&target, reason.clone()),
            EntryOutcome::FlowFinished(reason) => {
                self.update_entry(&target.entry_id, |entry| {
                    entry.status = EntryStatus::Pending;
                    entry.message = reason.clone();
                });
                self.set_current_entry("", None);
            }
            EntryOutcome::Cancelled => {
                self.update_entry(&target.entry_id, |entry| {
                    entry.status = EntryStatus::Pending;
                    entry.message = "已停止".into();
                });
                self.set_current_entry("", None);
            }
        }
        Ok(outcome)
    }

    /// Navigate from wherever the game is to the target-selection list and
    /// pick the requested servant by face template.
    fn select_target(&mut self, target: &ServantEnhancementTarget) -> Result<SelectionOutcome, String> {
        let mut progress = SelectionProgress::default();
        let mut list_prepared = false;
        let mut filter_applied = false;
        let mut scale_checked = false;
        for _ in 0..NAV_MAX_TICKS {
            if self.is_cancelled() {
                return Ok(SelectionOutcome::Cancelled);
            }
            // A transition verified by a fast probe already knows the next
            // screen, so the loop can skip one full-frame OCR (3-5 s).
            let (screen, ocr) = if let Some(screen) = self.known_screen.take() {
                (
                    screen,
                    OcrRegionResult {
                        fragments: Vec::new(),
                        full_text: String::new(),
                    },
                )
            } else {
                self.detect()?
            };
            if self.is_cancelled() {
                return Ok(SelectionOutcome::Cancelled);
            }
            if let Some(outcome) = progress.observe_screen(screen) {
                return Ok(outcome);
            }
            let text = normalize_text(&ocr.full_text);
            match screen {
                Screen::HomeClosed => {
                    if self.open_menu_probe()? {
                        self.known_screen = Some(Screen::HomeOpen);
                    }
                }
                Screen::HomeOpen => {
                    if self.enter_strengthen_probe()? {
                        self.known_screen = Some(Screen::EnhanceMenu);
                    }
                }
                Screen::EnhanceMenu => self.enter_servant_enhance_probe()?,
                Screen::Main => {
                    if main_shows_empty_selection(&text) {
                        self.navigate(SERVANT_SELECT_PLUS, "选择从者")?;
                    } else if text.contains(&target.name_cn) {
                        // The target is already on the enhancement page; do not
                        // bounce back to the selection list just because the
                        // level OCR is temporarily empty.
                        return Ok(SelectionOutcome::Selected);
                    } else {
                        self.navigate(SERVANT_SELECT_PLUS, "选择从者")?;
                    }
                }
                Screen::EnhanceConfirm => {
                    self.tap(ENHANCE_CONFIRM_CANCEL, "取消强化确认")?
                }
                Screen::Filter => self.tap(FILTER_CANCEL, "关闭筛选")?,
                Screen::Select => {
                    if !scale_checked {
                        // The face templates are sized for the 7-column grid;
                        // switch the list density before filtering/searching.
                        let _ = self.ensure_seven_column_list()?;
                        scale_checked = true;
                    }
                    if !filter_applied {
                        // Filtering by the target's class and rarity keeps the
                        // list short enough to avoid relying on scrolling.
                        if self.apply_filter(target)? {
                            filter_applied = true;
                            self.settle(700);
                        }
                        if self.is_cancelled() {
                            return Ok(SelectionOutcome::Cancelled);
                        }
                        list_prepared = true;
                    }
                    if !list_prepared {
                        for _ in 0..3 {
                            self.swipe(
                                LIST_RESET_FROM,
                                LIST_RESET_TO,
                                2000,
                                "回到从者列表顶部",
                            )?;
                            self.settle(250);
                        }
                        list_prepared = true;
                    }
                    let threshold = if filter_applied { 0.60 } else { 0.85 };
                    let found = self.find_target_in_list(target, threshold)?;
                    if self.is_cancelled() {
                        return Ok(SelectionOutcome::Cancelled);
                    }
                    match found {
                        ListLookup::Selected => {
                            self.settle(900);
                            return Ok(SelectionOutcome::Selected);
                        }
                        ListLookup::MaxLevel { current_level } => {
                            if let Some(current) = current_level {
                                if current >= target.target_level {
                                    return Ok(SelectionOutcome::TargetReached { current });
                                }
                            }
                            if !self.select_target_via_grail(target)? {
                                return Ok(SelectionOutcome::Failed(format!(
                                    "{} 卡面已满级，需要圣杯转临，但未能通过圣杯转临入口选中目标",
                                    target.name_cn
                                )));
                            }
                            return Ok(SelectionOutcome::Selected);
                        }
                        ListLookup::NotFound => {
                            let Some(scroll) = progress.next_scroll() else {
                                return Ok(progress.failure(SelectionFailure::ScrollLimit));
                            };
                            self.emit(
                                SCREEN_SELECT,
                                &format!("向上滑动列表（{scroll}/{SELECT_MAX_SCROLLS}）"),
                                LogLevel::Debug,
                            );
                            self.swipe(
                                LIST_SCROLL_FROM,
                                LIST_SCROLL_TO,
                                2000,
                                "继续查找从者",
                            )?;
                            progress.record_scroll();
                            self.settle(700);
                        }
                    }
                }
                Screen::GrailSelect => {
                    if self.pick_target_in_grail_list(target)? {
                        return Ok(SelectionOutcome::Selected);
                    }
                    return Ok(SelectionOutcome::Failed(format!(
                        "{} 需要圣杯转临，但未能在圣杯转临列表中找到目标",
                        target.name_cn
                    )));
                }
                Screen::Recommend => {
                    self.navigate(RECOMMEND_CLOSE, "关闭推荐素材选择")?;
                }
                Screen::Result | Screen::Overflow => {
                    self.handle_result_screen(screen)?;
                }
                Screen::Ascension => {
                    self.navigate(TOP_LEFT_BACK, "返回强化菜单")?;
                }
                Screen::Grail => {
                    self.navigate(TOP_LEFT_BACK, "返回强化菜单")?;
                }
                Screen::GrailConfirm => {
                    self.navigate(GRAIL_CONFIRM_CANCEL, "取消圣杯转临确认")?;
                }
                Screen::Unknown => self.settle(800),
            }
        }
        if self.is_cancelled() {
            Ok(SelectionOutcome::Cancelled)
        } else {
            Ok(progress.failure(SelectionFailure::NavigationLimit))
        }
    }

    fn apply_filter(&mut self, target: &ServantEnhancementTarget) -> Result<bool, String> {
        self.apply_filter_with_rarity(target, target.rarity)
    }

    fn apply_filter_with_rarity(
        &mut self,
        target: &ServantEnhancementTarget,
        rarity: u32,
    ) -> Result<bool, String> {
        // The dialog changes the screen a lot; a luma change of the centre ROI
        // is a cheap "dialog opened" signal. If the frame barely changes, fall
        // back to the full OCR classifier so a differently themed dialog is
        // still recognised.
        let baseline = self.settle_luma()?;
        self.tap(FILTER_OPEN, "打开筛选")?;
        let changed = self.wait_for_luma_change(baseline, 800)?;
        if !changed {
            let (screen, _) = self.detect_ocr_fallback()?;
            if screen != Screen::Filter {
                return Ok(false);
            }
        }
        // Wait for the dialog opening animation to settle: taps sent during the
        // fade are swallowed, which previously left the reset (回到初始设定)
        // un-applied and made the class selection toggle the old filter off.
        self.settle(500);
        // A previous session may have left the dialog scrolled down. Tap a
        // small region at the top of the scrollbar track repeatedly so at least
        // one tap lands on the narrow track and jumps the list back to the top
        // before the fixed row coordinates below are used.
        for point in FILTER_SCROLL_TOP_POINTS {
            self.tap(point, "筛选列表回顶")?;
            thread::sleep(Duration::from_millis(60));
        }
        self.settle(300);
        // The dialog remembers the previous selection. Reset to "no filter"
        // (all buttons off) so re-selecting the same rarity/class does not
        // toggle it back off.
        self.tap(FILTER_RESET, "重置筛选")?;
        self.settle(250);
        let rarity = filter_rarity_point(rarity);
        let class = filter_class_point(&target.class_name);
        // Angra Mainyu (0★) has no rarity radio in the dialog. Keep the class
        // filter instead of abandoning the filter entirely, so the Avenger list
        // still gets narrowed down and the target stays reachable.
        if rarity.is_none() && class.is_none() {
            return Ok(false);
        }
        if let Some(rarity) = rarity {
            self.tap(rarity, "筛选稀有度")?;
            self.settle(250);
        }
        if let Some(class) = class {
            self.tap(class, "筛选职阶")?;
            self.settle(250);
        }
        self.tap(FILTER_APPLY, "应用筛选")?;
        self.settle(600);
        Ok(true)
    }

    /// One CN list search. `directSearchThreshold` must be forwarded: when it
    /// is omitted the sidecar floors the direct search at 0.85, which silently
    /// overrides every lower threshold below — exactly what made the filtered
    /// (0.60) and 2EXP (0.72) searches miss in production while the debug tool
    /// (which passes the threshold explicitly) matched.
    fn search_servant_list(
        &mut self,
        paths: &[std::path::PathBuf],
        template_crop: NormRect,
        mask: Option<NormRect>,
        threshold: f64,
        template_size: Option<(u32, u32)>,
    ) -> Result<crate::screen::FindEnhancementServantGridResult, crate::screen::CvError> {
        self.sidecar().find_enhancement_servant_grid(
            None,
            paths,
            SERVANT_LIST_REGION,
            template_crop,
            template_size,
            threshold,
            1.0,
            mask,
            Some(threshold),
            false,
            true,
        )
    }

    /// Read the matched card's top level label and max-level status banner.
    /// The banner is a text overlay, so the rec-only model on card-relative
    /// strips is enough and avoids a detection pass over the whole screen.
    fn card_level_status(
        &mut self,
        result: &FindEnhancementServantGridResult,
        crop: NormRect,
    ) -> CardLevelStatus {
        let Some(template) = face_template_rect(
            (self.screen_w, self.screen_h),
            self.template_size,
            (result.x, result.y),
            crop,
        ) else {
            return CardLevelStatus::default();
        };
        let strips = [
            relative_rect(template, CARD_LEVEL_STRIP),
            relative_rect(template, CARD_MAX_LINE1_STRIP),
            relative_rect(template, CARD_MAX_LINE2_STRIP),
        ];
        let texts = match self.sidecar().recognize_strips(None, &strips) {
            Ok(texts) => texts,
            Err(error) => {
                self.emit(
                    SCREEN_SELECT,
                    &format!("读取目标卡面等级/满级标记失败: {error}"),
                    LogLevel::Warn,
                );
                return CardLevelStatus::default();
            }
        };
        let level_text = texts.first().map(String::as_str).unwrap_or("");
        let banner_texts: &[String] = if texts.len() > 1 { &texts[1..] } else { &[] };
        let status = card_status_from_ocr(level_text, banner_texts);
        self.emit(
            SCREEN_SELECT,
            &format!(
                "目标卡面识别：等级 {}，满级标记 {}",
                if level_text.is_empty() { "-" } else { level_text },
                if status.maxed { "有" } else { "无" }
            ),
            LogLevel::Debug,
        );
        status
    }

    /// Turn a matched card into the next selection action. Maxed cards with
    /// the `等级&强化达到最大` banner cannot be picked for normal enhancement;
    /// return that status without tapping so the caller can take the grail
    /// route. Ordinary cards are tapped here.
    fn finish_list_match(
        &mut self,
        target: &ServantEnhancementTarget,
        result: &FindEnhancementServantGridResult,
        crop: NormRect,
    ) -> Result<ListLookup, String> {
        let status = self.card_level_status(result, crop);
        if status.maxed {
            let level = status
                .current
                .map(|level| format!("（Lv.{level}）"))
                .unwrap_or_default();
            self.emit(
                SCREEN_SELECT,
                &format!(
                    "{} 卡面显示「等级&强化达到最大」{level}，不执行普通选择",
                    target.name_cn
                ),
                LogLevel::Info,
            );
            return Ok(ListLookup::MaxLevel {
                current_level: status.current,
            });
        }
        self.tap(Point::new(result.x, result.y), "选择从者")?;
        Ok(ListLookup::Selected)
    }

    /// Poll `detect` until one of the expected screens is visible. Used only
    /// for transitions where the usual anchor is ambiguous (for example, both
    /// the grail page and its picker show the same top-right title).
    fn wait_for_any_screen(
        &mut self,
        expected: &[Screen],
        timeout: Duration,
    ) -> Result<Option<Screen>, String> {
        let deadline = Instant::now() + timeout;
        loop {
            if self.is_cancelled() {
                return Ok(None);
            }
            let (screen, _) = self.detect()?;
            if expected.contains(&screen) {
                return Ok(Some(screen));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            self.settle(250);
        }
    }

    /// Close the enhancement picker and its main page until the strengthen
    /// menu is visible again.
    fn back_out_to_enhance_menu(&mut self) -> Result<bool, String> {
        for _ in 0..NAV_MAX_TICKS {
            if self.is_cancelled() {
                return Ok(false);
            }
            let (screen, _) = self.detect()?;
            match screen {
                Screen::EnhanceMenu => return Ok(true),
                Screen::Select | Screen::GrailSelect | Screen::Main => {
                    self.tap(TOP_LEFT_BACK, "关闭强化页面")?;
                    self.settle(600);
                }
                Screen::Grail => self.navigate(TOP_LEFT_BACK, "关闭圣杯转临")?,
                Screen::Filter => self.navigate(FILTER_CANCEL, "关闭筛选")?,
                Screen::Recommend => self.navigate(RECOMMEND_CLOSE, "关闭推荐选择")?,
                Screen::EnhanceConfirm => {
                    self.navigate(ENHANCE_CONFIRM_CANCEL, "取消强化确认")?
                }
                Screen::GrailConfirm => {
                    self.navigate(GRAIL_CONFIRM_CANCEL, "取消圣杯转临确认")?
                }
                Screen::Result | Screen::Overflow => self.handle_result_screen(screen)?,
                Screen::Unknown => self.settle(400),
                // Leaving the enhancement flow entirely; this detour only
                // expects Select → Main → EnhanceMenu.
                Screen::Ascension | Screen::HomeOpen | Screen::HomeClosed => return Ok(false),
            }
        }
        Ok(false)
    }

    /// Scroll the strengthen menu and locate the `圣杯转临` row. The template
    /// is calibrated for 1920-wide enhancement probes. The menu can keep the
    /// last scroll position, so return to the top and scan down from there.
    fn locate_grail_menu_entry(&mut self) -> Result<Option<Point>, String> {
        let probe = |runner: &mut Self| -> Result<Option<Point>, String> {
            runner.probe_template_point(
                GRAIL_MENU_ENTRY_TEMPLATE,
                GRAIL_MENU_ENTRY_REGION,
                0.80,
            )
        };
        if let Some(point) = probe(self)? {
            return Ok(Some(point));
        }
        // Return to the top of the submenu, then drag downward through the
        // entries.
        self.scroll_enhance_menu_top()?;
        if let Some(point) = probe(self)? {
            return Ok(Some(point));
        }
        for _ in 0..ENHANCE_MENU_SCROLL_ATTEMPTS {
            self.swipe(
                ENHANCE_MENU_SCROLL_DOWN_FROM,
                ENHANCE_MENU_SCROLL_DOWN_TO,
                400,
                "强化菜单向下滚动",
            )?;
            self.settle_enhance_menu_scroll();
            if let Some(point) = probe(self)? {
                return Ok(Some(point));
            }
        }
        // A template miss should not stop the flow if OCR can still read the
        // row label.
        if let Some(point) = self.find_text_point("圣杯转临")? {
            self.emit(
                SCREEN_ENHANCE_MENU,
                "强化菜单未匹配到圣杯转临模板，按 OCR 文本位置进入",
                LogLevel::Warn,
            );
            return Ok(Some(point));
        }
        Ok(None)
    }

    /// Strengthen menu → grail page → grail servant picker.
    fn open_grail_picker_from_menu(&mut self) -> Result<bool, String> {
        let Some(point) = self.locate_grail_menu_entry()? else {
            self.emit(
                SCREEN_ENHANCE_MENU,
                "强化菜单中未找到「圣杯转临」入口",
                LogLevel::Warn,
            );
            return Ok(false);
        };
        self.tap(point, "进入圣杯转临")?;
        self.settle(800);
        let Some(screen) =
            self.wait_for_any_screen(&[Screen::Grail, Screen::GrailSelect], Duration::from_secs(4))?
        else {
            self.emit(
                SCREEN_GRAIL,
                "点击圣杯转临后未进入圣杯转临界面",
                LogLevel::Warn,
            );
            return Ok(false);
        };
        if screen == Screen::Grail {
            self.tap(SERVANT_SELECT_PLUS, "选择圣杯转临从者")?;
            self.settle(800);
            if self
                .wait_for_any_screen(&[Screen::GrailSelect], Duration::from_secs(4))?
                .is_none()
            {
                self.emit(
                    SCREEN_GRAIL_SELECT,
                    "未能打开圣杯转临选人列表",
                    LogLevel::Warn,
                );
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Prepare the grail picker list and select the target there. Returns true
    /// once the game is back on the grail page with the target selected.
    fn pick_target_in_grail_list(
        &mut self,
        target: &ServantEnhancementTarget,
    ) -> Result<bool, String> {
        let mut scale_checked = false;
        let mut filter_applied = false;
        let mut scrolls = 0_u32;
        for _ in 0..NAV_MAX_TICKS {
            if self.is_cancelled() {
                return Ok(false);
            }
            let (screen, _) = self.detect()?;
            match screen {
                Screen::GrailSelect => {
                    if !scale_checked {
                        if !self.ensure_seven_column_list()? {
                            self.emit(
                                SCREEN_GRAIL_SELECT,
                                "无法确认圣杯转临列表为 7 列显示，放弃本次选择",
                                LogLevel::Warn,
                            );
                            return Ok(false);
                        }
                        scale_checked = true;
                    }
                    if !filter_applied {
                        let rarity = grail_filter_rarity(target);
                        if self.apply_filter_with_rarity(target, rarity)? {
                            filter_applied = true;
                            self.settle(700);
                        }
                        if self.is_cancelled() {
                            return Ok(false);
                        }
                    }
                    let threshold = if filter_applied {
                        GRAIL_SELECT_FILTERED_THRESHOLD
                    } else {
                        0.85
                    };
                    if self.find_target_in_grail_list(target, threshold)? {
                        self.settle(800);
                        if self
                            .wait_for_any_screen(&[Screen::Grail], Duration::from_secs(4))?
                            .is_some()
                        {
                            return Ok(true);
                        }
                        self.emit(
                            SCREEN_GRAIL_SELECT,
                            &format!(
                                "{} 在圣杯转临列表点击后未进入圣杯转临界面",
                                target.name_cn
                            ),
                            LogLevel::Warn,
                        );
                        return Ok(false);
                    }
                    if scrolls >= SELECT_MAX_SCROLLS {
                        return Ok(false);
                    }
                    scrolls += 1;
                    self.emit(
                        SCREEN_GRAIL_SELECT,
                        &format!("圣杯转临列表向上滑动（{scrolls}/{SELECT_MAX_SCROLLS}）"),
                        LogLevel::Debug,
                    );
                    self.swipe(
                        LIST_SCROLL_FROM,
                        LIST_SCROLL_TO,
                        2000,
                        "查找圣杯转临从者",
                    )?;
                    self.settle(700);
                }
                Screen::Filter => self.tap(FILTER_CANCEL, "关闭筛选")?,
                Screen::Unknown => self.settle(500),
                _ => self.settle(400),
            }
        }
        Ok(false)
    }

    /// The max-level card cannot be selected in the enhancement picker. Exit
    /// to the strengthen menu and select the target through 圣杯转临 instead.
    fn select_target_via_grail(
        &mut self,
        target: &ServantEnhancementTarget,
    ) -> Result<bool, String> {
        self.emit(
            SCREEN_SELECT,
            &format!("{} 从圣杯转临入口选择目标", target.name_cn),
            LogLevel::Info,
        );
        if !self.back_out_to_enhance_menu()? {
            self.emit(
                SCREEN_SELECT,
                "未能回到强化菜单，无法进入圣杯转临",
                LogLevel::Warn,
            );
            return Ok(false);
        }
        if !self.open_grail_picker_from_menu()? {
            let _ = self.back_out_to_enhance_menu();
            return Ok(false);
        }
        let picked = self.pick_target_in_grail_list(target)?;
        if !picked {
            // Leave the next queue entry with a screen it can navigate from.
            let _ = self.back_out_to_enhance_menu();
        }
        Ok(picked)
    }

    fn find_target_in_grail_list(
        &mut self,
        target: &ServantEnhancementTarget,
        threshold: f64,
    ) -> Result<bool, String> {
        self.trace_begin("查找圣杯转临目标", "cv");
        let paths: Vec<std::path::PathBuf> = target
            .face_template_paths
            .iter()
            .map(|(_, path)| path.clone())
            .collect();
        if paths.is_empty() {
            return Ok(false);
        }
        let template_size = self.template_size;
        if target.two_exp {
            let corner = self.search_servant_list(
                &paths,
                TWO_EXP_FACE_MATCH_CROP,
                None,
                threshold.max(0.72),
                Some(template_size),
            );
            if let Ok(result) = corner {
                if result.found {
                    self.emit(
                        SCREEN_GRAIL_SELECT,
                        &format!(
                            "圣杯转临列表命中 2EXP 左下角模板 {}（score {:.3}）",
                            target.name_cn, result.score
                        ),
                        LogLevel::Info,
                    );
                    self.tap(Point::new(result.x, result.y), "选择圣杯转临从者")?;
                    return Ok(true);
                }
            }
        }
        let timer = self.trace_timer();
        let result = self
            .search_servant_list(
                &paths,
                UPPER_FACE_MATCH_CROP,
                None,
                threshold,
                Some(template_size),
            )
            .map_err(|err| format!("圣杯转临列表头像匹配失败: {err}"));
        if let Some(timer) = timer {
            self.trace_tool(
                "cv",
                "cv:find_enhancement_servant_grid (grail)",
                timer.elapsed().as_secs_f64() * 1000.0,
            );
        }
        let result = result?;
        self.emit(
            SCREEN_GRAIL_SELECT,
            &format!(
                "圣杯转临列表查找 {}：best={:.3} reason={}",
                target.name_cn,
                result.score,
                result.diagnostics.fail_reason.as_deref().unwrap_or("none")
            ),
            LogLevel::Debug,
        );
        if result.found {
            self.tap(Point::new(result.x, result.y), "选择圣杯转临从者")?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn find_target_in_list(
        &mut self,
        target: &ServantEnhancementTarget,
        threshold: f64,
    ) -> Result<ListLookup, String> {
        self.trace_begin("查找目标从者", "cv");
        let paths: Vec<std::path::PathBuf> = target
            .face_template_paths
            .iter()
            .map(|(_, path)| path.clone())
            .collect();
        if paths.is_empty() {
            return Ok(ListLookup::NotFound);
        }

        let template_size = self.template_size;
        if target.two_exp {
            let corner_timer = self.trace_timer();
            let corner = self.search_servant_list(
                &paths,
                TWO_EXP_FACE_MATCH_CROP,
                None,
                threshold.max(0.72),
                Some(template_size),
            );
            if let Some(timer) = corner_timer {
                self.trace_tool(
                    "cv",
                    "cv:find_enhancement_servant_grid (2EXP)",
                    timer.elapsed().as_secs_f64() * 1000.0,
                );
            }
            match corner {
                Ok(result) if result.found => {
                    self.emit(
                        SCREEN_SELECT,
                        &format!(
                            "命中 2EXP 左下角模板 {}（score {:.3}，method={}）",
                            target.name_cn,
                            result.score,
                            if result.best.as_ref().is_some_and(|best| best.row.is_none()) {
                                "direct"
                            } else {
                                "grid"
                            }
                        ),
                        LogLevel::Info,
                    );
                    return self.finish_list_match(target, &result, TWO_EXP_FACE_MATCH_CROP);
                }
                Ok(result) => {
                    self.emit(
                        SCREEN_SELECT,
                        &format!(
                            "2EXP 左下角未命中 {}（score {:.3}），回退上半脸模板",
                            target.name_cn, result.score
                        ),
                        LogLevel::Debug,
                    );
                }
                Err(err) => {
                    self.emit(
                        SCREEN_SELECT,
                        &format!("2EXP 左下角匹配失败: {err}，回退上半脸模板"),
                        LogLevel::Debug,
                    );
                }
            }
        }

        let timer = self.trace_timer();
        let result = self
            .search_servant_list(
                &paths,
                UPPER_FACE_MATCH_CROP,
                None,
                threshold,
                Some(template_size),
            )
            .map_err(|err| format!("头像匹配失败: {err}"));
        if let Some(timer) = timer {
            self.trace_tool(
                "cv",
                "cv:find_enhancement_servant_grid",
                timer.elapsed().as_secs_f64() * 1000.0,
            );
        }
        let result = result?;
        self.emit(
            SCREEN_SELECT,
            &format!(
                "查找 {}：anchors={} cells={} best={:.3} method={} reason={}",
                target.name_cn,
                result.anchors.len(),
                result.grid_cells.len(),
                result.score,
                if result.best.as_ref().is_some_and(|best| best.row.is_none()) {
                    "direct"
                } else {
                    "grid"
                },
                result.diagnostics.fail_reason.as_deref().unwrap_or("none")
            ),
            LogLevel::Debug,
        );
        if result.found {
            self.finish_list_match(target, &result, UPPER_FACE_MATCH_CROP)
        } else {
            Ok(ListLookup::NotFound)
        }
    }

    fn drive_entry(&mut self, target: &ServantEnhancementTarget) -> Result<EntryOutcome, String> {
        let mut unknown = 0_u32;
        let mut level_retries = 0_u32;
        let mut recommendation_attempted = false;
        let mut scale_checked = false;
        loop {
            if self.is_cancelled() {
                return Ok(EntryOutcome::Cancelled);
            }
            let (screen, ocr) = self.detect()?;
            let text = normalize_text(&ocr.full_text);
            match screen {
                Screen::Main => {
                    unknown = 0;
                    // Back on the servant page: any previous grail detour is
                    // finished, so its retry budget starts over.
                    self.grail_returns = 0;
                    if main_shows_empty_selection(&text) {
                        self.navigate(SERVANT_SELECT_PLUS, "选择从者")?;
                        continue;
                    }
                    let current = match self.read_level_or_reuse(&target.entry_id) {
                        CurrentLevelRead::Confirmed(current) => current,
                        CurrentLevelRead::Unknown(reason) => {
                            level_retries += 1;
                            self.emit(
                                SCREEN_MAIN,
                                &format!("当前等级暂不可确认（第 {level_retries}/7 次）：{reason}"),
                                LogLevel::Warn,
                            );
                            if level_retries > 6 {
                                let frame = self
                                    .capture_stuck_frame("level-unreadable")
                                    .map(|path| format!("（已保存画面：{path}）"))
                                    .unwrap_or_default();
                                return Ok(EntryOutcome::Skipped(format!(
                                    "无法确认当前从者等级：{reason}{frame}"
                                )));
                            }
                            self.settle(500);
                            continue;
                        }
                        CurrentLevelRead::Cancelled => return Ok(EntryOutcome::Cancelled),
                    };
                    level_retries = 0;
                    self.note_level(target, current);
                    // The displayed cap is the reliable "maxed out" signal; when
                    // it is unreadable fall back to the page's route text.
                    let cap_reached = match self.entry_max_level {
                        Some(max) => current >= max,
                        None => {
                            text.contains("前往圣杯转临")
                                || text.contains("前往灵基再临")
                        }
                    };
                    match self.flow_stage {
                        ServantEnhancementFlowStage::SelectServant => {
                            return Ok(EntryOutcome::FlowFinished(format!(
                                "已选择从者 {}（Lv.{current}）",
                                target.name_cn
                            )));
                        }
                        ServantEnhancementFlowStage::EnhanceToCap if cap_reached => {
                            return Ok(EntryOutcome::FlowFinished(format!(
                                "{} 已强化到当前上限 Lv.{current}",
                                target.name_cn
                            )));
                        }
                        ServantEnhancementFlowStage::AscensionOrGrail if !cap_reached => {
                            return Ok(EntryOutcome::FlowFinished(format!(
                                "{} 当前 Lv.{current} 未到上限，无需灵基再临/圣杯降临",
                                target.name_cn
                            )));
                        }
                        _ => {}
                    }
                    if self.flow_stage == ServantEnhancementFlowStage::Full
                        && current >= target.target_level
                    {
                        if self.flow_test {
                            return Ok(EntryOutcome::FlowFinished(format!(
                                "{} 已达到目标 Lv.{}",
                                target.name_cn, target.target_level
                            )));
                        }
                        return Ok(EntryOutcome::Completed);
                    }
                    let bright = self.button_is_bright()?;
                    // Grail/ascension only make sense at the servant's current
                    // cap; a dim button below the cap just means no material is
                    // selected yet (the page can still show the route text).
                    let at_cap = level_reached_cap(current, self.entry_max_level);
                    // Flow stages own their stop conditions above, so the
                    // decision must never report Complete for them.
                    let decision_target = match self.flow_stage {
                        ServantEnhancementFlowStage::Full => target.target_level,
                        _ => 150,
                    };
                    match decide_main_action(
                        current,
                        decision_target,
                        bright,
                        recommendation_attempted,
                        at_cap && text.contains("前往圣杯转临"),
                        at_cap && text.contains("前往灵基再临"),
                    ) {
                        MainAction::Complete => return Ok(EntryOutcome::Completed),
                        MainAction::Enhance => {
                            recommendation_attempted = false;
                            self.trigger_enhance()?;
                            match self.wait_for_enhance_result(target, current) {
                                Ok(()) => {}
                                Err(failure) => return wait_outcome(failure),
                            }
                        }
                        MainAction::Grail => {
                            self.emit(
                                SCREEN_MAIN,
                                &format!("{} 当前强化按钮未亮，前往圣杯转临", target.name_cn),
                                LogLevel::Info,
                            );
                            self.navigate(GRAIL_ENTRY, "前往圣杯转临")?;
                            // The new page fades in over the previous one; the
                            // next loop iteration could still read the fading
                            // main screen and route its 强化 tap into the grail
                            // flow. Wait for the grail page's own title first.
                            self.wait_for_template(
                                "圣杯转临界面",
                                "enhancement/grail_title",
                                GRAIL_TITLE_REGION,
                                PROBE_TIMEOUT_MS,
                            )?;
                            // Let the fade finish: a half-faded page still has a
                            // dim 强化 button and would be reported as not ready.
                            self.settle(500);
                            if let Some(reason) = self.handle_grail(target)? {
                                return Ok(EntryOutcome::Skipped(reason));
                            }
                            if self.flow_stage == ServantEnhancementFlowStage::AscensionOrGrail {
                                return Ok(EntryOutcome::FlowFinished(format!(
                                    "圣杯降临流程结束：{}",
                                    target.name_cn
                                )));
                            }
                            recommendation_attempted = false;
                        }
                        MainAction::Ascension => {
                            self.emit(
                                SCREEN_MAIN,
                                &format!("{} 当前强化按钮未亮，前往灵基再临", target.name_cn),
                                LogLevel::Info,
                            );
                            self.navigate(ASCENSION_ENTRY, "前往灵基再临")?;
                            // Same transition guard as the grail route: a
                            // fading frame still matches the old main-screen
                            // title while the ascension button is already
                            // bright, which made the loop tap 强化 as an
                            // enhancement and wait forever for a result.
                            self.wait_for_template(
                                "灵基再临界面",
                                "enhancement/ascension_title",
                                ASCENSION_TITLE_REGION,
                                PROBE_TIMEOUT_MS,
                            )?;
                            // Let the fade finish: a half-faded page still has a
                            // dim 强化 button and would be reported as not ready.
                            self.settle(500);
                            if let Some(reason) = self.handle_ascension(target)? {
                                return Ok(EntryOutcome::Skipped(reason));
                            }
                            if self.flow_stage == ServantEnhancementFlowStage::AscensionOrGrail {
                                return Ok(EntryOutcome::FlowFinished(format!(
                                    "灵基再临流程结束：{}",
                                    target.name_cn
                                )));
                            }
                            recommendation_attempted = false;
                        }
                        MainAction::Recommend => {
                            recommendation_attempted = true;
                            self.auto_select_materials()?;
                        }
                        MainAction::SkipUnlitButton => {
                            return Ok(EntryOutcome::Skipped("强化按钮未亮".into()));
                        }
                    }
                }
                Screen::Select => {
                    unknown = 0;
                    if !scale_checked {
                        let _ = self.ensure_seven_column_list()?;
                        scale_checked = true;
                    }
                    match self.find_target_in_list(target, 0.85)? {
                        ListLookup::Selected => {
                            self.settle(900);
                        }
                        ListLookup::MaxLevel { current_level } => {
                            if let Some(current) = current_level {
                                if current >= target.target_level {
                                    if self.flow_test {
                                        return Ok(EntryOutcome::FlowFinished(format!(
                                            "{} 已达到目标 Lv.{}（卡面 Lv.{current}）",
                                            target.name_cn, target.target_level
                                        )));
                                    }
                                    return Ok(EntryOutcome::Completed);
                                }
                            }
                            if !self.select_target_via_grail(target)? {
                                return Ok(EntryOutcome::Skipped(format!(
                                    "{} 卡面已满级，需要圣杯转临，但未能通过圣杯转临入口选中目标",
                                    target.name_cn
                                )));
                            }
                            continue;
                        }
                        ListLookup::NotFound => {
                            self.swipe(LIST_SCROLL_FROM, LIST_SCROLL_TO, 2000, "查找从者")?;
                            self.settle(700);
                        }
                    }
                }
                Screen::GrailSelect => {
                    unknown = 0;
                    if !self.pick_target_in_grail_list(target)? {
                        return Ok(EntryOutcome::Skipped(format!(
                            "{} 需要圣杯转临，但未能在圣杯转临列表中找到目标",
                            target.name_cn
                        )));
                    }
                }
                Screen::Recommend => {
                    unknown = 0;
                    if recommends_no_material(&text) {
                        return self.stop_after_material_exhausted();
                    }
                    self.ensure_recommend_dialog_and_execute()?;
                }
                Screen::EnhanceConfirm => {
                    self.tap(ENHANCE_CONFIRM_CANCEL, "取消强化确认")?;
                }
                Screen::Result | Screen::Overflow => {
                    unknown = 0;
                    self.handle_result_screen(screen)?;
                }
                Screen::Ascension => {
                    unknown = 0;
                    if let Some(reason) = self.handle_ascension(target)? {
                        return Ok(EntryOutcome::Skipped(reason));
                    }
                }
                Screen::Grail => {
                    unknown = 0;
                    // The max-level detour selects targets through the grail
                    // picker even in the partial flow-test stages. Do not run
                    // the grail action itself in stages that must stop before
                    // or exclude transfers.
                    match self.flow_stage {
                        ServantEnhancementFlowStage::SelectServant => {
                            return Ok(EntryOutcome::FlowFinished(format!(
                                "已选择从者 {}（满级，已在圣杯转临页）",
                                target.name_cn
                            )));
                        }
                        ServantEnhancementFlowStage::EnhanceToCap => {
                            return Ok(EntryOutcome::FlowFinished(format!(
                                "{} 已强化到当前上限",
                                target.name_cn
                            )));
                        }
                        ServantEnhancementFlowStage::Full
                        | ServantEnhancementFlowStage::AscensionOrGrail => {}
                    }
                    if let Some(reason) = self.handle_grail(target)? {
                        return Ok(EntryOutcome::Skipped(reason));
                    }
                }
                Screen::GrailConfirm => {
                    unknown = 0;
                    self.tap(GRAIL_CONFIRM_DECIDE, "确认圣杯转临")?;
                    self.settle(1200);
                }
                Screen::HomeClosed | Screen::HomeOpen | Screen::EnhanceMenu => {
                    unknown = 0;
                    self.navigate_to_enhancement()?;
                }
                Screen::Filter => self.tap(FILTER_CANCEL, "关闭筛选")?,
                Screen::Unknown => {
                    unknown += 1;
                    if unknown > UNKNOWN_MAX_TICKS {
                        return Ok(EntryOutcome::Skipped(
                            "连续多次无法识别当前画面".into(),
                        ));
                    }
                    self.settle(800);
                }
            }
        }
    }

    fn handle_ascension(
        &mut self,
        target: &ServantEnhancementTarget,
    ) -> Result<Option<String>, String> {
        let (screen, ocr) = self.detect()?;
        let text = normalize_text(&ocr.full_text);
        if screen != Screen::Ascension {
            return Ok(None);
        }
        let bright = self.button_is_bright()?;
        if bright {
            self.emit(
                SCREEN_ASCENSION,
                &format!("{} 执行灵基再临", target.name_cn),
                LogLevel::Info,
            );
            self.tap(ENHANCE_BUTTON, "执行灵基再临")?;
            self.wait_for_ascension_result()?;
            self.return_to_enhance_main()?;
            return Ok(None);
        }
        if text.contains("未达到可灵基再临的等级") {
            self.navigate(ASCENSION_BACK_TO_SERVANT, "返回强化从者")?;
            return Ok(None);
        }
        // The game can expose the grail route before its required level; keep
        // the existing return-to-normal-enhancement navigation for that state.
        if text.contains("尚未达到圣杯转临所需的等级") || text.contains("圣杯转临结果") {
            self.navigate(GRAIL_BACK_TO_SERVANT, "返回强化从者")?;
            return Ok(None);
        }
        self.emit(
            SCREEN_ASCENSION,
            &format!("{} 灵基再临按钮未亮", target.name_cn),
            LogLevel::Info,
        );
        let frame = self
            .capture_stuck_frame("ascension-not-ready")
            .map(|path| format!("（已保存画面：{path}）"))
            .unwrap_or_default();
        Ok(Some(format!("灵基再临按钮未亮{frame}")))
    }

    fn handle_grail(
        &mut self,
        target: &ServantEnhancementTarget,
    ) -> Result<Option<String>, String> {
        let (screen, ocr) = self.detect()?;
        let text = normalize_text(&ocr.full_text);
        if screen != Screen::Grail {
            return Ok(None);
        }
        if !self.button_is_bright()? {
            // The grail screen can be shown before the servant reaches the
            // natural max (e.g. right after the final ascension at 70/80).
            // That is "not ready yet", not a material shortage; go back and
            // keep levelling.
            if text.contains("尚未达到圣杯转临所需的等级") {
                self.grail_returns += 1;
                if self.grail_returns > 4 {
                    self.emit(
                        SCREEN_GRAIL,
                        &format!("{} 圣杯转临后未能返回强化界面", target.name_cn),
                        LogLevel::Warn,
                    );
                    return Ok(Some("圣杯转临后未能返回强化界面".into()));
                }
                self.navigate(GRAIL_BACK_TO_SERVANT, "返回强化从者")?;
                return Ok(None);
            }
            if text.contains("所需道具不足") {
                self.emit(
                    SCREEN_GRAIL,
                    &format!("{} 圣杯转临所需道具不足", target.name_cn),
                    LogLevel::Info,
                );
                return Ok(Some("圣杯转临所需道具不足".into()));
            }
            // The reason was not readable. Returning to the servant screen lets
            // the main page decide again (enhance when below the cap) instead of
            // skipping a servant that could still be levelled; the count keeps
            // a broken return from looping forever.
            self.grail_returns += 1;
            if self.grail_returns > 2 {
                self.emit(
                    SCREEN_GRAIL,
                    &format!("{} 圣杯转临按钮未亮", target.name_cn),
                    LogLevel::Info,
                );
                return Ok(Some("圣杯转临按钮未亮".into()));
            }
            self.emit(
                SCREEN_GRAIL,
                &format!(
                    "{} 圣杯转临按钮未亮且原因未识别，返回从者强化主界面重试",
                    target.name_cn
                ),
                LogLevel::Warn,
            );
            self.navigate(GRAIL_BACK_TO_SERVANT, "返回强化从者")?;
            return Ok(None);
        }
        self.emit(
            SCREEN_GRAIL,
            &format!("{} 执行圣杯转临", target.name_cn),
            LogLevel::Info,
        );
        self.tap(ENHANCE_BUTTON, "执行圣杯转临")?;
        self.wait_for_grail_result()?;
        self.return_to_enhance_main()?;
        Ok(None)
    }

    fn auto_select_materials(&mut self) -> Result<(), String> {
        self.tap(RECOMMEND_BUTTON, "打开推荐选择")?;
        self.settle(900);

        let mut opened = false;
        for _ in 0..12 {
            if self.is_cancelled() {
                return Ok(());
            }
            let (screen, _) = self.detect()?;
            if screen == Screen::Recommend {
                opened = true;
                break;
            }
            if screen == Screen::Main {
                self.settle(400);
                continue;
            }
            break;
        }
        if !opened {
            return Ok(());
        }

        let (_, ocr) = self.detect()?;
        let text = normalize_text(&ocr.full_text);
        if text.contains("自动配置关") || text.contains("自动配置off") {
            self.emit(
                SCREEN_RECOMMEND,
                "自动配置为关，切换为开",
                LogLevel::Info,
            );
            self.tap(RECOMMEND_AUTO_SWITCH, "打开自动配置")?;
            self.settle(500);
        }
        self.tap(RECOMMEND_EXECUTE, "执行推荐选择")?;
        self.settle(1400);
        Ok(())
    }

    fn ensure_recommend_dialog_and_execute(&mut self) -> Result<(), String> {
        let (_, ocr) = self.detect()?;
        let text = normalize_text(&ocr.full_text);
        if text.contains("自动配置关") || text.contains("自动配置off") {
            self.tap(RECOMMEND_AUTO_SWITCH, "打开自动配置")?;
            self.settle(500);
        }
        self.tap(RECOMMEND_EXECUTE, "执行推荐选择")?;
        self.settle(1200);
        Ok(())
    }

    /// The game reported that no matching EXP material exists. Close the
    /// message, close the recommend dialog, walk back to the home screen
    /// (返回强化菜单 → 关闭) and stop the queue there.
    fn stop_after_material_exhausted(&mut self) -> Result<EntryOutcome, String> {
        self.emit(
            SCREEN_RECOMMEND,
            "推荐选择没有可用的经验值素材，关闭提示与推荐选择，返回主页后停止从者强化队列",
            LogLevel::Warn,
        );
        for attempt in 0..3 {
            self.tap(RECOMMEND_EMPTY_CLOSE, "关闭素材不足提示")?;
            self.settle(700);
            let (screen, ocr) = self.detect()?;
            if screen != Screen::Recommend
                || !recommends_no_material(&normalize_text(&ocr.full_text))
            {
                break;
            }
            if attempt == 2 {
                self.emit(
                    SCREEN_RECOMMEND,
                    "素材不足提示未能关闭，继续关闭推荐选择",
                    LogLevel::Warn,
                );
            }
        }
        for _ in 0..4 {
            let (screen, _) = self.detect()?;
            if screen != Screen::Recommend {
                break;
            }
            self.tap(RECOMMEND_CLOSE, "关闭推荐素材选择")?;
            self.settle(800);
        }
        // The queue is about to stop, so leave the game where a finished run
        // leaves it: 返回强化菜单 → 关闭强化菜单 → 关闭菜单 (home screen).
        if let Err(error) = self.return_to_home() {
            self.emit(
                SCREEN_MAIN,
                &format!("返回主页失败: {error}"),
                LogLevel::Warn,
            );
        }
        self.cancel.store(true, Ordering::Relaxed);
        Ok(EntryOutcome::Cancelled)
    }

    fn button_is_bright(&mut self) -> Result<bool, String> {
        let timer = self.trace_timer();
        let read = self
            .sidecar()
            .read_region_color(None, BUTTON_LUMA_REGION)
            .map_err(|err| format!("读取强化按钮亮度失败: {err}"));
        if let Some(timer) = timer {
            self.trace_tool("cv", "cv:read_region_color", timer.elapsed().as_secs_f64() * 1000.0);
        }
        Ok(read?.mean_luma >= 150.0)
    }

    fn read_current_level_once(&mut self) -> Result<CurrentLevelReading, String> {
        let timer = self.trace_timer();
        let read = self
            .sidecar()
            .read_enhancement_current_level(None)
            .map_err(|error| format!("等级识别命令失败：{error}"));
        if let Some(timer) = timer {
            self.trace_tool(
                "cv",
                "cv:read_enhancement_current_level",
                timer.elapsed().as_secs_f64() * 1000.0,
            );
        }
        let result = read?;
        let max = result.max.filter(|value| (1..=150).contains(value));
        let current = current_level_from_result(result)?;
        Ok(CurrentLevelReading { current, max })
    }

    fn read_level(&mut self) -> CurrentLevelRead {
        if self.is_cancelled() {
            return CurrentLevelRead::Cancelled;
        }
        let first = self.read_current_level_once();
        let wait_started = Instant::now();
        while wait_started.elapsed() < LEVEL_CONFIRM_INTERVAL {
            if self.is_cancelled() {
                return CurrentLevelRead::Cancelled;
            }
            let remaining = LEVEL_CONFIRM_INTERVAL.saturating_sub(wait_started.elapsed());
            thread::sleep(remaining.min(Duration::from_millis(25)));
        }
        if self.is_cancelled() {
            return CurrentLevelRead::Cancelled;
        }
        let second = self.read_current_level_once();
        if self.is_cancelled() {
            return CurrentLevelRead::Cancelled;
        }
        self.last_read_max = match (&first, &second) {
            (Ok(first), Ok(second)) if first.max.is_some() && first.max == second.max => first.max,
            _ => None,
        };
        match resolve_current_level_reads(first.map(|read| read.current), second.map(|read| read.current))
        {
            Ok(current) => CurrentLevelRead::Confirmed(current),
            Err(reason) => CurrentLevelRead::Unknown(reason),
        }
    }

    /// Read the live level, falling back to the last confirmed reading of this
    /// entry when the frame is dimmed or overlaid, then reuse it. The fallback
    /// does not replace re-reading: every caller's next loop iteration reads
    /// again. Failures without any confirmed reading keep the old retry path.
    fn read_level_or_reuse(&mut self, entry_id: &str) -> CurrentLevelRead {
        let cached = self
            .last_confirmed_level
            .as_ref()
            .filter(|(id, _)| id == entry_id)
            .map(|(_, level)| *level);
        match resolve_level_reuse(self.read_level(), cached) {
            LevelResolution::Confirmed(level) => {
                self.last_level_failure_emit = None;
                self.last_reuse_emit = None;
                self.entry_max_level = self.last_read_max;
                CurrentLevelRead::Confirmed(level)
            }
            LevelResolution::Reused { level, reason } => {
                if self.last_reuse_emit.as_deref() != Some(reason.as_str()) {
                    self.emit(
                        SCREEN_MAIN,
                        &format!(
                            "当前等级暂无法确认（{reason}），沿用上次确认的 Lv.{level}"
                        ),
                        LogLevel::Warn,
                    );
                    self.last_reuse_emit = Some(reason.clone());
                }
                // The failure behind the reuse is not reported a second time:
                // the reuse warning above already names its reason.
                self.last_level_failure_emit = Some(reason);
                CurrentLevelRead::Confirmed(level)
            }
            LevelResolution::Unknown(reason) => {
                if self.last_level_failure_emit.as_ref() != Some(&reason) {
                    self.emit(
                        SCREEN_MAIN,
                        &format!("当前等级无法确认：{reason}"),
                        LogLevel::Warn,
                    );
                    self.last_level_failure_emit = Some(reason.clone());
                }
                CurrentLevelRead::Unknown(reason)
            }
            LevelResolution::Cancelled => CurrentLevelRead::Cancelled,
        }
    }

    /// Persist one live frame when the runner cannot verify a result, so the
    /// exact screen behind a stuck run can be inspected afterwards.
    fn capture_stuck_frame(&mut self, label: &str) -> Option<String> {
        let jpeg = self.sidecar().get_frame_jpeg(0.0).ok()?;
        let dir = crate::profile_data_dir(&self.app)
            .join("debug")
            .join("enhancement-stuck");
        std::fs::create_dir_all(&dir).ok()?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis();
        let path = dir.join(format!("{label}-{stamp}.jpg"));
        std::fs::write(&path, jpeg).ok()?;
        Some(path.display().to_string())
    }

    /// Classify the page from the bottom prompt strip only. Used while waiting
    /// for an animation result, where the template anchor can be defeated by
    /// the servant art behind the prompt and the full-frame OCR costs seconds.
    fn probe_result_prompt(&mut self) -> Result<Option<Screen>, String> {
        let texts = self
            .sidecar()
            .recognize_strips(None, &[RESULT_PROMPT_STRIP])
            .map_err(|err| format!("识别结果提示失败: {err}"))?;
        let text = normalize_text(&texts.join(" "));
        let screen = classify_screen(&text);
        Ok(if screen == Screen::Unknown {
            None
        } else {
            Some(screen)
        })
    }

    fn note_level(&mut self, target: &ServantEnhancementTarget, current: u32) {
        self.last_confirmed_level = Some((target.entry_id.clone(), current));
        let key = (target.entry_id.clone(), current);
        if self.last_level_emit.as_ref() == Some(&key) {
            return;
        }
        self.last_level_emit = Some(key);
        let max_level = self.entry_max_level;
        self.update_entry(&target.entry_id, |entry| {
            entry.current_level = Some(current);
            entry.max_level = max_level;
        });
        self.emit(
            SCREEN_MAIN,
            &format!("{} 当前 Lv.{current}，目标 Lv.{}", target.name_cn, target.target_level),
            LogLevel::Debug,
        );
    }

    fn trigger_enhance(&mut self) -> Result<(), String> {
        self.tap(ENHANCE_BUTTON, "执行强化")?;
        self.settle(1600);
        let (screen, _) = self.detect()?;
        if screen == Screen::EnhanceConfirm {
            self.tap(ENHANCE_CONFIRM_DECIDE, "确认强化合成")?;
            self.settle(1200);
        }
        Ok(())
    }

    fn wait_for_enhance_result(
        &mut self,
        target: &ServantEnhancementTarget,
        before_level: u32,
    ) -> Result<(), WaitFailure> {
        let stall_limit_ms = ENHANCE_RESULT_STALL_TIMEOUT.as_millis() as u64;
        let mut stalled_since: Option<Instant> = None;
        let mut stall_reason: Option<String> = None;
        let mut last_screen: Option<Screen> = None;
        let mut unchanged_since: Option<Instant> = None;
        let mut saw_other_screen = false;
        // Set once the wait saw the confirmation, animation or a result page,
        // proving the tapped action really started. Only then may the still
        // dim page fallback below end the wait.
        let mut action_started = false;
        let mut finished_without_change = false;
        let screen = self
            .wait_for_animation("强化动画", |runner, screen, ocr| {
                if last_screen != Some(screen) {
                    runner.emit(
                        SCREEN_MAIN,
                        &format!("强化等待：当前画面 {}", screen.label()),
                        LogLevel::Debug,
                    );
                    last_screen = Some(screen);
                }
                match screen {
                    Screen::Result | Screen::Overflow => true,
                    // Re-check after every enhancement. A level change ends
                    // the wait; once the game has left the main page and come
                    // back with the same level, the batch only moved the EXP
                    // bar and the caller enhances again (see enhance_progress).
                    Screen::Main => {
                        let read = runner.read_level_or_reuse(&target.entry_id);
                        let stalled_ms = stalled_since
                            .map(|started: Instant| started.elapsed().as_millis() as u64)
                            .unwrap_or(0);
                        let unchanged_ms = unchanged_since
                            .map(|started: Instant| started.elapsed().as_millis() as u64)
                            .unwrap_or(0);
                        match enhance_progress(
                            before_level,
                            &read,
                            stalled_ms,
                            stall_limit_ms,
                            unchanged_ms,
                            saw_other_screen,
                        ) {
                            EnhanceProgress::Advanced(current) => {
                                stalled_since = None;
                                unchanged_since = None;
                                runner.no_change_enhances = 0;
                                runner.note_level(target, current);
                                true
                            }
                            EnhanceProgress::Waiting => {
                                stalled_since.get_or_insert_with(Instant::now);
                                unchanged_since.get_or_insert_with(Instant::now);
                                false
                            }
                            EnhanceProgress::FinishedWithoutChange => {
                                finished_without_change = true;
                                true
                            }
                            EnhanceProgress::Unverifiable(reason) => {
                                stall_reason = Some(reason);
                                true
                            }
                            EnhanceProgress::Cancelled => false,
                        }
                    }
                    // The 强化 tap can land on the ascension/grail page when
                    // the page detection was made on a transition frame: the
                    // button is bright there while the level line no longer
                    // reads. The game then runs the ascension/grail flow and
                    // there is no enhancement result to wait for; end the wait
                    // so the caller re-reads the level and walks back to the
                    // enhancement main screen instead of polling until
                    // ANIMATION_TIMEOUT.
                    Screen::Ascension | Screen::Grail => {
                        saw_other_screen = true;
                        unchanged_since = None;
                        let text = normalize_text(&ocr.full_text);
                        let settled = runner.settled_transfer_page();
                        if screen == Screen::Ascension {
                            ascension_wait_done(screen, &text, action_started, settled)
                        } else {
                            grail_wait_done(screen, &text, action_started, settled)
                        }
                    }
                    _ => {
                        action_started = true;
                        saw_other_screen = true;
                        unchanged_since = None;
                        false
                    }
                }
            })?
            .unwrap_or(Screen::Unknown);
        if self.is_cancelled() {
            return Ok(());
        }
        if screen == Screen::Ascension || screen == Screen::Grail {
            self.emit(
                SCREEN_MAIN,
                "强化等待：画面进入灵基再临/圣杯转临，返回强化主界面重新判断",
                LogLevel::Warn,
            );
        }
        if finished_without_change {
            self.no_change_enhances += 1;
            self.emit(
                SCREEN_MAIN,
                &format!(
                    "强化完成但等级未变化（Lv.{before_level}），继续强化（已连续第 {} 次）",
                    self.no_change_enhances
                ),
                LogLevel::Info,
            );
            // No attempt cap: whether a batch was enough for a level depends on
            // the cards (1-3★ fodder on a 100+ servant needs many batches). The
            // queue stops when the game reports no EXP material left.
            if self.no_change_enhances % ENHANCE_NO_CHANGE_LOG_EVERY == 0 {
                self.emit(
                    SCREEN_MAIN,
                    &format!(
                        "已连续 {} 次强化未提升等级（Lv.{before_level}），素材用尽时会自动停止",
                        self.no_change_enhances
                    ),
                    LogLevel::Warn,
                );
            }
            return Ok(());
        }
        if let Some(reason) = stall_reason {
            let frame = self
                .capture_stuck_frame("enhance-stall")
                .map(|path| format!("（已保存画面：{path}）"))
                .unwrap_or_default();
            self.emit(SCREEN_MAIN, &format!("{reason}{frame}"), LogLevel::Warn);
            return Err(WaitFailure::Unverifiable(reason));
        }
        self.handle_result_screen(screen).map_err(WaitFailure::Fatal)
    }

    fn handle_result_screen(&mut self, screen: Screen) -> Result<(), String> {
        match screen {
            Screen::Overflow => {
                self.tap(OVERFLOW_CLOSE, "关闭溢出提示")?;
                self.settle(800);
            }
            Screen::Result => {
                self.tap(BOTTOM_TAP, "关闭强化结果")?;
                self.wait_until_anchor_gone(
                    "强化结果",
                    "enhancement/result_click_prompt",
                    RESULT_PROMPT_REGION,
                    2500,
                )?;
            }
            _ => {}
        }
        Ok(())
    }

    /// After an ascension/grail result, close the result overlays and walk back
    /// to the enhancement main screen. The final ascension adds result screens
    /// and leaves a page without the readable level message, so the walk is
    /// bounded by time instead of a couple of detections: first the fixed
    /// `前往强化从者` point, then the same label located by OCR, and finally the
    /// standard 返回强化菜单 button; the main loop re-enters 从者强化 from there.
    fn return_to_enhance_main(&mut self) -> Result<(), String> {
        let deadline = Instant::now() + TRANSFER_RETURN_TIMEOUT;
        let mut servant_taps = 0_u32;
        while Instant::now() < deadline {
            if self.is_cancelled() {
                return Ok(());
            }
            let (screen, _) = self.detect()?;
            match screen {
                Screen::Main => return Ok(()),
                // The back button below already left the transfer page; the
                // main loop re-enters 从者强化 from the strengthen menu.
                Screen::EnhanceMenu | Screen::HomeOpen | Screen::HomeClosed => return Ok(()),
                Screen::Result | Screen::Overflow => self.handle_result_screen(screen)?,
                Screen::Ascension | Screen::Grail => {
                    servant_taps += 1;
                    if servant_taps <= 2 {
                        let point = if screen == Screen::Ascension {
                            ASCENSION_BACK_TO_SERVANT
                        } else {
                            GRAIL_BACK_TO_SERVANT
                        };
                        self.navigate(point, "返回强化从者")?;
                    } else if servant_taps == 3 {
                        // The button can sit elsewhere on the post-final-
                        // ascension page; locate its label before giving up.
                        self.emit(
                            SCREEN_ASCENSION,
                            "灵基再临后固定按钮未回到强化界面，按文字定位「前往强化从者」",
                            LogLevel::Warn,
                        );
                        match self.find_text_point("前往强化从者")? {
                            Some(point) => self.navigate(point, "返回强化从者")?,
                            None => {
                                self.emit(
                                    SCREEN_ASCENSION,
                                    "灵基再临后未找到「前往强化从者」，返回强化菜单重新进入",
                                    LogLevel::Warn,
                                );
                                self.navigate(TOP_LEFT_BACK, "返回强化菜单")?;
                                return Ok(());
                            }
                        }
                    } else {
                        self.emit(
                            SCREEN_ASCENSION,
                            "灵基再临后仍停留在转临页，返回强化菜单重新进入",
                            LogLevel::Warn,
                        );
                        self.navigate(TOP_LEFT_BACK, "返回强化菜单")?;
                        return Ok(());
                    }
                }
                _ => self.settle(300),
            }
        }
        Ok(())
    }

    /// Locate a UI label anywhere on the current frame and return its centre.
    /// Only used by the bounded transfer-page walk, where the fixed points are
    /// no longer trustworthy; a full-frame OCR costs a few seconds.
    fn find_text_point(&mut self, label: &str) -> Result<Option<Point>, String> {
        let ocr = self
            .sidecar()
            .ocr_region(None, FULL_SCREEN)
            .map_err(|err| format!("识别「{label}」失败: {err}"))?;
        Ok(text_point(&ocr.fragments, label))
    }

    fn wait_for_ascension_result(&mut self) -> Result<(), String> {
        let mut action_started = false;
        self.wait_for_animation("灵基再临动画", |runner, screen, ocr| {
            let text = normalize_text(&ocr.full_text);
            if screen != Screen::Ascension {
                action_started = true;
            }
            let settled = screen == Screen::Ascension && runner.settled_transfer_page();
            matches!(screen, Screen::Result | Screen::Main)
                || ascension_wait_done(screen, &text, action_started, settled)
                || (screen == Screen::Grail && text.contains("尚未达到圣杯转临所需的等级"))
        })
        .map(|_| ())
        .map_err(wait_failure_message)
    }

    fn wait_for_grail_result(&mut self) -> Result<(), String> {
        let mut confirm_seen = false;
        self.wait_for_animation("圣杯转临动画", |runner, screen, ocr| {
            confirm_seen |= screen == Screen::GrailConfirm;
            let text = normalize_text(&ocr.full_text);
            // After a successful grail the game comes back to the 圣杯转临 page
            // instead of staying on the result page, with a dim 强化 button
            // because the servant is below the raised cap. Only a still frame
            // counts, so a frame captured mid-animation cannot end the wait.
            let settled_grail = screen == Screen::Grail && runner.settled_transfer_page();
            grail_wait_done(screen, &text, confirm_seen, settled_grail)
        })
        .map(|_| ())
        .map_err(wait_failure_message)
    }

    /// The ascension/grail page came back still, with a dim 强化 button and no
    /// confirmation dialog on top. This is the non-OCR completion signal for
    /// the page left behind by a finished transfer: the confirmation dialog
    /// dims the page the same way, so its 决定 button must be absent.
    fn settled_transfer_page(&mut self) -> bool {
        if self.button_is_bright().unwrap_or(true) {
            return false;
        }
        let no_dialog = matches!(
            self.probe_template_point(
                "enhancement/confirm_decide_button",
                CONFIRM_DECIDE_REGION,
                0.80,
            ),
            Ok(None)
        );
        no_dialog && self.frame_is_stable().unwrap_or(false)
    }

    /// Poll while the long servant dialogue plays. Periodic centre taps advance
    /// the dialogue, matching the game's own "tap to continue" affordance.
    /// Returns the screen that ended the wait, so the caller does not have to
    /// re-detect a screen it just observed.
    fn wait_for_animation<F>(
        &mut self,
        label: &str,
        mut done: F,
    ) -> Result<Option<Screen>, WaitFailure>
    where
        F: FnMut(&mut ServantEnhancementRunner, Screen, &OcrRegionResult) -> bool,
    {
        let start = Instant::now();
        let mut last_tap = Instant::now() - Duration::from_secs(4);
        loop {
            if self.is_cancelled() {
                return Ok(None);
            }
            let probed = self.probe_screen().map_err(WaitFailure::Fatal)?;
            let (screen, ocr) = match probed {
                Some(screen) => {
                    let text = self.fast_text(screen).map_err(WaitFailure::Fatal)?;
                    (
                        screen,
                        OcrRegionResult {
                            fragments: Vec::new(),
                            full_text: text,
                        },
                    )
                }
                None => {
                    // No anchor matched: the result page (its prompt template
                    // does not survive a different servant behind it), a
                    // mid-animation transition (skip OCR, advance the dialogue
                    // periodically) or an unanchored static screen (fall back to
                    // the full OCR classifier).
                    if let Some(screen) = self.probe_result_prompt().map_err(WaitFailure::Fatal)? {
                        (
                            screen,
                            OcrRegionResult {
                                fragments: Vec::new(),
                                full_text: String::new(),
                            },
                        )
                    } else if self.frame_is_stable().map_err(WaitFailure::Fatal)? {
                        self.detect_ocr_fallback().map_err(WaitFailure::Fatal)?
                    } else {
                        if start.elapsed() >= ANIMATION_TIMEOUT {
                            return Err(WaitFailure::Unverifiable(format!(
                                "{label}等待超时"
                            )));
                        }
                        if last_tap.elapsed() >= Duration::from_millis(2000) {
                            self.tap(BOTTOM_TAP, "点击跳过对话")
                                .map_err(WaitFailure::Fatal)?;
                            last_tap = Instant::now();
                        }
                        self.settle(300);
                        continue;
                    }
                }
            };
            if done(self, screen, &ocr) {
                return Ok(Some(screen));
            }
            // A confirmation dialog can sit on top of any of these screens.
            // Match its 决定 button, tap the detected position and wait for it
            // to disappear instead of guessing which dialog it is.
            if let Some(point) = self
                .probe_template_point(
                    "enhancement/confirm_decide_button",
                    CONFIRM_DECIDE_REGION,
                    0.80,
                )
                .map_err(WaitFailure::Fatal)?
            {
                self.tap(point, "确认对话框").map_err(WaitFailure::Fatal)?;
                self.wait_until_anchor_gone(
                    "确认对话框",
                    "enhancement/confirm_decide_button",
                    CONFIRM_DECIDE_REGION,
                    2000,
                )
                .map_err(WaitFailure::Fatal)?;
                continue;
            }
            match screen {
                Screen::EnhanceConfirm => {
                    self.tap(ENHANCE_CONFIRM_DECIDE, "确认强化合成")
                        .map_err(WaitFailure::Fatal)?;
                    self.wait_until_anchor_gone(
                        "强化确认",
                        "enhancement/dialog_confirm_title",
                        CONFIRM_TITLE_REGION,
                        2000,
                    )
                    .map_err(WaitFailure::Fatal)?;
                    continue;
                }
                Screen::GrailConfirm => {
                    self.tap(GRAIL_CONFIRM_DECIDE, "确认圣杯转临")
                        .map_err(WaitFailure::Fatal)?;
                    self.settle(1200);
                    continue;
                }
                Screen::Overflow => {
                    self.tap(OVERFLOW_CLOSE, "关闭溢出提示")
                        .map_err(WaitFailure::Fatal)?;
                    self.settle(700);
                    continue;
                }
                Screen::Result => {
                    self.tap(BOTTOM_TAP, "关闭结果画面")
                        .map_err(WaitFailure::Fatal)?;
                    self.wait_until_anchor_gone(
                        "强化结果",
                        "enhancement/result_click_prompt",
                        RESULT_PROMPT_REGION,
                        2500,
                    )
                    .map_err(WaitFailure::Fatal)?;
                    continue;
                }
                _ => {}
            }
            if start.elapsed() >= ANIMATION_TIMEOUT {
                return Err(WaitFailure::Unverifiable(format!("{label}等待超时")));
            }
            // Only advance an unanchored/animation frame. Once a known page is
            // up (e.g. the enhancement main screen) there is no dialogue to
            // skip, and the periodic bottom tap just pokes the UI.
            if screen == Screen::Unknown && last_tap.elapsed() >= Duration::from_millis(2000) {
                self.tap(BOTTOM_TAP, "点击跳过对话")
                    .map_err(WaitFailure::Fatal)?;
                last_tap = Instant::now();
            }
            self.settle(500);
        }
    }

    /// Flow-trace helpers. With the `flow-trace` Cargo feature disabled these
    /// compile to empty inline functions, so production builds carry neither
    /// the trace state nor the measurement work.
    #[cfg(any(debug_assertions, feature = "flow-trace"))]
    fn trace_begin(&self, name: impl Into<String>, kind: impl Into<String>) {
        let state = self
            .app
            .global()
            .state::<Mutex<crate::flow_trace::FlowTrace>>();
        if let Ok(mut trace) = state.inner().lock() {
            if trace.is_enabled() {
                trace.begin_step(name, kind);
            }
        }
    }

    #[cfg(not(any(debug_assertions, feature = "flow-trace")))]
    #[inline(always)]
    fn trace_begin(&self, _name: impl Into<String>, _kind: impl Into<String>) {}

    #[cfg(any(debug_assertions, feature = "flow-trace"))]
    fn trace_tool(&self, name: &str, label: impl Into<String>, duration_ms: f64) {
        let state = self
            .app
            .global()
            .state::<Mutex<crate::flow_trace::FlowTrace>>();
        if let Ok(mut trace) = state.inner().lock() {
            if trace.is_enabled() {
                trace.record_tool(name, label, duration_ms);
            }
        }
    }

    #[cfg(not(any(debug_assertions, feature = "flow-trace")))]
    #[inline(always)]
    fn trace_tool(&self, _name: &str, _label: impl Into<String>, _duration_ms: f64) {}

    #[cfg(any(debug_assertions, feature = "flow-trace"))]
    fn trace_timer(&self) -> Option<Instant> {
        Some(Instant::now())
    }

    #[cfg(not(any(debug_assertions, feature = "flow-trace")))]
    #[inline(always)]
    fn trace_timer(&self) -> Option<Instant> {
        None
    }


    #[cfg(any(debug_assertions, feature = "flow-trace"))]
    fn trace_finish(&self, status: &str) {
        let state = self
            .app
            .global()
            .state::<Mutex<crate::flow_trace::FlowTrace>>();
        if let Ok(mut trace) = state.inner().lock() {
            if trace.is_enabled() {
                trace.finish_step(status);
            }
        }
    }

    #[cfg(not(any(debug_assertions, feature = "flow-trace")))]
    #[inline(always)]
    fn trace_finish(&self, _status: &str) {}

    #[cfg(any(debug_assertions, feature = "flow-trace"))]
    fn trace_probe(&self, probes: u32, started: Instant) {
        self.trace_tool(
            "cv",
            format!("probe_template ×{probes}"),
            started.elapsed().as_secs_f64() * 1000.0,
        );
    }

    #[cfg(not(any(debug_assertions, feature = "flow-trace")))]
    #[inline(always)]
    fn trace_probe(&self, _probes: u32, _started: Instant) {}

    /// Classify the current screen from a handful of fast template probes.
    /// Returns `None` when no anchor matches (caller falls back to full OCR).
    fn probe_screen(&mut self) -> Result<Option<Screen>, String> {
        let probes: [(&str, NormRect, Screen); 13] = [
            ("enhancement/recommend_title", RECOMMEND_TITLE_REGION, Screen::Recommend),
            ("enhancement/grail_confirm_title", GRAIL_CONFIRM_TITLE_REGION, Screen::GrailConfirm),
            ("enhancement/dialog_confirm_title", CONFIRM_TITLE_REGION, Screen::EnhanceConfirm),
            ("enhancement/overflow_title", OVERFLOW_TITLE_REGION, Screen::Overflow),
            ("enhancement/result_click_prompt", RESULT_PROMPT_REGION, Screen::Result),
            (GRAIL_SELECT_TITLE_TEMPLATE, GRAIL_SELECT_TITLE_REGION, Screen::GrailSelect),
            ("enhancement/select_title", SELECT_TITLE_REGION, Screen::Select),
            ("enhancement/screen_servant_enhance_title", SERVANT_ENHANCE_TITLE_REGION, Screen::Main),
            ("enhancement/ascension_title", ASCENSION_TITLE_REGION, Screen::Ascension),
            ("enhancement/grail_title", GRAIL_TITLE_REGION, Screen::Grail),
            ("enhancement/menu_strengthen", MENU_STRENGTHEN_REGION, Screen::HomeOpen),
            ("enhancement/menu_servant_enhance", ENHANCE_MENU_REGION, Screen::EnhanceMenu),
            ("enhancement/home_notice_button", HOME_NOTICE_REGION, Screen::HomeClosed),
        ];
        for (template, region, screen) in probes {
            if self.probe_template_point(template, region, 0.80)?.is_some() {
                return Ok(Some(screen));
            }
        }
        Ok(None)
    }

    /// Synthesize just the text a screen needs, using rec-only strips instead
    /// of a full-frame OCR. Screens without text decisions return "".
    fn fast_text(&mut self, screen: Screen) -> Result<String, String> {
        let regions: &[NormRect] = match screen {
            Screen::Main => &[MAIN_NAME_STRIP, MAIN_ACTION_STRIP],
            Screen::Recommend => &[RECOMMEND_TOGGLE_STRIP, RECOMMEND_EMPTY_STRIP],
            Screen::Ascension | Screen::Grail => {
                &[ENHANCEMENT_MESSAGE_STRIP, ENHANCEMENT_HEADER_STRIP]
            }
            _ => return Ok(String::new()),
        };
        let texts = self
            .sidecar()
            .recognize_strips(None, regions)
            .map_err(|err| format!("识别文本条失败: {err}"))?;
        Ok(texts.join(" "))
    }

    fn settle_luma(&mut self) -> Result<f64, String> {
        self.sidecar()
            .read_region_color(None, SETTLE_REGION)
            .map(|color| color.mean_luma)
            .map_err(|err| format!("读取画面亮度失败: {err}"))
    }

    /// Poll every 25 ms until the centre luma changes by ~5 (dialog opened).
    fn wait_for_luma_change(&mut self, baseline: f64, timeout_ms: u64) -> Result<bool, String> {
        self.trace_begin("等待筛选对话框", "settle");
        let started = Instant::now();
        let mut samples = 0_u32;
        let mut elapsed_ms = 0.0_f64;
        loop {
            samples += 1;
            let luma = self.settle_luma()?;
            elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            if (luma - baseline).abs() >= 5.0 {
                break;
            }
            if elapsed_ms >= timeout_ms as f64 {
                #[cfg(any(debug_assertions, feature = "flow-trace"))]
                self.trace_tool("cv", format!("luma ×{samples}"), elapsed_ms);
                let _ = samples;
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(25));
        }
        #[cfg(any(debug_assertions, feature = "flow-trace"))]
        self.trace_tool("cv", format!("luma ×{samples}"), elapsed_ms);
        let _ = samples;
        Ok(true)
    }

    /// Poll a known anchor until it disappears (dialog dismissed), so closing
    /// a dialog and confirming it closed happen in one wait instead of a fixed
    /// sleep followed by a second detection.
    fn wait_until_anchor_gone(
        &mut self,
        label: &str,
        template: &str,
        region: NormRect,
        timeout_ms: u64,
    ) -> Result<(), String> {
        #[cfg(any(debug_assertions, feature = "flow-trace"))]
        self.trace_begin(format!("等待{label}关闭"), "probe");
        let started = Instant::now();
        let mut probes = 0_u32;
        loop {
            probes += 1;
            if self
                .probe_template_point(template, region, 0.80)?
                .is_none()
            {
                thread::sleep(Duration::from_millis(60));
                break;
            }
            if started.elapsed() >= Duration::from_millis(timeout_ms) {
                break;
            }
            thread::sleep(Duration::from_millis(30));
        }
        self.trace_probe(probes, started);
        Ok(())
    }

    /// Two luma samples 80 ms apart agree -> the frame stopped animating.
    fn frame_is_stable(&mut self) -> Result<bool, String> {
        let first = self.settle_luma()?;
        thread::sleep(Duration::from_millis(80));
        let second = self.settle_luma()?;
        Ok((first - second).abs() <= SETTLE_LUMA_EPSILON)
    }

    /// Wait until the centre of the frame stops changing instead of sleeping a
    /// fixed duration. Returns as soon as two consecutive luma samples agree
    /// for ~75 ms, capped at `max_ms` (the old fixed wait).
    fn settle(&mut self, max_ms: u64) {
        #[cfg(any(debug_assertions, feature = "flow-trace"))]
        self.trace_begin(format!("等待画面稳定（≤{max_ms} ms）"), "settle");
        let started = Instant::now();
        let mut last: Option<f64> = None;
        let mut stable = 0_u32;
        let mut samples = 0_u32;
        let mut elapsed_ms = 0.0_f64;
        loop {
            thread::sleep(Duration::from_millis(SETTLE_INTERVAL_MS));
            if self.is_cancelled() {
                break;
            }
            let luma = self
                .sidecar()
                .read_region_color(None, SETTLE_REGION)
                .map(|color| color.mean_luma)
                .unwrap_or(0.0);
            samples += 1;
            if let Some(previous) = last {
                if (luma - previous).abs() <= SETTLE_LUMA_EPSILON {
                    stable += 1;
                } else {
                    stable = 0;
                }
            }
            last = Some(luma);
            elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            if stable >= 3 || elapsed_ms >= max_ms as f64 {
                break;
            }
        }
        #[cfg(any(debug_assertions, feature = "flow-trace"))]
        self.trace_tool("cv", format!("luma ×{samples}"), elapsed_ms);
        let _ = (samples, elapsed_ms);
    }

    fn probe_template_point(
        &mut self,
        template_key: &str,
        region: NormRect,
        threshold: f64,
    ) -> Result<Option<Point>, String> {
        self.probe_template_point_at(template_key, region, threshold, 1920)
    }

    fn probe_template_point_at(
        &mut self,
        template_key: &str,
        region: NormRect,
        threshold: f64,
        template_reference_width: u32,
    ) -> Result<Option<Point>, String> {
        let result = self
            .sidecar()
            .probe_template(
                None,
                template_key,
                region,
                threshold,
                template_reference_width,
            )
            .map_err(|err| format!("检测 {template_key} 失败: {err}"))?;
        Ok(if result.found {
            Some(Point::new(result.x, result.y))
        } else {
            None
        })
    }

    /// Poll for the 7-column display button for a bounded time. A tap only
    /// requests the density change; the game applies it a moment later, and
    /// probing once immediately after the tap can miss the new icon.
    fn wait_for_seven_column_button(&mut self, timeout_ms: u64) -> Result<bool, String> {
        let started = Instant::now();
        loop {
            if self.is_cancelled() {
                return Ok(false);
            }
            if self
                .probe_template_point_at(
                    LIST_SCALE_BUTTON_TEMPLATE,
                    LIST_SCALE_BUTTON_REGION,
                    LIST_SCALE_BUTTON_THRESHOLD,
                    LIST_SCALE_BUTTON_TEMPLATE_REFERENCE_WIDTH,
                )?
                .is_some()
            {
                return Ok(true);
            }
            if started.elapsed() >= Duration::from_millis(timeout_ms) {
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(80));
        }
    }

    /// Make sure the servant list is in its 7-column layout. The list cycles
    /// through three display densities (5/6/7 columns); the portrait size and
    /// `SERVANT_FACE_MATCH_CROP` are only calibrated for the densest one. The
    /// bottom-left button shows a 4×4 grid icon (`button_scale_level_3`)
    /// exactly in that state, so tap it until the icon matches.
    fn ensure_seven_column_list(&mut self) -> Result<bool, String> {
        for attempt in 0..=LIST_SCALE_BUTTON_MAX_TAPS {
            let timeout_ms = if attempt == 0 { 800 } else { 2200 };
            if self.wait_for_seven_column_button(timeout_ms)? {
                if attempt > 0 {
                    self.settle(300);
                    self.emit(
                        SCREEN_SELECT,
                        "从者列表已切换为 7 列显示",
                        LogLevel::Info,
                    );
                }
                return Ok(true);
            }
            if attempt == LIST_SCALE_BUTTON_MAX_TAPS {
                break;
            }
            self.emit(
                SCREEN_SELECT,
                "从者列表不是 7 列，点击左下角切换显示密度",
                LogLevel::Info,
            );
            self.tap(
                Point::new(
                    LIST_SCALE_BUTTON_REGION.x + LIST_SCALE_BUTTON_REGION.w / 2.0,
                    LIST_SCALE_BUTTON_REGION.y + LIST_SCALE_BUTTON_REGION.h / 2.0,
                ),
                "切换从者列表显示密度",
            )?;
            self.settle(600);
        }
        self.emit(
            SCREEN_SELECT,
            "未能确认从者列表为 7 列",
            LogLevel::Warn,
        );
        Ok(false)
    }

    /// Poll a small region every 20 ms until the template appears (or timeout).
    /// Returns the template centre so callers can tap the detected position.
    fn wait_for_template(
        &mut self,
        label: &str,
        template_key: &str,
        region: NormRect,
        timeout_ms: u64,
    ) -> Result<Option<Point>, String> {
        #[cfg(any(debug_assertions, feature = "flow-trace"))]
        self.trace_begin(format!("等待 {label}"), "probe");
        #[cfg(not(any(debug_assertions, feature = "flow-trace")))]
        let _ = label;
        let started = Instant::now();
        let mut probes = 0_u32;
        loop {
            if self.is_cancelled() {
                return Ok(None);
            }
            probes += 1;
            if let Some(point) = self.probe_template_point(template_key, region, 0.80)? {
                self.trace_probe(probes, started);
                return Ok(Some(point));
            }
            if started.elapsed() >= Duration::from_millis(timeout_ms) {
                self.trace_probe(probes, started);
                return Ok(None);
            }
            thread::sleep(Duration::from_millis(PROBE_INTERVAL_MS));
        }
    }

    /// Home → menu: tap the menu button, then poll for the strengthen button.
    fn open_menu_probe(&mut self) -> Result<bool, String> {
        self.tap(HOME_MENU_BUTTON, "打开菜单")?;
        Ok(self
            .wait_for_template(
                "强化按钮",
                "enhancement/menu_strengthen",
                MENU_STRENGTHEN_REGION,
                PROBE_TIMEOUT_MS,
            )?
            .is_some())
    }

    /// Menu → strengthen: tap the detected strengthen button, then poll for the
    /// servant-enhance entry.
    fn enter_strengthen_probe(&mut self) -> Result<bool, String> {
        let found = self.wait_for_template(
            "强化按钮",
            "enhancement/menu_strengthen",
            MENU_STRENGTHEN_REGION,
            800,
        )?;
        let point = found.unwrap_or(HOME_STRENGTHEN_BUTTON);
        self.tap(point, "进入强化")?;
        Ok(self
            .wait_for_template(
                "从者强化",
                "enhancement/menu_servant_enhance",
                ENHANCE_MENU_REGION,
                PROBE_TIMEOUT_MS,
            )?
            .is_some())
    }

    /// Scroll the strengthen submenu until its 从者强化 entry is visible again.
    /// The submenu holds more entries than fit on screen and may be left at the
    /// bottom by a previous run, so the number of swipes is not fixed to two.
    fn scroll_enhance_menu_top(&mut self) -> Result<(), String> {
        for attempt in 0..=ENHANCE_MENU_TOP_ATTEMPTS {
            if self
                .probe_template_point(
                    "enhancement/menu_servant_enhance",
                    ENHANCE_MENU_REGION,
                    0.80,
                )?
                .is_some()
            {
                return Ok(());
            }
            if attempt == ENHANCE_MENU_TOP_ATTEMPTS {
                break;
            }
            self.swipe(
                ENHANCE_MENU_SCROLL_TOP_FROM,
                ENHANCE_MENU_SCROLL_TOP_TO,
                400,
                "强化菜单回到顶部",
            )?;
            self.settle_enhance_menu_scroll();
        }
        Ok(())
    }

    /// Let a strengthen-menu swipe finish before reading or swiping again.
    /// `settle` samples only the centre of the frame, which barely overlaps the
    /// right-hand menu, so it can return while the list is still flinging; the
    /// fixed beat keeps the next gesture from arriving mid-animation.
    fn settle_enhance_menu_scroll(&mut self) {
        thread::sleep(Duration::from_millis(ENHANCE_MENU_SCROLL_SETTLE_MS));
        self.settle(400);
    }

    /// Strengthen → servant enhance: tap the detected entry, then poll for the
    /// top-left return button that both the select list and the main screen show.
    fn enter_servant_enhance_probe(&mut self) -> Result<(), String> {
        let mut found = self.wait_for_template(
            "从者强化",
            "enhancement/menu_servant_enhance",
            ENHANCE_MENU_REGION,
            800,
        )?;
        // The submenu scrolls: when it rests at the bottom the anchor is not on
        // screen, and the fixed fallback point would hit whatever row is there
        // (圣杯转临 / 灵衣开放 / 职阶星图分值) instead of 从者强化.
        for _ in 0..2 {
            if found.is_some() {
                break;
            }
            self.scroll_enhance_menu_top()?;
            found = self.wait_for_template(
                "从者强化",
                "enhancement/menu_servant_enhance",
                ENHANCE_MENU_REGION,
                800,
            )?;
        }
        let point = found.unwrap_or(ENHANCE_SERVANT_ENTRY);
        self.tap(point, "进入从者强化")?;
        // The enhancement select list and the main screen both show the
        // `从者强化` title; the strengthen submenu does not, so this is a
        // reliable "entered the servant enhancement" signal.
        self.wait_for_template(
            "从者强化界面",
            "enhancement/screen_servant_enhance_title",
            SERVANT_ENHANCE_TITLE_REGION,
            PROBE_TIMEOUT_MS,
        )?;
        Ok(())
    }

    fn navigate_to_enhancement(&mut self) -> Result<(), String> {
        let (screen, _) = self.detect()?;
        match screen {
            Screen::HomeClosed => self.navigate(HOME_MENU_BUTTON, "打开菜单"),
            Screen::HomeOpen => self.navigate(HOME_STRENGTHEN_BUTTON, "进入强化"),
            Screen::EnhanceMenu => self.enter_servant_enhance_probe(),
            _ => Ok(()),
        }
    }

    fn navigate(&mut self, point: Point, label: &str) -> Result<(), String> {
        self.tap(point, label)?;
        self.settle(1000);
        Ok(())
    }

    /// Full-frame OCR classification that bypasses the template probes.
    /// Needed for screens without an anchor whose background still matches a
    /// probed screen (the filter dialog is a translucent overlay above the
    /// select list, so the list title would otherwise win).
    fn detect_ocr_fallback(&mut self) -> Result<(Screen, OcrRegionResult), String> {
        self.trace_begin("识别画面（OCR 回退）", "detect");
        let timer = self.trace_timer();
        let ocr_result = self
            .sidecar()
            .ocr_region(None, FULL_SCREEN)
            .map_err(|err| format!("OCR 失败: {err}"));
        if let Some(timer) = timer {
            self.trace_tool("cv", "cv:ocr_region", timer.elapsed().as_secs_f64() * 1000.0);
        }
        let ocr = ocr_result?;
        Ok((classify_screen(&normalize_text(&ocr.full_text)), ocr))
    }

    fn detect(&mut self) -> Result<(Screen, OcrRegionResult), String> {
        self.trace_begin("识别画面", "detect");
        // Fast path: classify by template probes (~20-40 ms) and read only the
        // text strips the screen needs (rec-only), instead of a 3-5 s
        // full-frame OCR.
        let probe_timer = self.trace_timer();
        let probed = self.probe_screen();
        if let Some(timer) = probe_timer {
            self.trace_tool("cv", "probe_screen", timer.elapsed().as_secs_f64() * 1000.0);
        }
        if let Some(screen) = probed? {
            let text_timer = self.trace_timer();
            let text = self.fast_text(screen);
            if let Some(timer) = text_timer {
                self.trace_tool(
                    "cv",
                    "recognize_strips",
                    timer.elapsed().as_secs_f64() * 1000.0,
                );
            }
            return Ok((
                screen,
                OcrRegionResult {
                    fragments: Vec::new(),
                    full_text: text?,
                },
            ));
        }
        // Fallback: layouts without an anchor (filter dialog, ascension/grail
        // prompts, overflow, unknown) still use the full OCR.
        let timer = self.trace_timer();
        let ocr_result = self
            .sidecar()
            .ocr_region(None, FULL_SCREEN)
            .map_err(|err| format!("OCR 失败: {err}"));
        if let Some(timer) = timer {
            self.trace_tool("cv", "cv:ocr_region", timer.elapsed().as_secs_f64() * 1000.0);
        }
        let ocr = ocr_result?;
        Ok((classify_screen(&normalize_text(&ocr.full_text)), ocr))
    }

    fn complete_entry(&mut self, target: &ServantEnhancementTarget) {
        self.update_entry(&target.entry_id, |entry| {
            entry.status = EntryStatus::Completed;
            entry.message = format!("已到达 Lv.{}", target.target_level);
        });
        self.remove_from_store(&target.entry_id);
        self.set_current_entry("", None);
        self.emit(
            SCREEN_MAIN,
            &format!("{} 已完成，移出强化队列", target.name_cn),
            LogLevel::Info,
        );
    }

    fn skip_entry(&mut self, target: &ServantEnhancementTarget, reason: String) {
        let auto_disabled = self.auto_disable_skipped_entry(&target.entry_id);
        self.update_entry(&target.entry_id, |entry| {
            entry.status = EntryStatus::Skipped;
            entry.message = reason.clone();
            if auto_disabled {
                entry.enabled = false;
            }
        });
        self.set_current_entry("", None);
        self.emit(
            SCREEN_MAIN,
            &format!(
                "{} 跳过：{}{}",
                target.name_cn,
                reason,
                if auto_disabled { "（已自动禁用）" } else { "" }
            ),
            LogLevel::Info,
        );
    }

    fn auto_disable_skipped_entry(&self, entry_id: &str) -> bool {
        // Debug flow tests promise not to modify queue entries.
        if self.flow_test {
            return false;
        }
        let store = self
            .app
            .global()
            .state::<Mutex<ServantEnhancementQueueStore>>();
        let mut guard = store.lock().unwrap();
        if !guard.auto_disable_skipped_entry(entry_id) {
            return false;
        }
        if let Err(err) = guard.save(self.app.global()) {
            eprintln!("[servant-enhancement] failed to save auto-disabled entry: {err}");
        }
        true
    }

    fn remove_from_store(&self, entry_id: &str) {
        let store = self
            .app
            .global()
            .state::<Mutex<ServantEnhancementQueueStore>>();
        let mut guard = store.lock().unwrap();
        guard.remove_entry(entry_id);
        if let Err(err) = guard.save(self.app.global()) {
            eprintln!("[servant-enhancement] failed to save queue: {err}");
        }
    }

    fn update_entry<F>(&self, entry_id: &str, update: F)
    where
        F: FnOnce(&mut ServantEnhancementEntryState),
    {
        let mut entries = self.entries.lock().unwrap();
        if let Some(entry) = entries.iter_mut().find(|entry| entry.id == entry_id) {
            update(entry);
        }
    }

    fn set_current_entry(&self, entry_id: &str, name: Option<&str>) {
        *self.current_entry_id.lock().unwrap() = if entry_id.is_empty() {
            None
        } else {
            Some(entry_id.to_string())
        };
        if let Some(name) = name {
            self.emit(SCREEN_SELECT, &format!("当前从者：{name}"), LogLevel::Info);
        }
    }

    fn transition(&self, event: ServantEnhancementLifecycleEvent) {
        let mut state = self.state.lock().unwrap();
        let transition = servant_enhancement_lifecycle_transition(state.clone(), event);
        if transition.accepted {
            *state = transition.next;
        }
    }

    fn fail(&self, message: &str) {
        self.transition(ServantEnhancementLifecycleEvent::Failed {
            message: message.to_string(),
        });
        self.emit(SCREEN_UNKNOWN, message, LogLevel::Warn);
    }

    fn emit(&self, screen: &str, message: &str, level: LogLevel) {
        let (state_str, status) = {
            let state = self.state.lock().unwrap();
            (format!("{:?}", *state), state.status())
        };
        let entries = self.entries.lock().unwrap().clone();
        let current_entry_id = self.current_entry_id.lock().unwrap().clone();
        crate::recognition_diagnostics::logs::record(&self.app, screen, message);
        let _ = self.app.emit(
            EVENT_NAME,
            ServantEnhancementAutomationEvent {
                state: state_str,
                status,
                current_screen: screen.to_string(),
                message: message.to_string(),
                level,
                entries,
                current_entry_id,
            },
        );
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn sidecar(&mut self) -> &mut SidecarClient {
        self.sidecar
            .as_mut()
            .expect("servant enhancement sidecar missing")
    }

    fn tap(&mut self, point: Point, label: &str) -> Result<(), String> {
        if self.is_cancelled() {
            return Err("从者强化已取消".into());
        }
        self.trace_begin(label, "tap");
        let (px, py) = point.to_physical(self.screen_w, self.screen_h);
        let timer = self.trace_timer();
        let result = self.touch.tap(px, py);
        if let Some(timer) = timer {
            self.trace_tool("touch", label, timer.elapsed().as_secs_f64() * 1000.0);
        }
        result.map_err(|err| format!("{label}点击失败: {err}"))
    }

    fn swipe(
        &mut self,
        from: Point,
        to: Point,
        duration_ms: u32,
        label: &str,
    ) -> Result<(), String> {
        if self.is_cancelled() {
            return Err("从者强化已取消".into());
        }
        self.trace_begin(label, "swipe");
        let from = from.to_physical(self.screen_w, self.screen_h);
        let to = to.to_physical(self.screen_w, self.screen_h);
        let timer = self.trace_timer();
        let result = self.touch.swipe(from, to, duration_ms);
        if let Some(timer) = timer {
            self.trace_tool("swipe", label, timer.elapsed().as_secs_f64() * 1000.0);
        }
        result.map_err(|err| format!("{label}滑动失败: {err}"))
    }

}

impl Drop for ServantEnhancementRunner {
    fn drop(&mut self) {
        self.trace_finish("ok");
        if let Some(sidecar) = self.sidecar.take() {
            sidecar.return_to_cache(self.sidecar_cache.as_deref());
        }
    }
}

fn normalize_text(text: &str) -> String {
    text.nfkc()
        .collect::<String>()
        .to_lowercase()
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect()
}

/// Centre of the first confident OCR fragment containing `label`.
///
/// The post-ascension page after the *final* ascension is not anchored by the
/// `未达到可灵基再临的等级` message (there is no further stage), and its
/// `前往强化从者` button can sit at a slightly different place, so the runner
/// locates the label itself instead of trusting a fixed point.
pub(super) fn text_point(fragments: &[OcrFragment], label: &str) -> Option<Point> {
    let needle = normalize_text(label);
    if needle.is_empty() {
        return None;
    }
    fragments
        .iter()
        .filter(|fragment| fragment.ocr_confidence >= 0.8)
        .find_map(|fragment| {
            normalize_text(&fragment.text).contains(&needle).then(|| {
                Point::new(
                    fragment.region.x + fragment.region.w / 2.0,
                    fragment.region.y + fragment.region.h / 2.0,
                )
            })
        })
}

/// Convert a rect expressed relative to a parent rect into screen coordinates.
pub(super) fn relative_rect(parent: NormRect, relative: NormRect) -> NormRect {
    NormRect {
        x: parent.x + relative.x * parent.w,
        y: parent.y + relative.y * parent.h,
        w: relative.w * parent.w,
        h: relative.h * parent.h,
    }
}

/// Recover the full face-template rectangle from a match of one of its crops.
/// The sidecar reports the centre of the matched crop, so adding back the crop
/// offset recovers the original card-art template placement.
pub(super) fn face_template_rect(
    screen_size: (u32, u32),
    template_size: (u32, u32),
    center: (f64, f64),
    crop: NormRect,
) -> Option<NormRect> {
    if screen_size.0 == 0
        || screen_size.1 == 0
        || template_size.0 == 0
        || template_size.1 == 0
        || !center.0.is_finite()
        || !center.1.is_finite()
    {
        return None;
    }
    let width = template_size.0 as f64 / screen_size.0 as f64;
    let height = template_size.1 as f64 / screen_size.1 as f64;
    Some(NormRect {
        x: center.0 - (crop.x + crop.w / 2.0) * width,
        y: center.1 - (crop.y + crop.h / 2.0) * height,
        w: width,
        h: height,
    })
}

pub(super) fn card_status_from_ocr(level_text: &str, banner_texts: &[String]) -> CardLevelStatus {
    let level = normalize_text(level_text);
    let current = parse_bare_level(&level).map(|(current, _max)| current);
    let maxed = banner_texts.iter().any(|text| {
        let text = normalize_text(text);
        text.contains("达到最大") || text.contains("等级&强化")
    });
    CardLevelStatus { maxed, current }
}

pub(super) fn filter_rarity_point(rarity: u32) -> Option<Point> {
    Some(match rarity {
        5 => FILTER_RARITY_5,
        4 => FILTER_RARITY_4,
        3 => FILTER_RARITY_3,
        2 => FILTER_RARITY_2,
        1 => FILTER_RARITY_1,
        // 0★ (Angra Mainyu) has no radio in the rarity row.
        _ => return None,
    })
}

pub(super) fn filter_class_point(class_name: &str) -> Option<Point> {
    // Queue entries store class names from the catalog, where Moon Cancer has
    // an ASCII space while the in-game filter option and the asset field use
    // MoonCancer/moonCancer. Strip whitespace (and common separators) before
    // matching so both forms select 月之癌.
    let name = class_name
        .split_whitespace()
        .collect::<String>()
        .to_ascii_lowercase()
        .replace('_', "")
        .replace('-', "");
    Some(match name.as_str() {
        "剑士" | "saber" => FILTER_CLASS_SABER,
        "弓兵" | "archer" => FILTER_CLASS_ARCHER,
        "枪兵" | "lancer" => FILTER_CLASS_LANCER,
        "骑兵" | "rider" => FILTER_CLASS_RIDER,
        "魔术师" | "caster" => FILTER_CLASS_CASTER,
        "暗匿者" | "assassin" => FILTER_CLASS_ASSASSIN,
        "狂战士" | "berserker" => FILTER_CLASS_BERSERKER,
        "盾兵" | "shielder" => FILTER_CLASS_SHIELDER,
        "裁定者" | "ruler" => FILTER_CLASS_RULER,
        "复仇者" | "avenger" => FILTER_CLASS_AVENGER,
        "月之癌" | "mooncancer" => FILTER_CLASS_MOONCANCER,
        "他人格" | "alterego" => FILTER_CLASS_ALTEREGO,
        "降临者" | "foreigner" => FILTER_CLASS_FOREIGNER,
        "身披角色者" | "pretender" => FILTER_CLASS_PRETENDER,
        "兽" | "beast" => FILTER_CLASS_BEAST,
        _ => return None,
    })
}

/// The grail picker classifies Mash's rarity differently from the normal
/// enhancement list; its filter row is the 5★ row for the 4★ Shielder.
pub(super) fn grail_filter_rarity(target: &ServantEnhancementTarget) -> u32 {
    let class = target.class_name.trim().to_ascii_lowercase();
    if class == "shielder" || class == "盾兵" {
        (target.rarity + 1).min(5)
    } else {
        target.rarity
    }
}

/// The recommend dialog answered 执行 with `未发现符合条件的从者（经验值）`:
/// the account has no EXP material left for this servant.
pub(super) fn recommends_no_material(text: &str) -> bool {
    text.contains("未发现符合条件的") || text.contains("请变更种类")
}

pub(super) fn classify_screen(text: &str) -> Screen {
    if text.contains("推荐素材选择") {
        return Screen::Recommend;
    }
    if text.contains("经验值溢出") || text.contains("并未使用") {
        return Screen::Overflow;
    }
    if text.contains("是否进行") && text.contains("圣杯转临") {
        return Screen::GrailConfirm;
    }
    if text.contains("圣杯转临结果") || text.contains("圣杯转临所必需") {
        return Screen::Grail;
    }
    if text.contains("灵基再临结果") || text.contains("灵基再临必要道具") {
        return Screen::Ascension;
    }
    if text.contains("请点击游戏界面")
        || text.contains("已到达等级上限")
        || text.contains("习得新的技能")
        || text.contains("圣肖像进化")
    {
        return Screen::Result;
    }
    if text.contains("是否进行强化合成")
        || text.contains("包含★3以上的素材")
        || text.contains("包含★3以上的素材！")
    {
        return Screen::EnhanceConfirm;
    }
    if text.contains("仅在列表中显示选择的项目")
        || (text.contains("稀有度") && text.contains("职阶") && text.contains("决定"))
    {
        return Screen::Filter;
    }
    if text.contains("请选择希望进行圣杯转临的从者") {
        return Screen::GrailSelect;
    }
    if text.contains("请选择想要强化的从者")
        || text.contains("持有从者")
        || text.contains("等级顺序")
    {
        return Screen::Select;
    }
    if text.contains("强化用素材") || text.contains("请先选择想要强化的从者") {
        return Screen::Main;
    }
    if text.contains("从者技能强化")
        || text.contains("概念礼装强化")
        // The strengthen submenu scrolls; when it rests at the bottom the
        // 从者强化 entry is off-screen and only these rows are visible.
        || text.contains("灵衣开放")
        || text.contains("职阶星图分值")
    {
        return Screen::EnhanceMenu;
    }
    if text.contains("个人空间") || text.contains("召唤") {
        return Screen::HomeOpen;
    }
    if text.contains("通知") && text.contains("菜单") {
        return Screen::HomeClosed;
    }
    if text.contains("请点击「强化」按钮") && text.contains("灵基再临") {
        return Screen::Ascension;
    }
    if text.contains("请点击「强化」按钮") && text.contains("圣杯转临") {
        return Screen::Grail;
    }
    Screen::Unknown
}

pub(super) fn main_shows_empty_selection(text: &str) -> bool {
    text.contains("请先选择想要强化的从者") || text.contains("点击选择")
}

/// OCR crop fragments retain full-screen normalized coordinates. Keep the
/// current row separate from material cards and the right-hand level preview.
#[cfg(test)]
pub(super) fn read_level_from_ocr(ocr: &OcrRegionResult) -> Option<(u32, u32)> {
    let mut fragments: Vec<_> = ocr
        .fragments
        .iter()
        .filter(|fragment| {
            let x = fragment.region.x + fragment.region.w / 2.0;
            let y = fragment.region.y + fragment.region.h / 2.0;
            (LEVEL_REGION.x..=LEVEL_REGION.x + LEVEL_REGION.w).contains(&x)
                && (LEVEL_REGION.y..=LEVEL_REGION.y + LEVEL_REGION.h).contains(&y)
        })
        .collect();
    let mut level = None;
    while let Some(first) = fragments.pop() {
        let mut row = vec![first];
        // Group every adjacent box before parsing: a complete-looking pair can
        // still be a truncated reading such as [10/12] [0] or [10] [1/120].
        loop {
            let mut changed = false;
            for index in (0..fragments.len()).rev() {
                let next = fragments[index];
                if row.iter().any(|part| {
                    let overlap = (part.region.y + part.region.h)
                        .min(next.region.y + next.region.h)
                        - part.region.y.max(next.region.y);
                    let gap = part.region.x.max(next.region.x)
                        - (part.region.x + part.region.w)
                            .min(next.region.x + next.region.w);
                    overlap >= part.region.h.min(next.region.h) * 0.5 && gap <= 0.025
                }) {
                    row.push(fragments.remove(index));
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        row.sort_by(|a, b| a.region.x.total_cmp(&b.region.x));
        row.dedup_by(|a, b| {
            a.text == b.text
                && a.region.x == b.region.x
                && a.region.y == b.region.y
                && a.region.w == b.region.w
                && a.region.h == b.region.h
        });
        let text = row.iter().map(|part| part.text.nfkc().collect::<String>()).collect::<Vec<_>>().join(" ");
        let text = text.strip_prefix("等级").unwrap_or(&text).trim();
        let Some((current, max_level)) = text.split_once('/') else {
            continue;
        };
        // Each number must be one intact run. Never guess whether [1] [2]
        // means 12 or accept only its suffix as 2. Split slash boxes are safe.
        let current = current.trim();
        let max_level = max_level.trim();
        if current.is_empty() || max_level.is_empty()
            || !current.chars().all(|c| c.is_ascii_digit())
            || !max_level.chars().all(|c| c.is_ascii_digit())
        {
            continue;
        }
        if let Some(candidate) = parse_bare_level(&format!("{current}/{max_level}")) {
            if level.is_some_and(|previous| previous != candidate) {
                return None;
            }
            level = Some(candidate);
        }
    }
    level
}

pub(super) fn parse_bare_level(text: &str) -> Option<(u32, u32)> {
    let chars: Vec<char> = text.chars().collect();
    let mut best: Option<(u32, u32)> = None;
    let mut index = 0;
    while index < chars.len() {
        if !chars[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let current_start = index;
        while index < chars.len() && chars[index].is_ascii_digit() {
            index += 1;
        }
        let current: u32 = chars[current_start..index]
            .iter()
            .collect::<String>()
            .parse()
            .unwrap_or(0);
        let mut cursor = index;
        while cursor < chars.len() && chars[cursor].is_whitespace() {
            cursor += 1;
        }
        if cursor >= chars.len() || chars[cursor] != '/' {
            continue;
        }
        cursor += 1;
        while cursor < chars.len() && chars[cursor].is_whitespace() {
            cursor += 1;
        }
        let max_start = cursor;
        while cursor < chars.len() && chars[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if cursor == max_start {
            continue;
        }
        let max_level: u32 = chars[max_start..cursor]
            .iter()
            .collect::<String>()
            .parse()
            .unwrap_or(0);
        // Do not truncate HP/QP/decimal values such as 1/40,000 or 1/40.5.
        if matches!(chars.get(cursor), Some(',' | '.' | '/'))
            || (current_start > 0
                && matches!(chars[current_start - 1], ',' | '.' | '/'))
            || max_level < 10
            || max_level > 150
            || current == 0
            || current > max_level
        {
            continue;
        }
        let candidate = (current, max_level);
        if best.is_some_and(|previous| previous != candidate) {
            return None;
        }
        best = Some(candidate);
    }
    best
}
