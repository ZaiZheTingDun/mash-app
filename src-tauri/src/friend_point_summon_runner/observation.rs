//! Screen probes and classification for startup, confirmation and results.

use super::home_reference::capture_frame;
use super::FriendPointSummonRunner;
use crate::automation_error::{AutomationResult, AutomationResultExt};
use crate::screen::{ElementMatch, Point, SidecarClient};
use std::path::Path;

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

impl FriendPointSummonRunner {
    pub(super) fn observe(&mut self) -> AutomationResult<ObservedScreen> {
        let confirmation = self.probe(CONFIRMATION_ELEMENT)?.found;
        let result_continue_100 = self.probe(CONTINUE_100_ELEMENT)?.found;
        let main = self.probe(MAIN_ELEMENT)?.found;
        let summon_shell = self.probe(SUMMON_SHELL_ELEMENT)?.found;
        Ok(classify_snapshot(ProbeSnapshot {
            confirmation,
            result_continue_100,
            main,
            summon_shell,
        }))
    }

    pub(super) fn observe_start(
        &mut self,
        allow_capture: bool,
    ) -> AutomationResult<ObservedScreen> {
        // Every probe sees the same frame, including the resolution check.
        let current = capture_frame(self.sidecar())?;
        if let Some(reference) = self.home_reference.lock().unwrap().as_ref() {
            reference.validate_size(current.size)?;
        }
        let frame = Some(current.frame.path());
        let mut snapshot = ProbeSnapshot {
            confirmation: self.probe_at(frame, CONFIRMATION_ELEMENT)?.found,
            result_continue_100: self.probe_at(frame, CONTINUE_100_ELEMENT)?.found,
            summon_shell: self.probe_at(frame, SUMMON_SHELL_ELEMENT)?.found,
            main: false,
        };
        if can_record_home(snapshot) {
            let mut home_reference = self.home_reference.lock().unwrap();
            if let Some(reference) = home_reference.as_ref() {
                snapshot.main =
                    reference.matches(self.sidecar.as_mut().unwrap(), current.frame.path())?;
            } else if allow_capture {
                // Do not match the captured frame against itself or replace the
                // reference with an unexpected page later in the task.
                *home_reference = Some(current);
            }
        }
        Ok(classify_snapshot(snapshot))
    }

    fn probe(&mut self, element: &str) -> AutomationResult<ElementMatch> {
        Ok(self.probe_at(None, element)?)
    }

    fn probe_at(&mut self, frame: Option<&Path>, element: &str) -> AutomationResult<ElementMatch> {
        Ok(self
            .sidecar()
            .find_element_by_name(frame, SCREEN_NAME, element)
            .context(format!("{SCREEN_NAME}.{element}"))?)
    }

    pub(super) fn summon_button_point(&mut self, element: &str) -> AutomationResult<Option<Point>> {
        let result = self.probe(element)?;
        Ok(result.found.then_some(Point::new(result.x, result.y)))
    }

    pub(super) fn sidecar(&mut self) -> &mut SidecarClient {
        self.sidecar
            .as_mut()
            .expect("friend point summon sidecar missing")
    }
}
