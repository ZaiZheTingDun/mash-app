//! Ordered desktop snapshots. MCP and battle history retain their existing progress payloads.
use super::*;
use crate::battle_statistics::unix_timestamp_ms;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "source", rename_all = "camelCase")]
pub(crate) enum BattleSource {
    Battle,
    RankUpQuest { mode: RankUpQuestMode },
    Interlude { mode: RankUpQuestMode },
    Mcp,
}

/// Only the registered run owns the profile's revision counter. Moving it to
/// the next run prevents a retained handle from publishing after replacement.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BattlePublication {
    #[serde(flatten)]
    source: BattleSource,
    battle_revision: u64,
    started_at_ms: i64,
    last_completed_at_ms: Option<i64>,
    ended_at_ms: Option<i64>,
    current_screen: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BattleSnapshot {
    pub(crate) run_id: String,
    pub(crate) status: &'static str,
    error_message: Option<String>,
    #[serde(flatten)]
    publication: BattlePublication,
    #[serde(flatten)]
    progress: BattleRunProgressEvent,
}

/// Preserve the query's error message without shadowing a log event's message.
#[derive(Debug, Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub(crate) enum BattleStatus {
    Empty {
        battle_revision: u64,
        run_id: (),
        status: &'static str,
    },
    Run {
        #[serde(flatten)]
        snapshot: BattleSnapshot,
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
}

impl RunnerHandle {
    pub(crate) fn replace_current(
        &mut self,
        run: Arc<BattleRunHandle>,
        source: BattleSource,
    ) -> BattleSnapshot {
        self.register_at(run, source, unix_timestamp_ms())
    }

    fn register_at(
        &mut self,
        run: Arc<BattleRunHandle>,
        source: BattleSource,
        now: i64,
    ) -> BattleSnapshot {
        let previous = self
            .current
            .as_ref()
            .and_then(|old| old.publication.lock().unwrap().take());
        *run.publication.lock().unwrap() = Some(BattlePublication {
            source,
            battle_revision: previous.map_or(1, |old| old.battle_revision + 1),
            started_at_ms: now,
            last_completed_at_ms: None,
            ended_at_ms: None,
            current_screen: String::new(),
        });
        if matches!(source, BattleSource::Mcp) {
            self.latest_mcp = Some(run.clone());
        }
        let started = run.snapshot().expect("newly registered battle");
        self.current = Some(run);
        started
    }

    pub(crate) fn battle_status(&self) -> BattleStatus {
        match self.current.as_ref().and_then(|run| run.snapshot()) {
            Some(snapshot) => BattleStatus::Run {
                message: snapshot.error_message.clone(),
                snapshot,
            },
            None => BattleStatus::Empty {
                battle_revision: 0,
                run_id: (),
                status: "idle",
            },
        }
    }
}

impl BattleRunHandle {
    // Writers advance the version while still holding the changed state or
    // progress lock, so a read cannot see new data with an older revision.
    pub(super) fn state_changed(&self, state: &RunnerState) {
        if let Some(record) = self.publication.lock().unwrap().as_mut() {
            record.battle_revision += 1;
            if !state.is_active() {
                record.ended_at_ms.get_or_insert_with(unix_timestamp_ms);
            }
        }
    }

    pub(super) fn progress_changed(&self, completed_at_ms: Option<i64>) {
        if let Some(record) = self.publication.lock().unwrap().as_mut() {
            record.battle_revision += 1;
            if completed_at_ms.is_some() {
                record.last_completed_at_ms = completed_at_ms;
            }
        }
    }

    fn snapshot(&self) -> Option<BattleSnapshot> {
        self.snapshot_with(&self.state.lock().unwrap(), |_| {})
    }

    pub(super) fn progress_event(&self) -> Option<BattleSnapshot> {
        self.snapshot_with(&self.state.lock().unwrap(), |p| p.battle_revision += 1)
    }

    pub(super) fn status_event(
        &self,
        screen: &str,
        message: &str,
        level: LogLevel,
        attack: Option<AttackLogMeta>,
        action: Option<ActionLogMeta>,
    ) -> Option<AutomationEvent> {
        let state = self.state.lock().unwrap();
        let snapshot = self.snapshot_with(&state, |p| {
            p.battle_revision += 1;
            screen.clone_into(&mut p.current_screen);
        })?;
        Some(AutomationEvent {
            snapshot,
            state: state.event_state(),
            message: message.to_owned(),
            level,
            attack,
            action,
        })
    }

    // Match MCP's state -> progress lock order. Publication is always last,
    // and no lock is held while delivering the resulting payload to the UI.
    fn snapshot_with(
        &self,
        state: &RunnerState,
        update: impl FnOnce(&mut BattlePublication),
    ) -> Option<BattleSnapshot> {
        let progress = self.progress.lock().unwrap();
        let mut slot = self.publication.lock().unwrap();
        let record = slot.as_mut()?;
        update(record);
        Some(BattleSnapshot {
            run_id: self.run_id.to_string(),
            status: state.status(),
            error_message: match state {
                RunnerState::Error { message } => Some(message.clone()),
                _ => None,
            },
            publication: record.clone(),
            progress: progress.clone(),
        })
    }
}

#[cfg(test)]
mod tests;
