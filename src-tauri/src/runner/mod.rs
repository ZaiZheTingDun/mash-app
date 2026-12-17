//! Battle automation engine and runtime helpers.
//! Public runner DTOs live in submodules; this module keeps the high-level loop.

use crate::automation_error::{AutomationResult, AutomationResultExt};
mod actions;
mod ap_recovery;
mod attack;
mod auto_battle;
#[cfg(dev)]
mod battle_trace;
mod config;
mod coords;
mod diagnostics;
mod engine;
mod fault_injection;
mod grand;
mod interlude_quest;
mod party;
mod prebattle;
mod progress;
mod rank_up_quest;
mod results;
mod runtime;
mod state;
mod support;
mod team_verification;
mod team_verification_grand;

pub(crate) use actions::*;
#[cfg(test)]
pub(crate) use ap_recovery::*;
pub(crate) use attack::*;
use config::GrandServantRuntimeConfig;
pub use config::*;
pub(crate) use coords::*;
pub(crate) use grand::*;
pub(crate) use interlude_quest::*;
pub(crate) use party::*;
use progress::{RunStatistics, Settlement, SupportSearch};
pub(crate) use rank_up_quest::*;
pub(crate) use results::*;
pub(crate) use state::*;
pub(crate) use support::*;
pub(crate) use team_verification::{
    build_team_check_targets, GrandCeExpectation, TeamCheckPlan, TeamCheckTarget,
};
pub use team_verification::{
    TeamCheckIssue, TeamVerificationControl, TeamVerificationDecision, TeamVerificationReport,
};

use crate::adb::Adb;
use crate::battle_statistics::BattleRunRecorder;
use crate::commands::settings::CommandCodeMode;
use crate::screen::{
    BondLevelUpReadResult, CommandCardMatch, NoblePhantasmMatch, NormRect, Point, Screen,
    SidecarClient, SkillUseDialogProbe, SupportCeArtworkCheck, SupportCeIconCheck,
    SupportCeVerificationOptions, SupportCeVerificationResult, SupportRowMatch,
};
use crate::touch::{self, TouchBackend};
#[cfg(test)]
use crate::GrandCardRuleSlotConfig;
#[cfg(test)]
use crate::SkillSlotRef;
use crate::{
    default_grand_chain_priority, load_servant_metadata_for_variant, servant_np_card, Action,
    AdvancedBattleScene, AdvancedCardStrategy, AdvancedCommandCardCondition, AdvancedOutputType,
    AdvancedRule, AttackCard, AttackMemberPriorityItem, AttackMode, AutoBattleStrategy,
    BattleScene, BattleTurn, CommandCardColor, CommandCardMode, CommandCardStrategy,
    CriticalAttackStrategy, CriticalChainType, EnemyTargetMode, FailurePolicy, GrandCardRuleConfig,
    GrandCardStrategy, GrandChainPriorityItem, GrandClass, GrandClassDefinition,
    GrandRoleDefinition, GrandServantConfig, LancerGrandRole, NoblePhantasmUseMode,
    ServantMetadata, Server, SkillOrder, SkillTargetMode, SkillUseMode,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(dev)]
macro_rules! battle_span {
    ($runner:expr, $name:literal $(, $($fields:tt)+)?) => {
        match $runner.battle_trace.parent_span() {
            Some(parent) => tracing::info_span!(
                target: crate::telemetry::BATTLE_TARGET, parent: &parent, $name $(, $($fields)+)?
            ),
            None => tracing::Span::none(),
        }
    };
}
#[cfg(dev)]
use battle_span;

macro_rules! battle_step {
    ($runner:expr, $name:literal, $operation:expr) => {{
        #[cfg(dev)]
        let _span = battle_span!($runner, $name).entered();
        $operation
    }};
}
use battle_step;

/// Poll cadence for `wait_for_attack_button` while a skill animation
/// (cut-in, NP charge effect, etc.) is hiding the attack button.
const SKILL_POLL_INTERVAL: Duration = Duration::from_millis(300);
/// Hard cap on how long we'll wait for the attack button to come back
/// after a skill. Some skills trigger long buff cut-ins or animations
/// (and a few skills push an NP-charge cut-in on top), so this needs
/// to cover NP-length animations without hanging forever if something
/// genuinely went wrong.
const SKILL_WAIT_TIMEOUT: Duration = Duration::from_secs(15);
/// Order Change has an extra servant-swap settle window after the Battle
/// HUD becomes visible again. Without this, the next skill tap can land
/// while the swap animation is still unwinding.
const ORDER_CHANGE_EXTRA_SETTLE: Duration = Duration::from_secs(1);
/// Give the Order Change marker time to appear after each slot tap before
/// deciding whether the tap needs to be repeated.
const ORDER_CHANGE_SELECTION_CONFIRM_DELAY: Duration = Duration::from_millis(500);
/// Bound retries for one slot. A retry is only issued after a fresh probe
/// says that the preceding tap did not select the slot.
const ORDER_CHANGE_SELECTION_TIMEOUT: Duration = Duration::from_secs(3);
/// Maximum time to suppress duplicate Battle-screen attack taps after tapping
/// Attack and before the Attack screen classifier catches up.
const ATTACK_SCREEN_WAIT_TIMEOUT: Duration = Duration::from_secs(3);
/// If the Attack screen is still visible this long after the runner issued
/// three card taps, the game did not accept the complete chain. Return to
/// Battle and retry the cached picks without repeating card recognition.
const ATTACK_SUBMISSION_STUCK_TIMEOUT: Duration = Duration::from_secs(5);
/// The retried Attack screen must be observed repeatedly before cached taps
/// are replayed. This avoids tapping through the card entrance animation on
/// a device that just demonstrated a lag spike.
const ATTACK_RETRY_SCREEN_STABLE_POLLS: u32 = 2;
const ATTACK_RETRY_SCREEN_SETTLE: Duration = Duration::from_secs(1);
const ATTACK_RETRY_NAVIGATION_TIMEOUT: Duration = Duration::from_secs(5);
/// Short window after a skill tap where the Battle action menu should
/// disappear if the game accepted the input. Keep this small so a missed
/// tap retries promptly instead of stalling the whole turn.
const SKILL_ACTIVATION_START_TIMEOUT: Duration = Duration::from_secs(2);
/// Allow the HUD to settle before selecting the initial normal-mode scene
/// or advancing the turn after a submitted attack.
const BATTLE_HUD_READ_TIMEOUT: Duration = Duration::from_secs(3);
const COMMAND_CARD_COUNT: usize = 5;

pub(crate) struct BattlePlan {
    pub(crate) config: RunConfig,
    pub(crate) scenes: Vec<BattleScene>,
    pub(crate) advanced_mode: bool,
    pub(crate) advanced_scenes: Vec<AdvancedBattleScene>,
    pub(crate) server: Server,
    /// Resolved auto-battle strategy snapshot. `None` means the project did
    /// not enable takeover; `Some` drives the normal-mode fallback turns.
    pub(crate) auto_battle: Option<AutoBattleStrategy>,
    #[cfg(dev)]
    pub(crate) run_id: uuid::Uuid,
}

/// Paths and verification targets resolved under the same asset reader lease.
pub(crate) struct BattleResources {
    /// Per-servant face assets (`{id}/card_servant_*.png`). When ``None`` the
    /// sidecar can still report suit + slot but cannot identify which
    /// servant owns each command card, which means priority entries can't
    /// be matched and we fall through to the leftmost-fill path.
    pub(crate) assets_dir: Option<PathBuf>,
    /// Per-CE icon assets (`{ce_id}/card_ce.png`). Used by
    /// `handle_support_select` to verify a row's equipped CE matches the
    /// pinned support CE. `None` means we couldn't locate the dir on
    /// disk; CE verification is silently skipped in that case so the
    /// existing flow (pick first OCR match) still works.
    pub(crate) ce_assets_dir: Option<PathBuf>,
    /// Available outfit icons of both genders for the selected Mystic Code.
    pub(crate) mystic_code_item_templates: Vec<PathBuf>,
    pub(crate) team_check_targets: TeamCheckPlan,
    pub(crate) mystic_code_name: Option<String>,
}

pub struct Runner {
    sidecar: Option<SidecarClient>,
    sidecar_cache: Arc<Mutex<Option<SidecarClient>>>,
    config: RunConfig,
    rank_up_quest: Option<RankUpQuestRuntime>,
    interlude_quest: Option<InterludeQuestRuntime>,
    scenes: Vec<BattleScene>,
    advanced_mode: bool,
    advanced_scenes: Vec<AdvancedBattleScene>,
    run: Arc<BattleRunHandle>,
    app_handle: crate::ProfileApp,
    screen_w: u32,
    screen_h: u32,
    frame_w: u32,
    frame_h: u32,
    resources: BattleResources,
    /// Game server this run targets (JP/CN). Forwarded to
    /// `load_servant_metadata` so the cached `support_meta.name` /
    /// `np_names` come out in the right language for the OCR model the
    /// sidecar is using.
    server: Server,
    command_code_catalog: std::sync::OnceLock<crate::commands::catalog::CommandCodeCatalog>,
    // Pre-battle progress tracking
    team_changed: bool,
    search: SupportSearch,
    /// Cached `(name, np_names, class_name)` for the pinned support
    /// servant. Loaded lazily on the first `handle_support_select` poll so
    /// we don't do disk I/O at 500ms cadence (and cleared between runs
    /// because each run owns its own `Runner`).
    support_meta: Option<ServantMetadata>,
    /// Cached ordinary-support CE template paths. The filesystem lookup is
    /// performed once on the first poll where at least one CE id is set.
    /// Outer `Option` records whether resolution has already been attempted.
    support_ce_templates: Option<Vec<PathBuf>>,
    support_grand_ce_templates: Option<[Vec<PathBuf>; 3]>,
    servants_placed: Vec<u32>,
    // Battle progress tracking
    battle: BattleState,
    #[cfg(dev)]
    battle_trace: battle_trace::BattleTrace,
    /// Exact three-card chain last submitted on the Attack screen. Kept until
    /// the next submission so a stuck partial selection can return to Battle
    /// and replay the same targets without repeating command-card/NP CV.
    last_attack_plan: Option<AttackRetryPlan>,
    statistics: RunStatistics,
    settlement: Settlement,
    /// Resolved auto-battle strategy snapshot. `None` means the project did
    /// not enable takeover; `Some` drives the normal-mode fallback turns.
    auto_battle: Option<AutoBattleStrategy>,
    /// Per-skill cooldown-label OCR text from this turn, kept for diagnostics
    /// when a supposedly-ready skill turns out to be on cooldown.
    auto_skill_label_texts: [String; 9],
    /// Pluggable touch-injection backend (see `touch::TouchBackend`).
    /// Chooses scrcpy when available, otherwise ADB Input.
    /// The runner just calls `tap` / `swipe` /
    /// `swipe_with_settle` against the trait.
    touch: Box<dyn TouchBackend>,
    diagnostic_adb: Adb,
}

impl Runner {
    pub(crate) fn new(
        session: crate::commands::automation::AutomationSession,
        plan: BattlePlan,
        resources: BattleResources,
        app_handle: crate::ProfileApp,
        run: Arc<BattleRunHandle>,
        sidecar_cache: Arc<Mutex<Option<SidecarClient>>>,
        run_recorder: Option<BattleRunRecorder>,
    ) -> Self {
        let crate::commands::automation::AutomationSession {
            adb,
            sidecar,
            input_size: (screen_w, screen_h),
            frame_size: (frame_w, frame_h),
        } = session;
        let BattlePlan {
            config,
            scenes,
            advanced_mode,
            advanced_scenes,
            server,
            auto_battle,
            #[cfg(dev)]
            run_id,
        } = plan;
        let touch = touch::build(&adb, &sidecar, &app_handle, (screen_w, screen_h));
        let rank_up_quest = config.rank_up_quest.clone().map(RankUpQuestRuntime::new);
        let interlude_quest = config
            .interlude_quest
            .clone()
            .map(InterludeQuestRuntime::new);
        Self {
            diagnostic_adb: adb,
            touch,
            sidecar: Some(sidecar),
            sidecar_cache,
            config,
            rank_up_quest,
            interlude_quest,
            scenes,
            advanced_mode,
            advanced_scenes,
            run,
            app_handle,
            screen_w,
            screen_h,
            frame_w,
            frame_h,
            resources,
            server,
            command_code_catalog: Default::default(),
            team_changed: false,
            search: SupportSearch::default(),
            support_meta: None,
            support_ce_templates: None,
            support_grand_ce_templates: None,
            servants_placed: Vec::new(),
            battle: BattleState::new(),
            #[cfg(dev)]
            battle_trace: battle_trace::BattleTrace::new(run_id),
            last_attack_plan: None,
            statistics: RunStatistics::new(run_recorder),
            settlement: Settlement::default(),
            auto_battle,
            auto_skill_label_texts: std::array::from_fn(|_| String::new()),
        }
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.clear_team_verification_report();
        // The touch backend's own Drop handles its cleanup. Today the
        // adb-input backend has nothing to clean up, but the trait
        // contract still lets a future backend (e.g. minitouch /
        // sendevent / native helper) release resources here.

        if let Some(sidecar) = self.sidecar.take() {
            sidecar.return_to_cache(Some(&self.sidecar_cache));
        }
    }
}

#[cfg(test)]
mod tests;
