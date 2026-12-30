use super::*;

#[test]
fn normal_attack_priority_is_used_even_when_scene_was_not_reexecuted() {
    let scene = normal_scene(
        "scene_1",
        vec![normal_turn(
            vec![],
            vec![AttackCard {
                command_code_id: None,
                id: "chain_1".into(),
                card: Some("servant_1_all".into()),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        )],
    );

    let scenes = [scene];
    let priority = attack_priority_for_current_scene(false, false, &scenes, 0, 0).unwrap();

    assert_eq!(priority[0].card.as_deref(), Some("servant_1_all"));
}

#[test]
fn normal_attack_priority_reuses_last_turn_after_configured_turns() {
    let scene = normal_scene(
        "scene_1",
        vec![
            normal_turn(
                vec![],
                vec![AttackCard {
                    command_code_id: None,
                    id: "turn_1_attack".into(),
                    card: Some("servant_1_buster".into()),
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            ),
            normal_turn(
                vec![],
                vec![AttackCard {
                    command_code_id: None,
                    id: "turn_2_attack".into(),
                    card: Some("servant_2_arts".into()),
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            ),
        ],
    );

    let scenes = [scene];
    let priority = attack_priority_for_current_scene(false, false, &scenes, 0, 2).unwrap();

    assert_eq!(priority[0].card.as_deref(), Some("servant_2_arts"));
}

#[test]
fn normal_scenes_skip_command_card_recognition_when_no_regular_cards_are_configured() {
    let scenes = [
        normal_scene(
            "scene_1",
            vec![normal_turn(
                vec![],
                vec![AttackCard {
                    command_code_id: None,
                    id: "np_1".into(),
                    card: Some("servant_1_np".into()),
                    member_id: None,
                    servant_id: None,
                    is_support: false,
                }],
            )],
        ),
        normal_scene("scene_2", vec![normal_turn(vec![], vec![])]),
    ];

    assert!(!normal_scenes_need_command_card_recognition(&scenes));
}

#[test]
fn normal_scenes_need_command_card_recognition_when_regular_card_is_configured() {
    let scenes = [normal_scene(
        "scene_1",
        vec![normal_turn(
            vec![],
            vec![AttackCard {
                command_code_id: None,
                id: "card_1".into(),
                card: Some("servant_1_all".into()),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        )],
    )];

    assert!(normal_scenes_need_command_card_recognition(&scenes));
}

#[test]
fn normal_turn_for_current_state_marks_over_configured_turns() {
    let mut first = normal_turn(vec![], vec![]);
    first.id = "turn_1".into();
    let mut second = normal_turn(vec![], vec![]);
    second.id = "turn_2".into();
    let scene = normal_scene("scene_1", vec![first, second]);

    let (turn, over_configured_turns) = normal_turn_for_current_state(&[scene], 0, 2).unwrap();

    assert_eq!(turn.id, "turn_2");
    assert!(over_configured_turns);
}

#[test]
fn advanced_enemy_target_is_selected_only_when_scene_first_executes() {
    let mut first = empty_advanced_scene();
    first.enemy_target = Some("enemy_5".into());
    let scenes = [first, empty_advanced_scene()];

    assert_eq!(
        advanced_enemy_target_for_current_scene(&scenes, 0, true),
        Some("enemy_5")
    );
    assert_eq!(
        advanced_enemy_target_for_current_scene(&scenes, 0, false),
        None
    );
    assert_eq!(
        advanced_enemy_target_for_current_scene(&scenes, 1, true),
        None
    );
    assert_eq!(
        advanced_enemy_target_for_current_scene(&scenes, 2, true),
        None
    );
}

#[test]
fn advanced_attack_priority_still_requires_scene_config_used() {
    let scene = normal_scene(
        "scene_1",
        vec![normal_turn(
            vec![],
            vec![AttackCard {
                command_code_id: None,
                id: "chain_1".into(),
                card: Some("servant_1_all".into()),
                member_id: None,
                servant_id: None,
                is_support: false,
            }],
        )],
    );

    assert!(attack_priority_for_current_scene(true, false, &[scene], 0, 0).is_none());
}

#[test]
fn failed_target_tap_ends_preparation_even_with_a_pending_pause() {
    let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, None);
    let turn = normal_turn(
        ["enemy_1", "enemy_2"]
            .map(|target| Action::EnemyTarget {
                id: target.into(),
                target: Some(target.into()),
            })
            .into(),
        vec![],
    );
    let mut taps = Vec::new();
    let mut statistics = RunStatistics::new(None);
    let completed = execute_preparation_actions(
        &run,
        &turn,
        &mut taps,
        |taps, duration| {
            assert!(taps.is_empty(), "a terminal run must not wait for resume");
            run.wait_at_boundary(duration, &mut statistics, |_| panic!("unexpected pause"))
        },
        |taps, action| {
            let Action::EnemyTarget { id, .. } = action else {
                unreachable!()
            };
            taps.push(id.clone());
            // The request arrives during the gesture, before its failed receipt.
            run.set_paused(true).unwrap();
            run.transition_lifecycle(RunnerLifecycleEvent::Failed {
                message: "点击失败".into(),
            });
            Ok(true)
        },
    )
    .unwrap();
    assert!(!completed);
    assert_eq!(taps, ["enemy_1"]);
    assert!(!run.control.snapshot().manual_pause);
    assert!(!run.control.is_cancelled());
    assert_eq!(
        *run.state.lock().unwrap(),
        RunnerState::Error {
            message: "点击失败".into()
        }
    );
}

#[test]
fn turn_preparation_actions_preserves_configured_row_order() {
    let turn = BattleTurn {
        id: "turn_1".into(),
        preparation_actions: vec![
            Action::Equipment {
                id: "eq_1".into(),
                skill: Some("skill_2".into()),
                target: None,
                target_member_id: None,
                target_servant_id: None,
                target_is_support: false,
                order_change: None,
            },
            Action::Servant {
                id: "sa_1".into(),
                servant: Some("servant_1".into()),
                servant_member_id: None,
                servant_id: None,
                servant_is_support: false,
                skill: Some("skill_3".into()),
                skill_form_id: None,
                skill_selection: None,
                target: Some("servant_2".into()),
                target_member_id: None,
                target_servant_id: None,
                target_is_support: false,
            },
            Action::CommandSpell {
                id: "cs_1".into(),
                spell: Some("restore".into()),
                target: Some("servant_1".into()),
                target_member_id: None,
                target_servant_id: None,
                target_is_support: false,
            },
        ],
        servant_actions: vec![],
        equipment_actions: vec![],
        command_spell_actions: vec![],
        enemy_target: None,
        attack_priority: vec![],
        attack_mode: AttackMode::Normal,
        critical_strategy: CriticalAttackStrategy::default(),
        advanced_card_strategy: AdvancedCardStrategy::default(),
    };

    let kinds: Vec<&str> = turn_preparation_actions(&turn)
        .map(|action| match action {
            Action::Servant { .. } => "servant",
            Action::Equipment { .. } => "equipment",
            Action::CommandSpell { .. } => "commandSpell",
            Action::EnemyTarget { .. } => "enemyTarget",
        })
        .collect();

    assert_eq!(kinds, vec!["equipment", "servant", "commandSpell"]);
}
