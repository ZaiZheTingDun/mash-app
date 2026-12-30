//! Screen probes and classification for startup, confirmation and results.

use super::FriendPointSummonRunner;
use crate::automation_error::{AutomationResult, AutomationResultExt};
use crate::screen::{ElementMatch, Point, SidecarClient};
use std::path::Path;
use std::sync::Arc;

const SCREEN_NAME: &str = "FriendPointSummon";
const MAIN_ELEMENT: &str = "text_grand_summon_friends_point";
const CONFIRMATION_ELEMENT: &str = "dialog_grand_summon_friends_point_confirmation";
pub(super) const SUMMON_100_ELEMENT: &str = "button_grand_summon_friends_point_100";
pub(super) const CONTINUE_100_ELEMENT: &str = "button_grand_summon_friends_point_continue_100";
const SUMMON_SHELL_ELEMENT: &str = "screen_grand_summon";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ObservedScreen {
    Confirmation,
    ResultContinue100,
    Main,
    SummonShell,
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct ProbeSnapshot {
    pub(super) confirmation: bool,
    pub(super) result_continue_100: bool,
    pub(super) main: bool,
    pub(super) summon_shell: bool,
}

pub(super) fn classify_snapshot(snapshot: ProbeSnapshot) -> ObservedScreen {
    if snapshot.confirmation {
        ObservedScreen::Confirmation
    } else if snapshot.result_continue_100 {
        ObservedScreen::ResultContinue100
    } else if snapshot.main {
        ObservedScreen::Main
    } else if snapshot.summon_shell {
        ObservedScreen::SummonShell
    } else {
        ObservedScreen::Unknown
    }
}

pub(super) fn can_record_home(snapshot: ProbeSnapshot) -> bool {
    snapshot.summon_shell && !snapshot.confirmation && !snapshot.result_continue_100
}

pub(super) fn current_screen_name(screen: ObservedScreen) -> &'static str {
    match screen {
        ObservedScreen::Confirmation => "FriendPointSummonConfirmation",
        ObservedScreen::ResultContinue100 => "FriendPointSummonResult",
        ObservedScreen::Main => "FriendPointSummonMain",
        ObservedScreen::SummonShell => "GrandSummon",
        ObservedScreen::Unknown => "Unknown",
    }
}

impl FriendPointSummonRunner<'_> {
    // A partial observation does not consume a check or combine pre- and
    // post-pause evidence. A captured frame uses the reference instead of text.
    fn snapshot(&mut self, frame: Option<&Path>) -> AutomationResult<Option<ProbeSnapshot>> {
        let epoch = self.pause_epoch;
        let mut snapshot = ProbeSnapshot::default();
        for (element, found) in [
            (CONFIRMATION_ELEMENT, &mut snapshot.confirmation),
            (CONTINUE_100_ELEMENT, &mut snapshot.result_continue_100),
            (MAIN_ELEMENT, &mut snapshot.main),
            (SUMMON_SHELL_ELEMENT, &mut snapshot.summon_shell),
        ] {
            if frame.is_some() && element == MAIN_ELEMENT {
                continue;
            }
            self.checkpoint()?;
            if self.pause_epoch != epoch {
                return Ok(None);
            }
            *found = self.probe_at(frame, element)?.found;
        }
        Ok(Some(snapshot))
    }

    // A timed workflow must check its own deadline before retrying an
    // observation interrupted by a pause. Only count-based checks retry here.
    pub(super) fn observe_live_once(&mut self) -> AutomationResult<Option<ObservedScreen>> {
        Ok(self.snapshot(None)?.map(classify_snapshot))
    }

    pub(super) fn observe(&mut self) -> AutomationResult<ObservedScreen> {
        loop {
            if let Some(screen) = self.observe_live_once()? {
                return Ok(screen);
            }
        }
    }

    pub(super) fn observe_start(
        &mut self,
        allow_capture: bool,
    ) -> AutomationResult<ObservedScreen> {
        loop {
            if let Some(screen) = self.observe_start_once(allow_capture)? {
                return Ok(screen);
            }
        }
    }

    pub(super) fn observe_start_once(
        &mut self,
        allow_capture: bool,
    ) -> AutomationResult<Option<ObservedScreen>> {
        // The reference is immutable. No lock is held across waits or sidecar requests.
        let reference = self.home_reference.lock().unwrap().clone();
        let current = self.capture_frame()?;
        if let Some(reference) = reference.as_ref() {
            reference.validate_size(current.size)?;
        }
        let Some(mut snapshot) = self.snapshot(Some(current.frame.path()))? else {
            return Ok(None);
        };
        if can_record_home(snapshot) {
            if let Some(reference) = reference.as_ref() {
                let Some(matched) = self.matches_home(reference, current.frame.path())? else {
                    return Ok(None);
                };
                snapshot.main = matched;
            } else if allow_capture {
                // The initial candidate never matches itself.
                *self.home_reference.lock().unwrap() = Some(Arc::new(current));
            }
        }
        Ok(Some(classify_snapshot(snapshot)))
    }

    fn probe_at(&mut self, frame: Option<&Path>, element: &str) -> AutomationResult<ElementMatch> {
        self.sidecar
            .find_element_by_name(frame, SCREEN_NAME, element)
            .context(format!("{SCREEN_NAME}.{element}"))
    }

    pub(super) fn summon_button_point(
        &mut self,
        element: &str,
        observed_at: Option<u64>,
    ) -> AutomationResult<Option<Point>> {
        self.checkpoint()?;
        if observed_at.is_some_and(|epoch| epoch != self.pause_epoch) {
            return Ok(None);
        }
        let result = self.probe_at(None, element)?;
        Ok(result.found.then_some(Point::new(result.x, result.y)))
    }

    pub(super) fn sidecar(&mut self) -> &mut SidecarClient {
        self.sidecar
    }
}
