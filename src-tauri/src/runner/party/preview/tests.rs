use super::*;
use serde_json::{json, Value};

fn config(ids: [u32; 6]) -> RunConfig {
    let mut project = crate::new_project("预览".into(), true, GrandClass::Rider);
    for (slot, id) in project.slots.iter_mut().zip(ids) {
        if slot.kind == "support" {
            project.support_servant_id = Some(id);
        } else {
            slot.servant_id = Some(id);
        }
    }
    RunConfig::from_project(&project)
}

fn grand(config: &RunConfig, turns: Value) -> ScenePartyPreview {
    let scene = serde_json::from_value(json!({"id":"grand","turns":turns})).unwrap();
    grand_party_preview(config, &[scene]).remove(0)
}

fn lilith(choice: usize) -> Value {
    json!({"id":"arm","type":"servant","servant":"servant_1","servantMemberId":"slot-0",
        "skill":"skill_3","skillSelection":{"type":"SelectAddInfo","optionCount":2,"index":choice}})
}

fn swap(front: usize, back: usize) -> Value {
    json!({"type":"equipment","id":"swap","skill":"skill_3","orderChange":{
        "front":format!("servant_{}",front+1),"frontMemberId":format!("slot-{front}"),
        "back":format!("servant_{}",back+1),"backMemberId":format!("slot-{back}")
    }})
}

fn previews_after_swapping_in_arash(
    caster: u32,
    skill: Value,
    later_turns: &[Value],
) -> [ScenePartyPreview; 2] {
    let config = config([caster, 65, 132, 16, 2, 3]);
    let actions = json!([skill, swap(0, 3)]);
    let mut turns = vec![json!({
        "id":"one","actions":actions,"preparationActions":actions,"attackMode":"normal",
        "attackPriority":[{"id":"arash","card":"servant_1_np","memberId":"slot-3"}]
    })];
    turns.extend_from_slice(later_turns);
    let scene = serde_json::from_value(json!({"id":"scene","turns":turns})).unwrap();
    [
        normal_party_preview(&config, &[scene]).remove(0),
        grand(&config, Value::Array(turns)),
    ]
}

#[test]
fn both_editors_defer_end_of_turn_exits_until_the_caster_returns() {
    for (id, skill) in [(458, "skill_3"), (388, "skill_2"), (315, "skill_3")] {
        // Target Drake, so Habetrot and Chloe do not give themselves Guts.
        let action = json!({"id":"skill","type":"servant","servant":"servant_1",
            "servantMemberId":"slot-0","skill":skill,"target":"servant_2","targetMemberId":"slot-1"});
        let later = [
            json!({"id":"two","attackMode":"normal","attackPriority":[
                {"id":"drake","card":"servant_2_np","memberId":"slot-1"}]}),
            json!({"id":"three","attackMode":"normal"}),
        ];
        let tail = (id == 388).then_some(0);
        for preview in previews_after_swapping_in_arash(id, action, &later) {
            let turns = preview.turns;
            assert_eq!(turns[0].attack[0], Some(3), "{id}");
            assert_eq!(
                turns[1].start,
                [Some(0), Some(1), Some(2), Some(4), Some(5), None],
                "{id}"
            );
            assert_eq!(
                turns[2].start,
                [Some(4), Some(1), Some(2), Some(5), tail, None],
                "{id}"
            );
        }
    }
}

#[test]
fn both_editors_keep_lilith_armed_through_turn_four_after_reentry() {
    let later = [
        json!({"id":"two","attackMode":"normal"}),
        json!({"id":"three","attackMode":"normal"}),
        json!({"id":"four","attackMode":"normal","attackPriority":[
            {"id":"lilith","card":"servant_1_np","memberId":"slot-0"}]}),
        json!({"id":"five","attackMode":"normal"}),
    ];
    for preview in previews_after_swapping_in_arash(478, lilith(1), &later) {
        assert_eq!(preview.turns[1].start[0], Some(0));
        assert_eq!(preview.turns[3].attack[0], Some(0));
        assert_eq!(
            preview.turns[4].start,
            [Some(4), Some(1), Some(2), Some(5), None, None]
        );
    }
}

#[test]
fn both_editors_resolve_conditional_retreat_for_the_selected_member_only() {
    let config = config([478, 315, 478, 65, 16, 1]);
    for (choice, slot, expected) in [(1, 0, 3), (0, 0, 0), (1, 2, 0)] {
        let np = json!({"id":"np","memberId":format!("slot-{slot}"),
            "card":format!("servant_{}_np",slot+1),"isSupport":slot==2});
        let turns = json!([
            {"id":"one","actions":[lilith(choice)],"attackMode":"normal","attackPriority":[np]},
            {"id":"two"}
        ]);
        let preview = grand(&config, turns);
        assert_eq!(preview.turns[0].attack[0], Some(0));
        assert_eq!(preview.turns[1].start[0], Some(expected));
        assert_eq!(preview.turns[1].start[2], Some(2));
        let normal: Vec<BattleScene> = serde_json::from_value(json!([
            {"id":"wave1","turns":[{"id":"one","preparationActions":[lilith(choice)],"attackPriority":[np]}]},
            {"id":"wave2","turns":[{"id":"two"}]}
        ])).unwrap();
        let waves = normal_party_preview(&config, &normal);
        assert_eq!(waves[1].turns[0].start, preview.turns[1].start);
    }
}

#[test]
fn normal_and_grand_previews_keep_the_support_copy_and_move_withdrawals_to_the_tail() {
    for (id, skill, withdraws) in [
        (16, None, false),
        (486, None, false),
        (307, None, true),
        (315, Some("skill_3"), false),
        (458, Some("skill_3"), false),
        (388, Some("skill_2"), true),
    ] {
        let config = config([id, 1, id, 65, 2, 3]);
        let actions = skill
            .map(|skill| {
                json!({"id":"skill","type":"servant",
            "servant":"servant_1","servantMemberId":"slot-0","skill":skill})
            })
            .into_iter()
            .collect::<Vec<_>>();
        let cards = if skill.is_none() {
            json!([{"id":"np","card":"servant_1_np","memberId":"slot-0"}])
        } else {
            json!([])
        };
        let turns = json!([{"id":"one","attackMode":"normal","actions":actions,
            "preparationActions":actions,"attackPriority":cards},{"id":"two"}]);
        let expected = [
            Some(3),
            Some(1),
            Some(2),
            Some(4),
            Some(5),
            withdraws.then_some(0),
        ];
        let normal = serde_json::from_value(json!({"id":"scene","turns":turns})).unwrap();
        assert_eq!(
            normal_party_preview(&config, &[normal])[0].turns[1].start,
            expected,
            "{id}"
        );
        assert_eq!(grand(&config, turns).turns[1].start, expected, "{id}");
    }
}

#[test]
fn both_editors_fill_np_and_end_of_turn_vacancies_in_frontline_order() {
    let config = config([458, 486, 1, 65, 2, 3]);
    let actions = json!([{"id":"s3","type":"servant","servant":"servant_1","skill":"skill_3"}]);
    let turns = json!([
        {"id":"one","attackMode":"normal","actions":actions,"preparationActions":actions,
            "attackPriority":[{"id":"np","card":"servant_2_np","memberId":"slot-1"}]},
        {"id":"two"}
    ]);
    let normal = serde_json::from_value(json!({"id":"scene","turns":turns})).unwrap();
    let expected = [Some(3), Some(4), Some(2), Some(5), None, None];
    assert_eq!(
        normal_party_preview(&config, &[normal])[0].turns[1].start,
        expected
    );
    assert_eq!(grand(&config, turns).turns[1].start, expected);
}

#[test]
fn mixed_departures_use_the_reserve_order_after_a_swap_and_keep_crane_at_the_tail() {
    let config = config([16, 1, 307, 65, 2, 3]);
    let preview = grand(
        &config,
        json!([
            {"id":"one","attackMode":"normal","actions":[swap(1, 4)],"attackPriority":[
                {"id":"crane","card":"servant_3_np","memberId":"slot-2","isSupport":true},
                {"id":"arash","card":"servant_1_np","memberId":"slot-0"}]},
            {"id":"two"}
        ]),
    );
    assert_eq!(
        preview.turns[1].start,
        [Some(3), Some(4), Some(1), Some(5), Some(2), None]
    );
}

#[test]
fn inactive_priorities_do_not_consume_a_buff_or_hide_an_end_of_turn_exit() {
    let config = config([478, 315, 478, 65, 16, 1]);
    let actions =
        json!([lilith(1),{"id":"exit","type":"servant","servant":"servant_2","skill":"skill_3"}]);
    let priority = json!([{"id":"np","card":"servant_1_np"}]);
    let mut turns = json!([
        {"id":"one","actions":actions,"attackPriority":priority,
         "grandCardStrategy":{"customRules":[{"id":"np","slots":[{"kind":"np","color":"any"}]}]}},
        {"id":"two","attackMode":"normal","attackPriority":priority},
        {"id":"three"}
    ]);
    let preview = grand(&config, turns.clone());
    assert_eq!(preview.turns[0].attack[1], Some(1));
    assert_eq!(preview.turns[1].start[..3], [Some(0), Some(3), Some(2)]);
    assert_eq!(preview.turns[2].start[..3], [Some(4), Some(3), Some(2)]);
    turns[0]["preparationActions"] = actions;
    for mode in ["critical", "advanced"] {
        turns[0]["attackMode"] = json!(mode);
        let scene = serde_json::from_value(json!({"id":"scene","turns":turns})).unwrap();
        let normal = normal_party_preview(&config, &[scene]);
        assert_eq!(normal[0].turns[1].start, preview.turns[1].start);
        assert_eq!(normal[0].turns[2].start, preview.turns[2].start);
    }
}

#[test]
fn a_retreat_in_the_chain_does_not_transfer_an_np_to_the_replacement() {
    let config = config([258, 16, 1, 486, 307, 315]);
    let preview = grand(
        &config,
        json!([
            {"id":"one","attackMode":"normal","attackPriority":[
                {"id":"a","card":"servant_1_np"},{"id":"b","card":"servant_2_np"}]},
            {"id":"two"}
        ]),
    );
    assert_eq!(
        preview.turns[1].start,
        [Some(0), Some(3), Some(2), Some(4), Some(5), None]
    );
}

#[test]
fn a_reserve_priority_counts_once_and_second_np_activation_survives_turns() {
    let config = config([463, 315, 478, 65, 16, 1]);
    let preview = grand(
        &config,
        json!([
            {"id":"one","attackMode":"normal","attackPriority":[
                {"id":"a","card":"servant_1_np"},{"id":"b","card":"servant_1_np"}]},
            {"id":"two","attackMode":"normal","attackPriority":[
                {"id":"a","card":null},{"id":"b","card":null},{"id":"c","card":null},
                {"id":"d","card":"servant_1_np"}]},
            {"id":"three"}
        ]),
    );
    assert_eq!(preview.turns[1].start[0], Some(0));
    assert_eq!(preview.turns[2].start[0], Some(3));
}

#[test]
fn three_frontline_turns_expire_the_effect_but_reserve_turns_do_not() {
    let config = config([478, 315, 478, 65, 16, 1]);
    let mut turns = json!([
        {"id":"one","actions":[lilith(1)]},{"id":"two"},{"id":"three"},
        {"id":"four","attackMode":"normal","attackPriority":[{"id":"np","card":"servant_1_np","memberId":"slot-0"}]},
        {"id":"five"}
    ]);
    let expired = grand(&config, turns.clone());
    assert_eq!(expired.turns[4].start[0], Some(0));
    turns[0]["actions"] = json!([lilith(1), swap(0, 3)]);
    turns[3]["actions"] = json!([swap(3, 0)]);
    let restored = grand(&config, turns);
    assert_eq!(restored.turns[0].actions[1][0], Some(0));
    assert_eq!(restored.turns[0].actions[2][0], Some(3));
    assert_eq!(restored.turns[3].attack[0], Some(0));
    assert_eq!(restored.turns[4].start[0], Some(3));
}

#[test]
fn grand_controls_follow_the_startup_route_without_inventing_an_auto_swap() {
    let mut config = config([478, 315, 478, 65, 16, 1]);
    config.grand_servants = serde_json::from_value(json!([{"slotIndex":0}])).unwrap();
    let mut scene: AdvancedBattleScene = serde_json::from_value(json!({
        "id":"a","controlActions":[{"id":"a","type":"equipment","skill":"skill_1"},swap(0,3)],
        "turns":[{"id":"one","actions":[lilith(1)]},{"id":"two"}]
    }))
    .unwrap();
    let early = grand_party_preview(&config, std::slice::from_ref(&scene));
    let first = &early[0].turns[0];
    assert_eq!(first.control_count, 1);
    assert_eq!(first.actions[1][0], Some(0));
    assert_eq!(first.attack[0], Some(3));
    assert_eq!(early[0].turns[1].control_count, 2);
    assert_eq!(early[0].controls.len(), 3);

    scene.command_conditions =
        serde_json::from_value(json!([{"slot":0,"servant":"any","suit":"arts"}])).unwrap();
    let matched = grand_party_preview(&config, std::slice::from_ref(&scene));
    assert_eq!(matched[0].turns[0].attack[0], Some(0));
    assert_eq!(matched[0].turns[1].start[0], Some(0));
    assert_eq!(matched[0].turns[1].attack[0], Some(3));
    assert_eq!(matched[0].controls[2][0], Some(3));

    scene.command_conditions.clear();
    scene.grand_auto_order_change = Some(true);
    config.grand_servants[0].slot_index = 4;
    let automatic = grand_party_preview(&config, &[scene]);
    assert_eq!(
        automatic[0].turns[0].attack[..3],
        [Some(0), Some(1), Some(2)]
    );
    assert_eq!(automatic[0].turns[1].attack[0], Some(3));
}
