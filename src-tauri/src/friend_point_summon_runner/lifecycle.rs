//! Worker state, manual starts and progress events.

use super::HomeReference;
use crate::automation_protocol::RegisteredControl;
use crate::runner::LogLevel;
use std::sync::{Arc, Mutex};

pub(crate) const EVENT_NAME: &str = "friend-point-summon-automation-status";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum FriendPointSummonRunnerState {
    Idle,
    Starting,
    Running,
    Finished,
    Error { message: String },
}

impl FriendPointSummonRunnerState {
    pub(crate) fn status(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Finished => "finished",
            Self::Error { .. } => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LifecycleEvent {
    WorkerStarted,
    StopRequested,
    Finished,
    Failed { message: String },
}

pub(crate) fn lifecycle_transition(
    state: FriendPointSummonRunnerState,
    event: LifecycleEvent,
) -> FriendPointSummonRunnerState {
    match (&state, event) {
        (FriendPointSummonRunnerState::Starting, LifecycleEvent::WorkerStarted) => {
            FriendPointSummonRunnerState::Running
        }
        (
            FriendPointSummonRunnerState::Starting | FriendPointSummonRunnerState::Running,
            LifecycleEvent::StopRequested,
        ) => FriendPointSummonRunnerState::Idle,
        (FriendPointSummonRunnerState::Running, LifecycleEvent::Finished) => {
            FriendPointSummonRunnerState::Finished
        }
        (_, LifecycleEvent::Failed { message }) => FriendPointSummonRunnerState::Error { message },
        _ => state,
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendPointSummonAutomationEvent {
    pub state: String,
    pub status: &'static str,
    pub current_screen: String,
    pub message: String,
    pub level: LogLevel,
    pub completed_batches: u32,
    pub summoned_count: u32,
}

pub(crate) type HomeReferenceSlot = Arc<Mutex<Option<Arc<HomeReference>>>>;

pub struct FriendPointSummonRunnerHandle {
    pub(crate) home_reference: HomeReferenceSlot,
    pub state: Arc<Mutex<FriendPointSummonRunnerState>>,
    pub(crate) control: Option<RegisteredControl>,
}

impl FriendPointSummonRunnerHandle {
    /// Start a fresh generation only for an accepted manual start. Keeping
    /// the slot on the handle retains the frame after the worker exits.
    pub(crate) fn begin_manual_start(&mut self) -> HomeReferenceSlot {
        self.home_reference = Arc::new(Mutex::new(None));
        self.home_reference.clone()
    }

    pub fn new_idle() -> Self {
        Self {
            home_reference: Arc::new(Mutex::new(None)),
            state: Arc::new(Mutex::new(FriendPointSummonRunnerState::Idle)),
            control: None,
        }
    }
}
