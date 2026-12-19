//! State grouped by the lifetime of a search, a settlement and a whole run.
use super::*;

#[derive(Default)]
pub(super) struct SupportSearch {
    pub(super) selected: bool,
    pub(super) scroll_count: u32,
    pub(super) scroll_end: SupportScrollEndProgress,
    pub(super) refresh_count: u32,
    pub(super) class: SupportClassSearchProgress,
    pub(super) levels: SupportLevelPanelProgress,
    /// Polls spent waiting for the freshly opened support page to finish its
    /// fade-in before the class tab is tapped. Reset whenever the page is
    /// left or a tab action has been performed.
    pub(super) select_settle_ticks: u8,
    /// Persists across refreshes and repeat battles, but not a fresh quest phase.
    pub(super) extra_configured: bool,
}

impl SupportSearch {
    fn reset_rows(&mut self) {
        self.scroll_count = 0;
        // A refreshed list can snap back to all classes. Discard skill evidence
        // for the previous row and reapply the tab on the next observation.
        self.class = SupportClassSearchProgress::default();
        self.levels = SupportLevelPanelProgress::default();
    }

    pub(super) fn refresh(&mut self) {
        self.reset_rows();
        self.refresh_count += 1;
    }

    pub(super) fn select(&mut self) {
        self.reset_rows();
        self.refresh_count = 0;
        self.selected = true;
    }
}

#[derive(Default)]
pub(super) struct Settlement {
    pub(super) bond_handled: bool,
    pub(super) loot_handled: bool,
    pub(super) friend_request: FriendRequestProgress,
    pub(super) continue_handled: bool,
}

impl Settlement {
    pub(super) fn observe(&mut self, screen: Screen) {
        self.continue_handled &= screen == Screen::BattleResultContinue;
        self.loot_handled &= screen == Screen::BattleResultLoot;
        self.friend_request.observe_screen(screen);
        self.bond_handled &= screen == Screen::BattleResultBond;
    }
}

/// Counters visible to MCP, notifications and history live only in the handle.
/// Never hold the progress mutex while recording statistics or emitting events.
impl BattleRunHandle {
    pub(super) fn progress_snapshot(&self) -> BattleRunProgressEvent {
        self.progress.lock().unwrap().clone()
    }

    pub(super) fn completed_runs(&self) -> u32 {
        self.progress.lock().unwrap().completed_runs
    }

    pub(super) fn record_recovery(&self, item: ApRecoveryItem) {
        self.progress
            .lock()
            .unwrap()
            .ap_recovery_usage
            .increment(item);
    }
}

pub(super) struct RunStatistics {
    pub(super) pending_ap_recovery_item: Option<ApRecoveryItem>,
    pub(super) five_star_ce_drop_count: u32,
    pub(super) recorder: Option<BattleRunRecorder>,
    last_checkpoint: Instant,
}

impl RunStatistics {
    pub(super) fn new(recorder: Option<BattleRunRecorder>) -> Self {
        Self {
            pending_ap_recovery_item: None,
            five_star_ce_drop_count: 0,
            recorder,
            last_checkpoint: Instant::now(),
        }
    }

    pub(super) fn checkpoint(&self, progress: &BattleRunProgressEvent) {
        if let Some(recorder) = &self.recorder {
            recorder.checkpoint(progress.completed_runs, &progress.ap_recovery_usage);
        }
    }

    pub(super) fn checkpoint_if_due(&mut self, run: &BattleRunHandle) {
        if self.last_checkpoint.elapsed() >= Duration::from_secs(30) {
            self.checkpoint(&run.progress_snapshot());
            self.last_checkpoint = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_or_selection_discards_row_evidence_but_keeps_extra_filter() {
        let mut search = SupportSearch {
            extra_configured: true,
            scroll_count: 3,
            ..Default::default()
        };
        search.levels.owned_met = true;
        search.levels.candidate_key = Some("old".into());
        search.class.tab_done = true;
        search.refresh();
        assert_eq!((search.scroll_count, search.refresh_count), (0, 1));
        assert!(search.extra_configured && !search.class.tab_done);
        assert!(search.levels.candidate_key.is_none() && !search.levels.owned_met);
        search.levels.append_met = true;
        search.select();
        assert!(search.extra_configured && search.selected);
        assert!(!search.levels.append_met);
        assert_eq!(search.refresh_count, 0);
        assert!(!SupportSearch::default().extra_configured);
    }

    #[test]
    fn result_reentry_and_ap_usage_share_the_progress_seen_by_stop_after_round() {
        let id = uuid::Uuid::new_v4();
        let db = tempfile::tempdir().unwrap();
        let path = db.path().join("battle.sqlite3");
        let recorder = BattleRunRecorder::start_at(path.clone(), Some(2), id, || {}).unwrap();
        recorder.mark_running();
        let statistics = RunStatistics::new(Some(recorder));
        let run = BattleRunHandle::new(id, RunnerState::Running, Some(2));
        let mut settlement = Settlement::default();
        run.record_recovery(ApRecoveryItem::Gold);
        for round in 1..=2 {
            settlement.observe(Screen::BattleResultBond);
            assert!(!settlement.bond_handled);
            settlement.bond_handled = true;
            settlement.observe(Screen::BattleResultBond);
            assert!(settlement.bond_handled);
            settlement.observe(Screen::BattleResultLoot);
            assert!(!settlement.loot_handled);
            settlement.loot_handled = true;
            settlement.observe(Screen::BattleResultLoot);
            assert!(settlement.loot_handled);
            settlement.observe(Screen::BattleResultContinue);
            assert!(!settlement.continue_handled);
            settlement.continue_handled = true;
            assert_eq!(run.count_settled_round(), round);
            settlement.observe(Screen::BattleResultContinue);
            assert!(settlement.continue_handled);
            let event = run.progress_snapshot();
            statistics.checkpoint(&event);
            statistics.checkpoint(&event);
            assert_eq!(event.ap_recovery_usage.gold, 1);
            assert_eq!(event.completed_runs, round);
            assert_eq!(event.max_runs, Some(2));
            run.advance_after_settlement(true, |repeat| {
                assert_eq!(repeat, round == 1);
                true
            });
        }
        assert_eq!(run.completed_runs(), 2);
        let saved = rusqlite::Connection::open(path)
            .unwrap()
            .query_row(
                "SELECT completed_runs, gold FROM battle_runs WHERE run_id = ?1",
                [id.to_string()],
                |row| Ok((row.get::<_, u32>(0)?, row.get::<_, u32>(1)?)),
            )
            .unwrap();
        assert_eq!(saved, (2, 1));
    }
}
