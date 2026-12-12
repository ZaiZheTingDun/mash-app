use super::*;
use crate::screen::ReadCraftEssenceGridResult;
use std::cell::Cell;
use std::collections::VecDeque;

// CN templates, PP-OCRv6 small and _read_craft_essence_grid with ITEM_GRID_REGION
// and 1920 reference width. The fixtures are the fields used here from
// sidecar/cv-code/tests/test_data/screenshots/enhancement_ce/
// enhancement_ce_material_same_target_markers.png (INTER_AREA at STREAM_TEST_SIZES)
// and enhancement_ce_inventory_bottom_sparse.png (original 1920x1080).
#[derive(serde::Deserialize)]
struct Grids {
    #[serde(rename = "sameTarget")]
    same_target: Vec<((u32, u32), ReadCraftEssenceGridResult)>,
    sparse: ReadCraftEssenceGridResult,
}

fn grids() -> Grids {
    serde_json::from_str(include_str!("tests/cn_grids.json")).unwrap()
}

#[derive(Debug, PartialEq)]
enum Event {
    Count(u8),
    Cap,
    Grid,
    Bottom,
    Pick(u32, u32),
    Decide,
    Clear,
    Scroll,
    Wait(u64),
    Confirm,
}
use Event::*;

#[derive(Default)]
struct Replay {
    state: MaterialSelection,
    counts: VecDeque<u8>,
    cells: Vec<CraftEssenceGridCell>,
    cap: bool,
    at_bottom: bool,
    fail_decide: bool,
    finished: Cell<bool>,
    events: Vec<Event>,
}

impl Replay {
    fn with_counts(counts: &[u8]) -> Self {
        Self {
            counts: counts.iter().copied().collect(),
            ..Self::default()
        }
    }

    fn confirm(&mut self, stage: StrategyStage) -> Result<bool, String> {
        enhancement_flow::confirm_enhancement(stage, self.state.committed, |point| {
            assert_eq!(
                point.to_physical(1920, 1080),
                ENHANCE_CONFIRM_BUTTON.to_physical(1920, 1080)
            );
            self.events.push(Confirm);
            true
        })
    }
}

impl MaterialIo for Replay {
    fn selection(&mut self) -> &mut MaterialSelection {
        &mut self.state
    }
    fn count(&mut self) -> AutomationResult<u8> {
        let n = self.counts.pop_front().expect("unexpected counter read");
        self.events.push(Count(n));
        Ok(n)
    }
    fn level_max(&mut self) -> AutomationResult<bool> {
        self.events.push(Cap);
        Ok(self.cap)
    }
    fn grid(&mut self) -> AutomationResult<GridRead> {
        self.events.push(Grid);
        Ok(GridRead::Ready(self.cells.clone()))
    }
    fn at_bottom(&mut self) -> AutomationResult<bool> {
        self.events.push(Bottom);
        Ok(self.at_bottom)
    }
    fn input(&mut self, input: Input<'_>) -> AutomationResult<bool> {
        self.events.push(match input {
            Input::Clear => Clear,
            Input::Card(cell) => Pick(cell.row, cell.col),
            Input::Decide => Decide,
            Input::Scroll => Scroll,
        });
        Ok(!(self.fail_decide && self.events.last() == Some(&Decide)))
    }
    fn status(&self, _: &str) {}
    fn finish(&self) {
        self.finished.set(true);
    }
    fn wait(&mut self, ms: u64) {
        self.events.push(Wait(ms));
    }
}

#[test]
fn cn_grid_replays_same_copy_confirmation_and_full_base_in_all_stream_sizes() {
    let packet = Batch::new(StrategyStage::PacketSelected, false, 0);
    let base = Batch::new(StrategyStage::BombBaseSelected, false, 0);
    let cases = grids().same_target;
    assert_eq!(cases.len(), 5);
    for ((width, height), grid) in cases {
        assert!(crate::is_supported_stream_resolution(width, height));
        assert_eq!(grid.cells.len(), 15);
        let mut io = Replay::with_counts(&[0, 0, 1, 1]);
        io.cells = grid.cells;
        assert!(select_materials(&mut io, packet).unwrap());
        assert!(io.state.pending);
        assert!(io.confirm(packet.stage).is_err());
        assert!(select_materials(&mut io, packet).unwrap());
        assert!(!io.state.same_copy);
        assert!(select_materials(&mut io, packet).unwrap());
        assert!(io.state.same_copy && !io.state.pending);
        assert!(io.confirm(packet.stage).unwrap());
        assert_eq!(
            io.events,
            [
                Count(0),
                Grid,
                Pick(0, 0),
                Wait(180),
                Count(0),
                Wait(500),
                Count(1),
                Grid,
                Count(1),
                Decide,
                Wait(850),
                Confirm
            ]
        );

        let mut base_io = Replay::with_counts(&[0, 4]);
        base_io.cells = io.cells;
        assert!(select_materials(&mut base_io, base).unwrap());
        assert!(base_io.confirm(base.stage).unwrap());
        assert_eq!(
            base_io.events,
            [
                Count(0),
                Grid,
                Pick(0, 0),
                Wait(180),
                Pick(0, 1),
                Wait(180),
                Pick(0, 2),
                Wait(180),
                Pick(0, 3),
                Wait(180),
                Count(4),
                Decide,
                Wait(850),
                Confirm
            ]
        );
        for cell in &base_io.cells[..4] {
            let (x, y) = batch::cell_center(cell).to_physical(width, height);
            let expected_x = 0.102 + 0.104 * f64::from(cell.col);
            assert!((f64::from(x) - expected_x * f64::from(width)).abs() < 1.5);
            assert!((f64::from(y) - 0.4995 * f64::from(height)).abs() < 1.5);
        }
    }
}

#[test]
fn only_validated_submissions_click_once_and_only_successful_taps_arm_confirmation() {
    let inventory = Batch::new(StrategyStage::BombSelectedForFeed, true, 0);
    let full = Batch::new(StrategyStage::BombBaseSelected, false, 0);
    for valid in [true, false] {
        for fail_decide in [true, false] {
            let mut max = Replay::with_counts(&[2]);
            max.state.selected = 3;
            max.cap = valid;
            let mut bottom = Replay::with_counts(&[2, if valid { 2 } else { 1 }]);
            bottom.state.selected = 2;
            bottom.at_bottom = true;
            bottom.cells = grids().sparse.cells;
            let mut filled = Replay::with_counts(&[4, if valid { 4 } else { 3 }]);
            filled.state.selected = 4;
            filled.cells = grids().same_target.remove(0).1.cells;
            for (mut io, batch) in [(max, inventory), (bottom, inventory), (filled, full)] {
                io.fail_decide = fail_decide;
                let result = select_materials(&mut io, batch);
                assert_eq!(result.is_ok(), valid);
                if valid {
                    assert_eq!(result.unwrap(), !fail_decide);
                }
                assert_eq!(
                    io.events.iter().filter(|e| **e == Decide).count(),
                    usize::from(valid)
                );
                assert_eq!(io.state.committed, valid && !fail_decide);
                assert_eq!(io.confirm(batch.stage).is_ok(), valid && !fail_decide);
                assert_eq!(io.events.contains(&Wait(850)), valid && !fail_decide);
                assert!(io.counts.is_empty());
            }
        }
    }
}

#[test]
fn automatic_preselection_and_delayed_counter_do_not_trigger_further_card_taps() {
    let batch = Batch::new(StrategyStage::PacketSelected, false, 0);
    let mut io = Replay::with_counts(&[7]);
    assert!(select_materials(&mut io, batch).unwrap());
    assert_eq!(io.events, [Count(7), Clear, Wait(700)]);
    io.state.selected = 1;
    io.state.pending = true;
    for _ in 1..MATERIAL_PENDING_COUNTER_MAX_WAITS {
        io.counts.push_back(0);
        assert!(select_materials(&mut io, batch).unwrap());
    }
    io.counts.push_back(0);
    assert!(select_materials(&mut io, batch).is_err());
    assert!(!io.events.contains(&Grid));
    assert!(!io.state.committed);
}

#[test]
fn reset_precedes_grid_validation_and_failures_never_advance_the_list() {
    let mut grid = grids().sparse;
    let mut state = MaterialSelection::new(Vec::new());
    let y = grid.diagnostics.scrollbar_thumb_y.unwrap();
    assert_eq!(state.observe_grid(&grid).unwrap(), page::GridStep::Reset(y));
    grid.diagnostics.scrollbar_thumb_top_y = Some(0.275);
    assert_eq!(state.observe_grid(&grid).unwrap(), page::GridStep::Ready);
    grid.cells[0].valid = false;
    for _ in 1..GRID_READ_MAX_FAILURES {
        assert_eq!(state.observe_grid(&grid).unwrap(), page::GridStep::Retry);
    }
    assert!(state.observe_grid(&grid).is_err());
    assert_eq!(state.scrolls, 0);
}

#[test]
fn sparse_last_page_excludes_locked_cards_and_finishes_an_empty_inventory_without_deciding() {
    let mut io = Replay::with_counts(&[0, 0]);
    io.cells = grids().sparse.cells;
    let inventory = Batch::new(StrategyStage::BombSelectedForFeed, true, 0);
    assert!(select_materials(&mut io, inventory).unwrap());
    io.at_bottom = true;
    assert!(!select_materials(&mut io, inventory).unwrap());
    assert!(io.finished.get());
    assert_eq!(
        io.events,
        [
            Count(0),
            Grid,
            Bottom,
            Scroll,
            Wait(700),
            Count(0),
            Grid,
            Bottom
        ]
    );
    assert!(!io.state.committed);
}

#[test]
fn packet_batch_consumes_one_matching_fingerprint_per_successful_tap() {
    let mut io = Replay::with_counts(&[0, 1]);
    let mut cell = grids().sparse.cells[5].clone();
    assert!(cell.locked);
    io.state.remaining = vec![cell.art_fingerprint.clone()];
    io.cells.push(cell.clone());
    cell.locked = false;
    cell.col = 6;
    io.cells.push(cell);
    let batch = Batch::new(StrategyStage::BombSelectedForFeed, false, 1);
    assert!(select_materials(&mut io, batch).unwrap());
    assert!(io.state.remaining.is_empty());
    assert_eq!(
        io.events,
        [
            Count(0),
            Grid,
            Pick(0, 6),
            Wait(180),
            Count(1),
            Decide,
            Wait(850)
        ]
    );
}
