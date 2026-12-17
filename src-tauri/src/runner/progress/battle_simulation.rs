//! Replay the settlement portion of the battle loop with successful page taps.
//! Feed every detection to Settlement, including non-result and unknown frames.
use super::*;
use Screen::*;

struct Replay {
    run: BattleRunHandle,
    pages: Settlement,
    repeat: bool,
    bond_pages: usize,
    loot_pages: usize,
    advances: Vec<(u32, bool)>,
}

impl Replay {
    fn new(max_runs: Option<u32>, repeat: bool) -> Self {
        Self {
            run: BattleRunHandle::new(uuid::Uuid::new_v4(), RunnerState::Running, max_runs),
            pages: Settlement::default(),
            repeat,
            bond_pages: 0,
            loot_pages: 0,
            advances: Vec::new(),
        }
    }

    fn observe(&mut self, frames: &[Screen]) {
        for &screen in frames {
            self.pages.observe(screen);
            match screen {
                BattleResultBond if self.pages.begin_bond() => self.bond_pages += 1,
                BattleResultLoot if self.pages.begin_loot() => self.loot_pages += 1,
                BattleResultContinue => {
                    let ContinuePage::RoundCompleted(round) =
                        self.pages.begin_continue(&self.run, false)
                    else {
                        continue;
                    };
                    assert_eq!(self.run.progress_snapshot().completed_runs, round);
                    self.run.advance_after_settlement(self.repeat, |repeat| {
                        self.advances.push((round, repeat));
                        true
                    });
                }
                _ => {}
            }
        }
    }
}

#[test]
fn two_rounds_repeat_then_close_at_the_limit() {
    let mut replay = Replay::new(Some(2), true);
    let round = [
        SupportSelect,
        Battle,
        Attack,
        BattleResultBond,
        BattleResultExp,
        BattleResultLoot,
        BattleResultFriendRequest,
        BattleResultContinue,
    ];
    replay.observe(&round);
    assert_eq!(replay.advances, [(1, true)]);
    assert_eq!(*replay.run.state.lock().unwrap(), RunnerState::Running);

    replay.observe(&round);
    assert_eq!((replay.bond_pages, replay.loot_pages), (2, 2));
    assert_eq!(replay.advances, [(1, true), (2, false)]);
    assert_eq!(replay.run.completed_runs(), 2);
    assert_eq!(*replay.run.state.lock().unwrap(), RunnerState::Finished);
    assert_eq!(replay.run.stop_reason.get(), None);
}

#[test]
fn lingering_result_pages_publish_and_advance_only_once() {
    let mut replay = Replay::new(None, true);
    replay.observe(&[
        BattleResultBond,
        BattleResultBond,
        BattleResultExp,
        BattleResultLoot,
        BattleResultLoot,
        BattleResultContinue,
        BattleResultContinue,
        BattleResultContinue,
    ]);
    assert_eq!((replay.bond_pages, replay.loot_pages), (1, 1));
    assert_eq!(replay.run.completed_runs(), 1);
    assert_eq!(replay.advances, [(1, true)]);
    assert_eq!(*replay.run.state.lock().unwrap(), RunnerState::Running);
}

#[test]
fn stop_after_current_waits_for_the_next_settlement_and_overrides_repeat() {
    let mut replay = Replay::new(Some(5), true);
    replay.observe(&[BattleResultContinue, SupportSelect, Battle, Attack]);
    replay.run.stop_after_current.store(true, Ordering::Relaxed);
    replay.observe(&[BattleResultBond, BattleResultExp, BattleResultLoot]);
    assert_eq!(replay.run.completed_runs(), 1);
    assert_eq!(*replay.run.state.lock().unwrap(), RunnerState::Running);
    assert_eq!(replay.run.stop_reason.get(), None);

    replay.observe(&[BattleResultContinue]);
    assert_eq!(replay.advances, [(1, true), (2, false)]);
    assert_eq!(replay.run.completed_runs(), 2);
    assert_eq!(*replay.run.state.lock().unwrap(), RunnerState::Finished);
    assert_eq!(
        replay.run.stop_reason.get(),
        Some(&BattleStopReason::AfterRound)
    );
}

#[test]
fn non_repeating_mission_closes_without_a_stop_request() {
    let mut replay = Replay::new(None, false);
    replay.observe(&[BattleResultLoot, BattleResultContinue]);
    assert_eq!(replay.advances, [(1, false)]);
    assert_eq!(*replay.run.state.lock().unwrap(), RunnerState::Finished);
    assert_eq!(replay.run.stop_reason.get(), None);
}

#[test]
fn rank_up_leaves_counting_to_the_quest_handler() {
    let mut replay = Replay::new(None, false);
    replay.pages.observe(BattleResultContinue);
    assert_eq!(
        replay.pages.begin_continue(&replay.run, true),
        ContinuePage::ReturnToRankUpList
    );
    replay.pages.observe(BattleResultContinue);
    assert_eq!(
        replay.pages.begin_continue(&replay.run, true),
        ContinuePage::Wait
    );
    assert_eq!(replay.run.completed_runs(), 0);
}

#[test]
#[ignore = "known issue: Unknown clears the continue-page guard and counts the same round twice"]
fn unknown_between_continue_frames_is_not_a_new_round() {
    let mut replay = Replay::new(Some(2), true);
    replay.observe(&[BattleResultContinue, Unknown, BattleResultContinue]);
    assert_eq!(replay.run.completed_runs(), 1);
    assert_eq!(replay.advances, [(1, true)]);
    assert_eq!(*replay.run.state.lock().unwrap(), RunnerState::Running);
}

#[test]
#[ignore = "known issue: Unknown clears the loot-page guard and reprocesses the same drops"]
fn unknown_between_loot_frames_does_not_repeat_drop_detection() {
    let mut replay = Replay::new(None, true);
    replay.observe(&[BattleResultLoot, Unknown, BattleResultLoot]);
    assert_eq!(replay.loot_pages, 1);
}
