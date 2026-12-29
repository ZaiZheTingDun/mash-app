use super::*;
use crate::pinned_support::{test_target, PinnedSupports};
use crate::runner::support::runtime::{selection, Selection};

fn row(id: u8, y: f64) -> Row {
    Row {
        anchor: NormRect {
            x: 0.846,
            y,
            w: 0.079,
            h: 0.05,
        },
        master_score: Some(0.55),
        portrait_score: Some(0.98),
        name_score: Some(0.92),
        np_score: Some(0.94),
        signature: vec![id * 20; 256],
    }
}

fn page(first: u8, position: Position) -> Frame {
    let (a, b) = match position {
        Position::Top => (0.25, 0.45),
        Position::Bottom => (0.75, 0.95),
        _ => (0.4, 0.6),
    };
    Frame {
        stream_id: "live".into(),
        frame_id: 0,
        screen: "SupportSelect".into(),
        rows: vec![row(first, 0.28), row(first + 1, 0.56)],
        scrollbar: if position == Position::Missing {
            Scrollbar::default()
        } else {
            Scrollbar {
                thumb_start: Some(Point::new(0.98, a)),
                thumb_end: Some(Point::new(0.98, b)),
                at_top: position == Position::Top,
                at_bottom: position == Position::Bottom,
            }
        },
        refresh_available: true,
        refresh_confirm: false,
    }
}

fn hit(mut page: Frame, index: usize) -> Frame {
    page.rows[index].master_score = Some(0.96);
    page
}

struct Replay {
    search: Search,
    now: Instant,
    frame_id: u64,
    operations: Vec<Action>,
}

impl Replay {
    fn new() -> Self {
        let now = Instant::ZERO;
        Self {
            search: Search::new(now),
            now,
            frame_id: 0,
            operations: vec![],
        }
    }

    fn show(&mut self, page: &Frame) -> Action {
        self.now += Duration::from_millis(300);
        self.frame_id += 1;
        let mut frame = page.clone();
        frame.frame_id = self.frame_id;
        let action = self.search.observe(Some(frame), self.now);
        if matches!(action, Action::Refresh) {
            self.search.refresh_count += 1;
        }
        if !matches!(action, Action::Wait) {
            self.operations.push(action);
        }
        action
    }

    fn scan_initial_list(&mut self) {
        let top = page(1, Position::Top);
        let bottom = page(2, Position::Bottom);
        assert!(matches!(self.show(&top), Action::Wait));
        assert!(matches!(self.show(&top), Action::Scroll));
        assert!(matches!(self.show(&bottom), Action::Wait));
        assert!(matches!(self.show(&bottom), Action::Notify));
        assert_eq!(self.search.refresh_count, 0);
    }
}

#[test]
fn pinned_search_owns_empty_ce_only_ordinary_and_grand_selections() {
    let mut config: RunConfig =
        serde_json::from_value(crate::runner::tests::minimal_run_config_json()).unwrap();
    let pins = PinnedSupports::default();
    let profile = uuid::Uuid::new_v4();
    pins.replace(profile, config.project_id.clone(), test_target());
    let check = |config: &RunConfig| {
        let cn = pins.get(profile, &config.project_id, Server::Cn);
        let Selection::Pinned(target) = selection(config, cn) else {
            panic!("ordinary route")
        };
        assert_eq!(target.servant_name, "梅林");
        // Mixed-list pages have no Grand boundary in the fixed-target route.
        let mut r = Replay::new();
        let top = page(1, Position::Top);
        let bottom = hit(page(2, Position::Bottom), 1);
        for f in [&top, &top, &bottom, &bottom] {
            r.show(f);
        }
        assert!(matches!(&r.operations[..], [Action::Scroll, Action::Select(p)] if p.y > 0.55));
        selection(config, pins.get(profile, &config.project_id, Server::Jp))
    };
    assert!(matches!(check(&config), Selection::First));
    config.support_craft_essence_id = Some(1001);
    assert!(matches!(check(&config), Selection::CraftEssence));
    config.support_servant_id = Some(316);
    config.support_skill_level_mins = [Some(10); 3];
    assert!(matches!(check(&config), Selection::Servant(316)));
    config.support_grand_mode = true;
    config.support_grand_craft_essence_ids[0] = Some(111);
    assert!(matches!(check(&config), Selection::Servant(316)));
}

#[test]
fn first_screen_hit_is_rechecked_and_both_touch_backends_stay_left_of_details() {
    let f = hit(page(1, Position::Middle), 1);
    let mut r = Replay::new();
    r.show(&f);
    r.show(&f);
    let [Action::Select(point)] = &r.operations[..] else {
        panic!("unexpected {:?}", r.operations)
    };
    let a = f.rows[1].anchor;
    // ADB and scrcpy share this physical jitter bound.
    let jitter = crate::touch::TOUCH_JITTER_PX;
    for (width, height) in [(1280, 720), (1600, 900), (1920, 1080), (2560, 1440)] {
        let (x, y) = point.to_physical(width, height);
        assert!(x as i32 + jitter < (a.x * width as f64) as i32);
        assert!(y as i32 - jitter > (a.y * height as f64) as i32);
        assert!(y as i32 + jitter < ((a.y + a.h) * height as f64) as i32);
    }
}

#[test]
fn stale_frames_moved_rows_overlays_and_stream_changes_invalidate_taps() {
    let mut r = Replay::new();
    let mut f = hit(page(1, Position::Middle), 1);
    r.show(&f);
    f.frame_id = r.frame_id;
    assert!(matches!(
        r.search.observe(Some(f.clone()), r.now),
        Action::Wait
    ));
    let mut reordered = hit(page(2, Position::Bottom), 0);
    r.show(&reordered);
    reordered.stream_id = "reconnected".into();
    r.show(&reordered);
    let mut overlay = reordered.clone();
    overlay.screen = "Unknown".into();
    r.show(&overlay);
    r.show(&reordered);
    assert!(r.operations.is_empty());
    assert!(matches!(r.show(&reordered), Action::Select(p) if p.y < 0.4));
}

#[test]
fn close_runner_up_and_conflicting_or_missing_scores_never_select() {
    let f = hit(page(1, Position::Middle), 1);
    for change in [
        |f: &mut Frame| f.rows[0].master_score = Some(0.85),
        |f: &mut Frame| f.rows[0].master_score = Some(0.95),
        |f: &mut Frame| f.rows[1].portrait_score = Some(0.5),
        |f: &mut Frame| f.rows[1].name_score = None,
        |f: &mut Frame| f.rows[1].np_score = Some(0.75),
    ] {
        let mut f = f.clone();
        change(&mut f);
        let mut r = Replay::new();
        r.show(&f);
        r.show(&f);
        assert!(matches!(&r.operations[..], [Action::Scroll]));
    }
}

#[test]
fn starting_in_the_middle_scans_towards_the_bottom_across_multiple_motion_frames() {
    let mut r = Replay::new();
    let middle = page(1, Position::Middle);
    let mut moving = middle.clone();
    moving.rows[1].anchor.y = 0.44;
    let next = page(2, Position::Middle);
    let bottom = hit(page(3, Position::Bottom), 1);
    for f in [&middle, &middle, &moving, &next, &next, &bottom, &bottom] {
        r.show(f);
    }
    assert!(matches!(
        &r.operations[..],
        [Action::Scroll, Action::Scroll, Action::Select(p)] if p.y > 0.55
    ));
}

#[test]
fn starting_at_the_bottom_never_scrolls_back_to_the_top() {
    let mut r = Replay::new();
    let bottom = page(2, Position::Bottom);
    for _ in 0..3 {
        r.show(&bottom);
    }
    assert!(matches!(
        &r.operations[..],
        [Action::Notify, Action::Refresh]
    ));
}

#[test]
fn a_new_view_after_each_downward_scroll_counts_as_progress_without_overlapping_rows() {
    let mut r = Replay::new();
    for first in [1, 3, 5, 7] {
        let middle = page(first, Position::Middle);
        assert!(matches!(r.show(&middle), Action::Wait));
        assert!(matches!(r.show(&middle), Action::Scroll));
        r.now += SUPPORT_REFRESH_AVAILABLE_TIMEOUT / 2;
    }
    let bottom = page(9, Position::Bottom);
    assert!(matches!(r.show(&bottom), Action::Wait));
    assert!(matches!(r.show(&bottom), Action::Notify));
}

#[test]
fn missing_thumb_and_stalled_scroll_do_not_exhaust_a_long_list() {
    let mut r = Replay::new();
    let middle = page(2, Position::Middle);
    let absent = page(2, Position::Missing);
    let mut contradiction = middle.clone();
    contradiction.scrollbar.at_bottom = true;
    for f in [
        &middle,
        &middle,
        &middle,
        &absent,
        &absent,
        &absent,
        &contradiction,
        &middle,
        &middle,
    ] {
        r.show(f);
    }
    assert!(r.operations.iter().all(|op| matches!(op, Action::Scroll)));
    r.now += SUPPORT_REFRESH_AVAILABLE_TIMEOUT;
    assert!(matches!(
        r.show(&middle),
        Action::Pause(SearchIssue::Unreadable)
    ));
}

#[test]
fn no_thumb_short_list_must_stay_stationary_after_one_downward_scroll() {
    let mut r = Replay::new();
    let short = page(1, Position::Missing);
    assert!(matches!(r.show(&short), Action::Wait));
    assert!(matches!(r.show(&short), Action::Scroll));
    assert!(matches!(r.show(&short), Action::Wait));
    assert!(matches!(r.show(&short), Action::Notify));
}

#[test]
fn natural_update_during_cooldown_cancels_the_refresh() {
    let mut r = Replay::new();
    r.scan_initial_list();
    let mut cold = page(2, Position::Bottom);
    cold.refresh_available = false;
    r.show(&cold);
    let new = hit(page(7, Position::Top), 0);
    assert!(matches!(r.show(&new), Action::Wait));
    assert!(matches!(r.show(&new), Action::Select(_)));
    assert_eq!(r.search.refresh_count, 0);
}

#[test]
fn exactly_99_refreshes_one_reminder_and_a_full_final_search() {
    for found_on_final in [false, true] {
        let mut r = Replay::new();
        r.scan_initial_list();
        let top = page(1, Position::Top);
        let mut bottom = page(2, Position::Bottom);
        let mut dialog = bottom.clone();
        dialog.refresh_confirm = true;
        dialog.screen = "SupportRefreshConfirm".into();
        dialog.rows.clear();
        for count in 1..=99 {
            assert!(matches!(r.show(&bottom), Action::Refresh));
            assert!(matches!(r.show(&dialog), Action::Wait));
            assert!(matches!(r.show(&dialog), Action::Wait));
            assert!(matches!(r.show(&dialog), Action::Confirm));
            assert!(matches!(r.show(&dialog), Action::Wait));
            assert_eq!(r.search.refresh_count, count);
            assert!(matches!(r.show(&top), Action::Wait));
            assert!(matches!(r.show(&top), Action::Scroll));
            if count == 99 && found_on_final {
                bottom = hit(bottom, 1);
            }
            assert!(matches!(r.show(&bottom), Action::Wait));
            let action = r.show(&bottom);
            if count < 99 {
                assert!(matches!(action, Action::Wait));
            } else if found_on_final {
                assert!(matches!(action, Action::Select(_)));
            } else {
                assert!(matches!(action, Action::Pause(SearchIssue::Exhausted)));
            }
        }
        assert_eq!(
            r.operations
                .iter()
                .filter(|a| matches!(a, Action::Notify))
                .count(),
            1
        );
        assert_eq!(r.search.refresh_count, 99);
        r.search = Search::new(r.now);
        assert!(r.search.previous.is_none());
        r.scan_initial_list();
    }
}

#[test]
fn pause_reasons_distinguish_inaccessible_frames_cooldown_and_stuck_confirmation() {
    let mut r = Replay::new();
    assert!(matches!(r.search.observe(None, r.now), Action::Wait));
    r.now += SUPPORT_REFRESH_AVAILABLE_TIMEOUT;
    assert!(matches!(
        r.search.observe(None, r.now),
        Action::Pause(SearchIssue::Unreadable)
    ));
    for available in [true, false] {
        let mut r = Replay::new();
        r.scan_initial_list();
        let mut f = page(2, Position::Bottom);
        f.refresh_available = available;
        r.show(&f);
        r.now += SUPPORT_REFRESH_AVAILABLE_TIMEOUT;
        if available {
            assert!(matches!(
                r.search.observe(None, r.now),
                Action::Pause(SearchIssue::Confirmation)
            ));
        } else {
            assert!(matches!(r.show(&f), Action::Pause(SearchIssue::Cooldown)));
        }
        assert_eq!(r.search.refresh_count, u32::from(available));
    }
}

#[test]
fn a_refresh_without_a_dialog_still_waits_for_redraw_before_scanning() {
    let mut r = Replay::new();
    r.scan_initial_list();
    assert!(matches!(
        r.show(&page(2, Position::Bottom)),
        Action::Refresh
    ));
    let top = hit(page(1, Position::Top), 0);
    for _ in 0..3 {
        assert!(matches!(r.show(&top), Action::Wait));
    }
    r.now += SUPPORT_REFRESH_DIALOG_APPEAR_TIMEOUT + SUPPORT_REFRESH_SETTLE;
    assert!(matches!(r.show(&top), Action::Wait));
    assert!(matches!(r.show(&top), Action::Select(_)));
    assert_eq!(r.search.refresh_count, 1);
}

fn requested_refresh() -> (Replay, Frame) {
    let mut r = Replay::new();
    r.scan_initial_list();
    let bottom = page(2, Position::Bottom);
    assert!(matches!(r.show(&bottom), Action::Refresh));
    let mut dialog = bottom.clone();
    dialog.refresh_confirm = true;
    dialog.screen = "SupportRefreshConfirm".into();
    dialog.rows.clear();
    (r, dialog)
}

#[test]
fn resuming_rechecks_rows_and_preserves_the_refresh_in_progress() {
    let (mut r, dialog) = requested_refresh();
    assert!(matches!(r.show(&dialog), Action::Wait));
    r.now += SUPPORT_REFRESH_DIALOG_CONFIRM_SETTLE;
    r.search.resume_after_manual_pause();
    // The interrupted probe read a frame newer than the last one passed to
    // observe. The same cached frame can be returned right after resume.
    assert!(matches!(r.show(&dialog), Action::Wait));
    let frozen = r.search.previous.clone();
    assert!(matches!(
        r.search.observe(frozen.clone(), r.now),
        Action::Wait
    ));
    // Waiting for a newer frame can time out and drop the sidecar cursor.
    r.now += Duration::from_millis(350);
    assert!(matches!(r.search.observe(None, r.now), Action::Wait));
    assert!(matches!(r.search.observe(frozen, r.now), Action::Wait));
    assert!(matches!(r.show(&dialog), Action::Confirm));
    r.search.resume_after_manual_pause();
    assert!(matches!(r.show(&dialog), Action::Wait));

    let target = hit(page(3, Position::Top), 0);
    assert!(matches!(r.show(&target), Action::Wait));
    r.search.resume_after_manual_pause();
    assert!(matches!(r.show(&target), Action::Wait));
    assert!(matches!(r.show(&target), Action::Select(_)));
    assert_eq!(r.search.refresh_count, 1);
    assert!(r.search.reminded);
}

#[test]
fn resumed_refresh_ignores_a_cached_list_even_after_the_redraw_wait() {
    let (mut r, dialog) = requested_refresh();
    let cached_list = r.search.previous.clone();
    r.now += SUPPORT_REFRESH_DIALOG_APPEAR_TIMEOUT + SUPPORT_REFRESH_SETTLE;
    r.search.resume_after_manual_pause();

    // The stream stalled at the frame that prompted the refresh.
    assert!(matches!(r.search.observe(cached_list, r.now), Action::Wait));
    assert!(matches!(r.show(&dialog), Action::Wait));
    assert!(matches!(r.show(&dialog), Action::Wait));
    assert!(matches!(r.show(&dialog), Action::Confirm));
    assert_eq!(r.search.refresh_count, 1);
}

#[test]
fn resumed_refresh_without_a_dialog_resumes_scanning_on_a_newer_list() {
    let (mut r, _) = requested_refresh();
    r.now += SUPPORT_REFRESH_DIALOG_APPEAR_TIMEOUT + SUPPORT_REFRESH_SETTLE;
    r.search.resume_after_manual_pause();

    let top = hit(page(1, Position::Top), 0);
    assert!(matches!(r.show(&top), Action::Wait));
    assert!(matches!(r.show(&top), Action::Wait));
    assert!(matches!(r.show(&top), Action::Select(_)));
}

#[test]
fn resumed_confirmation_accepts_a_newer_frame_across_a_gap() {
    let (mut r, dialog) = requested_refresh();
    r.search.resume_after_manual_pause();
    assert!(matches!(r.show(&dialog), Action::Wait));
    // The next frame arrives after the sidecar's 350 ms wait expires.
    r.now += Duration::from_millis(350);
    assert!(matches!(r.search.observe(None, r.now), Action::Wait));
    assert!(matches!(r.show(&dialog), Action::Confirm));
    assert!(matches!(r.show(&dialog), Action::Wait));
}

#[test]
fn resumed_confirmation_rechecks_a_replacement_stream_after_a_gap() {
    let (mut r, mut dialog) = requested_refresh();
    r.search.resume_after_manual_pause();
    assert!(matches!(r.show(&dialog), Action::Wait));
    r.now += SUPPORT_REFRESH_DIALOG_CONFIRM_SETTLE;
    assert!(matches!(r.search.observe(None, r.now), Action::Wait));

    // A higher frame number on a different stream is not evidence of progress.
    dialog.stream_id = "reconnected".into();
    assert!(matches!(r.show(&dialog), Action::Wait));
    r.now += Duration::from_millis(350);
    assert!(matches!(r.search.observe(None, r.now), Action::Wait));
    assert!(matches!(r.show(&dialog), Action::Confirm));
}

#[test]
fn resumed_confirmation_keeps_its_deadline_across_stream_changes_and_pauses() {
    let (mut r, mut dialog) = requested_refresh();
    r.search.resume_after_manual_pause();
    assert!(matches!(r.show(&dialog), Action::Wait));
    let deadline = r.search.progress_at + SUPPORT_REFRESH_DIALOG_DISMISS_TIMEOUT;
    r.now += SUPPORT_REFRESH_DIALOG_CONFIRM_SETTLE;
    dialog.stream_id = "reconnected".into();
    assert!(matches!(r.show(&dialog), Action::Wait));
    r.search.resume_after_manual_pause();
    assert!(matches!(r.show(&dialog), Action::Wait));
    let frozen = r.search.previous.clone();
    assert!(matches!(
        r.search.observe(frozen, deadline),
        Action::Pause(SearchIssue::Confirmation)
    ));
}

#[test]
fn resuming_cooldown_discards_cached_rows_but_keeps_progress_and_budget() {
    let mut r = Replay::new();
    r.scan_initial_list();
    r.search.refresh_count = 3;
    let progress_at = r.search.progress_at;
    let bottom = page(2, Position::Bottom);
    r.search.resume_after_manual_pause();
    assert!(r.search.previous.is_none());
    assert_eq!(r.search.progress_at, progress_at);
    assert!(r.search.reminded);
    assert!(matches!(r.show(&bottom), Action::Wait));
    assert!(matches!(r.show(&bottom), Action::Refresh));
    assert_eq!(r.search.refresh_count, 4);
}

#[test]
fn cooldown_resumes_with_the_remaining_interval_or_stops_without_another_probe() {
    use std::sync::mpsc;

    let limit = Duration::from_secs(5);
    for stop in [false, true] {
        let run = Arc::new(BattleRunHandle::for_test(
            uuid::Uuid::new_v4(),
            RunnerState::Running,
            None,
        ));
        run.control.set_test_time(Duration::ZERO);
        run.set_paused(true).unwrap();
        let worker = run.clone();
        let (send, states) = mpsc::channel();
        let (finish, result) = mpsc::channel();
        thread::spawn(move || {
            let waited = worker.wait_at_boundary(
                SUPPORT_REFRESH_AVAILABLE_POLL,
                &mut RunStatistics::new(None),
                |_| send.send(worker.state.lock().unwrap().status()).unwrap(),
            );
            finish.send(waited).unwrap();
        });

        assert_eq!(states.recv_timeout(limit).unwrap(), "paused");
        let held = Duration::from_secs(20);
        run.control.set_test_time(held);
        if stop {
            run.request_stop();
            assert!(matches!(
                result.recv_timeout(limit).unwrap(),
                Err(AutomationError::Cancelled)
            ));
        } else {
            run.set_paused(false).unwrap();
            assert_eq!(states.recv_timeout(limit).unwrap(), "running");
            assert!(matches!(result.try_recv(), Err(mpsc::TryRecvError::Empty)));
            run.control
                .set_test_time(held + SUPPORT_REFRESH_AVAILABLE_POLL);
            assert!(matches!(result.recv_timeout(limit).unwrap(), Ok(true)));
        }
        assert!(states.try_recv().is_err());
    }
}
