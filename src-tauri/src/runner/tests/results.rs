use super::*;

#[test]
fn returning_to_setup_after_loot_starts_a_fresh_battle_at_the_first_wave() {
    let mut config: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    config.max_mission_runs = Some(2);
    let scenes = [1, 2, 3].map(|wave| {
        let np = AttackCard {
            id: format!("np_{wave}"),
            card: Some(format!("servant_{wave}_np")),
            member_id: None,
            servant_id: None,
            command_code_id: None,
            is_support: false,
        };
        normal_scene(&format!("wave_{wave}"), vec![normal_turn(vec![], vec![np])])
    });
    for entry in [Screen::SupportSelect, Screen::TeamConfirm] {
        let run = BattleRunHandle::for_test(
            uuid::Uuid::new_v4(),
            RunnerState::Running,
            config.max_mission_runs,
        );
        run.record_recovery(ApRecoveryItem::Gold);
        let mut settlement = Settlement::default();
        let mut observe = |screen| settlement.observe(screen, &config, &run);
        let mut battle = BattleState::new();
        let at = Instant::ZERO;
        battle.current_scene_index = 2;
        battle.last_screen_scene = Some(3);
        battle.executed_turn_key = Some((2, 0));
        battle.transition(BattleFlowEvent::AttackScreenDetected);
        battle.transition(BattleFlowEvent::AttackCardsSubmitted { at });
        assert!(battle.awaiting_attack_resolution());

        for screen in [
            Screen::BattleResultBond,
            Screen::BattleResultExp,
            Screen::BattleResultLoot,
            Screen::Unknown,
        ] {
            assert_eq!(observe(screen), None);
        }
        assert_eq!(observe(entry), Some(1));
        battle = run
            .next_battle_after_settlement(entry, config.repeat_mission, |_| {
                panic!("already on a setup page")
            })
            .unwrap();
        for screen in [entry, Screen::BattleResultLoot, Screen::TeamConfirm] {
            assert_eq!(observe(screen), None);
        }
        assert_eq!(run.completed_runs(), 1);
        assert_eq!(run.progress_snapshot().ap_recovery_usage.gold, 1);
        assert_eq!(battle.flow, BattleFlowState::PreBattle);
        assert_eq!(battle.executed_turn_key, None);
        assert!(
            battle
                .transition(BattleFlowEvent::QuestStartTapped {
                    source: BattleLoadSource::TeamConfirm,
                    at
                })
                .accepted
        );
        assert_eq!(
            battle.observe_battle_load(Screen::Unknown, at, 100),
            BattleLoadGate::Waiting
        );
        assert_eq!(
            battle.observe_battle_load(Screen::Battle, at, 100),
            BattleLoadGate::NotWaiting
        );
        assert_eq!(observe(Screen::Battle), None);

        for wave in [1, 2] {
            let tick = tick_scene_state(
                battle.last_screen_scene,
                battle.current_scene_index,
                battle.executed_scene_index,
                Some(wave),
            );
            let (turn, overflow) = normal_turn_for_current_state(
                &scenes,
                tick.current_scene_index,
                battle.current_turn_index,
            )
            .unwrap();
            assert!(!overflow);
            assert_eq!(turn.id, "turn_1");
            assert_eq!(
                turn.attack_priority[0].card,
                Some(format!("servant_{wave}_np"))
            );
            battle.last_screen_scene = tick.last_screen_scene;
            battle.current_scene_index = tick.current_scene_index;
        }
        assert_eq!(observe(Screen::BattleResultContinue), Some(2));
    }
}

#[test]
fn stopped_takeover_confirms_its_exit_once_and_never_retries() {
    use Screen::{BattleResultContinue, InterludeList};

    for frame in [
        Ok(InterludeList),
        Ok(BattleResultContinue),
        Err(crate::screen::CvError::Other("缺帧".into())),
    ] {
        let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, None);
        let changed = matches!(frame, Ok(InterludeList));
        // Stop arrived while the successful exit gesture was in flight.
        run.request_stop();
        let mut observed = false;
        let result = confirm_result_tap(&run, BattleResultContinue, true, Duration::ZERO, || {
            observed = true;
            frame
        });
        assert!(observed);
        if changed {
            assert!(result.unwrap());
        } else {
            assert!(result.unwrap_err().is_cancelled());
        }
    }
}

#[test]
fn stop_interrupts_intermediate_result_taps_before_detection() {
    for (screen, takeover) in [
        (Screen::BattleResultContinue, false),
        (Screen::BattleResultExp, true),
        (Screen::BattleResultBondCe, true),
    ] {
        let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, None);
        run.request_stop();
        let error = confirm_result_tap(&run, screen, takeover, Duration::ZERO, || {
            panic!("only the final takeover exit requires confirmation")
        })
        .unwrap_err();
        assert!(error.is_cancelled());
    }
}

#[test]
fn stopping_before_the_exit_tap_preserves_settlement_without_advancing() {
    for repeat in [true, false] {
        let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, None);
        run.count_settled_round();
        run.request_stop();
        assert!(!run.advance_after_settlement(repeat, |_| panic!("no tap after stop")));
        assert!(run.finish_cancelled());
        assert_eq!(run.completed_runs(), 1);
    }
}

#[test]
fn manual_return_honors_the_run_limit_and_stop_request_without_tapping() {
    for (limit, repeat, requested) in [
        (Some(1), false, false),
        (None, false, false),
        (None, true, true),
    ] {
        let mut config: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
        config.repeat_mission = repeat;
        config.max_mission_runs = limit;
        let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, limit);
        run.stop_after_current.store(requested, Ordering::Relaxed);
        let mut settlement = Settlement::default();
        let entry = Screen::TeamConfirm;
        assert_eq!(
            settlement.observe(Screen::BattleResultFriendRequest, &config, &run),
            None
        );
        assert_eq!(settlement.observe(entry, &config, &run), Some(1));
        assert!(run
            .next_battle_after_settlement(entry, repeat, |_| panic!("unexpected tap"))
            .is_none());
        assert_eq!(*run.state.lock().unwrap(), RunnerState::Finished);
        assert_eq!(run.completed_runs(), 1);
        assert_eq!(
            run.stop_reason.get().cloned(),
            requested.then_some(BattleStopReason::AfterRound)
        );
    }
}

#[test]
fn setup_alone_and_special_quest_settlements_do_not_count_regular_rounds() {
    let mut config: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, None);
    let mut settlement = Settlement::default();
    for screen in [
        Screen::SupportSelect,
        Screen::Unknown,
        Screen::TeamConfirm,
        Screen::SupportSelect,
    ] {
        assert_eq!(settlement.observe(screen, &config, &run), None);
    }
    for (rank_up, interlude) in [
        (Some(RankUpQuestWorkflowConfig::all()), None),
        (None, Some(InterludeWorkflowConfig::All)),
    ] {
        config.rank_up_quest = rank_up;
        config.interlude = interlude;
        for screen in [
            Screen::BattleResultLoot,
            Screen::BattleResultContinue,
            Screen::SupportSelect,
            Screen::TeamConfirm,
        ] {
            assert_eq!(settlement.observe(screen, &config, &run), None);
        }
    }
    assert_eq!(run.completed_runs(), 0);
}

fn bond_level_read(level: Option<u32>) -> BondLevelUpReadResult {
    BondLevelUpReadResult {
        ok: level.is_some(),
        bond_level_after: level,
        servant_name: None,
        servant_name_matched: None,
        servant_collection_no: None,
        servant_collection_nos: Vec::new(),
        reason: None,
        servant_match_score: None,
        confidence: None,
        diagnostics: None,
    }
}

#[test]
fn bond_result_stop_action_ignores_normal_bond_page() {
    assert_eq!(
        bond_result_stop_action(true, None, false, false, false, false),
        BondResultStopAction::Continue
    );
    assert_eq!(
        bond_result_stop_action(false, None, true, true, false, false),
        BondResultStopAction::Continue
    );
}

#[test]
fn bond_result_stop_action_stops_on_any_level_up_when_enabled() {
    assert_eq!(
        bond_result_stop_action(true, None, true, false, false, false),
        BondResultStopAction::StopOnLevelUp
    );
}

#[test]
fn bond_result_stop_action_stops_on_max_level_threshold() {
    let below = bond_level_read(Some(9));
    let max = bond_level_read(Some(10));
    let above = bond_level_read(Some(11));

    assert_eq!(
        bond_result_stop_action(true, Some(&below), false, true, false, false),
        BondResultStopAction::Continue
    );
    assert_eq!(
        bond_result_stop_action(true, Some(&max), false, true, false, false),
        BondResultStopAction::StopOnMaxLevel
    );
    assert_eq!(
        bond_result_stop_action(true, Some(&above), false, true, false, false),
        BondResultStopAction::StopOnMaxLevel
    );
}

#[test]
fn bond_result_stop_action_releases_selected_servants_instead_of_stopping_at_max() {
    let max = bond_level_read(Some(10));
    assert_eq!(
        bond_result_stop_action(true, Some(&max), false, true, true, false),
        BondResultStopAction::Continue
    );
    assert_eq!(
        bond_result_stop_action(true, Some(&max), true, true, true, false),
        BondResultStopAction::StopOnLevelUp
    );
}

#[test]
fn bond_result_stop_action_continues_when_max_level_read_fails() {
    let failed = bond_level_read(None);

    assert_eq!(
        bond_result_stop_action(true, Some(&failed), false, true, false, false),
        BondResultStopAction::Continue
    );
    assert_eq!(
        bond_result_stop_action(true, None, false, true, false, false),
        BondResultStopAction::Continue
    );
}

#[test]
fn bond_ce_page_between_results_neither_adds_nor_loses_a_round() {
    let config: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, Some(2));
    let mut settlement = Settlement::default();

    // Opened by the player before the fight: returning to setup is no settlement.
    for screen in [
        Screen::SupportSelect,
        Screen::BattleResultBondCe,
        Screen::SupportSelect,
        Screen::BattleResultBondCe,
        Screen::TeamConfirm,
        Screen::Battle,
        Screen::BattleResultBond,
        Screen::BattleResultBondCe,
        Screen::BattleResultBond,
        Screen::BattleResultExp,
        Screen::BattleResultLoot,
    ] {
        assert_eq!(settlement.observe(screen, &config, &run), None, "{screen}");
    }
    assert_eq!(
        settlement.observe(Screen::BattleResultContinue, &config, &run),
        Some(1)
    );
}

#[test]
fn battle_result_popup_skip_only_applies_to_result_screens() {
    assert!(is_battle_result_screen(Screen::BattleResultBond));
    assert!(is_battle_result_screen(Screen::BattleResultBondCe));
    assert!(is_battle_result_screen(Screen::BattleResultExp));
    assert!(is_battle_result_screen(Screen::BattleResultLoot));
    assert!(is_battle_result_screen(Screen::BattleResultFriendRequest));
    assert!(is_battle_result_screen(Screen::BattleResultContinue));

    assert!(!is_battle_result_screen(Screen::Battle));
    assert!(!is_battle_result_screen(Screen::Attack));
    assert!(!is_battle_result_screen(Screen::SupportSelect));
    assert!(!is_battle_result_screen(Screen::APRecovery));
    assert!(!is_battle_result_screen(Screen::Unknown));
}

#[test]
fn bond_level_up_screenshot_path_uses_dedicated_directory_and_sortable_name() {
    let root = PathBuf::from("/tmp/mash-app-test");
    let timestamp = std::time::UNIX_EPOCH + Duration::from_millis(12_345);

    assert_eq!(
        bond_level_up_screenshot_dir_in_root(&root),
        root.join("screenshots").join("bond-level-up")
    );
    assert_eq!(
        bond_level_up_screenshot_filename(timestamp, 2),
        "bond-level-up-0000000012345-run0003.jpg"
    );
}
