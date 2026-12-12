//! Worker state, manual starts and progress events.

use super::{FriendPointSummonRunner, HomeReference};
use crate::runner::LogLevel;
use std::sync::atomic::AtomicBool;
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

pub struct FriendPointSummonRunnerHandle {
    pub(super) home_reference: Arc<Mutex<Option<HomeReference>>>,
    pub state: Arc<Mutex<FriendPointSummonRunnerState>>,
    pub cancel: Arc<AtomicBool>,
}

impl FriendPointSummonRunnerHandle {
    /// Start a fresh generation only for an accepted manual start. Keeping
    /// the slot on the handle retains the frame after the worker exits.
    pub(crate) fn begin_manual_start(&mut self) -> Arc<Mutex<Option<HomeReference>>> {
        self.home_reference = Arc::new(Mutex::new(None));
        self.home_reference.clone()
    }

    pub fn new_idle() -> Self {
        Self {
            home_reference: Arc::new(Mutex::new(None)),
            state: Arc::new(Mutex::new(FriendPointSummonRunnerState::Idle)),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl FriendPointSummonRunner {
    pub(super) fn complete_batch(&mut self) {
        self.cleaned.clear();
        self.completed_batches = self.completed_batches.saturating_add(1);
        self.emit(
            "FriendPointSummonResult",
            &format!(
                "完成第 {} 批友情点召唤，本次共召唤 {} 次",
                self.completed_batches,
                self.completed_batches.saturating_mul(100)
            ),
        );
    }

    pub(super) fn finish(&self, reason: &str) {
        self.transition(LifecycleEvent::Finished);
        self.emit(
            "FriendPointSummonResult",
            &format!(
                "{reason}；本次完成 {} 批，共 {} 次召唤",
                self.completed_batches,
                self.completed_batches.saturating_mul(100)
            ),
        );
    }

    pub(super) fn transition(&self, event: LifecycleEvent) {
        let mut state = self.state.lock().unwrap();
        *state = lifecycle_transition(state.clone(), event);
    }

    pub(super) fn fail(&self, screen: &str, message: String) {
        self.transition(LifecycleEvent::Failed {
            message: message.clone(),
        });
        self.emit(screen, &message);
    }

    pub(super) fn emit(&self, screen: &str, message: &str) {
        let (state, status) = {
            let state = self.state.lock().unwrap();
            (format!("{:?}", *state), state.status())
        };
        let _ = self.app_handle.emit(
            EVENT_NAME,
            FriendPointSummonAutomationEvent {
                state,
                status,
                current_screen: screen.into(),
                message: message.into(),
                level: LogLevel::Info,
                completed_batches: self.completed_batches,
                summoned_count: self.completed_batches.saturating_mul(100),
            },
        );
    }
}
