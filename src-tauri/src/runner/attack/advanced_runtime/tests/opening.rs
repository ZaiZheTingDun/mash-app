use super::*;
use crate::runner::tests::{np_slot, pick_labels};

struct Opening {
    members: [Option<PartyMemberRuntime>; 6],
    actions: Vec<String>,
    picks: Vec<String>,
}

impl Opening {
    fn new() -> Self {
        Self {
            members: [
                frontline_member("own", 0, 10, false),
                frontline_member("support", 1, 10, true),
                frontline_member("ally", 2, 30, false),
                frontline_member("grand", 3, 99, false),
                None,
                None,
            ],
            actions: Vec::new(),
            picks: Vec::new(),
        }
    }

    fn frontline(&self) -> Frontline {
        frontline_party_ids_and_supports(&frontline_party_members(&self.members))
    }
}

impl FollowupIo for Opening {
    fn perform_actions(&mut self, turn: &BattleTurn) -> AutomationResult<bool> {
        for action in &turn.preparation_actions {
            let id = match action {
                Action::Equipment { id, .. } | Action::Servant { id, .. } => id,
                _ => panic!("unexpected action"),
            };
            self.actions.push(id.clone());
            apply_party_member_lineup_change(&mut self.members, action);
        }
        Ok(true)
    }
    fn open_attack(&mut self, _: &str) -> AutomationResult<bool> {
        Ok(true)
    }
    fn read_hand(&mut self, party: &[Option<u32>; 3]) -> AutomationResult<Option<AttackFrame>> {
        assert_eq!(*party, self.frontline().0);
        let mut support = command_card(3, party[1], Some("a"), None);
        support.is_support = true;
        let hand = vec![
            command_card(0, party[0], Some("b"), None),
            command_card(1, party[0], Some("a"), None),
            command_card(2, party[0], Some("q"), None),
            support,
        ];
        Ok(Some((hand, vec![np_slot(0, true)])))
    }
    fn submit(
        &mut self,
        picks: &[Pick],
        _: &[CommandCardMatch],
        party: &[Option<u32>; 3],
    ) -> AutomationResult<()> {
        assert_eq!(*party, self.frontline().0);
        self.picks.extend(pick_labels(picks));
        Ok(())
    }
    fn skipped(&self, _: SkippedCode) {
        panic!("no command code requirements")
    }
    #[cfg(dev)]
    fn decision_span(&self) -> tracing::Span {
        tracing::Span::none()
    }
}

fn opening_scene() -> AdvancedBattleScene {
    serde_json::from_value(json!({
        "id":"wave",
        "controlActions":[
            {"id":"control1","type":"equipment","skill":"skill_1"},
            {"id":"control2","type":"equipment","skill":"skill_2"}
        ],
        "turns":[
            {"id":"one","actions":[{"id":"turn1","type":"servant","servant":"servant_2","skill":"skill_1"}]},
            {"id":"two","actions":[{"id":"turn2","type":"servant","servant":"servant_2","skill":"skill_2"}]}
        ]
    })).unwrap()
}

fn opening_strategy(owner: u32) -> GrandCardStrategy {
    serde_json::from_value(json!({"customRules":[
        {"id":"np","slots":[
            {"servantId":owner,"kind":"np","color":"any"},
            {"memberId":"support","servantId":10,"isSupport":true,"kind":"command","color":"arts"},
            {"servantId":owner,"kind":"command","color":"buster"}
        ]},
        {"id":"control","slots":[
            {"servantId":owner,"kind":"command","color":"quick"},
            {"memberId":"support","servantId":10,"isSupport":true,"kind":"command","color":"arts"},
            {"servantId":owner,"kind":"command","color":"buster"}
        ]}
    ]}))
    .unwrap()
}

#[test]
fn grand_startup_routes_keep_action_order_and_control_only_turns_suppress_ready_np() {
    enum Route {
        Early,
        Backline,
        Matched,
        Waiting,
    }
    for route in [
        Route::Early,
        Route::Backline,
        Route::Matched,
        Route::Waiting,
    ] {
        let mut io = Opening::new();
        let mut scene = opening_scene();
        let swap = matches!(route, Route::Backline);
        let waiting = matches!(route, Route::Waiting);
        let owner = if swap { 99 } else { 10 };
        let mut main = grand_config(owner, "buster", "damage");
        if swap {
            main.slot_index = 3;
            scene.grand_auto_order_change = Some(true);
        } else if !matches!(route, Route::Early) {
            scene.command_conditions.push(
                serde_json::from_value(json!({
                    "slot":0, "servant":"servant_1", "servantId":10, "suit":"buster"
                }))
                .unwrap(),
            );
        }
        let servants = [main];
        let (ids, supports) = io.frontline();
        let hand = [command_card(
            0,
            Some(10),
            Some(if waiting { "q" } else { "b" }),
            None,
        )];
        assert_eq!(
            grand_startup_can_run_before_attack(&scene, &servants, GrandClass::Saber),
            matches!(route, Route::Early)
        );
        assert_eq!(
            advanced_startup_conditions_match(&scene, &hand, &ids, &supports),
            !waiting
        );
        let change =
            grand_auto_order_change_action(&hand, &ids, &supports, &servants, GrandClass::Saber)
                .unwrap();
        assert_eq!(change.is_some(), swap);
        let original = io.members.clone();
        let mut battle = BattleState::new();
        let turn = if waiting {
            grand_preparation_turn("control".into(), vec![scene.control_actions[0].clone()])
        } else {
            let route = match route {
                Route::Early => StartupRoute::BeforeAttack,
                Route::Backline => StartupRoute::AutoOrder(change.as_ref()),
                Route::Matched => StartupRoute::Matched,
                Route::Waiting => unreachable!(),
            };
            let plan = GrandStartup::prepare(
                &scene,
                battle.grand_progress().controls,
                &original,
                route,
                |_, _, _| {},
            );
            assert_eq!(plan.frontline, plan.progress.frontline(&scene, &original));
            *battle.grand_progress_mut() = plan.progress;
            plan.turn
        };
        assert_eq!(battle.grand_progress().controls, usize::from(!waiting));
        assert_eq!(
            battle.grand_progress().prepared_turns,
            usize::from(!waiting)
        );
        GrandFollowup {
            scene: &scene,
            strategy: &opening_strategy(owner),
            servants: &servants,
            class: GrandClass::Saber,
            prefer_crit: false,
            code_mode: CommandCodeMode::Strict,
            allow_np: battle.grand_progress().started(),
        }
        .play(&mut io, &turn, "返回攻击", |runner| {
            if waiting {
                battle.grand_progress_mut().controls += 1;
            }
            let projected = battle.grand_progress().frontline(&scene, &original);
            assert_eq!(projected, runner.frontline());
            projected
        })
        .unwrap();
        assert_eq!(battle.grand_progress().controls, 1);
        assert_eq!(
            battle
                .grand_progress()
                .next_turn(&scene)
                .map(|(number, _)| number),
            (!waiting).then_some(2)
        );
        if swap {
            assert_eq!(io.actions, ["auto_grand_order_change", "control1", "turn1"]);
        } else if waiting {
            assert_eq!(io.actions, ["control1"]);
        } else {
            assert_eq!(io.actions, ["control1", "turn1"]);
        }
        assert_eq!(
            io.frontline(),
            ([Some(owner), Some(10), Some(30)], [false, true, false])
        );
        assert_eq!(
            io.picks,
            if waiting {
                ["C2", "C3", "C0"]
            } else {
                ["NP0", "C3", "C0"]
            }
        );
    }
}

#[test]
fn scenes_keep_zero_control_startup_and_waiting_for_a_hand_distinct_until_new_battle() {
    let mut battle = BattleState::new();
    let mut io = Opening::new();
    let mut early = opening_scene();
    early.control_actions.clear();
    assert!(!battle.grand_progress().started());
    assert!(battle.grand_progress().next_turn(&early).is_none());
    let first = GrandStartup::prepare(
        &early,
        0,
        &io.members,
        StartupRoute::BeforeAttack,
        |_, _, _| {},
    );
    *battle.grand_progress_mut() = first.progress;
    io.perform_actions(&first.turn).unwrap();
    assert_eq!(io.actions, ["turn1"]);
    assert!(battle.grand_progress().started());
    assert_eq!(battle.grand_progress().controls, 0);

    battle.current_scene_index = 1;
    let scene = opening_scene();
    assert!(!battle.grand_progress().started());
    assert!(battle.grand_progress().next_turn(&scene).is_none());
    // The first control was played on a hand that did not satisfy the condition.
    battle.grand_progress_mut().controls = 1;
    let second = GrandStartup::prepare(
        &scene,
        battle.grand_progress().controls,
        &io.members,
        StartupRoute::Matched,
        |_, _, _| {},
    );
    *battle.grand_progress_mut() = second.progress;
    io.perform_actions(&second.turn).unwrap();
    assert_eq!(io.actions, ["turn1", "control2", "turn1"]);
    assert_eq!(battle.grand_progress().controls, 2);

    battle.current_scene_index = 0;
    assert!(battle.grand_progress().started());
    assert_eq!(battle.grand_progress().controls, 0);
    let (number, actions) = battle.grand_progress().next_turn(&early).unwrap();
    assert_eq!(number, 2);
    let turn = grand_preparation_turn("two".into(), actions.to_vec());
    io.perform_actions(&turn).unwrap();
    battle.grand_progress_mut().prepared_turns = number;
    assert_eq!(io.actions, ["turn1", "control2", "turn1", "turn2"]);
    assert!(battle.grand_progress().next_turn(&early).is_none());
    battle.current_scene_index = 1;
    assert_eq!(battle.grand_progress().prepared_turns, 1);
    assert_eq!(battle.grand_progress().controls, 2);

    let fresh = BattleState::new();
    assert!(!fresh.grand_progress().started());
    assert_eq!(fresh.grand_progress().prepared_turns, 0);
    assert_eq!(fresh.grand_progress().controls, 0);
}

#[test]
fn grand_projects_owned_and_support_identities_from_an_already_changed_lineup() {
    // Grand receives the changed lineup here. Normal attacks test cross-turn NP replay.
    let mut io = Opening::new();
    io.members[0] = frontline_member("own", 3, 10, false);
    io.members[3] = None;
    let original = io.members.clone();
    let scene = opening_scene();
    let plan = GrandStartup::prepare(&scene, 0, &original, StartupRoute::Matched, |_, _, _| {});
    assert_eq!(
        plan.frontline,
        ([Some(10), Some(10), Some(30)], [false, true, false])
    );
    GrandFollowup {
        scene: &scene,
        strategy: &opening_strategy(10),
        servants: &[grand_config(10, "buster", "damage")],
        class: GrandClass::Saber,
        prefer_crit: false,
        code_mode: CommandCodeMode::Strict,
        allow_np: true,
    }
    .play(&mut io, &plan.turn, "返回攻击", |_| {
        plan.progress.frontline(&scene, &original)
    })
    .unwrap();
    // Two Arts cards belong to servant 10. Only the support's card at slot 3 matches.
    assert_eq!(io.picks, ["NP0", "C3", "C0"]);
}

#[test]
fn ambiguous_grand_swap_plays_commands_then_starts_on_a_clear_hand() {
    let mut io = Opening::new();
    let (party, supports) = io.frontline();
    let mut scene = opening_scene();
    scene.grand_auto_order_change = Some(true);
    let mut main = grand_config(99, "buster", "damage");
    main.slot_index = 3;
    let servants = [main];
    let mut cards: Vec<_> = (0..5)
        .map(|slot| command_card(slot, None, Some("b"), None))
        .collect();
    let mut battle = BattleState::new();
    assert!(!grand_startup_can_run_before_attack(
        &scene,
        &servants,
        GrandClass::Saber
    ));
    assert!(grand_auto_order_change_action(
        &cards,
        &party,
        &supports,
        &servants,
        GrandClass::Saber,
    )
    .is_err());
    GrandFollowup {
        scene: &scene,
        strategy: &opening_strategy(99),
        servants: &servants,
        class: GrandClass::Saber,
        prefer_crit: false,
        code_mode: CommandCodeMode::Strict,
        allow_np: false,
    }
    .play_before_start(&mut io, &cards, &party, &supports)
    .unwrap();
    assert_eq!(io.picks.len(), 3);
    assert!(io.picks.iter().all(|pick| pick.starts_with('C')));
    assert!(io.actions.is_empty());
    assert!(!battle.grand_progress().started());

    for card in &mut cards[..3] {
        card.servant_id = Some(10);
    }
    let swap =
        grand_auto_order_change_action(&cards, &party, &supports, &servants, GrandClass::Saber)
            .unwrap();
    let startup = GrandStartup::prepare(
        &scene,
        battle.grand_progress().controls,
        &io.members,
        StartupRoute::AutoOrder(swap.as_ref()),
        |_, _, _| {},
    );
    *battle.grand_progress_mut() = startup.progress;
    assert!(io.perform_actions(&startup.turn).unwrap());
    assert_eq!(io.actions, ["auto_grand_order_change", "control1", "turn1"]);
    assert_eq!(io.frontline().0, [Some(99), Some(10), Some(30)]);
    assert!(battle.grand_progress().started());
}

#[test]
fn partial_grand_hand_preserves_pending_startup_and_control_until_an_empty_hand() {
    use crate::runner::attack::controls::{ready_hand, Slot};
    let scene = opening_scene();
    let mut battle = BattleState::new();
    let mut io = Opening::new();
    let (party, supports) = io.frontline();
    let (cards, nps) = io.read_hand(&party).unwrap().unwrap();
    let hand = ready_hand(1, &[Slot::Card(0), Slot::Np(2)]);
    let empty = ready_hand(2, &[]);

    let progress = battle.grand_progress();
    assert_eq!(
        grand_preparation(&hand, &scene, progress),
        GrandPreparation::None
    );
    let followup = GrandFollowup {
        scene: &scene,
        strategy: &opening_strategy(10),
        servants: &[grand_config(10, "buster", "damage")],
        class: GrandClass::Saber,
        prefer_crit: false,
        code_mode: CommandCodeMode::Strict,
        allow_np: progress.started(),
    };
    let picks = followup.choose(&cards, &nps, &party, &supports, &mut |_| unreachable!());
    io.submit(&picks, &cards, &party).unwrap();
    // The full priority list goes to tap_picks, which skips the actual
    // selected slots. A ready NP must not run ahead of startup.
    assert_eq!(io.picks, ["C2", "C3", "C0"]);
    assert!(io.actions.is_empty());
    assert!(progress.next_turn(&scene).is_none());
    assert_eq!(
        grand_preparation(&empty, &scene, progress),
        GrandPreparation::Startup
    );

    let startup = GrandStartup::prepare(
        &scene,
        progress.controls,
        &io.members,
        StartupRoute::BeforeAttack,
        |_, _, _| {},
    );
    *battle.grand_progress_mut() = startup.progress;
    assert!(io.perform_actions(&startup.turn).unwrap());
    assert_eq!(io.actions, ["control1", "turn1"]);

    // If already started, never return to execute the next control on a
    // partially chosen hand or lose it by incrementing the control count.
    let progress = battle.grand_progress();
    assert_eq!(
        grand_preparation(&hand, &scene, progress),
        GrandPreparation::None
    );
    assert_eq!(
        grand_preparation(&empty, &scene, progress),
        GrandPreparation::Control
    );
    assert_eq!(progress.controls, 1);
    assert_eq!(progress.next_turn(&scene).unwrap().0, 2);
}
