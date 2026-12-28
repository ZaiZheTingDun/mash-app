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

#[derive(Clone, Copy, Default)]
enum RoundSettlement {
    #[default]
    AwaitingResult,
    Pending,
    Counted,
}

#[derive(Default)]
pub(super) struct Settlement {
    round: RoundSettlement,
    pub(super) bond_handled: bool,
    pub(super) loot_handled: bool,
    pub(super) friend_request: FriendRequestProgress,
    pub(super) continue_handled: bool,
}

impl Settlement {
    /// Returns the new total only when this observation completes a regular quest round.
    pub(super) fn observe(
        &mut self,
        screen: Screen,
        config: &RunConfig,
        run: &BattleRunHandle,
    ) -> Option<u32> {
        self.continue_handled &= screen == Screen::BattleResultContinue;
        self.loot_handled &= screen == Screen::BattleResultLoot;
        self.friend_request.observe_screen(screen);
        self.bond_handled &= screen == Screen::BattleResultBond;

        // These workflows confirm completion at their own quest boundaries.
        if config.rank_up_quest.is_some() || config.interlude.is_some() {
            return None;
        }

        // A transient Unknown can allow another button tap. The same result
        // stays counted until the next fight, including through AP recovery.
        use RoundSettlement::*;
        match (self.round, screen) {
            (Counted, Screen::Battle | Screen::Attack) => self.round = AwaitingResult,
            (Counted, _) => {}
            (_, Screen::BattleResultContinue)
            | (Pending, Screen::SupportSelect | Screen::TeamConfirm) => {
                self.round = Counted;
                return Some(run.count_settled_round());
            }
            (_, screen) if proves_battle_settlement(screen) => self.round = Pending,
            _ => {}
        }
        None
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
    // History includes time on hold, unlike the runner's action timeouts.
    last_checkpoint: std::time::Instant,
}

impl RunStatistics {
    pub(super) fn new(recorder: Option<BattleRunRecorder>) -> Self {
        Self {
            pending_ap_recovery_item: None,
            five_star_ce_drop_count: 0,
            recorder,
            last_checkpoint: std::time::Instant::now(),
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
            self.last_checkpoint = std::time::Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_round_config() -> RunConfig {
        let mut config: RunConfig =
            serde_json::from_value(crate::runner::tests::minimal_run_config_json()).unwrap();
        config.max_mission_runs = Some(2);
        config
    }

    #[test]
    fn repeat_page_reentry_allows_another_tap_but_counts_only_once() {
        let config = two_round_config();
        let run = BattleRunHandle::new(uuid::Uuid::new_v4(), RunnerState::Running, Some(2));
        let mut settlement = Settlement::default();
        let repeat = Screen::BattleResultContinue;

        // Starting on the repeat page also counts the round.
        assert_eq!(settlement.observe(repeat, &config, &run), Some(1));
        settlement.continue_handled = true;
        assert_eq!(settlement.observe(repeat, &config, &run), None);
        assert!(settlement.continue_handled);
        for screen in [
            Screen::ServantInventoryFull,
            Screen::Unknown,
            repeat,
            Screen::BattleResultLoot,
            Screen::SupportSelect,
            Screen::TeamConfirm,
        ] {
            assert_eq!(settlement.observe(screen, &config, &run), None);
            assert!(!settlement.continue_handled);
        }
        assert_eq!(run.completed_runs(), 1);
        assert_eq!(settlement.observe(Screen::Attack, &config, &run), None);
        assert_eq!(settlement.observe(repeat, &config, &run), Some(2));
    }

    #[test]
    fn refresh_or_selection_discards_row_evidence_but_keeps_extra_filter() {
        let mut search = SupportSearch {
            extra_configured: true,
            scroll_count: 3,
            ..Default::default()
        };
        search.levels.activate_candidate("old");
        search.levels.current_candidate_mut().unwrap().owned_met = true;
        search.class.tab_done = true;
        search.refresh();
        assert_eq!((search.scroll_count, search.refresh_count), (0, 1));
        assert!(search.extra_configured && !search.class.tab_done);
        assert!(search.levels.candidate_key.is_none() && search.levels.candidates.is_empty());
        search.levels.activate_candidate("old");
        search.levels.current_candidate_mut().unwrap().append_met = true;
        search.select();
        assert!(search.extra_configured && search.selected);
        assert!(search.levels.candidate_key.is_none() && search.levels.candidates.is_empty());
        assert_eq!(search.refresh_count, 0);
        assert!(!SupportSearch::default().extra_configured);
    }

    #[test]
    fn a_checkpoint_on_hold_does_not_delay_the_next_one_after_resume() {
        let id = uuid::Uuid::new_v4();
        let db = tempfile::tempdir().unwrap();
        let (updated, updates) = std::sync::mpsc::channel();
        let recorder =
            BattleRunRecorder::start_at(db.path().join("battle.sqlite3"), None, id, move || {
                updated.send(()).unwrap();
            })
            .unwrap();
        recorder.mark_running();
        updates.try_iter().for_each(drop); // Ignore creation and startup.
        let mut statistics = RunStatistics::new(Some(recorder));
        let run = BattleRunHandle::new(id, RunnerState::Running, None);

        // Backdate the last write to exercise both deadlines without a minute-long test.
        statistics.last_checkpoint -= Duration::from_secs(30);
        clock::hold(|| {
            thread::sleep(Duration::from_millis(20));
            statistics.checkpoint_if_due(&run);
        });
        assert_eq!(updates.try_iter().count(), 1);

        statistics.checkpoint_if_due(&run);
        assert!(updates.try_recv().is_err());
        statistics.last_checkpoint -= Duration::from_secs(30);
        statistics.checkpoint_if_due(&run);
        assert_eq!(updates.try_iter().count(), 1);
    }

    #[test]
    fn result_reentry_and_ap_usage_share_the_progress_seen_by_stop_after_round() {
        let id = uuid::Uuid::new_v4();
        let db = tempfile::tempdir().unwrap();
        let path = db.path().join("battle.sqlite3");
        let recorder = BattleRunRecorder::start_at(path.clone(), Some(2), id, || {}).unwrap();
        recorder.mark_running();
        let statistics = RunStatistics::new(Some(recorder));
        let config = two_round_config();
        let run = BattleRunHandle::new(id, RunnerState::Running, config.max_mission_runs);
        let mut settlement = Settlement::default();
        run.record_recovery(ApRecoveryItem::Gold);
        let observe =
            |settlement: &mut Settlement, screen| settlement.observe(screen, &config, &run);
        for round in 1..=2 {
            assert_eq!(observe(&mut settlement, Screen::BattleResultBond), None);
            assert!(!settlement.bond_handled);
            settlement.bond_handled = true;
            assert_eq!(observe(&mut settlement, Screen::BattleResultBond), None);
            assert!(settlement.bond_handled);
            assert_eq!(observe(&mut settlement, Screen::BattleResultLoot), None);
            assert!(!settlement.loot_handled);
            settlement.loot_handled = true;
            assert_eq!(observe(&mut settlement, Screen::BattleResultLoot), None);
            assert!(settlement.loot_handled);
            assert_eq!(
                observe(&mut settlement, Screen::BattleResultContinue),
                Some(round)
            );
            assert!(!settlement.continue_handled);
            settlement.continue_handled = true;
            assert_eq!(observe(&mut settlement, Screen::BattleResultContinue), None);
            assert!(settlement.continue_handled);
            let event = run.progress_snapshot();
            statistics.checkpoint(&event);
            statistics.checkpoint(&event);
            assert_eq!(event.ap_recovery_usage.gold, 1);
            assert_eq!(event.completed_runs, round);
            assert_eq!(event.max_runs, Some(2));
            let mut tapped = None;
            let next = run.next_battle_after_settlement(
                Screen::BattleResultContinue,
                config.repeat_mission,
                |repeat| {
                    tapped = Some(repeat);
                    true
                },
            );
            assert_eq!(tapped, Some(round == 1));
            assert_eq!(next.is_some(), round == 1);
            if round == 1 {
                for screen in [
                    Screen::APRecovery,
                    Screen::SupportSelect,
                    Screen::SupportSelect,
                    Screen::TeamConfirm,
                    Screen::TeamConfirm,
                    Screen::Battle,
                ] {
                    assert_eq!(observe(&mut settlement, screen), None);
                    assert_eq!(run.progress_snapshot().completed_runs, 1);
                }
            }
        }
        assert_eq!(run.completed_runs(), 2);
        assert_eq!(*run.state.lock().unwrap(), RunnerState::Finished);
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
