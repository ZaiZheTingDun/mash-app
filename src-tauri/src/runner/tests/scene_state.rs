use super::*;

// --- tick_scene_state -----------------------------------------------
//
// These cover the full state-transition matrix for the BATTLE m/n
// reading. The previous implementation reset `skills_executed` (and
// therefore re-fired skills) on every iteration where the CV read
// returned `None`, which double-fired skills any time the NP overlay
// covered the strip. The helper now treats failed reads as "stay
// put" so the bug can't come back without breaking these tests.

#[test]
fn tick_scene_state_first_successful_read_snaps_index_to_screen_scene() {
    // First successful read of scene 1 from a fresh runner. The
    // snap takes m=1 → index 0, which matches the runner's default
    // starting index, so behaviour is identical to the legacy
    // "lock in but don't advance" semantics for the m=1 case.
    let tick = tick_scene_state(None, 0, None, Some(1));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(1),
            current_scene_index: 0,
            needs_exec: true,
        }
    );
}

#[test]
fn tick_scene_state_first_successful_read_at_scene_two_snaps_to_index_one() {
    // Mid-quest start: the runner is launched while the screen is
    // already on scene 2/3. The first successful read must snap
    // current_scene_index to 1 so the user's second configured
    // command block runs — without the snap we would execute
    // block 0 for the actual scene 2 and only advance after the
    // *next* on-screen transition (i.e. when the screen moves to
    // 3/3), wasting block 1 entirely.
    let tick = tick_scene_state(None, 0, None, Some(2));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(2),
            current_scene_index: 1,
            needs_exec: true,
        }
    );
}

#[test]
fn tick_scene_state_delayed_first_read_at_scene_two_replaces_default_exec() {
    // First poll's CV read failed (e.g. NP overlay covered the
    // strip), so the runner emitted the default block 0. The next
    // poll succeeds with m=2: we must snap the index to 1 and
    // re-execute, otherwise the user's scene-2 block never fires
    // for the entire scene.
    let tick = tick_scene_state(None, 0, Some(0), Some(2));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(2),
            current_scene_index: 1,
            needs_exec: true,
        }
    );
}

#[test]
fn tick_scene_state_first_successful_read_at_scene_three_snaps_to_index_two() {
    // Same as the scene-2 case but proves the snap is general,
    // not a special-case of m=2.
    let tick = tick_scene_state(None, 0, None, Some(3));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(3),
            current_scene_index: 2,
            needs_exec: true,
        }
    );
}

#[test]
fn tick_scene_state_failed_read_after_lockin_holds_state_and_skips_exec() {
    // We executed scene 0 last iteration; the CV now fails (NP
    // overlay). Index must not advance, last_screen_scene must
    // stay at the previously locked value, and needs_exec must be
    // false so we don't double-fire skills.
    let tick = tick_scene_state(Some(1), 0, Some(0), None);
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(1),
            current_scene_index: 0,
            needs_exec: false,
        }
    );
}

#[test]
fn tick_scene_state_same_scene_read_skips_exec() {
    let tick = tick_scene_state(Some(1), 0, Some(0), Some(1));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(1),
            current_scene_index: 0,
            needs_exec: false,
        }
    );
}

#[test]
fn tick_scene_state_real_transition_advances_and_triggers_exec() {
    let tick = tick_scene_state(Some(1), 0, Some(0), Some(2));
    assert_eq!(
        tick,
        SceneTick {
            last_screen_scene: Some(2),
            current_scene_index: 1,
            needs_exec: true,
        }
    );
}

#[test]
fn tick_scene_state_failed_first_read_executes_default_index_zero() {
    // CV fails before we ever locked in a scene → we still want to
    // execute the configured first block so the runner doesn't
    // stall on a missing read. Subsequent successful reads must
    // not re-trigger execution for the same index.
    let first = tick_scene_state(None, 0, None, None);
    assert_eq!(
        first,
        SceneTick {
            last_screen_scene: None,
            current_scene_index: 0,
            needs_exec: true,
        }
    );
    // Caller would then mark executed_scene_index = Some(0). Next
    // iteration: still no successful read.
    let second = tick_scene_state(None, 0, Some(0), None);
    assert_eq!(second.needs_exec, false);
    // First successful read of scene 1: locks in but does NOT
    // advance the index (we never observed a transition), and
    // does NOT re-execute (executed already at index 0).
    let third = tick_scene_state(None, 0, Some(0), Some(1));
    assert_eq!(
        third,
        SceneTick {
            last_screen_scene: Some(1),
            current_scene_index: 0,
            needs_exec: false,
        }
    );
}

#[test]
fn initial_hud_read_waits_and_uses_the_second_wave_once_confirmed() {
    let mut battle = BattleState::new();
    let started_at = Instant::now();
    assert_eq!(
        battle.initial_hud_read_gate(true, None, started_at),
        HudReadGate::Waiting { started_at }
    );

    let scene = Some((2, 2));
    let next_poll = started_at + Duration::from_millis(300);
    assert_eq!(
        battle.initial_hud_read_gate(true, scene, next_poll),
        HudReadGate::Ready
    );
    let tick = tick_scene_state(
        battle.last_screen_scene,
        battle.current_scene_index,
        battle.executed_scene_index,
        scene.map(|(current, _)| current),
    );
    assert_eq!(tick.current_scene_index, 1);
    assert!(tick.needs_exec);

    battle.last_screen_scene = tick.last_screen_scene;
    assert_eq!(
        battle.initial_hud_read_gate(true, None, next_poll),
        HudReadGate::Ready
    );
}

#[test]
fn initial_hud_read_with_config_times_out_if_the_wave_is_still_unknown() {
    let mut battle = BattleState::new();
    let started_at = Instant::now();
    battle.initial_hud_read_gate(true, None, started_at);

    assert_eq!(
        battle.initial_hud_read_gate(true, None, started_at + BATTLE_HUD_READ_TIMEOUT),
        HudReadGate::TimedOut
    );
}

#[test]
fn initial_hud_read_does_not_wait_when_scene_is_not_required() {
    let mut battle = BattleState::new();
    assert_eq!(
        battle.initial_hud_read_gate(false, None, Instant::now()),
        HudReadGate::Ready
    );
}

#[test]
fn post_attack_hud_read_gate_continues_when_hud_read_succeeds() {
    let now = Instant::now();
    let gate = post_attack_hud_read_gate(
        false,
        true,
        Some((2, 3)),
        None,
        now,
        BATTLE_HUD_READ_TIMEOUT,
    );

    assert_eq!(gate, HudReadGate::Ready);
}

#[test]
fn post_attack_hud_read_gate_waits_before_timeout() {
    let now = Instant::now();
    let gate = post_attack_hud_read_gate(false, true, None, None, now, BATTLE_HUD_READ_TIMEOUT);

    assert_eq!(gate, HudReadGate::Waiting { started_at: now });
}

#[test]
fn post_attack_hud_read_gate_times_out_to_legacy_progression() {
    let started_at = Instant::now();
    let now = started_at + BATTLE_HUD_READ_TIMEOUT + Duration::from_millis(1);
    let gate = post_attack_hud_read_gate(
        false,
        true,
        None,
        Some(started_at),
        now,
        BATTLE_HUD_READ_TIMEOUT,
    );

    assert_eq!(gate, HudReadGate::TimedOut);
}

#[test]
fn post_attack_hud_read_gate_does_not_delay_advanced_mode() {
    let now = Instant::now();
    let gate = post_attack_hud_read_gate(true, true, None, None, now, BATTLE_HUD_READ_TIMEOUT);

    assert_eq!(gate, HudReadGate::Ready);
}
