//! Frame evidence for entering and editing an attack hand.  Navigation and
//! card decisions belong to the runner; CV reports only what it can see.
use super::*;
use crate::runner::feedback::{Observation, StepRetry};
use crate::screen::{AttackBadge, AttackObservation as Frame, AttackSlotKind, SkillCursor};

pub(super) const POLL: Duration = Duration::from_millis(100);
const SPEED_WAIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Slot {
    Card(u32),
    Np(u32),
}

impl From<&Pick> for Slot {
    fn from(p: &Pick) -> Self {
        match p {
            Pick::Card { slot, .. } => Self::Card(*slot),
            Pick::Np { slot, .. } => Self::Np(*slot),
        }
    }
}

impl From<&AttackBadge> for Slot {
    fn from(b: &AttackBadge) -> Self {
        match b.kind {
            AttackSlotKind::Card => Self::Card(b.slot),
            AttackSlotKind::Np => Self::Np(b.slot),
        }
    }
}

impl Frame {
    pub(super) fn selected(&self, slot: Slot) -> bool {
        self.badges.iter().any(|b| Slot::from(b) == slot)
    }

    fn valid_slots(&self) -> bool {
        self.badges.iter().enumerate().all(|(index, badge)| {
            let slot = Slot::from(badge);
            matches!(slot, Slot::Card(0..=4) | Slot::Np(0..=2))
                && !self.badges[..index].iter().any(|b| Slot::from(b) == slot)
        })
    }

    pub(super) fn submitted(&self) -> bool {
        self.played_cards || (self.badges.len() == 3 && self.valid_slots())
    }

    pub(super) fn submitted_nps(&self) -> Option<Vec<usize>> {
        (self.badges.len() == 3 && self.valid_slots()).then(|| self.selected_nps())
    }

    fn selected_nps(&self) -> Vec<usize> {
        (0..3)
            .filter(|&i| self.selected(Slot::Np(i as u32)))
            .collect()
    }

    /// The chain or next wave can be the first evidence of submission.
    /// Only the last confirmed pair and its final pick belong to this hand.
    pub(super) fn nps_after_last_pick(&self, slot: Slot) -> Option<Vec<usize>> {
        if self.badges.len() != 2 || self.selected(slot) {
            return None;
        }
        let mut slots = self.selected_nps();
        if let Slot::Np(index @ 0..=2) = slot {
            slots.push(index as usize);
        }
        Some(slots)
    }

    fn animating(&self) -> bool {
        self.badges.iter().any(|b| b.expanding)
    }

    pub(super) fn editable(&self) -> bool {
        self.return_visible
            && self.upright
            && self.dialog == Some(false)
            && self.badges.len() < 3
            && self.valid_slots()
            && !self.animating()
            && !self.submitted()
    }

    // CV reports slots in scan order, which says nothing about tap order.
    // Preserve the game's existing choices and continue from the unmarked slots.
    pub(super) fn retains_selection(&self, before: &Frame) -> bool {
        before.badges.iter().all(|b| self.selected(Slot::from(b)))
    }

    pub(super) fn same_selection(&self, other: &Frame) -> bool {
        self.badges.len() == other.badges.len() && self.retains_selection(other)
    }

    pub(super) fn lost_mark_on_unchanged_art(&self, before: &Frame) -> bool {
        before.badges.iter().any(|b| {
            let slot = Slot::from(b);
            !self.selected(slot) && self.same_slot(before, slot)
        })
    }

    pub(super) fn same_hand(&self, other: &Frame) -> bool {
        !self.hand.is_empty()
            && self.hand.len() == other.hand.len()
            && self
                .hand
                .iter()
                .zip(&other.hand)
                .map(|(a, b)| a.abs_diff(*b) as usize)
                .sum::<usize>()
                <= 8 * self.hand.len()
    }

    fn same_slot(&self, before: &Self, target: Slot) -> bool {
        let (a, b, slot, stride, len) = match target {
            Slot::Card(i) => (&self.hand, &before.hand, i as usize, 20, 4),
            Slot::Np(i) => (&self.np_faces, &before.np_faces, i as usize, 18, 6),
        };
        a.len() == b.len()
            && a.len() >= stride
            && slot < stride / len
            && a.chunks_exact(stride)
                .zip(b.chunks_exact(stride))
                .all(|(a, b)| {
                    let at = slot * len;
                    a[at..at + len]
                        .iter()
                        .zip(&b[at..at + len])
                        .map(|(x, y)| x.abs_diff(*y) as usize)
                        .sum::<usize>()
                        <= 10 * len
                })
    }

    fn dealt_after(&self, prev: &Self, elapsed: Duration) -> bool {
        same_editable_command_hand(prev, self)
            && (elapsed >= Duration::from_secs(1)
                || (!self.revealing
                    && !prev.revealing
                    && (0..3).all(|i| self.same_slot(prev, Slot::Np(i)))))
    }

    fn left_hand(&self) -> bool {
        !self.upright
            && !self.return_visible
            && self.badges.is_empty()
            && self.dialog == Some(false)
            && self.battle_dialog == Some(false)
            && self.attack == Some(false)
            && self.menu == Some(false)
            && self.speed_one != Some(true)
            && self.speed_two != Some(true)
    }

    fn entering(&self) -> Observation {
        if self.submitted() || self.return_visible {
            Observation::Complete
        } else if self.battle_dialog == Some(true) || self.dialog == Some(true) {
            Observation::Unexpected
        } else if self.menu == Some(false)
            || self.attack == Some(false)
            || self.upright
            || self.speed_one == Some(true)
            || self.speed_two == Some(true)
        {
            // Cards and speed arrows can linger after the return button is gone.
            // Suppress a repeat Attack tap without declaring the hand open.
            Observation::Progressing
        } else if self.attack == Some(true)
            && self.menu == Some(true)
            && self.battle_dialog == Some(false)
            && self.dialog == Some(false)
        {
            Observation::Unchanged
        } else {
            Observation::Unknown
        }
    }

    fn speed(&self) -> Observation {
        if self.submitted() || self.dialog == Some(true) {
            Observation::Unexpected
        } else if self.speed_two == Some(true) {
            Observation::Complete
        } else if self.editable() && self.speed_one == Some(true) && self.speed_two == Some(false) {
            Observation::Unchanged
        } else {
            Observation::Unknown
        }
    }

    /// A vanished badge or newly selected slot invalidates the
    /// previous retry baseline even when the card controls are still visible.
    pub(super) fn after_pick(&self, before: &Frame, slot: Slot) -> Observation {
        if self.submitted() || self.selected(slot) {
            Observation::Complete
        } else if self.dialog == Some(true) || !self.same_selection(before) {
            Observation::Unexpected
        } else if !self.return_visible || self.animating() {
            Observation::Progressing
        } else if self.editable()
            && self.same_hand(before)
            && !self.revealing
            && self.same_slot(before, slot)
        {
            Observation::Unchanged
        } else {
            Observation::Unknown
        }
    }
}

impl AttackTurn {
    pub(super) fn from_tap(frame: &Frame) -> Option<Self> {
        Some(Self {
            tap: frame.frame.clone()?,
            scene: frame.scene?,
            turn: frame.turn?,
            dealt: None,
        })
    }

    pub(super) fn bind(mut self, hand: &Frame) -> Option<Self> {
        let cursor = hand.frame.as_ref()?;
        if self.dealt.is_some()
            || cursor.stream_id != self.tap.stream_id
            || cursor.frame_id <= self.tap.frame_id
        {
            return None;
        }
        self.dealt = Some(hand.clone());
        Some(self)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Presentation {
    Wait,
    SwitchSpeed,
    RetrySpeed,
    Ready,
    Submitted,
    TimedOut,
}

#[derive(Default)]
struct Deal {
    previous: Option<Frame>,
    speed: Option<(StepRetry, Duration)>,
}

impl Deal {
    fn observe(&mut self, frame: Option<Frame>, elapsed: Duration) -> Presentation {
        use Presentation::*;
        if frame.as_ref().is_some_and(Frame::submitted) {
            self.previous = frame;
            return Submitted;
        }
        if elapsed >= SKILL_WAIT_TIMEOUT {
            return TimedOut;
        }
        let prior = std::mem::replace(&mut self.previous, frame);
        let Some(f) = self.previous.as_ref() else {
            if let Some((retry, _)) = &mut self.speed {
                retry.missing()
            }
            return Wait;
        };
        let ready = prior.as_ref().is_some_and(|p| f.dealt_after(p, elapsed));
        let state = f.speed();
        if ready
            && (state == Observation::Complete
                || !f.badges.is_empty()
                || elapsed >= SPEED_WAIT
                || (state == Observation::Unknown
                    && self.speed.is_none()
                    && elapsed >= ACTION_DELAY))
        {
            return Ready;
        }
        let stable_one = ready
            && state == Observation::Unchanged
            && prior.is_some_and(|p| p.speed() == Observation::Unchanged);
        if let Some((retry, started)) = &mut self.speed {
            let feedback = if !stable_one && state == Observation::Unchanged {
                Observation::Unknown
            } else {
                state
            };
            if retry.due(
                feedback,
                f.frame.as_ref(),
                elapsed.saturating_sub(*started),
                SKILL_ACTIVATION_START_TIMEOUT,
            ) {
                return RetrySpeed;
            }
        } else if stable_one {
            self.speed = Some((StepRetry::new(f.frame.as_ref()), elapsed));
            return SwitchSpeed;
        }
        Wait
    }
}

/// A batch interlude started on Attack has to return to the battle HUD.
/// The outer loop owns the deadline, so keep this input across its polls.
#[derive(Default)]
pub(in crate::runner) enum TakeoverReturn {
    #[default]
    Waiting,
    Sent {
        before: Box<Frame>,
        retry: StepRetry,
        sent_at: Instant,
    },
    Done,
}

impl TakeoverReturn {
    pub(in crate::runner) fn missing(&mut self) {
        if let Self::Sent { retry, .. } = self {
            retry.missing();
        }
    }

    fn should_tap(&mut self, frame: Option<Frame>, now: Instant) -> bool {
        let Some(f) = frame.filter(|f| f.frame.is_some()) else {
            self.missing();
            return false;
        };
        match self {
            Self::Waiting if f.submitted() => {
                *self = Self::Done;
                false
            }
            Self::Waiting if f.editable() => {
                *self = Self::Sent {
                    retry: StepRetry::new(f.frame.as_ref()),
                    before: Box::new(f),
                    sent_at: now,
                };
                true
            }
            Self::Sent {
                before,
                retry,
                sent_at,
            } => {
                let state = if f.submitted()
                    || !f.return_visible
                    || !f.upright
                    || !f.same_selection(before)
                    || !f.same_hand(before)
                    || f.dialog == Some(true)
                    || f.animating()
                {
                    Observation::Unexpected
                } else if f.editable() {
                    Observation::Unchanged
                } else {
                    Observation::Unknown
                };
                let due = retry.due(
                    state,
                    f.frame.as_ref(),
                    now.saturating_duration_since(*sent_at),
                    ATTACK_SCREEN_WAIT_TIMEOUT,
                );
                if due || retry.cursor().is_none() {
                    *self = Self::Done;
                }
                due
            }
            _ => false,
        }
    }
}

impl Runner {
    pub(super) fn attack_observation(
        &mut self,
        after: Option<&SkillCursor>,
        battle: bool,
    ) -> AutomationResult<Option<Frame>> {
        self.attack_snapshot(after, battle, false)
    }

    pub(super) fn attack_snapshot(
        &mut self,
        after: Option<&SkillCursor>,
        battle: bool,
        check_exit: bool,
    ) -> AutomationResult<Option<Frame>> {
        let frame = self
            .sidecar()
            .probe_attack_frame(after, battle, BATTLE_SCENE_REGION, check_exit)
            .recoverable()?
            .ok();
        Ok(frame.filter(|f| {
            f.frame.as_ref().is_some_and(|c| {
                after.is_none_or(|a| a.stream_id != c.stream_id || c.frame_id > a.frame_id)
            })
        }))
    }

    /// Only the original unobstructed battle controls can authorize another
    /// attack tap. Once an entrance animation starts never treat it as a miss.
    pub(in crate::runner) fn enter_attack(&mut self) -> AutomationResult<bool> {
        let start = Instant::now();
        let mut cursor = None;
        let mut retry: Option<(StepRetry, Instant)> = None;
        let mut turn = None;
        let mut leaving = false;
        while !self.is_cancelled() && start.elapsed() < SKILL_WAIT_TIMEOUT {
            let frame = self.attack_observation(cursor.as_ref(), true)?;
            let state = frame.as_ref().map_or(Observation::Unknown, Frame::entering);
            if let Some(f) = &frame {
                cursor = f.frame.clone();
            }
            if self.is_cancelled() || start.elapsed() >= SKILL_WAIT_TIMEOUT {
                break;
            }
            if state == Observation::Complete {
                self.transition_battle_flow(BattleFlowEvent::AttackScreenDetected);
                // A direct takeover never had an Attack tap of our own.
                self.battle.attack_turn = turn;
                return Ok(true);
            }
            if let Some((step, at)) = &mut retry {
                if step.due(
                    state,
                    cursor.as_ref(),
                    at.elapsed(),
                    ATTACK_SCREEN_WAIT_TIMEOUT,
                ) {
                    self.emit_warn("Battle", "确认仍在原战斗界面，仅补点一次攻击");
                    if self.is_cancelled() || !self.tap_at("Battle", ATTACK_BUTTON) {
                        return Ok(false);
                    }
                    turn = frame.as_ref().and_then(AttackTurn::from_tap);
                }
            } else if state == Observation::Progressing {
                leaving = true;
            } else if state == Observation::Unchanged && !leaving {
                if !self.tap_at("Battle", ATTACK_BUTTON) {
                    return Ok(false);
                }
                let at = Instant::now();
                turn = frame.as_ref().and_then(AttackTurn::from_tap);
                self.transition_battle_flow(BattleFlowEvent::AttackButtonTapped { at });
                retry = Some((StepRetry::new(cursor.as_ref()), at));
            }
            thread::sleep(POLL);
        }
        if !self.is_cancelled() {
            self.fail_action(
                "Battle",
                "等待进入选卡",
                format!(
                    "未确认进入牌面，已点击={}，已补点={}",
                    retry.is_some(),
                    retry.is_some_and(|(r, _)| r.retried())
                ),
            );
        }
        Ok(false)
    }

    pub(super) fn ensure_battle_speed_level_two(&mut self) -> AutomationResult<bool> {
        Ok(self.wait_for_dealt_hand()?.is_some())
    }

    /// The optional speed switch and required dealing observations have
    /// separate budgets. Taking over a ready partial hand never toggles speed.
    pub(super) fn wait_for_dealt_hand(&mut self) -> AutomationResult<Option<Frame>> {
        let mut deal = Deal::default();
        let turn = self.battle.attack_turn.take();
        let started = Instant::now();
        let mut cursor = None;
        while !self.is_cancelled() {
            let frame = self.attack_observation(cursor.as_ref(), false)?;
            if let Some(f) = &frame {
                cursor = f.frame.clone();
            }
            let action = deal.observe(frame, started.elapsed());
            match action {
                Presentation::Ready => {
                    if let Some(hand) = &deal.previous {
                        self.battle.attack_turn = turn.and_then(|t| t.bind(hand));
                    }
                    return Ok(deal.previous.filter(|_| !self.is_cancelled()));
                }
                Presentation::Submitted => {
                    self.mark_hand_submitted(
                        &[],
                        deal.previous.as_ref().and_then(Frame::submitted_nps),
                    );
                    return Ok(None);
                }
                Presentation::SwitchSpeed | Presentation::RetrySpeed => {
                    self.emit(
                        "Attack",
                        if action == Presentation::SwitchSpeed {
                            "切换二倍速"
                        } else {
                            "仍为一倍速，仅补点一次倍速"
                        },
                    );
                    if self.is_cancelled() || !self.tap_at("Attack", ATTACK_SCREEN_SPEED_BUTTON) {
                        return Ok(None);
                    }
                }
                Presentation::TimedOut => {
                    if !self.is_cancelled() {
                        self.fail_action(
                            "Attack",
                            "等待发牌",
                            format!(
                                "未确认手牌可操作，弹框={:?}，倍速已补点={}",
                                deal.previous.as_ref().and_then(|f| f.dialog),
                                deal.speed.is_some_and(|(r, _)| r.retried())
                            ),
                        );
                    }
                    return Ok(None);
                }
                Presentation::Wait => {}
            }
            thread::sleep(POLL);
        }
        Ok(None)
    }

    pub(in crate::runner) fn return_for_interlude(
        &mut self,
        pending: &mut TakeoverReturn,
    ) -> AutomationResult<()> {
        let after = match pending {
            TakeoverReturn::Waiting => None,
            TakeoverReturn::Sent { retry, .. } => retry.cursor(),
            TakeoverReturn::Done => return Ok(()),
        };
        let frame = self.attack_observation(after, false)?;
        if !pending.should_tap(frame, Instant::now()) {
            return Ok(());
        }
        if matches!(pending, TakeoverReturn::Done) {
            self.emit_warn("Attack", "确认仍是同一手牌，补点一次返回");
        }
        if !self.is_cancelled() && self.tap_at("Attack", ATTACK_SCREEN_RETURN) {
            if let TakeoverReturn::Sent { sent_at, .. } = pending {
                *sent_at = Instant::now();
            }
        }
        Ok(())
    }

    pub(in crate::runner) fn can_skip_after_submission(&mut self) -> AutomationResult<bool> {
        Ok(self
            .attack_observation(None, true)?
            .is_some_and(|f| f.left_hand()))
    }

    pub(super) fn mark_hand_submitted(&mut self, picks: &[Pick], np_slots: Option<Vec<usize>>) {
        let transition = self
            .transition_battle_flow(BattleFlowEvent::AttackCardsSubmitted { at: Instant::now() });
        if !transition.accepted {
            return;
        }
        if !self.advanced_mode {
            self.battle
                .record_normal_submission(&self.scenes, picks, np_slots);
        }
        #[cfg(dev)]
        self.battle_trace.record_submission(picks);
        self.battle.scene_config_used = false;
    }
}
#[cfg(test)]
pub(super) fn ready_hand(id: u64, slots: &[Slot]) -> Frame {
    Frame {
        frame: Some(SkillCursor {
            stream_id: "hand".into(),
            frame_id: id,
            decoded_at_ms: Some(id * 100),
        }),
        upright: true,
        return_visible: true,
        dialog: Some(false),
        hand: vec![93; 60],
        np_faces: vec![70; 18],
        speed_one: Some(false),
        speed_two: Some(true),
        badges: slots
            .iter()
            .map(|slot| {
                let (kind, slot) = match slot {
                    Slot::Card(i) => (AttackSlotKind::Card, *i),
                    Slot::Np(i) => (AttackSlotKind::Np, *i),
                };
                AttackBadge {
                    kind,
                    slot,
                    expanding: false,
                }
            })
            .collect(),
        ..Frame::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Presentation::*;

    #[test]
    fn fading_attack_button_and_dialog_invalidate_an_entry_retry() {
        let start = Frame {
            menu: Some(true),
            attack: Some(true),
            dialog: Some(false),
            battle_dialog: Some(false),
            frame: ready_hand(1, &[]).frame,
            ..Frame::default()
        };
        assert_eq!(start.entering(), Observation::Unchanged);
        for f in [
            Frame {
                menu: Some(false),
                ..start.clone()
            },
            Frame {
                attack: Some(false),
                ..start.clone()
            },
            Frame {
                battle_dialog: Some(true),
                ..start.clone()
            },
            Frame {
                played_cards: true,
                ..start.clone()
            },
            Frame {
                speed_two: Some(true),
                ..start.clone()
            },
            ready_hand(2, &[Slot::Np(0)]),
        ] {
            let mut gate = StepRetry::new(start.frame.as_ref());
            assert_ne!(f.entering(), Observation::Unchanged);
            assert!(!gate.due(
                f.entering(),
                ready_hand(2, &[]).frame.as_ref(),
                Duration::ZERO,
                ATTACK_SCREEN_WAIT_TIMEOUT
            ));
            for id in 3..6 {
                assert!(!gate.due(
                    start.entering(),
                    ready_hand(id, &[]).frame.as_ref(),
                    ATTACK_SCREEN_WAIT_TIMEOUT,
                    ATTACK_SCREEN_WAIT_TIMEOUT
                ));
            }
        }
    }

    #[test]
    fn entry_uses_return_instead_of_lingering_speed_or_cards() {
        let mut frame = ready_hand(1, &[]);
        frame.return_visible = false;
        assert_eq!(frame.entering(), Observation::Progressing);
        frame.upright = false;
        assert_eq!(frame.entering(), Observation::Progressing);
        frame.speed_one = None;
        frame.speed_two = None;
        frame.return_visible = true;
        assert_eq!(frame.entering(), Observation::Complete);
        assert!(!frame.editable());
    }

    #[test]
    fn takeover_can_return_with_partial_picks_but_not_through_a_dialog_or_submission() {
        let mut frame = ready_hand(1, &[Slot::Card(0), Slot::Card(1)]);
        frame.speed_one = None;
        frame.speed_two = None;
        assert!(frame.editable());
        frame.dialog = Some(true);
        assert!(frame.return_visible && !frame.editable());
        frame.dialog = Some(false);
        frame.badges = ready_hand(2, &[Slot::Card(0), Slot::Card(1), Slot::Card(2)]).badges;
        assert!(frame.return_visible && !frame.editable());
    }

    #[test]
    fn interlude_return_retries_once_only_after_two_fresh_unchanged_frames() {
        let mut pending = TakeoverReturn::default();
        let start = Instant::now();
        let late = start + ATTACK_SCREEN_WAIT_TIMEOUT;
        let hand = |i| Some(ready_hand(i, &[Slot::Card(1)]));
        assert!(pending.should_tap(hand(1), start));
        assert!(!pending.should_tap(hand(2), start + POLL));
        assert!(!pending.should_tap(hand(3), start + POLL * 2));
        for _ in 0..5 {
            assert!(!pending.should_tap(hand(3), late));
        }
        assert!(!pending.should_tap(hand(4), late));
        pending.missing();
        assert!(!pending.should_tap(hand(5), late));
        assert!(pending.should_tap(hand(6), late + POLL));
        for id in 7..12 {
            assert!(!pending.should_tap(hand(id), late + ATTACK_SCREEN_WAIT_TIMEOUT));
        }
    }

    #[test]
    fn interlude_return_retires_on_submission_change_dialog_or_reconnect() {
        let start = Instant::now();
        let late = start + ATTACK_SCREEN_WAIT_TIMEOUT;
        let hand = |i| Some(ready_hand(i, &[]));
        let mut reconnected = ready_hand(2, &[]);
        reconnected.frame.as_mut().unwrap().stream_id = "other".into();
        let submitted = ready_hand(2, &[Slot::Card(0), Slot::Card(1), Slot::Card(2)]);
        let mut pending = TakeoverReturn::default();
        assert!(!pending.should_tap(Some(submitted.clone()), start));
        assert!(!pending.should_tap(hand(3), late));
        for progress in [
            submitted,
            ready_hand(2, &[Slot::Card(0)]),
            Frame {
                dialog: Some(true),
                ..ready_hand(2, &[])
            },
            Frame {
                return_visible: false,
                ..ready_hand(2, &[])
            },
            Frame {
                hand: vec![30; 60],
                ..ready_hand(2, &[])
            },
            reconnected,
        ] {
            let mut pending = TakeoverReturn::default();
            assert!(pending.should_tap(hand(1), start));
            assert!(!pending.should_tap(Some(progress), late));
            for id in 3..6 {
                assert!(!pending.should_tap(hand(id), late + POLL));
            }
        }
    }

    #[test]
    fn speed_and_suits_are_not_a_dealt_hand() {
        let mut deal = Deal::default();
        for (i, frame) in [
            Frame {
                upright: false,
                ..ready_hand(1, &[])
            },
            Frame {
                revealing: true,
                ..ready_hand(2, &[])
            },
            ready_hand(3, &[]),
            Frame {
                np_faces: vec![120; 18],
                ..ready_hand(4, &[])
            },
            ready_hand(5, &[]),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(deal.observe(Some(frame), POLL * i as u32), Wait);
        }
        assert_eq!(deal.observe(Some(ready_hand(6, &[])), POLL * 5), Ready);
    }

    #[test]
    fn switch_once_retry_once_and_never_switch_partial_or_fast_hands() {
        let slow = |i| Frame {
            speed_one: Some(true),
            speed_two: Some(false),
            ..ready_hand(i, &[])
        };
        let mut deal = Deal::default();
        for (i, ms, expected) in [
            (1, 0, Wait),
            (2, 100, SwitchSpeed),
            (3, 2000, Wait),
            (4, 2100, RetrySpeed),
            (5, 3300, Wait),
            (6, 4500, Wait),
            (7, 5000, Ready),
        ] {
            assert_eq!(
                deal.observe(Some(slow(i)), Duration::from_millis(ms)),
                expected
            );
        }
        for mode in [Some(false), None, Some(true)] {
            let mut deal = Deal::default();
            for id in [1, 2] {
                let mut f = ready_hand(id, &[]);
                if mode == Some(false) {
                    f = slow(id);
                    f.badges = ready_hand(id, &[Slot::Np(1)]).badges;
                } else if mode.is_none() {
                    f.speed_one = None;
                    f.speed_two = None;
                }
                assert_eq!(
                    deal.observe(Some(f), ACTION_DELAY),
                    if id == 2 { Ready } else { Wait }
                );
            }
        }
    }

    #[test]
    fn persistent_dialog_and_missing_frames_are_bounded() {
        let mut deal = Deal::default();
        let dialog = Frame {
            dialog: Some(true),
            np_unavailable: true,
            ..ready_hand(1, &[])
        };
        assert_eq!(deal.observe(Some(dialog), Duration::ZERO), Wait);
        assert_eq!(deal.observe(None, SKILL_WAIT_TIMEOUT), TimedOut);
        assert_eq!(
            deal.observe(
                Some(ready_hand(
                    3,
                    &[Slot::Card(1), Slot::Card(2), Slot::Card(3)]
                )),
                SKILL_WAIT_TIMEOUT
            ),
            Submitted
        );
    }

    #[test]
    fn submission_is_not_permission_to_tap_through_a_lingering_card_screen() {
        let playing = Frame {
            played_cards: true,
            dialog: Some(false),
            battle_dialog: Some(false),
            attack: Some(false),
            menu: Some(false),
            ..Frame::default()
        };
        assert!(playing.left_hand() && playing.submitted());
        assert!(!Frame::default().left_hand());
        assert!(!Frame {
            speed_two: Some(true),
            ..playing.clone()
        }
        .left_hand());
        assert!(!Frame {
            attack: Some(true),
            ..playing
        }
        .left_hand());
        let last = ready_hand(4, &[Slot::Card(0), Slot::Card(1), Slot::Card(2)]);
        assert!(last.submitted() && !last.editable() && !last.left_hand());
    }
}
