//! One pinned-support selection. The reference belongs to the battle plan,
//! while movement, frame evidence and refresh limits belong to this search.
use super::pinned_pause::SearchIssue;
use super::*;
use crate::pinned_support::PinnedSupport;
use crate::screen::pinned_match::{Frame, Row, Scrollbar};

mod runtime;
#[cfg(test)]
mod tests;

const OBSERVE_INTERVAL: Duration = Duration::from_millis(100);
const POSITION_TOLERANCE: f64 = 0.006;
const SCORE_MARGIN: f64 = 0.05;

fn passes(row: &Row, margin: f64) -> bool {
    [
        (row.master_score, 0.88),
        (row.portrait_score, 0.90),
        (row.name_score, 0.80),
        (row.np_score, 0.80),
    ]
    .into_iter()
    .all(|(score, minimum)| score.is_some_and(|s| (minimum - margin..=1.0).contains(&s)))
}

fn unique_target(frame: &Frame) -> Option<&Row> {
    // A very similar runner-up even just below a threshold prevents a tap.
    // Independent gates keep the same portrait from masking a different name.
    let mut plausible = frame.rows.iter().filter(|row| passes(row, SCORE_MARGIN));
    let target = plausible.next()?;
    let a = target.anchor;
    (plausible.next().is_none()
        && passes(target, 0.0)
        && a.w > 0.0
        && a.h > 0.0
        && a.x >= 0.79
        && a.x + a.w <= 1.0
        && a.y >= 0.23
        && a.y + a.h <= 1.0)
        .then_some(target)
}

fn same_signature(a: &Row, b: &Row) -> bool {
    // Two 16x8 grayscale patches. These are for tracking scroll position,
    // never a substitute for the full-resolution scores.
    a.signature.len() == 256
        && b.signature.len() == 256
        && a.signature
            .chunks_exact(128)
            .zip(b.signature.chunks_exact(128))
            .all(|(a, b)| {
                a.iter()
                    .zip(b)
                    .map(|(&x, &y)| u32::from(x.abs_diff(y)))
                    .sum::<u32>()
                    <= 8 * 128
            })
}

fn same_position(a: &Row, b: &Row) -> bool {
    (a.anchor.y - b.anchor.y).abs() <= POSITION_TOLERANCE
        && (a.anchor.x - b.anchor.x).abs() <= POSITION_TOLERANCE
}

fn same_view(a: &Frame, b: &Frame) -> bool {
    a.rows.len() == b.rows.len()
        && a.rows.iter().zip(&b.rows).all(|(a, b)| {
            same_position(a, b)
                && ((a.signature.is_empty() && b.signature.is_empty()) || same_signature(a, b))
        })
}

#[derive(PartialEq, Eq, Debug)]
enum Position {
    Top,
    Middle,
    Bottom,
    Missing,
    Uncertain,
}

fn position(bar: Scrollbar) -> Position {
    match (bar.thumb_start, bar.thumb_end) {
        (None, None) if !bar.at_top && !bar.at_bottom => Position::Missing,
        (Some(a), Some(b)) if (a.x - b.x).abs() <= 0.015 && a.y < b.y => {
            match (bar.at_top, bar.at_bottom) {
                (true, false) if a.y <= 0.29 => Position::Top,
                (false, true) if b.y >= 0.90 => Position::Bottom,
                (false, false) => Position::Middle,
                _ => Position::Uncertain,
            }
        }
        _ => Position::Uncertain,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Scanning,
    Cooling,
    RefreshRequested,
    Confirming,
    Confirmed,
}

#[derive(Debug, Clone, Copy)]
enum Action {
    Wait,
    Scroll,
    Select(Point),
    Notify,
    Refresh,
    Confirm,
    Pause(SearchIssue),
}

// Unlike the sidecar cursor, the resume baseline survives a missed frame.
enum ConfirmationRecheck {
    Ready,
    AwaitingFrame,
    After { stream_id: String, frame_id: u64 },
}

impl ConfirmationRecheck {
    fn observe(&mut self, frame: &Frame) {
        match self {
            Self::Ready => {}
            Self::After {
                stream_id,
                frame_id,
            } if *stream_id == frame.stream_id => {
                if frame.frame_id > *frame_id {
                    *self = Self::Ready;
                }
            }
            _ => {
                *self = Self::After {
                    stream_id: frame.stream_id.clone(),
                    frame_id: frame.frame_id,
                };
            }
        }
    }
}

struct Search {
    phase: Phase,
    progress_at: Instant,
    previous: Option<Frame>,
    confirmation_recheck: ConfirmationRecheck,
    swiped: bool,
    stationary: bool,
    saw_scrollbar: bool,
    reminded: bool,
    refresh_count: u32,
}

impl Search {
    fn new(now: Instant) -> Self {
        Self {
            phase: Phase::Scanning,
            progress_at: now,
            previous: None,
            confirmation_recheck: ConfirmationRecheck::Ready,
            swiped: false,
            stationary: false,
            saw_scrollbar: false,
            reminded: false,
            refresh_count: 0,
        }
    }

    fn change_phase(&mut self, phase: Phase, now: Instant) {
        self.phase = phase;
        self.progress_at = now;
        self.swiped = false;
        self.stationary = false;
    }

    fn resume_after_manual_pause(&mut self) {
        if matches!(self.phase, Phase::Scanning | Phase::Cooling) {
            self.previous = None;
            self.swiped = false;
            self.stationary = false;
        } else if matches!(self.phase, Phase::RefreshRequested | Phase::Confirming) {
            // The first snapshot may be the one discarded during the pause.
            self.previous = None;
            self.confirmation_recheck = ConfirmationRecheck::AwaitingFrame;
        }
    }

    fn observe(&mut self, frame: Option<Frame>, now: Instant) -> Action {
        let elapsed = now.duration_since(self.progress_at);
        let Some(frame) = frame.filter(|f| !f.stream_id.is_empty()) else {
            // Retry without a cursor in case the stream was replaced.
            self.previous = None;
            self.reset_scroll();
            return self.wait_or_pause(elapsed);
        };
        if let Some(last) = &self.previous {
            if last.stream_id != frame.stream_id {
                self.previous = None;
                self.reset_scroll();
            } else if frame.frame_id <= last.frame_id {
                return self.wait_or_pause(elapsed);
            }
        }
        let action = self.observe_fresh(&frame, now, elapsed);
        self.previous = Some(frame);
        action
    }

    fn wait_or_pause(&self, elapsed: Duration) -> Action {
        let (deadline, issue) = match self.phase {
            Phase::Cooling => (SUPPORT_REFRESH_AVAILABLE_TIMEOUT, SearchIssue::Cooldown),
            Phase::RefreshRequested | Phase::Confirming | Phase::Confirmed => (
                SUPPORT_REFRESH_DIALOG_DISMISS_TIMEOUT,
                SearchIssue::Confirmation,
            ),
            Phase::Scanning => (SUPPORT_REFRESH_AVAILABLE_TIMEOUT, SearchIssue::Unreadable),
        };
        if elapsed >= deadline {
            Action::Pause(issue)
        } else {
            Action::Wait
        }
    }

    fn reset_scroll(&mut self) {
        // Invalidate a pending refresh without resetting the search budget.
        if self.phase == Phase::Cooling {
            self.phase = Phase::Scanning;
        }
        self.swiped = false;
        self.stationary = false;
        self.saw_scrollbar = false;
    }

    fn observe_fresh(&mut self, frame: &Frame, now: Instant, elapsed: Duration) -> Action {
        self.confirmation_recheck.observe(frame);
        let dialog = frame.refresh_confirm || frame.screen == "SupportRefreshConfirm";
        // A cached dialog can start the settle timer, but only a newer frame
        // can authorize a tap or a return to scanning.
        if dialog && self.phase == Phase::RefreshRequested {
            self.change_phase(Phase::Confirming, now);
            return Action::Wait;
        }
        if !matches!(self.confirmation_recheck, ConfirmationRecheck::Ready) {
            return self.wait_or_pause(elapsed);
        }
        if dialog {
            if self.phase == Phase::Confirming && elapsed >= SUPPORT_REFRESH_DIALOG_CONFIRM_SETTLE {
                self.change_phase(Phase::Confirmed, now);
                return Action::Confirm;
            }
            return self.wait_or_pause(elapsed);
        }
        if frame.screen != "SupportSelect"
            || !frame.rows.iter().any(|r| {
                r.signature.len() == 256
                    && r.master_score.is_some()
                    && r.portrait_score.is_some()
                    && r.name_score.is_some()
                    && r.np_score.is_some()
            })
        {
            return self.wait_or_pause(elapsed);
        }
        if matches!(
            self.phase,
            Phase::RefreshRequested | Phase::Confirming | Phase::Confirmed
        ) {
            let wait = if self.phase == Phase::Confirmed {
                SUPPORT_REFRESH_DIALOG_POLL
            } else {
                SUPPORT_REFRESH_DIALOG_APPEAR_TIMEOUT + SUPPORT_REFRESH_SETTLE
            };
            if elapsed >= wait {
                self.change_phase(Phase::Scanning, now);
                self.saw_scrollbar = false;
            }
            return Action::Wait;
        }

        let Some(last) = &self.previous else {
            return self.wait_or_pause(elapsed);
        };
        if last.screen != "SupportSelect" || last.refresh_confirm || !same_view(last, frame) {
            // The ordinary support swipe may move past every visible row.
            // Count progress once per swipe, then wait for a stable view even
            // when the movement spans several frames.
            if self.swiped {
                self.change_phase(Phase::Scanning, now);
                return Action::Wait;
            }
            if self.phase == Phase::Cooling {
                self.reset_scroll();
            }
            return self.wait_or_pause(elapsed);
        }

        if let Some(row) = unique_target(frame) {
            if unique_target(last)
                .is_some_and(|prev| same_position(prev, row) && same_signature(prev, row))
            {
                return Action::Select(support_anchor_tap_point(row.anchor));
            }
            return self.wait_or_pause(elapsed);
        }
        if unique_target(last).is_some() {
            return self.wait_or_pause(elapsed);
        }

        let here = position(frame.scrollbar);
        if matches!(here, Position::Top | Position::Middle | Position::Bottom) {
            self.saw_scrollbar = true;
        }
        if here == Position::Uncertain
            || here != position(last.scrollbar)
            || (here == Position::Missing && self.saw_scrollbar)
        {
            return self.wait_or_pause(elapsed);
        }
        if self.phase == Phase::Cooling {
            if !matches!(here, Position::Bottom | Position::Missing) {
                self.reset_scroll();
                return Action::Wait;
            }
            if frame.refresh_available && last.refresh_available {
                self.change_phase(Phase::RefreshRequested, now);
                return Action::Refresh;
            }
            return self.wait_or_pause(elapsed);
        }

        if elapsed >= SUPPORT_REFRESH_AVAILABLE_TIMEOUT {
            return Action::Pause(SearchIssue::Unreadable);
        }
        // A short list without a thumb must stay still after scrolling.
        if self.swiped && !self.stationary {
            self.stationary = true;
            return Action::Wait;
        }
        if here == Position::Bottom || (here == Position::Missing && self.stationary) {
            if self.refresh_count >= SUPPORT_MAX_REFRESHES {
                return Action::Pause(SearchIssue::Exhausted);
            }
            self.change_phase(Phase::Cooling, now);
            if !self.reminded {
                self.reminded = true;
                return Action::Notify;
            }
            return Action::Wait;
        }
        self.stationary = false;
        self.swiped = true;
        Action::Scroll
    }
}
