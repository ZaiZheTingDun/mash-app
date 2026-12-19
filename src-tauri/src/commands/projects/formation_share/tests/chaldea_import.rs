//! Offline imports using trimmed Laplace recordings. Skill metadata and external API
//! responses are stubbed. The editor and the runner read the saved project independently.
use super::*;
use crate::runner::{
    build_party_members, grand_card_strategy_for_attack, normal_turn_for_current_state,
    BattleState, RunConfig,
};

const SABER: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/chaldea/77881.json"
));
const ARCHER: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/chaldea/84214.json"
));

const THREE_WAVES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/chaldea/101110.json"
));

fn import(
    (recording, info): (chaldea::Recording, chaldea::Preview),
    class: Option<GrandClass>,
) -> (Value, Vec<Value>, ConfigExportEntry) {
    let root = tempfile::tempdir().unwrap();
    let state = FormationSharePreviews::default();
    let preview = register_preview(
        &state,
        PreviewSource::Chaldea(recording),
        Some(info),
        &[],
        Server::Jp,
    )
    .unwrap();
    let info = serde_json::to_value(&preview.chaldea).unwrap();
    let saved = import_preview_from_root(
        root.path(),
        &mut state.pending.lock().unwrap(),
        &preview.token,
        preview.target_name,
        None,
        None,
        class,
    )
    .unwrap();
    let editor =
        command_editor::read_document_from_root(root.path(), &saved.id, saved.advanced_mode)
            .unwrap();
    let snapshot = read_desktop_snapshot_from_root(root.path(), &saved.id).unwrap();
    (info, editor, snapshot)
}

#[test]
fn archer_recording_keeps_both_turns_in_the_editor_and_runner() {
    let recording = || chaldea::tests::id_fixture(&serde_json::from_str(ARCHER).unwrap(), 84214);
    let (info, editor, normal) = import(recording(), None);
    assert_eq!(info["turns"].as_array().unwrap().len(), 2);
    assert_eq!(editor.len(), 2);
    assert!(editor
        .iter()
        .all(|wave| wave["turns"].as_array().unwrap().len() == 1));
    let actions = &editor[1]["turns"][0]["preparationActions"];
    assert_eq!(actions[0]["target"], "enemy_2");
    assert_eq!(actions[1]["skill"], "skill_1");
    let (second, fallback) = normal_turn_for_current_state(&normal.battle_scenes, 1, 0).unwrap();
    assert!(!fallback);
    assert_eq!(second.attack_priority[0].servant_id, Some(142));

    let (_, editor, grand) = import(recording(), Some(GrandClass::Archer));
    assert_eq!(editor.len(), 1);
    let turns = editor[0]["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[1]["actions"][0]["target"], "enemy_2");
    assert_eq!(turns[1]["actions"][1]["skill"], "skill_1");
    let scene = &grand.advanced_battle_scenes[0];
    let strategy = |n| grand_card_strategy_for_attack(scene, n, &grand.project.grand_card_strategy);
    let first = &strategy(1).custom_rules[0].slots;
    assert_eq!(first[0].servant_id, Some(450));
    assert!(first[0].is_support);
    assert_eq!(first[1].servant_id, Some(450));
    assert!(!first[1].is_support);
    let mut battle = BattleState::new();
    let progress = battle.grand_progress_mut();
    progress.startup_controls = Some(0);
    progress.prepared_turns = 1;
    let (turn, actions) = progress.next_turn(scene).unwrap();
    assert_eq!(turn, 2);
    assert_eq!(serde_json::to_value(actions).unwrap(), turns[1]["actions"]);
    let cards = &strategy(turn).custom_rules[0].slots;
    assert_eq!(cards.len(), 3);
    assert!(cards.iter().all(|c| c.servant_id == Some(142)));
    assert_eq!(cards[0].kind, "np");
    assert!(cards[1..]
        .iter()
        .all(|c| c.kind == "command" && c.color == "buster"));
}

#[test]
fn saber_recording_keeps_grand_roles_and_nps_after_order_change() {
    let (_, editor, grand) = import(
        chaldea::tests::preview_fixture(&serde_json::from_str(SABER).unwrap(), Server::Jp),
        Some(GrandClass::Saber),
    );
    let roles = &grand.project.grand_servants;
    assert_eq!(roles[0].servant_id, Some(384));
    assert!(roles[0].is_support);
    assert_eq!(roles[1].servant_id, Some(405));
    assert_eq!(
        editor[0]["turns"][0]["actions"][4]["orderChange"]["back"],
        "servant_4"
    );
    let scene = &grand.advanced_battle_scenes[0];
    let members = build_party_members(&RunConfig::from_project(&grand.project));
    let mut battle = BattleState::new();
    let progress = battle.grand_progress_mut();
    progress.prepared_turns = 1;
    let (front, supports) = progress.frontline(scene, &members);
    assert_eq!(front, [Some(384), Some(405), Some(227)]);
    assert_eq!(supports, [true, false, false]);
    let rule = &grand_card_strategy_for_attack(scene, 1, &grand.project.grand_card_strategy)
        .custom_rules[0];
    assert!(rule.slots.iter().all(|c| c.kind == "np"));
    assert_eq!(
        rule.slots.iter().map(|c| c.servant_id).collect::<Vec<_>>(),
        [Some(227), Some(405), Some(384)]
    );
    assert_eq!(
        rule.slots[0].member_id.as_ref(),
        Some(&grand.project.slots[3].id)
    );
}

fn lilith_recording() -> Value {
    json!({
        "team": {
            "onFieldSvts": [
                {"svtId":405900},
                {"svtId":403700},
                {"svtId":405700,"supportType":"friend","grandSvt":true}
            ],
            "backupSvts": [{"svtId":400300}]
        },
        "delegate": {"skillActSelectSelections":[1]},
        "actions": [
            {"type":"skill","svt":0,"skill":2},
            {"type":"attack","attacks":[{"svt":0,"isTD":true}]},
            {"type":"skill","svt":0,"skill":2},
            {"type":"attack","attacks":[{"svt":0,"isTD":true}]}
        ]
    })
}

fn import_lilith(class: Option<GrandClass>) -> (Vec<Value>, ConfigExportEntry) {
    let (info, editor, entry) = import(
        chaldea::tests::preview_fixture(&lilith_recording(), Server::Jp),
        class,
    );
    assert_eq!(info["turns"].as_array().unwrap().len(), 2, "{info}");
    (editor, entry)
}

fn assert_lilith_and_drake_skills(first: &Value, second: &Value, reserve: &str) {
    assert_eq!(first["servantId"], 478);
    assert_eq!(first["skillSelection"]["index"], 1);
    assert_eq!(second["skill"], "skill_3");
    assert_eq!(second["servantId"], 65);
    assert_eq!(second["servantMemberId"], reserve);
    assert!(second["skillSelection"].is_null());
}

#[test]
fn lilith_retreat_keeps_drakes_skill_and_np_in_the_next_wave() {
    let (editor, entry) = import_lilith(None);
    let drake = &entry.project.slots[3].id;
    assert_lilith_and_drake_skills(
        &editor[0]["turns"][0]["preparationActions"][0],
        &editor[1]["turns"][0]["preparationActions"][0],
        drake,
    );
    let np = &entry.battle_scenes[1].turns[0].attack_priority[0];
    assert_eq!(np.member_id.as_ref(), Some(drake));
}

#[test]
fn lilith_retreat_keeps_drakes_skill_and_np_in_the_next_grand_turn() {
    let (editor, entry) = import_lilith(Some(GrandClass::Rider));
    let drake = &entry.project.slots[3].id;
    let turns = &editor[0]["turns"];
    assert_lilith_and_drake_skills(&turns[0]["actions"][0], &turns[1]["actions"][0], drake);
    let scene = &entry.advanced_battle_scenes[0];
    let strategy = grand_card_strategy_for_attack(scene, 2, &entry.project.grand_card_strategy);
    assert_eq!(
        strategy.custom_rules[0].slots[0].member_id.as_ref(),
        Some(drake)
    );
}

#[test]
fn lilith_stays_without_the_retreat_choice_or_her_own_np() {
    for (choice, attacker) in [(0, 0), (1, 1)] {
        let mut data = lilith_recording();
        data["delegate"]["skillActSelectSelections"] = json!([choice]);
        data["actions"][1]["attacks"][0]["svt"] = json!(attacker);
        data["actions"][2]["skill"] = json!(0);
        let (info, editor, entry) =
            import(chaldea::tests::preview_fixture(&data, Server::Jp), None);
        assert_eq!(info["turns"].as_array().unwrap().len(), 2, "{info}");
        let skill = &editor[1]["turns"][0]["preparationActions"][0];
        assert_eq!(skill["servantMemberId"], entry.project.slots[0].id);
        assert_eq!(skill["servantId"], 478);
    }
}

#[test]
fn consecutive_attacks_keep_the_skill_free_middle_wave() {
    let data = serde_json::from_str(THREE_WAVES).unwrap();
    let (info, editor, normal) = import(chaldea::tests::id_fixture(&data, 101110), None);
    assert_eq!(info["turns"].as_array().unwrap().len(), 3);
    assert_eq!(editor.len(), 3);
    let expected: [&[&str]; 3] = [
        &["servant_2_np", "servant_2_quick"],
        &["servant_1_np"],
        &["servant_1_np", "servant_2_np", "servant_2_arts"],
    ];
    for (i, scene) in editor.iter().enumerate() {
        assert_eq!(scene["turns"].as_array().unwrap().len(), 1);
        let actions = scene["turns"][0]["preparationActions"].as_array().unwrap();
        assert_eq!(
            actions.iter().filter(|a| a.get("skill").is_some()).count(),
            [6, 0, 4][i]
        );
        let (turn, fallback) = normal_turn_for_current_state(&normal.battle_scenes, i, 0).unwrap();
        assert!(!fallback);
        let cards: Vec<_> = turn
            .attack_priority
            .iter()
            .filter_map(|c| c.card.as_deref())
            .collect();
        assert_eq!(cards, expected[i]);
    }
    let middle = &editor[1]["turns"][0];
    assert_eq!(middle["preparationActions"], json!([]));
    assert_eq!(middle["enemyTarget"], "enemy_3");
}

#[test]
fn unknown_servant_warns_and_keeps_the_editable_lineup_without_partial_commands() {
    let mut data: Value = serde_json::from_str(SABER).unwrap();
    data["team"]["backupSvts"][0]["svtId"] = json!(99999999);
    let (info, editor, entry) = import(
        chaldea::tests::preview_fixture(&data, Server::Jp),
        Some(GrandClass::Saber),
    );
    assert!(info["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w.as_str().unwrap().contains("未导入战斗指令")));
    assert_eq!(info["turns"], json!([]));
    assert_eq!(entry.project.support_servant_id, Some(384));
    assert_eq!(entry.project.slots[1].servant_id, Some(405));
    assert!(entry.project.slots[3].servant_id.is_none());
    assert!(entry.advanced_battle_scenes.is_empty());
    assert_eq!(editor[0]["turns"][0]["actions"], json!([]));
}
