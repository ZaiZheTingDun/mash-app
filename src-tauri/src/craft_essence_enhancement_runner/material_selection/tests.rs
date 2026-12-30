use super::super::control_tests::{elapse, pause_in_wait, runner, setup};
use crate::automation_control::test_support::{drive, element, tap};
use serde_json::json;

use super::*;
use crate::screen::ReadCraftEssenceGridResult;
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
    events: Vec<Event>,
}

impl Replay {
    fn with_counts(counts: &[u8]) -> Self {
        Self {
            counts: counts.iter().copied().collect(),
            ..Self::default()
        }
    }

    fn confirm(&mut self, stage: StrategyStage) -> AutomationResult<()> {
        enhancement_flow::confirm_enhancement(stage, self.state.committed, |point| {
            assert_eq!(
                point.to_physical(1920, 1080),
                ENHANCE_CONFIRM_BUTTON.to_physical(1920, 1080)
            );
            self.events.push(Confirm);
            Ok(())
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
    fn input(&mut self, input: Input<'_>) -> AutomationResult<()> {
        self.events.push(match input {
            Input::Clear => Clear,
            Input::Card(cell) => Pick(cell.row, cell.col),
            Input::Decide => Decide,
            Input::Scroll => Scroll,
        });
        if self.fail_decide && self.events.last() == Some(&Decide) {
            return Err("点击失败".into());
        }
        Ok(())
    }
    fn status(&self, _: &str) {}
    fn wait(&mut self, ms: u64) -> AutomationResult<()> {
        self.events.push(Wait(ms));
        Ok(())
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
        assert_eq!(select_materials(&mut io, packet).unwrap(), Step::Continue);
        assert!(io.state.pending);
        assert!(io.confirm(packet.stage).is_err());
        assert_eq!(select_materials(&mut io, packet).unwrap(), Step::Continue);
        assert!(!io.state.same_copy);
        assert_eq!(select_materials(&mut io, packet).unwrap(), Step::Continue);
        assert!(io.state.same_copy && !io.state.pending);
        io.confirm(packet.stage).unwrap();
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
        assert_eq!(
            select_materials(&mut base_io, base).unwrap(),
            Step::Continue
        );
        base_io.confirm(base.stage).unwrap();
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
                assert_eq!(result.is_ok(), valid && !fail_decide);
                if valid && fail_decide {
                    assert_eq!(result.unwrap_err().to_string(), "点击失败");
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
    assert_eq!(select_materials(&mut io, batch).unwrap(), Step::Continue);
    assert_eq!(io.events, [Count(7), Clear, Wait(700)]);
    io.state.selected = 1;
    io.state.pending = true;
    for _ in 1..MATERIAL_PENDING_COUNTER_MAX_WAITS {
        io.counts.push_back(0);
        assert_eq!(select_materials(&mut io, batch).unwrap(), Step::Continue);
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
    assert_eq!(
        select_materials(&mut io, inventory).unwrap(),
        Step::Continue
    );
    io.at_bottom = true;
    assert!(matches!(
        select_materials(&mut io, inventory).unwrap(),
        Step::Finished {
            screen: "MaterialSelect",
            ..
        }
    ));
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
    assert_eq!(select_materials(&mut io, batch).unwrap(), Step::Continue);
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

fn counter(n: u8) -> serde_json::Value {
    json!({"fullText": format!("{n}/20")})
}

#[test]
fn material_density_is_checked_independently_before_filtering() {
    for already_max in [false, true] {
        let mut replies = vec![element(true), element(already_max)];
        if !already_max {
            replies.push(element(true));
        }
        replies.push(counter(0));
        let (mut touch, mut client, mut rig) = setup(replies);
        let mut runner = runner(
            &mut touch,
            &mut client,
            &rig,
            CraftEssenceEnhancementMode::QpEfficient,
        );
        drive(
            &mut rig,
            || {
                runner.handle_craft_essence_select(true)?;
                // Resume on the main screen after selecting the packet base.
                runner.strategy_stage = StrategyStage::PacketSelected;
                runner.handle_strategy_main(false)?;
                runner.handle_strategy_material_select()
            },
            |rig| {
                elapse(rig, 800);
                elapse(rig, 850);
                if !already_max {
                    elapse(rig, 500);
                }
                elapse(rig, 800);
            },
        )
        .unwrap();
        let mut actions = vec![tap(FILTER_BUTTON), tap(MATERIAL_SELECT_BUTTON)];
        if !already_max {
            actions.push(tap(GRID_DENSITY_BUTTON));
        }
        actions.push(tap(FILTER_BUTTON));
        assert_eq!(rig.actions(), actions);
        assert_eq!(
            client.scripted_requests()[1]["element"],
            "button_scale_level_3"
        );
    }
}

#[test]
fn unconfirmed_material_density_stops_on_the_material_screen_before_selecting_cards() {
    let (mut touch, mut client, mut rig) = setup(vec![element(false); 4]);
    let mut runner = runner(
        &mut touch,
        &mut client,
        &rig,
        CraftEssenceEnhancementMode::QpEfficient,
    );
    runner.strategy_stage = StrategyStage::PacketSelected;
    let err = drive(
        &mut rig,
        || runner.handle_strategy_material_select(),
        |rig| {
            for _ in 0..3 {
                elapse(rig, 500);
            }
        },
    )
    .unwrap_err();
    assert_eq!(err.screen(), "MaterialSelect");
    assert!(err.to_string().contains("button_scale_level_3"));
    assert_eq!(rig.actions(), vec![tap(GRID_DENSITY_BUTTON); 3]);
}

#[test]
fn card_and_decide_resume_the_remaining_wait_without_reusing_a_packet() {
    let mut packet = grids().sparse.cells[5].clone();
    packet.locked = false;
    let (mut touch, mut client, mut rig) = setup([
        counter(0),
        element(false),
        json!({"found":true, "cells":[packet], "diagnostics":{"scrollbarThumbY":0.3}}),
        counter(1),
        element(false),
    ]);
    let mut runner = runner(
        &mut touch,
        &mut client,
        &rig,
        CraftEssenceEnhancementMode::QpEfficient,
    );
    runner.strategy_stage = StrategyStage::BombSelectedForFeed;
    runner.packet_fingerprints = vec![packet.art_fingerprint.clone()];
    runner.reset_material_selection();
    runner.filter_two_star_enabled = Some(false);
    runner.order_configured = true;
    runner.materials.density_checked = true;
    drive(
        &mut rig,
        || -> AutomationResult<()> {
            runner.handle_strategy_material_select()?;
            // A residual list frame after a successful Decide must not repeat the submission.
            runner.handle_strategy_material_select()?;
            Ok(())
        },
        |rig| {
            pause_in_wait(rig, 180, 80);
            pause_in_wait(rig, 850, 300);
            elapse(rig, 500);
        },
    )
    .unwrap();
    assert!(runner.materials.committed);
    assert_eq!(runner.materials.selected, 1);
    assert!(runner.materials.remaining.is_empty());
    assert_eq!(runner.materials.seen.len(), 1);
    assert_eq!(
        rig.actions(),
        [
            tap(batch::cell_center(&packet)),
            tap(MATERIAL_DECIDE_BUTTON)
        ]
    );
    assert_eq!(client.scripted_requests().len(), 5);
}

#[test]
fn a_stuck_list_after_submission_uses_the_existing_conflict_budget_without_resubmitting() {
    let (mut touch, mut client, mut rig) = setup([]);
    let mut runner = runner(
        &mut touch,
        &mut client,
        &rig,
        CraftEssenceEnhancementMode::QpEfficient,
    );
    runner.strategy_stage = StrategyStage::PacketSelected;
    runner.materials.committed = true;
    let err = drive(
        &mut rig,
        || {
            runner.handle_strategy_material_select()?;
            runner.handle_strategy_material_select()?;
            runner.handle_strategy_material_select()
        },
        |rig| {
            elapse(rig, 500);
            pause_in_wait(rig, 500, 300);
        },
    )
    .unwrap_err();
    assert_eq!(err.screen(), "MaterialSelect");
    assert!(err.to_string().contains("素材已提交"));
    assert!(rig.actions().is_empty());
    assert!(client.scripted_requests().is_empty());
}

#[test]
fn same_copy_counter_retries_survive_pause_and_stop_without_confirmation() {
    let (mut touch, mut client, mut rig) = setup([counter(0), counter(0)]);
    let mut runner = runner(
        &mut touch,
        &mut client,
        &rig,
        CraftEssenceEnhancementMode::QpEfficient,
    );
    runner.strategy_stage = StrategyStage::PacketSelected;
    runner.materials.selected = 1;
    runner.materials.pending = true;
    runner.materials.density_checked = true;
    let err = drive(
        &mut rig,
        || {
            runner.handle_strategy_material_select()?;
            runner.handle_strategy_material_select()
        },
        |rig| {
            pause_in_wait(rig, 500, 200);
            rig.wait(500);
            rig.control.request_stop();
        },
    )
    .unwrap_err();
    assert!(err.is_cancelled());
    assert_eq!(runner.materials.pending_waits, 2);
    assert!(runner.materials.pending);
    assert!(!runner.materials.same_copy);
    assert!(!runner.materials.committed);
    assert!(rig.actions().is_empty());
}

#[test]
fn stop_mid_batch_preserves_the_one_successful_tap_and_skips_remaining_cards() {
    let grid = grids().same_target.remove(0).1;
    let (mut touch, mut client, mut rig) = setup([counter(0), element(false), json!(grid)]);
    let mut runner = runner(
        &mut touch,
        &mut client,
        &rig,
        CraftEssenceEnhancementMode::QpEfficient,
    );
    runner.strategy_stage = StrategyStage::BombBaseSelected;
    runner.filter_two_star_enabled = Some(false);
    runner.order_configured = true;
    runner.materials.density_checked = true;
    runner.materials.reset_needed = false;
    let err = drive(
        &mut rig,
        || runner.handle_strategy_material_select(),
        |rig| {
            rig.wait(180);
            rig.pause();
            rig.devices.begin_close();
        },
    )
    .unwrap_err();
    assert!(err.is_cancelled());
    assert_eq!(runner.materials.selected, 1);
    assert!(!runner.materials.committed);
    assert_eq!(rig.actions(), [tap(batch::cell_center(&grid.cells[0]))]);
    assert_eq!(client.scripted_requests().len(), 3);
}
