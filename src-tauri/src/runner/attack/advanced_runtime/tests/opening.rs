use super::*;
use crate::runner::tests::{np_slot, pick_labels};

mod retry;

pub(super) struct Opening {
    members: [Option<PartyMemberRuntime>; 6],
    actions: Vec<String>,
    picks: Vec<String>,
    skips: std::cell::RefCell<Vec<u32>>,
}

impl Opening {
    pub(super) fn new() -> Self {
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
            skips: Default::default(),
        }
    }

    fn frontline(&self) -> Frontline {
        frontline_party_ids_and_supports(&frontline_party_members(&self.members))
    }
}

impl FollowupIo for Opening {
    fn members(&self, _: &AdvancedBattleScene) -> [Option<PartyMemberRuntime>; 6] {
        self.members.clone()
    }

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
        Ok(Some((hand, vec![np_slot(0, true), np_slot(1, true)])))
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
    fn skipped(&self, code: SkippedCode) {
        self.skips.borrow_mut().push(code.id);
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
fn waiting_control_uses_the_observed_frontline_and_skips_only_the_unavailable_action() {
    let mut io = Opening::new();
    io.members[0] = frontline_member("lilith", 0, 478, false);
    io.members[3] = frontline_member("drake", 3, 65, false);
    let mut scene = opening_scene();
    scene.turns[0].attack_mode = crate::GrandAttackMode::Normal;
    let drake: Action = serde_json::from_value(json!({
        "type":"servant","id":"drake-s3","servant":"servant_1","servantId":65,
        "servantMemberId":"drake","skill":"skill_3"
    }))
    .unwrap();
    scene.control_actions.insert(1, drake);
    let mut battle = BattleState::new();
    battle.observed_party = Some(ObservedPartyState::new(io.members.clone()));
    battle.grand_progress_mut().controls = 1;

    // The preview assumed Turn 1's NP, but the opening hand still hasn't matched.
    assert!(battle
        .prepare_waiting_control(&scene, &io.members)
        .is_none());
    assert_eq!(battle.grand_progress().controls, 2);
    assert_eq!(battle.grand_progress().prepared_turns, 0);
    assert!(!battle.grand_progress().started());
    let next = battle.prepare_waiting_control(&scene, &io.members).unwrap();
    assert!(
        matches!(next.preparation_actions.as_slice(), [Action::Equipment { id, .. }] if id == "control2")
    );
    assert_eq!(battle.grand_progress().controls, 2);

    // A previous swap could instead have put Drake in another front slot.
    battle.grand_progress_mut().controls = 1;
    battle.observed_party.as_mut().unwrap().members.swap(2, 3);
    let turn = battle.prepare_waiting_control(&scene, &io.members).unwrap();
    assert!(
        matches!(&turn.preparation_actions[0], Action::Servant { servant, .. } if servant.as_deref() == Some("servant_3"))
    );
    assert_eq!(battle.grand_progress().controls, 1);
}

#[test]
fn waiting_for_a_matching_hand_does_not_consume_a_normal_turn_or_allow_nps() {
    let mut io = Opening::new();
    let mut scene = opening_scene();
    scene.command_conditions.push(
        serde_json::from_value(json!({
            "slot":0, "servant":"servant_3", "servantId":30, "suit":"buster"
        }))
        .unwrap(),
    );
    scene.turns[0].attack_mode = crate::GrandAttackMode::Normal;
    scene.turns[0].attack_priority = serde_json::from_value(json!([
        {"id":"a","card":"servant_1_np","memberId":"own"}
    ]))
    .unwrap();
    let mut battle = BattleState::new();
    let (ids, supports) = io.frontline();
    let (cards, nps) = io.read_hand(&ids).unwrap().unwrap();
    assert!(!advanced_startup_conditions_match(
        &scene, &cards, &ids, &supports
    ));
    let turn = battle.prepare_waiting_control(&scene, &io.members).unwrap();
    let mut flow = GrandFollowup {
        scene: &scene,
        attack: &GrandAttack::resolve(&scene, 0, &opening_strategy(10)),
        servants: &[grand_config(10, "buster", "damage")],
        class: GrandClass::Saber,
        prefer_crit: false,
        code_mode: CommandCodeMode::Strict,
        allow_np: battle.grand_progress().started(),
    };
    flow.play(&mut io, &turn, "返回攻击", |runner| {
        battle.grand_progress_mut().controls += 1;
        runner.frontline()
    })
    .unwrap();
    assert!(nps[0].ready);
    assert_eq!(io.actions, ["control1"]);
    assert_eq!(io.picks.len(), 3);
    assert!(io.picks.iter().all(|label| label.starts_with('C')));

    io.picks.clear();
    let matched = [command_card(4, Some(30), Some("b"), None)];
    assert!(advanced_startup_conditions_match(
        &scene, &matched, &ids, &supports
    ));
    let plan = GrandStartup::prepare(
        &scene,
        battle.grand_progress().controls,
        &io.members,
        io.members.clone(),
        StartupRoute::Matched,
        |_, _, _| {},
    );
    flow.allow_np = plan.progress.started();
    flow.play(&mut io, &plan.turn, "返回攻击", |runner| {
        runner.frontline()
    })
    .unwrap();
    assert_eq!(io.actions, ["control1", "control2", "turn1"]);
    assert_eq!(io.picks, ["NP0", "C0", "C1"]);
}

#[test]
fn pausing_after_a_swap_keeps_the_new_frontline_and_next_action() {
    let actions: Vec<Action> = serde_json::from_value(json!([
        {"type":"equipment","id":"swap","skill":"skill_3",
         "orderChange":{"front":"servant_1","back":"servant_4"}},
        {"type":"servant","id":"next","servant":"servant_3","servantMemberId":"ally","servantId":30,"skill":"skill_1"}
    ])).unwrap();
    let mut scene = opening_scene();
    scene.turns[0].actions = actions.clone();
    let normal: BattleTurn = serde_json::from_value(json!({
        "id":"normal","preparationActions":actions
    }))
    .unwrap();
    let advanced = grand_preparation_turn("advanced".into(), scene.turns[0].actions.clone());
    let grand = GrandStartup::prepare(
        &scene,
        0,
        &Opening::new().members,
        Opening::new().members,
        StartupRoute::BeforeAttack,
        |_, _, _| {},
    )
    .turn;
    for turn in [normal, advanced, grand] {
        let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Running, None);
        let mut io = Opening::new();
        let mut events = Vec::new();
        let mut statistics = RunStatistics::new(None);
        assert!(execute_preparation_actions(
            &run,
            &turn,
            &mut io,
            |io, duration| {
                run.wait_at_boundary(duration, &mut statistics, |message| {
                    assert_eq!(io.frontline().0[0], Some(99));
                    events.push(message.to_owned());
                    run.set_paused(false).unwrap();
                })
            },
            |io, action| {
                if matches!(
                    action,
                    Action::Equipment {
                        order_change: Some(_),
                        ..
                    }
                ) {
                    run.set_paused(true).unwrap();
                    assert_eq!(*run.state.lock().unwrap(), RunnerState::Running);
                }
                io.perform_actions(&grand_preparation_turn("step".into(), vec![action.clone()]))
            },
        )
        .unwrap());
        assert_eq!(
            events,
            ["已暂停，进度已保留", "继续运行"],
            "{}: {:?}",
            turn.id,
            io.actions
        );
        assert!(io.actions.ends_with(&["swap".into(), "next".into()]));
        assert_eq!(io.frontline().0[0], Some(99));
    }
}

#[test]
fn normal_turn_rebinds_after_automatic_order_change() {
    let mut io = Opening::new();
    io.members[0] = frontline_member("own", 0, 15, false);
    io.members[3] = frontline_member("grand", 3, 10, false);
    let mut scene = opening_scene();
    scene.grand_auto_order_change = Some(true);
    let turn = &mut scene.turns[0];
    turn.attack_mode = crate::GrandAttackMode::Normal;
    turn.attack_priority = serde_json::from_value(json!([
        {"id":"a","card":"servant_4_np","memberId":"grand","servantId":10},
        {"id":"b","card":"servant_1_arts","memberId":"support","isSupport":true},
        {"id":"c","card":"servant_1_buster","memberId":"own"}
    ]))
    .unwrap();
    let attack = GrandAttack::resolve(&scene, 0, &opening_strategy(10));
    let mut main = grand_config(10, "buster", "damage");
    main.slot_index = 3;
    let servants = [main];
    assert!(!grand_startup_can_run_before_attack(&scene, &servants));
    let (ids, supports) = io.frontline();
    let (cards, _) = io.read_hand(&ids).unwrap().unwrap();
    let swap =
        grand_auto_order_change_action(&cards, &ids, &supports, &servants, GrandClass::Saber)
            .unwrap();
    let plan = GrandStartup::prepare(
        &scene,
        0,
        &io.members,
        io.members.clone(),
        StartupRoute::AutoOrder(Some(&swap)),
        |_, _, _| {},
    );
    GrandFollowup {
        scene: &scene,
        attack: &attack,
        servants: &servants,
        class: GrandClass::Saber,
        prefer_crit: false,
        code_mode: CommandCodeMode::Strict,
        allow_np: plan.progress.started(),
    }
    .play(&mut io, &plan.turn, "返回攻击", |runner| {
        runner.frontline()
    })
    .unwrap();
    assert_eq!(io.actions, ["auto_grand_order_change", "control1", "turn1"]);
    assert_eq!(
        io.frontline(),
        ([Some(10), Some(10), Some(30)], [false, true, false])
    );
    assert_eq!(io.picks, ["NP0", "C3", "C0"]);
}

#[test]
fn direct_normal_priority_never_adds_an_extra_np_or_uses_a_hidden_rule() {
    let mut io = Opening::new();
    let (ids, supports) = io.frontline();
    let (cards, _) = io.read_hand(&ids).unwrap().unwrap();
    let nps = [np_slot(0, true), np_slot(1, true), np_slot(2, true)];
    let mut scene = opening_scene();
    scene.turns[0].grand_card_strategy = Some(opening_strategy(10));
    scene.turns[0].attack_priority = serde_json::from_value(json!([
        {"id":"a","card":"servant_3_np","memberId":"ally"},
        {"id":"b","card":"servant_1_np","memberId":"support","isSupport":true},
        {"id":"c","card":null}
    ]))
    .unwrap();
    for (mode, expected) in [
        (crate::GrandAttackMode::Normal, ["NP2", "NP1", "C0"]),
        (crate::GrandAttackMode::Grand, ["NP0", "C3", "C0"]),
    ] {
        scene.turns[0].attack_mode = mode;
        io.picks.clear();
        let attack = GrandAttack::resolve(&scene, 1, &GrandCardStrategy::default());
        GrandFollowup {
            scene: &scene,
            attack: &attack,
            servants: &[grand_config(10, "buster", "damage")],
            class: GrandClass::Saber,
            prefer_crit: false,
            code_mode: CommandCodeMode::Strict,
            allow_np: true,
        }
        .submit_hand(&mut io, &cards, &nps, &ids, &supports)
        .unwrap();
        assert_eq!(io.picks, expected);
    }
}

#[test]
fn grand_normal_priorities_use_the_ordinary_code_mode_and_fallback_order() {
    let mut io = Opening::new();
    let (ids, supports) = io.frontline();
    let (cards, _) = io.read_hand(&ids).unwrap().unwrap();
    let scene = opening_scene();
    let attack = GrandAttack::Normal(
        serde_json::from_value(json!([
            {"id":"a","card":"servant_1_buster","commandCodeId":55},
            {"id":"b","card":"servant_1_np"},
            {"id":"c","card":"servant_1_arts","memberId":"support"},
            {"id":"d","card":"servant_1_quick"}
        ]))
        .unwrap(),
    );
    for (code_mode, first, skipped) in [
        (CommandCodeMode::Strict, "C2", vec![55]),
        (CommandCodeMode::Prefer, "C0", vec![]),
    ] {
        io.picks.clear();
        GrandFollowup {
            scene: &scene,
            attack: &attack,
            servants: &[],
            class: GrandClass::Saber,
            prefer_crit: false,
            code_mode,
            allow_np: true,
        }
        .submit_hand(&mut io, &cards, &[np_slot(0, true)], &ids, &supports)
        .unwrap();
        assert_eq!(io.picks, [first, "NP0", "C3"]);
        assert_eq!(io.skips.take(), skipped);
    }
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
            grand_startup_can_run_before_attack(&scene, &servants),
            matches!(route, Route::Early)
        );
        assert_eq!(
            advanced_startup_conditions_match(&scene, &hand, &ids, &supports),
            !waiting
        );
        let change =
            grand_auto_order_change_action(&hand, &ids, &supports, &servants, GrandClass::Saber);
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
                battle.grand_members(&scene, &original),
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
            attack: &GrandAttack::Strategy(opening_strategy(owner)),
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
        io.members.clone(),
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
        io.members.clone(),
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
    let plan = GrandStartup::prepare(
        &scene,
        0,
        &original,
        original.clone(),
        StartupRoute::Matched,
        |_, _, _| {},
    );
    assert_eq!(
        plan.frontline,
        ([Some(10), Some(10), Some(30)], [false, true, false])
    );
    GrandFollowup {
        scene: &scene,
        attack: &GrandAttack::Strategy(opening_strategy(10)),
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
