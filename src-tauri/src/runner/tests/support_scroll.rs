use super::*;

#[test]
fn scroll_delta_falls_back_to_fixed_when_no_anchors() {
    assert!((scroll_support_list_delta(&[]) - SUPPORT_SCROLL_FALLBACK_DELTA).abs() < 1e-9);
}

#[test]
fn scroll_delta_moves_last_anchor_to_first_row_target() {
    let anchors = vec![anchor_at_y(0.364), anchor_at_y(0.642), anchor_at_y(0.919)];
    let delta = scroll_support_list_delta(&anchors);
    assert!((delta - (0.919 - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y)).abs() < 1e-9);
    let new_position_of_last_button = 0.919 - delta;
    assert!((new_position_of_last_button - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y).abs() < 1e-9);
}

#[test]
fn scroll_delta_uses_last_anchor_even_with_two_visible_buttons() {
    let anchors = vec![anchor_at_y(0.62), anchor_at_y(0.92)];
    let delta = scroll_support_list_delta(&anchors);
    assert!(
        (delta - (0.92 - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y)).abs() < 1e-9,
        "got {delta}"
    );
}

#[test]
fn scroll_delta_does_not_extrapolate_clipped_offscreen_buttons() {
    let anchors = vec![anchor_at_y(0.462), anchor_at_y(0.740)];
    let delta = scroll_support_list_delta(&anchors);
    assert!(
        (delta - (0.740 - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y)).abs() < 1e-9,
        "got {delta}"
    );
}

#[test]
fn scroll_delta_uses_last_anchor_near_screen_edge() {
    let anchors = vec![anchor_at_y(0.55), anchor_at_y(0.90)];
    let delta = scroll_support_list_delta(&anchors);
    assert!(
        (delta - (0.90 - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y)).abs() < 1e-9,
        "got {delta}"
    );
}

#[test]
fn scroll_delta_uses_single_visible_button() {
    let anchors = vec![anchor_at_y(0.50)];
    let delta = scroll_support_list_delta(&anchors);
    assert!((delta - (0.50 - SUPPORT_SCROLL_TARGET_TOP_ANCHOR_Y)).abs() < 1e-9);
}

#[test]
fn scroll_delta_clamps_unusually_large_distance() {
    // Pathological case: 4+ visible cards with the bottom button
    // way down at y=0.99. Even though the raw delta would be 0.71,
    // the clamp keeps the swipe inside `SUPPORT_SCROLL_MAX_DELTA`
    // so a misdetection can't fling the list past the bottom.
    let anchors = vec![
        anchor_at_y(0.28),
        anchor_at_y(0.50),
        anchor_at_y(0.72),
        anchor_at_y(0.99),
    ];
    let delta = scroll_support_list_delta(&anchors);
    assert!((delta - SUPPORT_SCROLL_MAX_DELTA).abs() < 1e-9);
}

#[test]
fn scroll_delta_independent_of_anchor_input_order() {
    // Runner must not depend on sidecar returning anchors sorted.
    let sorted = vec![anchor_at_y(0.30), anchor_at_y(0.55), anchor_at_y(0.80)];
    let shuffled = vec![anchor_at_y(0.80), anchor_at_y(0.30), anchor_at_y(0.55)];
    let from_sorted = scroll_support_list_delta(&sorted);
    let from_shuffled = scroll_support_list_delta(&shuffled);
    assert!((from_sorted - from_shuffled).abs() < 1e-9);
}

#[test]
fn format_scroll_debug_lists_sorted_anchor_positions() {
    // The shuffled-input case is intentional: the message must be
    // human-readable regardless of detector order so an operator
    // reading the debug log can quickly eyeball whether the row
    // pitch looks right.
    let anchors = vec![anchor_at_y(0.80), anchor_at_y(0.30), anchor_at_y(0.55)];
    let msg = format_scroll_debug(&anchors, 0.500, 0.78, 0.28, 588, 400);
    assert!(
        msg.contains("0.300, 0.550, 0.800"),
        "expected sorted anchor list in message, got: {msg}"
    );
    assert!(msg.contains("Δ=0.500"));
    assert!(msg.contains("n=3"));
    assert!(msg.contains("swipe=0.78→0.28"));
    assert!(msg.contains("(588ms+400ms settle)"));
}

#[test]
fn support_scroll_preserves_adb_wait_and_only_shortens_streamed_input() {
    assert_eq!(
        support_scroll_redraw_wait(crate::touch::TouchTiming::CommandBased),
        Duration::from_millis(450)
    );
    assert_eq!(
        support_scroll_redraw_wait(crate::touch::TouchTiming::Streamed),
        Duration::from_millis(150)
    );
}

#[test]
fn format_scroll_debug_handles_empty_anchors() {
    let msg = format_scroll_debug(
        &[],
        SUPPORT_SCROLL_FALLBACK_DELTA,
        0.78,
        0.38,
        SUPPORT_SCROLL_MIN_DURATION_MS,
        SUPPORT_SCROLL_SETTLE_MS,
    );
    assert!(
        msg.contains("无"),
        "empty anchors should render as 无, got: {msg}"
    );
    assert!(msg.contains("n=0"));
}

#[test]
fn scroll_duration_scales_linearly_with_delta_within_bounds() {
    // Mid-range delta: duration should equal `delta / velocity * 1000`,
    // i.e. the velocity-matched value, neither clamped to the min
    // nor the max.
    let delta = 0.556;
    let expected = (delta / SUPPORT_SCROLL_VELOCITY * 1000.0).round() as u32;
    assert!(expected > SUPPORT_SCROLL_MIN_DURATION_MS);
    assert!(expected < SUPPORT_SCROLL_MAX_DURATION_MS);
    assert_eq!(scroll_support_list_duration_ms(delta), expected);
}

#[test]
fn scroll_duration_clamped_at_minimum_for_tiny_deltas() {
    // A near-zero delta would compute a duration of just a few ms,
    // which the OS touch dispatcher may reject as too fast. The min
    // clamp keeps every swipe a deliberate gesture.
    assert_eq!(
        scroll_support_list_duration_ms(0.01),
        SUPPORT_SCROLL_MIN_DURATION_MS
    );
    assert_eq!(
        scroll_support_list_duration_ms(0.0),
        SUPPORT_SCROLL_MIN_DURATION_MS
    );
}

#[test]
fn scroll_duration_clamped_at_maximum_for_pathological_deltas() {
    // A pathological delta (e.g. detector returning an anchor near
    // y=1.0 on a misaligned frame) must not stall the runner with a
    // multi-second swipe.
    assert_eq!(
        scroll_support_list_duration_ms(5.0),
        SUPPORT_SCROLL_MAX_DURATION_MS
    );
}

fn scrollbar_tip(found: bool, x: f64, y: f64) -> crate::screen::ElementMatch {
    crate::screen::ElementMatch {
        found,
        x,
        y,
        score: if found { 0.97 } else { 0.5 },
        region: None,
    }
}

#[test]
fn support_scrollbar_middle_and_long_thumb_are_not_exhausted_on_first_scan() {
    let mut progress = SupportScrollEndProgress::default();
    for (top, bottom) in [(0.335, 0.395), (0.252, 0.85)] {
        assert_eq!(
            progress.observe(
                &scrollbar_tip(true, 0.980, top),
                &scrollbar_tip(true, 0.979, bottom),
                false,
                0
            ),
            SupportScrollEndDecision::Scrollable
        );
    }
}

#[test]
fn support_scrollbar_requires_a_valid_thumb_pair_at_the_bottom() {
    let mut progress = SupportScrollEndProgress::default();
    assert_eq!(
        progress.observe(
            &scrollbar_tip(true, 0.98, 0.91),
            &scrollbar_tip(true, 0.98, 0.96),
            true,
            2
        ),
        SupportScrollEndDecision::AtEnd
    );
    for (top, bottom) in [
        (
            scrollbar_tip(false, 0.98, 0.91),
            scrollbar_tip(true, 0.98, 0.96),
        ),
        (
            scrollbar_tip(true, 0.98, 0.91),
            scrollbar_tip(false, 0.98, 0.96),
        ),
        (
            scrollbar_tip(true, 0.90, 0.91),
            scrollbar_tip(true, 0.98, 0.96),
        ),
        (
            scrollbar_tip(true, 0.98, 0.97),
            scrollbar_tip(true, 0.98, 0.96),
        ),
    ] {
        assert_eq!(
            progress.observe(&top, &bottom, true, 2),
            SupportScrollEndDecision::Unconfirmed
        );
    }
    // A bottom-region false positive elsewhere cannot exhaust a middle thumb.
    assert_eq!(
        progress.observe(
            &scrollbar_tip(true, 0.98, 0.335),
            &scrollbar_tip(true, 0.98, 0.395),
            true,
            0
        ),
        SupportScrollEndDecision::Scrollable
    );
}

#[test]
fn support_scrollbar_absence_needs_an_intervening_scroll_attempt() {
    let mut progress = SupportScrollEndProgress::default();
    let missing = scrollbar_tip(false, 0.0, 0.0);
    assert_eq!(
        progress.observe(&missing, &missing, false, 0),
        SupportScrollEndDecision::Unconfirmed
    );
    assert_eq!(
        progress.observe(&missing, &missing, false, 0),
        SupportScrollEndDecision::Unconfirmed
    );
    assert_eq!(
        progress.observe(&missing, &missing, false, 1),
        SupportScrollEndDecision::NoScrollbar
    );
    // A new search starts from zero even if the previous one ended there.
    assert_eq!(
        progress.observe(&missing, &missing, false, 0),
        SupportScrollEndDecision::Unconfirmed
    );
}

#[test]
fn support_scrollbar_visible_or_partial_observation_clears_pending_absence() {
    let mut progress = SupportScrollEndProgress::default();
    let missing = scrollbar_tip(false, 0.0, 0.0);
    for partial in [false, true] {
        assert_eq!(
            progress.observe(&missing, &missing, false, 0),
            SupportScrollEndDecision::Unconfirmed
        );
        progress.observe(
            &scrollbar_tip(true, 0.98, 0.30),
            &scrollbar_tip(!partial, 0.98, 0.50),
            false,
            1,
        );
        assert_eq!(
            progress.observe(&missing, &missing, false, 2),
            SupportScrollEndDecision::Unconfirmed
        );
    }
    progress = SupportScrollEndProgress::default();
    progress.observe(&missing, &missing, false, 5);
    // Refresh resets the scroll counter, so an earlier miss is not reused.
    assert_eq!(
        progress.observe(&missing, &missing, false, 0),
        SupportScrollEndDecision::Unconfirmed
    );
}
