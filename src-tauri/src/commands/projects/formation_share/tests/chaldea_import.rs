//! Offline imports using trimmed Laplace recordings. Skill metadata and external API
//! responses are stubbed. The editor and the runner read the saved project independently.
use super::*;
use crate::runner::{
    build_party_members, grand_turn_for_attack, normal_turn_for_current_state, BattleState,
    RunConfig,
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

fn import_into(
    root: &Path,
    (recording, info): (chaldea::Recording, chaldea::Preview),
    class: Option<GrandClass>,
) -> (Value, Project) {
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
        root,
        &mut state.pending.lock().unwrap(),
        &preview.token,
        preview.target_name,
        None,
        None,
        class,
    )
    .unwrap();
    (info, saved)
}

fn import(
    recording: (chaldea::Recording, chaldea::Preview),
    class: Option<GrandClass>,
) -> (Value, Vec<Value>, ConfigExportEntry) {
    let root = tempfile::tempdir().unwrap();
    let (info, saved) = import_into(root.path(), recording, class);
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
    for (index, turn) in turns.iter().enumerate() {
        let current = grand_turn_for_attack(scene, index + 1).unwrap();
        assert_eq!(current.attack_mode, crate::GrandAttackMode::Normal);
        assert!(current.grand_card_strategy.is_none());
        assert_eq!(turn["attackMode"], "normal");
        assert_eq!(turn["attackPriority"], json!(current.attack_priority));
    }
    let first = &scene.turns[0].attack_priority;
    assert_eq!(first.len(), 3);
    assert_eq!(first[0].card.as_deref(), Some("servant_3_np"));
    assert_eq!(first[0].servant_id, Some(450));
    assert!(first[0].is_support);
    assert_eq!(
        first[0].member_id.as_ref(),
        Some(&grand.project.slots[2].id)
    );
    assert_eq!(first[1].card.as_deref(), Some("servant_2_np"));
    assert_eq!(first[1].servant_id, Some(450));
    assert!(!first[1].is_support);
    assert_eq!(
        first[1].member_id.as_ref(),
        Some(&grand.project.slots[1].id)
    );
    assert!(first[2].card.is_none());
    assert!(first[2].member_id.is_none());
    let mut battle = BattleState::new();
    let progress = battle.grand_progress_mut();
    progress.startup_controls = Some(0);
    progress.prepared_turns = 1;
    let (turn, actions) = progress.next_turn(scene).unwrap();
    assert_eq!(turn, 2);
    assert_eq!(serde_json::to_value(actions).unwrap(), turns[1]["actions"]);
    let cards = &grand_turn_for_attack(scene, turn).unwrap().attack_priority;
    assert_eq!(cards.len(), 3);
    assert!(cards.iter().all(|c| c.servant_id == Some(142)));
    assert_eq!(cards[0].card.as_deref(), Some("servant_1_np"));
    assert!(cards[1..]
        .iter()
        .all(|c| c.card.as_deref() == Some("servant_1_buster")));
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
    let turn = grand_turn_for_attack(scene, 1).unwrap();
    assert_eq!(turn.attack_mode, crate::GrandAttackMode::Normal);
    let cards = &turn.attack_priority;
    assert_eq!(
        cards
            .iter()
            .filter_map(|c| c.card.as_deref())
            .collect::<Vec<_>>(),
        ["servant_3_np", "servant_2_np", "servant_1_np"]
    );
    assert_eq!(
        cards.iter().map(|c| c.servant_id).collect::<Vec<_>>(),
        [Some(227), Some(405), Some(384)]
    );
    assert_eq!(
        cards[0].member_id.as_ref(),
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
    let next = grand_turn_for_attack(scene, 2).unwrap();
    assert_eq!(next.attack_mode, crate::GrandAttackMode::Normal);
    assert_eq!(next.attack_priority[0].member_id.as_ref(), Some(drake));
    assert_eq!(
        next.attack_priority[0].card.as_deref(),
        Some("servant_1_np")
    );
    assert_eq!(turns[1]["attackPriority"][0]["memberId"], *drake);
}

#[test]
fn missing_cn_skill_options_do_not_trigger_the_jp_retreat() {
    let (recording, info) = chaldea::tests::preview_fixture(&lilith_recording(), Server::Cn);
    let info = json!(info);
    assert!(info["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|warning| warning.as_str().unwrap().contains("未匹配的技能选项")));
    let entry = recording.to_entry(None, Some(GrandClass::Rider)).unwrap();
    let turns = &entry.advanced_battle_scenes[0].turns;
    assert!(json!(turns[0].actions)[0]["skillSelection"].is_null());
    assert_eq!(
        turns[1].attack_priority[0].member_id.as_ref(),
        Some(&entry.project.slots[0].id)
    );
}

#[test]
fn lilith_stays_without_the_retreat_choice_or_her_own_np() {
    for (choice, attacker) in [(0, 0), (1, 1)] {
        let mut data = lilith_recording();
        data["delegate"]["skillActSelectSelections"] = json!([choice]);
        data["actions"][1]["attacks"][0]["svt"] = json!(attacker);
        data["actions"][2]["skill"] = json!(0);
        for class in [None, Some(GrandClass::Rider)] {
            let (info, editor, entry) =
                import(chaldea::tests::preview_fixture(&data, Server::Jp), class);
            assert_eq!(info["turns"].as_array().unwrap().len(), 2, "{info}");
            let skill = if class.is_some() {
                &editor[0]["turns"][1]["actions"][0]
            } else {
                &editor[1]["turns"][0]["preparationActions"][0]
            };
            assert_eq!(skill["servantMemberId"], entry.project.slots[0].id);
            assert_eq!(skill["servantId"], 478);
        }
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

#[test]
fn shared_grand_drake_action_follows_the_submitted_attack_even_after_editing() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let (_, saved) = import_into(
        root,
        chaldea::tests::preview_fixture(&lilith_recording(), Server::Jp),
        Some(GrandClass::Rider),
    );
    let load = |edit| {
        let state = command_editor::update_editor_from_root(root, &saved.id, true, edit).unwrap();
        serde_json::to_value(state).unwrap()
    };
    let editor = load(None);
    assert_eq!(editor["partyPreview"][0]["turns"][1]["actions"][0][0], 3);
    let mut turn = editor["scenes"][0]["turns"][1].clone();
    turn["actions"][0] = json!({
        "id":"edited","type":"servant","servant":"servant_1",
        "servantMemberId":saved.slots[3].id,"servantId":65,"skill":"skill_3"
    });
    let edited = load(Some((
        command_editor::CommandEditorMutation::UpdateTurn { turn },
        0,
        1,
    )));
    assert_eq!(edited["partyPreview"][0]["turns"][1]["attack"][0], 3);
    // Sharing rewrites local row IDs. Check the ID before encoding and
    // the member/skill relationship after decoding.
    assert_eq!(
        edited["scenes"][0]["turns"][1]["actions"][0]["id"],
        "edited"
    );
    let code = code_from_entry(&snapshot_from_root(root, &saved.id).unwrap()).unwrap();
    assert_drake_after_execution(&decode_entry(&code).unwrap());
}

fn assert_drake_after_execution(entry: &ConfigExportEntry) {
    use crate::runner::{
        frontline_party_ids_and_supports, frontline_party_members, grand_attack_priority,
        pick_by_priority, refresh_retry_picks_for_np_state, resolve_available_member_action,
        test_command_card, test_np_slot, BattleFlowEvent, ObservedPartyState, Pick,
    };

    let scene = &entry.advanced_battle_scenes[0];
    let first = grand_turn_for_attack(scene, 1).unwrap();
    let second = grand_turn_for_attack(scene, 2).unwrap();
    let next = serde_json::to_value(&second.actions[0]).unwrap();
    assert_lilith_and_drake_skills(
        &serde_json::to_value(&first.actions[0]).unwrap(),
        &next,
        &entry.project.slots[3].id,
    );

    let original = build_party_members(&RunConfig::from_project(&entry.project));
    let cards = (0..5)
        .map(|slot| test_command_card(slot, Some(478), Some("a"), None))
        .collect::<Vec<_>>();
    for submitted_np in [true, false] {
        let mut party = ObservedPartyState::new(original.clone());
        let skill =
            resolve_available_member_action(&party.members, &original, &first.actions[0]).unwrap();
        assert!(party.apply_action(&skill));
        let priority = grand_attack_priority(&party.members, &first.attack_priority);
        let (ids, supports) =
            frontline_party_ids_and_supports(&frontline_party_members(&party.members));
        let picks = pick_by_priority(
            &priority,
            &cards,
            &[test_np_slot(0, true)],
            &ids,
            &supports,
            &mut Default::default(),
            &mut Default::default(),
        );
        assert!(matches!(picks[0], Pick::Np { slot: 0, .. }));
        let actual = refresh_retry_picks_for_np_state(
            &picks,
            &cards,
            &[test_np_slot(0, submitted_np)],
            false,
        );
        assert_eq!(actual.len(), 3);
        party.submit_picks(&actual);
        let mut battle = BattleState::new();
        battle.observed_party = Some(party);
        for event in [
            BattleFlowEvent::BattleActionable,
            BattleFlowEvent::AttackScreenDetected,
            BattleFlowEvent::AttackCardsSubmitted {
                at: crate::runner::Instant::ZERO,
            },
            BattleFlowEvent::PostAttackHudWaitStarted {
                at: crate::runner::Instant::ZERO,
            },
            BattleFlowEvent::PostAttackHudResolved,
        ] {
            assert!(battle.transition(event).accepted);
        }
        let party = battle.observed_party.as_mut().unwrap();
        let skill = resolve_available_member_action(&party.members, &original, &second.actions[0]);
        let np = grand_attack_priority(&party.members, &second.attack_priority);
        if submitted_np {
            assert_eq!(party.members[0], original[3]);
            assert_eq!(np[0].card.as_deref(), Some("servant_1_np"));
            let skill = skill.unwrap();
            assert_eq!(
                serde_json::to_value(&skill).unwrap()["servant"],
                "servant_1"
            );
            party.apply_action(&skill);
        } else {
            assert_eq!(party.members[0], original[0]);
            assert!(skill.is_none());
            assert!(np[0].card.is_none());
        }
    }
}
