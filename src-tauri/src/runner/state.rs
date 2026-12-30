//! Battle progress state and scene-transition helpers.
//!
//! This module owns the pure state transitions that decide when scene config
//! should run and when post-attack HUD reads can advance normal-mode turns.

use super::*;

// ---------------------------------------------------------------------------
// Battle state
// ---------------------------------------------------------------------------

pub(crate) struct BattleState {
    pub(crate) observed_party: Option<ObservedPartyState>,
    /// Explicit finite state for the battle runner's screen/action flow.
    /// Counters below are context carried by this state machine; transient
    /// "where are we in the flow?" facts live in `flow` instead of booleans.
    pub(crate) flow: BattleFlowState,
    pub(super) speed_wait: BattleSpeedWait,
    /// Submission/last skip time while waiting for attack animations. Cleared
    /// as soon as Battle becomes actionable or another page is recognized.
    attack_animation_skip_at: Option<Instant>,
    /// Which battle-scene config index we're executing (0-based into the
    /// `scenes` vec). One config block = one battle scene as labeled in
    /// the HUD's `BATTLE m/n`.
    pub(crate) current_scene_index: usize,
    /// 0-based turn counter inside the current normal-mode battle scene.
    /// It resets when the HUD moves to a new `BATTLE m/n` scene and
    /// increments when a submitted attack resolves back to an actionable
    /// Battle screen.
    pub(crate) current_turn_index: usize,
    /// `m` value last successfully detected from the BATTLE m/n HUD strip.
    /// Stays `Some(prev)` across transient failed reads (e.g. NP overlay
    /// briefly covers the strip) so we don't double-trigger skill
    /// execution when the strip reappears.
    pub(crate) last_screen_scene: Option<u32>,
    initial_hud_wait_started_at: Option<Instant>,
    /// `current_scene_index` value we last executed skills for. We
    /// re-run the configured skills exactly once per index value, so
    /// transient failed reads (`scene_m == None`) never cause duplicate
    /// execution — only an actual `Some(prev) → Some(curr != prev)`
    /// transition advances the index and triggers a re-execution.
    pub(crate) executed_scene_index: Option<usize>,
    /// Normal-mode turn config that has already had preparation actions
    /// executed. Advanced mode continues to use `executed_scene_index`.
    pub(crate) executed_turn_key: Option<(usize, usize)>,
    /// Whether we used the scene config (vs fallback) — drives card selection
    pub(crate) scene_config_used: bool,
    /// Consecutive command-card owner recognition failures across the current
    /// battle. A successful front-line-only read resets this before we
    /// permanently fall back to scanning the full six-member party.
    pub(crate) command_card_owner_failure_count: u32,
    /// Once owner recognition has failed three times in a row, keep scanning
    /// against the full party for the rest of the current battle because a
    /// back-line servant has likely rotated into the front line.
    pub(crate) command_card_owner_fallback_to_full_party: bool,
    /// Bottom NP-gauge readiness sampled on the Battle screen immediately
    /// before tapping Attack when the pre-attack gauge mode is enabled.
    pub(crate) pre_attack_nps: Option<Vec<NoblePhantasmMatch>>,
    /// The pre-attack gauge mode can obscure readiness behind servant dialogue;
    /// keep its user warning to one log entry per quest.
    pub(crate) pre_attack_np_warning_emitted: bool,
    grand_scenes: HashMap<usize, GrandSceneProgress>,
}

/// A count of zero is a valid startup checkpoint. Only None means we
/// still have to check the opening hand or run the first turn.
pub(crate) struct GrandSceneProgress {
    pub(crate) controls: usize,
    pub(crate) startup_controls: Option<usize>,
    pub(crate) prepared_turns: usize,
    pub(crate) auto_order_change: Option<Action>,
}

impl GrandSceneProgress {
    const fn new() -> Self {
        Self {
            controls: 0,
            startup_controls: None,
            prepared_turns: 0,
            auto_order_change: None,
        }
    }

    pub(crate) fn started(&self) -> bool {
        self.startup_controls.is_some()
    }

    pub(crate) fn next_turn<'a>(
        &self,
        scene: &'a AdvancedBattleScene,
    ) -> Option<(usize, &'a [Action])> {
        self.startup_controls?;
        let actions = advanced_turn_actions(scene, self.prepared_turns)?;
        Some((self.prepared_turns + 1, actions))
    }

    pub(crate) fn active_actions(&self, scene: &AdvancedBattleScene) -> Vec<Action> {
        advanced_startup_flow_actions(
            scene,
            self.controls,
            self.startup_controls.unwrap_or(self.controls),
            self.prepared_turns,
            self.auto_order_change.as_ref(),
        )
    }
}

impl BattleState {
    pub(crate) fn new() -> Self {
        Self {
            observed_party: None,
            flow: BattleFlowState::PreBattle,
            speed_wait: BattleSpeedWait::default(),
            attack_animation_skip_at: None,
            current_scene_index: 0,
            current_turn_index: 0,
            last_screen_scene: None,
            initial_hud_wait_started_at: None,
            executed_scene_index: None,
            executed_turn_key: None,
            scene_config_used: false,
            command_card_owner_failure_count: 0,
            command_card_owner_fallback_to_full_party: false,
            pre_attack_nps: None,
            pre_attack_np_warning_emitted: false,
            grand_scenes: HashMap::new(),
        }
    }

    pub(crate) fn grand_progress(&self) -> &GrandSceneProgress {
        static INITIAL: GrandSceneProgress = GrandSceneProgress::new();
        self.grand_scenes
            .get(&self.current_scene_index)
            .unwrap_or(&INITIAL)
    }

    pub(crate) fn grand_progress_mut(&mut self) -> &mut GrandSceneProgress {
        self.grand_scenes
            .entry(self.current_scene_index)
            .or_insert_with(GrandSceneProgress::new)
    }

    pub(crate) fn transition(&mut self, event: BattleFlowEvent) -> BattleFlowTransition {
        let transition = battle_flow_transition(self.flow, event);
        if transition.accepted {
            if matches!(event, BattleFlowEvent::PostAttackHudResolved) {
                if let Some(party) = &mut self.observed_party {
                    party.resolve_attack();
                }
            }
            self.flow = transition.next;
            if let BattleFlowEvent::AttackCardsSubmitted { at } = event {
                self.speed_wait = BattleSpeedWait::default();
                self.attack_animation_skip_at = Some(at);
            } else if !matches!(self.flow, BattleFlowState::AwaitingAttackResolution { .. }) {
                self.attack_animation_skip_at = None;
            }
        }
        transition
    }

    pub(crate) fn attack_animation_skip_due(
        &mut self,
        screen: Screen,
        actionable: bool,
        at: Instant,
    ) -> bool {
        if actionable || !matches!(screen, Screen::Battle | Screen::Attack | Screen::Unknown) {
            self.attack_animation_skip_at = None;
            return false;
        }
        // A lingering card screen belongs to the existing stuck-selection
        // recovery path. Do not tap it or disarm before animations start.
        if screen == Screen::Attack {
            return false;
        }
        let Some(last_at) = self.attack_animation_skip_at else {
            return false;
        };
        if at.saturating_duration_since(last_at) < ANIMATION_SKIP_INTERVAL {
            return false;
        }
        self.attack_animation_skip_at = Some(at);
        true
    }

    #[cfg(test)]
    pub(crate) fn observe_battle_load(
        &mut self,
        screen: Screen,
        at: Instant,
        timeout_count: u32,
    ) -> BattleLoadGate {
        self.transition(BattleFlowEvent::BattleLoadObserved {
            screen,
            at,
            timeout_count,
        })
        .battle_load_gate
        .unwrap_or(BattleLoadGate::NotWaiting)
    }

    pub(crate) fn resume_after_team_verification(&mut self, at: Instant) {
        if let BattleFlowState::AwaitingBattleLoad { ref mut wait, .. } = self.flow {
            wait.restart_timers(at);
            wait.polls = 0;
        }
    }

    pub(crate) fn awaiting_attack_resolution(&self) -> bool {
        matches!(
            self.flow,
            BattleFlowState::AwaitingAttackResolution { .. }
                | BattleFlowState::AwaitingPostAttackHud { .. }
        )
    }

    /// Both the main loop and the retry confirmation loop observe the same
    /// submission. A failed poll breaks continuity without resolving the turn.
    pub(super) fn observe_attack_submission(&mut self, screen: Option<Screen>, now: Instant) {
        if let BattleFlowState::AwaitingAttackResolution {
            attack_visible_since,
        } = &mut self.flow
        {
            if screen == Some(Screen::Attack) {
                attack_visible_since.get_or_insert(now);
            } else {
                *attack_visible_since = None;
            }
        }
    }

    /// Only the main loop starts recovery. Consume the interval before the
    /// return tap is rechecked, so a failed recheck cannot replay it.
    pub(super) fn take_stuck_attack(&mut self, now: Instant) -> bool {
        let BattleFlowState::AwaitingAttackResolution {
            attack_visible_since,
        } = &mut self.flow
        else {
            return false;
        };
        attack_visible_since
            .take_if(|since| {
                now.saturating_duration_since(*since) >= ATTACK_SUBMISSION_STUCK_TIMEOUT
            })
            .is_some()
    }

    pub(crate) fn attack_screen_wait_started_at(&self) -> Option<Instant> {
        match self.flow {
            BattleFlowState::AwaitingAttackScreen { started_at } => Some(started_at),
            _ => None,
        }
    }

    pub(crate) fn post_attack_hud_wait_started_at(&self) -> Option<Instant> {
        match self.flow {
            BattleFlowState::AwaitingPostAttackHud { started_at } => Some(started_at),
            _ => None,
        }
    }

    pub(super) fn update_scene_after_hud(
        &mut self,
        scene_m: Option<u32>,
        advanced_mode: bool,
        attack_returned_after_submit: bool,
    ) -> SceneTick {
        let tick = tick_scene_state(
            self.last_screen_scene,
            self.current_scene_index,
            self.executed_scene_index,
            scene_m,
        );
        if !advanced_mode {
            if tick.current_scene_index != self.current_scene_index {
                self.current_turn_index = 0;
            } else if attack_returned_after_submit {
                self.current_turn_index = self.current_turn_index.saturating_add(1);
            }
        }
        self.current_scene_index = tick.current_scene_index;
        self.last_screen_scene = tick.last_screen_scene;
        tick
    }

    pub(crate) fn initial_hud_read_gate(
        &mut self,
        requires_scene: bool,
        screen_scene: Option<(u32, u32)>,
        now: Instant,
    ) -> HudReadGate {
        if !requires_scene || self.last_screen_scene.is_some() || screen_scene.is_some() {
            self.initial_hud_wait_started_at = None;
            return HudReadGate::Ready;
        }

        let started_at = *self.initial_hud_wait_started_at.get_or_insert(now);
        hud_read_wait_gate(started_at, now, BATTLE_HUD_READ_TIMEOUT)
    }
}

/// Neither route may execute turn preparation when it revisits Battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AttackReentry {
    Takeover,
    Retry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BattleFlowState {
    /// No battle-start action has been submitted in this quest loop yet.
    PreBattle,
    /// Keep the purpose across missed taps and late screen transitions.
    ReturningToBattle {
        purpose: AttackReentry,
        started_at: Instant,
    },
    ReopeningAttack {
        purpose: AttackReentry,
        started_at: Instant,
    },
    /// The runner tapped a button that should eventually lead back to an
    /// actionable Battle screen. Unknown frames are expected while loading.
    AwaitingBattleLoad {
        source: BattleLoadSource,
        wait: BattleLoadWait,
    },
    /// Battle screen is visible; the handler still probes the attack button
    /// before executing skills or tapping Attack.
    BattleReady,
    /// Attack was tapped on Battle; suppress duplicate taps until Attack appears
    /// or the wait times out.
    AwaitingAttackScreen { started_at: Instant },
    /// Attack/card screen is visible and card selection can run.
    AttackScreen,
    /// Cards were submitted; wait through the attack animation until Battle returns.
    AwaitingAttackResolution {
        attack_visible_since: Option<Instant>,
    },
    /// Battle returned after an attack, but normal mode is waiting briefly for a
    /// reliable `BATTLE m/n` HUD read before advancing the turn counter.
    AwaitingPostAttackHud { started_at: Instant },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BattleLoadSource {
    TeamConfirm,
    SupportSelect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BattleFlowEvent {
    QuestStartTapped {
        source: BattleLoadSource,
        at: Instant,
    },
    BattleLoadObserved {
        screen: Screen,
        at: Instant,
        timeout_count: u32,
    },
    BattleLoadRetryDeferred,
    AttackReturnTapped {
        at: Instant,
    },
    BattleActionable,
    AttackButtonTapped {
        at: Instant,
    },
    AttackScreenDetected,
    AttackScreenWaitTimedOut,
    AttackCardsSubmitted {
        at: Instant,
    },
    PostAttackHudWaitStarted {
        at: Instant,
    },
    PostAttackHudResolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BattleFlowTransition {
    pub(crate) previous: BattleFlowState,
    pub(crate) event: BattleFlowEvent,
    pub(crate) next: BattleFlowState,
    pub(crate) accepted: bool,
    pub(crate) battle_load_gate: Option<BattleLoadGate>,
}

pub(crate) fn battle_flow_transition(
    state: BattleFlowState,
    event: BattleFlowEvent,
) -> BattleFlowTransition {
    let mut battle_load_gate = None;
    let next = match (state, event) {
        (_, BattleFlowEvent::QuestStartTapped { source, at }) => {
            let wait = match (state, source) {
                (BattleFlowState::PreBattle, _) => Some(BattleLoadWait::new(at)),
                (
                    BattleFlowState::AwaitingBattleLoad {
                        source: BattleLoadSource::TeamConfirm,
                        mut wait,
                    },
                    BattleLoadSource::TeamConfirm,
                ) => {
                    wait.restart_timers(at);
                    wait.tap_attempts += 1;
                    Some(wait)
                }
                _ => None,
            };
            wait.map(|wait| BattleFlowState::AwaitingBattleLoad { source, wait })
        }
        (
            BattleFlowState::AwaitingBattleLoad { source, wait },
            BattleFlowEvent::BattleLoadObserved {
                screen,
                at,
                timeout_count,
            },
        ) => {
            let (next, gate) = observe_battle_load_wait(source, wait, screen, at, timeout_count);
            battle_load_gate = Some(gate);
            Some(next)
        }
        (
            BattleFlowState::AwaitingBattleLoad { source, mut wait },
            BattleFlowEvent::BattleLoadRetryDeferred,
        ) => {
            wait.team_confirm_polls = 0;
            Some(BattleFlowState::AwaitingBattleLoad { source, wait })
        }
        (
            BattleFlowState::PreBattle
            | BattleFlowState::AwaitingBattleLoad { .. }
            | BattleFlowState::BattleReady
            | BattleFlowState::AwaitingAttackResolution { .. },
            BattleFlowEvent::BattleActionable,
        ) => Some(BattleFlowState::BattleReady),
        (BattleFlowState::BattleReady, BattleFlowEvent::AttackButtonTapped { at }) => {
            Some(BattleFlowState::AwaitingAttackScreen { started_at: at })
        }
        (state, BattleFlowEvent::AttackReturnTapped { at }) => {
            let purpose = match state {
                BattleFlowState::PreBattle => Some(AttackReentry::Takeover),
                BattleFlowState::AwaitingAttackResolution { .. } => Some(AttackReentry::Retry),
                BattleFlowState::ReturningToBattle { purpose, .. } => Some(purpose),
                _ => None,
            };
            purpose.map(|purpose| BattleFlowState::ReturningToBattle {
                purpose,
                started_at: at,
            })
        }
        (
            BattleFlowState::ReturningToBattle { purpose, .. }
            | BattleFlowState::ReopeningAttack { purpose, .. },
            BattleFlowEvent::AttackButtonTapped { at },
        ) => Some(BattleFlowState::ReopeningAttack {
            purpose,
            started_at: at,
        }),
        (
            BattleFlowState::PreBattle
            | BattleFlowState::AwaitingBattleLoad { .. }
            | BattleFlowState::ReopeningAttack { .. }
            | BattleFlowState::BattleReady
            | BattleFlowState::AwaitingAttackScreen { .. },
            BattleFlowEvent::AttackScreenDetected,
        ) => Some(BattleFlowState::AttackScreen),
        (
            BattleFlowState::AwaitingAttackScreen { .. },
            BattleFlowEvent::AttackScreenWaitTimedOut,
        ) => Some(BattleFlowState::BattleReady),
        (BattleFlowState::AttackScreen, BattleFlowEvent::AttackCardsSubmitted { .. }) => {
            Some(BattleFlowState::AwaitingAttackResolution {
                attack_visible_since: None,
            })
        }
        (
            BattleFlowState::AwaitingAttackResolution { .. },
            BattleFlowEvent::PostAttackHudWaitStarted { at },
        )
        | (
            BattleFlowState::AwaitingPostAttackHud { .. },
            BattleFlowEvent::PostAttackHudWaitStarted { at },
        ) => Some(BattleFlowState::AwaitingPostAttackHud { started_at: at }),
        (
            BattleFlowState::AwaitingAttackResolution { .. }
            | BattleFlowState::AwaitingPostAttackHud { .. },
            BattleFlowEvent::PostAttackHudResolved,
        ) => Some(BattleFlowState::BattleReady),
        // Repeated observations from a polling loop are valid self transitions.
        (BattleFlowState::AttackScreen, BattleFlowEvent::AttackScreenDetected) => {
            Some(BattleFlowState::AttackScreen)
        }
        _ => None,
    };

    BattleFlowTransition {
        previous: state,
        event,
        next: next.unwrap_or(state),
        accepted: next.is_some(),
        battle_load_gate,
    }
}

const ANIMATION_SKIP_INTERVAL: Duration = Duration::from_secs(1);
const QUEST_START_RETRY_DELAY: Duration = Duration::from_secs(3);
const QUEST_START_STABLE_POLLS: u32 = 2;
const QUEST_START_MAX_TAP_ATTEMPTS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BattleLoadWait {
    last_start_at: Instant,
    last_skip_at: Instant,
    tap_attempts: u32,
    polls: u32,
    team_confirm_polls: u32,
}

impl BattleLoadWait {
    pub(crate) fn new(at: Instant) -> Self {
        Self {
            last_start_at: at,
            last_skip_at: at,
            tap_attempts: 1,
            polls: 0,
            team_confirm_polls: 0,
        }
    }

    fn restart_timers(&mut self, at: Instant) {
        self.last_start_at = at;
        self.last_skip_at = at;
        self.team_confirm_polls = 0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BattleLoadGate {
    NotWaiting,
    Waiting,
    SkipAnimation,
    RetryStart { attempt: u32 },
    TimedOut,
    StartRetriesExhausted,
}

fn observe_battle_load_wait(
    source: BattleLoadSource,
    mut wait: BattleLoadWait,
    screen: Screen,
    at: Instant,
    timeout_count: u32,
) -> (BattleFlowState, BattleLoadGate) {
    // A support tap can start the fight directly or lead to setup. Let the
    // normal router handle known pages, including team verification.
    match screen {
        Screen::Battle => return (BattleFlowState::BattleReady, BattleLoadGate::NotWaiting),
        Screen::Attack => return (BattleFlowState::AttackScreen, BattleLoadGate::NotWaiting),
        _ if source == BattleLoadSource::SupportSelect && screen != Screen::Unknown => {
            return (BattleFlowState::PreBattle, BattleLoadGate::NotWaiting)
        }
        Screen::APRecovery => return (BattleFlowState::PreBattle, BattleLoadGate::NotWaiting),
        _ => {}
    }

    wait.polls = wait.polls.saturating_add(1);
    wait.team_confirm_polls = if screen == Screen::TeamConfirm
        && at.saturating_duration_since(wait.last_start_at) >= QUEST_START_RETRY_DELAY
    {
        wait.team_confirm_polls.saturating_add(1)
    } else {
        0
    };
    let gate = if wait.polls >= timeout_count {
        BattleLoadGate::TimedOut
    } else if wait.team_confirm_polls >= QUEST_START_STABLE_POLLS {
        if wait.tap_attempts >= QUEST_START_MAX_TAP_ATTEMPTS {
            BattleLoadGate::StartRetriesExhausted
        } else {
            BattleLoadGate::RetryStart {
                attempt: wait.tap_attempts + 1,
            }
        }
    } else if screen == Screen::Unknown
        && at.saturating_duration_since(wait.last_skip_at) >= ANIMATION_SKIP_INTERVAL
    {
        wait.last_skip_at = at;
        BattleLoadGate::SkipAnimation
    } else {
        BattleLoadGate::Waiting
    };
    (BattleFlowState::AwaitingBattleLoad { source, wait }, gate)
}

/// Outcome of merging a fresh `BATTLE m/n` reading into the prior scene
/// state. Returned by [`tick_scene_state`] so the decision logic
/// (advance? lock in? re-execute?) is testable independently of the
/// runner's I/O side effects (taps, sidecar IPC, emitted events).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) struct SceneTick {
    /// New value for `BattleState::last_screen_scene`. Preserves the
    /// prior `Some(prev)` across transient `None` reads.
    pub(crate) last_screen_scene: Option<u32>,
    /// New value for `BattleState::current_scene_index`. Increments
    /// only on an actual `Some(prev) → Some(curr != prev)` transition.
    pub(crate) current_scene_index: usize,
    /// True iff the configured skills for `current_scene_index` should
    /// be executed this iteration. False on every iteration where the
    /// caller has already executed for the same index value, including
    /// when the latest CV read failed and we're sitting on a previously
    /// locked-in scene.
    pub(crate) needs_exec: bool,
}

pub(crate) fn tick_scene_state(
    last_screen_scene: Option<u32>,
    current_scene_index: usize,
    executed_scene_index: Option<usize>,
    scene_m: Option<u32>,
) -> SceneTick {
    // Three update paths for `current_scene_index`:
    //
    // 1. First successful read (no prior `last_screen_scene`): snap the
    //    index to `scene_m - 1` so the runner aligns with whatever
    //    scene the screen is actually on. This handles the user
    //    starting the runner mid-quest (e.g. screen already shows 2/3
    //    on the first poll) — without the snap we would execute
    //    config block 0 for the actual scene 2 and only advance on the
    //    *next* observed transition.
    // 2. Subsequent transition (`prev → curr` with both Some and
    //    different): increment the index by 1, mirroring the on-screen
    //    advance.
    // 3. Anything else (failed read, same `m` re-read, no read yet):
    //    leave the index alone.
    let next_index = match (last_screen_scene, scene_m) {
        (None, Some(curr)) => curr.saturating_sub(1) as usize,
        (Some(prev), Some(curr)) if prev != curr => current_scene_index + 1,
        _ => current_scene_index,
    };
    let next_last = if scene_m.is_some() {
        scene_m
    } else {
        last_screen_scene
    };
    SceneTick {
        last_screen_scene: next_last,
        current_scene_index: next_index,
        needs_exec: executed_scene_index != Some(next_index),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HudReadGate {
    Ready,
    Waiting { started_at: Instant },
    TimedOut,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AttackScreenWaitGate {
    NotWaiting,
    Waiting,
    TimedOut,
}

pub(crate) fn attack_screen_wait_gate(
    wait_started: Option<Instant>,
    now: Instant,
    timeout: Duration,
) -> AttackScreenWaitGate {
    let Some(started_at) = wait_started else {
        return AttackScreenWaitGate::NotWaiting;
    };
    if now.duration_since(started_at) >= timeout {
        AttackScreenWaitGate::TimedOut
    } else {
        AttackScreenWaitGate::Waiting
    }
}

pub(crate) fn post_attack_hud_read_gate(
    advanced_mode: bool,
    attack_returned_after_submit: bool,
    screen_scene: Option<(u32, u32)>,
    wait_started: Option<Instant>,
    now: Instant,
    timeout: Duration,
) -> HudReadGate {
    if advanced_mode || !attack_returned_after_submit || screen_scene.is_some() {
        return HudReadGate::Ready;
    }

    hud_read_wait_gate(wait_started.unwrap_or(now), now, timeout)
}

fn hud_read_wait_gate(started_at: Instant, now: Instant, timeout: Duration) -> HudReadGate {
    if now.duration_since(started_at) >= timeout {
        HudReadGate::TimedOut
    } else {
        HudReadGate::Waiting { started_at }
    }
}
