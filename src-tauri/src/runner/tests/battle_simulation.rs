use super::*;
use serde_json::json;

// Wave 1 swaps Merlin for Waver on Turn 2. Wave 2 targets Typhon with Waver's skill.
fn wave_two_skill(last_executed_turn: usize) -> Option<Action> {
    let original = [
        Some(runtime_member("slot-typhon", 0, 441, true)),
        Some(runtime_member("slot-merlin", 1, 150, false)),
        Some(runtime_member("slot-phantasmoon", 2, 431, false)),
        Some(runtime_member("slot-waver", 3, 37, false)),
        None,
        None,
    ];
    let swap = serde_json::from_value(json!({
        "id":"swap", "type":"equipment", "skill":"skill_3",
        "orderChange":{
            "front":"servant_2", "frontMemberId":"slot-merlin", "frontServantId":150,
            "back":"servant_4", "backMemberId":"slot-waver", "backServantId":37
        }
    }))
    .unwrap();
    let skill = serde_json::from_value(json!({
        "id":"buff", "type":"servant", "skill":"skill_1",
        "servant":"servant_2", "servantMemberId":"slot-waver", "servantId":37,
        "target":"servant_1", "targetMemberId":"slot-typhon", "targetServantId":441,
        "targetIsSupport":true
    }))
    .unwrap();
    let mut second_turn = normal_turn(vec![swap], vec![]);
    second_turn.id = "turn_2".into();
    let scenes = [
        normal_scene("wave_1", vec![normal_turn(vec![], vec![]), second_turn]),
        normal_scene("wave_2", vec![normal_turn(vec![skill], vec![])]),
    ];
    let mut battle = BattleState::new();
    battle.last_screen_scene = Some(1);
    for index in 0..=last_executed_turn {
        battle.current_turn_index = index;
        battle.executed_turn_key = Some((0, index));
        battle.applied_actions.extend(
            scenes[0].turns[index]
                .preparation_actions
                .iter()
                .cloned()
                .enumerate(),
        );
        battle.record_normal_submission(&scenes, &[], Some(Vec::new()));
    }
    battle.current_scene_index = 1;
    battle.update_normal_turn(true, true);
    let current = normal_current_party_members_from(original.clone(), &scenes, &battle);
    let skill = &scenes[1].turns[0].preparation_actions[0];
    resolve_available_member_action(&current, &original, skill)
}

#[test]
fn completed_order_change_keeps_the_incoming_member_and_support_target() {
    let Some(Action::Servant {
        servant,
        target,
        target_is_support,
        ..
    }) = wave_two_skill(1)
    else {
        panic!("Waver should be available after the swap");
    };
    assert_eq!(servant.as_deref(), Some("servant_2"));
    assert_eq!(target.as_deref(), Some("servant_1"));
    assert!(target_is_support);
}

#[test]
fn clearing_wave_one_early_does_not_cast_wavers_skill_on_merlins_slot() {
    let resolved = wave_two_skill(0);
    assert!(
        resolved.is_none(),
        "Waver is still in reserve: {resolved:?}"
    );
}

fn check_lancer_startup(aoe_in_back: bool) {
    let mut scene = empty_advanced_scene();
    scene.grand_auto_order_change = Some(true);
    let front = grand_config_at(0, 10, "buster", "damage");
    let back = grand_config_at(4, 20, "arts", "damage");
    let (mut single, mut aoe) = if aoe_in_back {
        (front, back)
    } else {
        (back, front)
    };
    single.role = "single".into();
    aoe.role = "aoe".into();
    // The runtime sorts configs in role order regardless of current slot.
    let servants = [single, aoe];
    let cards = [
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(10), Some("q"), None),
        command_card(2, Some(10), Some("b"), None),
        command_card(3, Some(30), Some("a"), None),
        command_card(4, Some(40), Some("a"), None),
    ];
    let swap = grand_auto_order_change_action(
        &cards,
        &[Some(10), Some(30), Some(40)],
        &[false; 3],
        &servants,
        GrandClass::Lancer,
    )
    .unwrap();
    let Some(Action::Equipment {
        order_change: Some(change),
        ..
    }) = swap
    else {
        panic!("the backline Lancer needs a card-dependent swap");
    };
    assert_eq!(change.front.as_deref(), Some("servant_2"));
    assert_eq!(change.back.as_deref(), Some("servant_5"));
    assert!(
        !grand_startup_can_run_before_attack(&scene, &servants, GrandClass::Lancer),
        "starting before reading the hand bypasses the planned swap"
    );
    scene.grand_auto_order_change = Some(false);
    assert!(grand_startup_can_run_before_attack(
        &scene,
        &servants,
        GrandClass::Lancer
    ));
}

#[test]
fn backline_single_lancer_waits_for_the_hand_before_swapping() {
    check_lancer_startup(false);
}

#[test]
fn backline_aoe_lancer_waits_for_the_hand_before_swapping() {
    check_lancer_startup(true);
}
