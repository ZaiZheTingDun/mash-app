use super::*;
use crate::runner::attack::decision::AttackDecision;
use crate::runner::tests::{minimal_run_config_json, np_slot, pick_labels};

fn config() -> RunConfig {
    serde_json::from_value(minimal_run_config_json()).unwrap()
}

fn turns() -> Vec<AdvancedBattleScene> {
    serde_json::from_value(json!([{"id":"wave","turns":[
        {"id":"one","grandCardStrategy":{"customRules":[
            {"id":"first","name":"红蓝红","slots":[
                {"servantId":10,"kind":"command","color":"buster","commandCodeId":101},
                {"servantId":10,"kind":"command","color":"arts"},
                {"servantId":10,"kind":"command","color":"buster"}
            ]},
            {"id":"repeat","name":"红","slots":[
                {"servantId":10,"kind":"command","color":"buster","commandCodeId":101},
                {"servantId":10,"kind":"command","color":"buster"},
                {"servantId":10,"kind":"command","color":"arts"}
            ]}
        ]}},
        {"id":"two","grandCardStrategy":{"customRules":[
            {"id":"second","name":"宝具红蓝","slots":[
                {"servantId":10,"kind":"np","color":"any"},
                {"servantId":10,"kind":"command","color":"buster","commandCodeId":202},
                {"servantId":10,"kind":"command","color":"arts"}
            ]}
        ]}}
    ]}]))
    .unwrap()
}

#[test]
fn normal_grand_turn_reads_crit_for_manual_startup_only_while_waiting() {
    let config = config();
    let mut battle = BattleState::new();
    let mut scenes: Vec<AdvancedBattleScene> = serde_json::from_value(json!([{
        "id":"scene", "grandAutoOrderChange":false,
        "commandConditions":[{"slot":0,"servant":"any","suit":"buster","minCritChance":80}],
        "turns":[{"id":"one","attackMode":"normal"}]
    }]))
    .unwrap();
    let read = AttackDecision::resolve(&config, &battle, &[], Some(&scenes)).recognition();
    assert!(!read.recognize_critical_chance);
    let card = command_card(
        0,
        Some(65),
        Some("b"),
        read.include_critical_chance.then_some(100),
    );
    assert!(advanced_startup_conditions_match(
        &scenes[0],
        &[card],
        &[Some(65), None, None],
        &[false; 3]
    ));
    scenes[0].grand_auto_order_change = Some(true);
    assert!(
        !AttackDecision::resolve(&config, &battle, &[], Some(&scenes))
            .recognition()
            .include_critical_chance
    );
    scenes[0].grand_auto_order_change = Some(false);
    battle.grand_progress_mut().startup_controls = Some(0);
    battle.grand_progress_mut().prepared_turns = 1;
    assert!(
        !AttackDecision::resolve(&config, &battle, &[], Some(&scenes))
            .recognition()
            .include_critical_chance
    );
}

#[test]
fn automatic_swap_reads_the_incoming_members_np_and_command_codes_before_the_swap() {
    let mut scenes = turns();
    scenes[0].grand_auto_order_change = Some(true);
    scenes[0].turns[0].attack_mode = crate::GrandAttackMode::Normal;
    scenes[0].turns[0].attack_priority = serde_json::from_value(json!([
        {"id":"a","card":"servant_6_np","memberId":"main"},
        {"id":"b","card":"servant_6_buster","memberId":"main","commandCodeId":55}
    ]))
    .unwrap();
    let read =
        AttackDecision::resolve(&config(), &BattleState::new(), &[], Some(&scenes)).recognition();
    assert!(read.recognize_noble_phantasms);
    assert_eq!(read.ids, [55]);
    assert!(parse_priority_card("servant_6_np").is_none());
}

#[test]
fn mixed_turns_read_only_the_active_mode_including_backups_and_the_last_turn() {
    let mut battle = BattleState::new();
    let mut config = config();
    config.grand_servants =
        serde_json::from_value(json!([{"slotIndex":0,"servantId":10}])).unwrap();
    config.command_code_mode = CommandCodeMode::Prefer;
    let mut scenes = turns();
    let priority: Vec<AttackCard> = serde_json::from_value(json!([
        {"id":"a","card":"servant_1_buster","commandCodeId":55},
        {"id":"b","card":"servant_2_arts","commandCodeId":55},
        {"id":"c","card":null},
        {"id":"d","card":"servant_3_quick","commandCodeId":44}
    ]))
    .unwrap();
    scenes[0].turns[0].attack_priority = priority.clone();
    scenes[0].turns[1].attack_priority = priority;
    scenes[0].turns[1].attack_mode = crate::GrandAttackMode::Normal;
    for (prepared, normal) in [(0, false), (1, false), (2, true), (4, true)] {
        battle.grand_progress_mut().prepared_turns = prepared;
        let decision = AttackDecision::resolve(&config, &battle, &[], Some(&scenes));
        let read = decision.recognition();
        assert_eq!(decision.preferences.code_mode, CommandCodeMode::Prefer);
        assert_eq!(read.ids, if normal { vec![44, 55] } else { vec![101] });
        assert_eq!(decision.requires_np(), !normal);
        assert_eq!(read.recognize_noble_phantasms, !normal);
        assert!(read.recognize_command_cards);
    }

    // At the opening hand both the pre-attack gauge and the post-skill read
    // use Turn 1. Its explicit NP matters even without a configured Grand.
    config.grand_servants.clear();
    config.prefer_higher_critical_chance = true;
    scenes[0].turns[0].attack_mode = crate::GrandAttackMode::Normal;
    scenes[0].turns[0].attack_priority[3].card = Some("servant_3_np".into());
    for prepared in [0, 1] {
        battle.grand_progress_mut().prepared_turns = prepared;
        let decision = AttackDecision::resolve(&config, &battle, &[], Some(&scenes));
        let read = decision.recognition();
        assert!(decision.requires_np() && read.recognize_noble_phantasms);
        assert!(read.recognize_critical_chance && read.include_critical_chance);
        assert_eq!(read.ids, [55]);
    }
}

#[test]
fn each_grand_turn_reads_only_its_templates_then_uses_that_rule_on_the_current_hand() {
    let mut battle = BattleState::new();
    let mut config = config();
    let scenes = turns();
    for (prepared, id, uses_np) in [
        (0, 101, false),
        (1, 101, false),
        (2, 202, true),
        (5, 202, true),
    ] {
        battle.grand_progress_mut().prepared_turns = prepared;
        let decision = AttackDecision::resolve(&config, &battle, &[], Some(&scenes));
        let read = decision.recognition();
        assert_eq!(read.ids, [id]);
        assert_eq!(read.recognize_noble_phantasms, uses_np);
        assert!(read.include_critical_chance && !read.recognize_critical_chance);
    }

    // With a configured Grand servant, a ready NP can be recognized on
    // either turn. Only the active rule and startup state may select it.
    config.grand_servants =
        serde_json::from_value(json!([{"slotIndex":0,"servantId":10}])).unwrap();
    config.prefer_higher_critical_chance = true;
    for (prepared, expected) in [
        (1, ["C2", "C1", "C0"]),
        (2, ["NP0", "C0", "C1"]),
        (7, ["NP0", "C0", "C1"]),
    ] {
        battle.grand_progress_mut().prepared_turns = prepared;
        let decision = AttackDecision::resolve(&config, &battle, &[], Some(&scenes));
        let read = decision.recognition();
        assert!(read.recognize_noble_phantasms && read.recognize_critical_chance);
        let AttackRules::Advanced {
            scene: Some(scene),
            attack: Some(ref attack),
        } = decision.rules
        else {
            panic!("missing strategy")
        };
        let mut cards: Vec<_> = ["b", "a", "b", "q", "q"]
            .iter()
            .enumerate()
            .map(|(slot, suit)| command_card(slot as u32, Some(10), Some(suit), None))
            .collect();
        for (slot, id) in [(0, 202), (2, 101)] {
            if read.ids.contains(&id) {
                cards[slot].command_code = Some(crate::screen::CommandCodeMatch {
                    id,
                    score: 1.0,
                    region: cards[slot].card_region,
                });
            }
        }
        let mut followup = GrandFollowup {
            scene,
            attack,
            servants: &[grand_config(10, "buster", "damage")],
            class: GrandClass::Saber,
            prefer_crit: decision.preferences.prefer_crit,
            code_mode: decision.preferences.code_mode,
            allow_np: true,
        };
        let choose = |flow: &GrandFollowup<'_>| {
            flow.choose(
                &opening::Opening::new(),
                &cards,
                &[np_slot(0, true)],
                &[Some(10), None, None],
                &[false; 3],
            )
        };
        assert_eq!(pick_labels(&choose(&followup)), expected);
        followup.allow_np = false;
        let pending = choose(&followup);
        assert_eq!(pending.len(), 3);
        assert!(pending.iter().all(|pick| matches!(pick, Pick::Card { .. })));
    }
}

#[test]
fn project_fallback_and_legacy_actions_have_separate_recognition_requirements() {
    let mut config = config();
    let mut scenes = turns();
    config.grand_card_strategy = scenes[0].turns[0].grand_card_strategy.take().unwrap();
    let battle = BattleState::new();
    let read = |scenes: &[AdvancedBattleScene]| {
        AttackDecision::resolve(&config, &battle, &[], Some(scenes)).recognition()
    };
    assert_eq!(read(&scenes).ids, [101]);
    assert_eq!(read(&[]).ids, [101]);
    let legacy:Vec<AdvancedBattleScene>=serde_json::from_value(json!([{
        "id":"old","rules":[{"id":"np","actions":[{"id":"attack","type":"attack","card":"servant_1_np"}]}]
    }])).unwrap();
    assert!(read(&legacy).ids.is_empty());
    assert!(read(&legacy).recognize_noble_phantasms);
    let mut without = legacy;
    without[0].rules[0].actions.clear();
    assert!(!read(&without).recognize_noble_phantasms);
}

#[test]
fn normal_read_uses_the_last_turn_and_does_not_load_inactive_codes_for_critical_mode() {
    let config = config();
    let mut battle = BattleState::new();
    let scenes:Vec<BattleScene>=serde_json::from_value(json!([{"id":"wave","turns":[
        {"id":"one","attackPriority":[{"id":"a","card":"servant_1_buster","commandCodeId":44}]},
        {"id":"two","attackMode":"critical","attackPriority":[{"id":"b","card":"servant_1_buster","commandCodeId":55}]}
    ]}])).unwrap();
    let read = |battle: &BattleState| {
        AttackDecision::resolve(&config, battle, &scenes, None).recognition()
    };
    let first = read(&battle);
    assert_eq!(first.ids, [44]);
    assert!(!first.include_critical_chance && !first.recognize_noble_phantasms);
    battle.current_turn_index = 8;
    let last = read(&battle);
    assert!(last.ids.is_empty() && last.recognize_critical_chance && last.tolerate_missing_owners);
}
