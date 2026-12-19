use super::*;
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE},
    Engine,
};
use catalog::{MysticCodeSkillMode, SkillSelectionEntry, SkillTargetingMode};
use flate2::{write::GzEncoder, Compression};
use serde_json::json;
use std::io::Write;

struct TestSkills;

impl replay::Skills for TestSkills {
    fn has_code(&self, id: u32) -> bool {
        matches!(id, 20 | 110 | 210)
    }
    fn master(&self, id: u32, skill: u32) -> MysticCodeSkillMode {
        match (id, skill) {
            (210, 3) => MysticCodeSkillMode::OrderChange,
            (110, 2) => MysticCodeSkillMode::NeedsTarget,
            _ => MysticCodeSkillMode::NoTarget,
        }
    }
    fn servant(
        &self,
        id: u32,
        _: &str,
        skill: u32,
    ) -> (SkillTargetingMode, Option<SkillSelectionEntry>) {
        let selection = ((id, skill) == (478, 3)).then(|| SkillSelectionEntry {
            servant_collection_no: id,
            skill_id: 2682650,
            skill_num: skill,
            selection_type: "SelectAddInfo".into(),
            supplementary_types: vec![],
            options: ["付与しない", "付与する"]
                .into_iter()
                .enumerate()
                .map(|(index, label)| catalog::SkillSelectionOption {
                    index: index as u32,
                    label: label.into(),
                })
                .collect(),
        });
        (
            if matches!((id, skill), (7, 3) | (227 | 474, 2) | (2 | 50, 1)) {
                SkillTargetingMode::NeedsTarget
            } else {
                SkillTargetingMode::NoTarget
            },
            selection,
        )
    }
}

fn sample() -> Value {
    json!({
        "quest":{"id":94145437,"phase":1},
        "team":{"name":"换人周回","mysticCode":{"mysticCodeId":210},
            "onFieldSvts":[
                {"svtId":100100,"ceId":9400430},
                {"svtId":800100,"limitCount":4},
                {"svtId":100100,"supportType":"friend","grandSvt":true,"lv":100,"tdLv":3,"skillLvs":[10,10,9],
                 "classBoardData":{"grandBondEquipSkillChange":true,"classBoardSquares":[],
                    "grandClassBoardSquares":[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16],
                    "classStatistics":[{"classId":1,"type":1,"typeVal":62},{"classId":1,"type":2,"typeVal":200}]},
                 "equip1":{"id":9400410,"limitBreak":true},"equip2":{"id":9400360},"equip3":{"id":9400010}}],
            "backupSvts":[{"svtId":700500},null,null]},
        "delegate":{"replaceMemberIndexes":[[2,0]]},
        "actions":[
            {"type":"skill","svt":2,"skill":1,"options":{"playerTarget":1}},
            {"type":"skill","skill":2,"options":{"playerTarget":0}},
            {"type":"skill","svt":2,"skill":0,"options":{"playerTarget":0}},
            {"type":"attack","attacks":[{"isTD":true,"svt":2},{"svt":0,"cardType":2,"critical":true}]},
            {"type":"attack","attacks":[{"isTD":true,"svt":0}]}]
    })
}

fn packed(value: &Value) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(value.to_string().as_bytes()).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn input_routes_native_id_short_and_embedded_links_without_following_urls() {
    use source::{parse, Source};
    assert_eq!(parse("TUFTSAEBAA==").unwrap(), None);
    assert_eq!(parse(" 77881 ").unwrap(), Some(Source::Id(77881)));
    assert_eq!(
        parse("https://link.chaldea.center/laplace/share/?id=77881").unwrap(),
        Some(Source::Id(77881))
    );
    for bad in [
        "https://link.chaldea.center.evil.org/laplace/share?id=1",
        "https://link.chaldea.center/laplace/share?id=xyz",
        "https://chaldea.center/laplace/battle",
        "0",
    ] {
        assert!(parse(bad).is_err());
    }
    let compressed = packed(&sample());
    for payload in [
        format!("G{}", URL_SAFE.encode(&compressed)),
        STANDARD.encode(&compressed),
    ] {
        let input = format!("https://link.chaldea.center/laplace/share?id=1&data={payload}");
        let (share, id) = Cache::default()
            .read(parse(&input).unwrap().unwrap())
            .unwrap();
        assert_eq!(share.actions.len(), 5);
        assert_eq!(id, None);
    }
    let cache = Cache::default();
    assert!(cache.read(Source::Data("G!!".into())).is_err());
    let oversized = packed(
        &json!({"team":{"onFieldSvts":[],"name":"0".repeat(crate::formation_share::MAX_JSON_BYTES)}}),
    );
    assert!(cache
        .read(Source::Data(format!("G{}", URL_SAFE.encode(oversized))))
        .err()
        .unwrap()
        .contains("1 MiB"));
}

#[test]
fn records_follow_member_identity_across_swaps_and_wave_edits() {
    let (recording, info) = convert(
        serde_json::from_value(sample()).unwrap(),
        Some(77881),
        Server::Cn,
        None,
        &TestSkills,
    )
    .unwrap();
    assert_eq!(info.turns.len(), 2, "{:?}", info.warnings);
    assert!(info.warnings.iter().any(|w| w.contains("暴击")));
    assert_eq!(info.support_choices, vec![1, 3]);
    let entry = recording.to_entry(None, None).unwrap();
    let project = &entry.project;
    assert_eq!(project.support_servant_id, Some(2));
    assert_eq!(project.support_servant_level_min, Some(100));
    assert!(matches!(
        project.support_grand_bond_ce_mode,
        crate::SupportGrandBondCeMode::BondNp
    ));
    assert_eq!(
        project.support_grand_craft_essence_ids,
        [Some(41), Some(36), Some(1)]
    );
    assert_eq!(
        project.support_skill_level_mins,
        [Some(10), Some(10), Some(9)]
    );
    assert_eq!(project.slots[0].craft_essence_id, Some(43));
    let turn = &entry.battle_scenes[0].turns[0];
    assert!(matches!(
        &turn.preparation_actions[0],
        Action::Servant {
            servant_is_support: true,
            target: None,
            ..
        }
    ));
    assert!(
        matches!(&turn.preparation_actions[2],Action::Servant{servant_member_id:Some(id),target_member_id:Some(target),..} if id==&project.slots[3].id && target==&project.slots[0].id)
    );
    assert_eq!(turn.attack_priority[0].servant_id, Some(50));
    assert_eq!(
        turn.attack_priority[1].card.as_deref(),
        Some("servant_1_buster")
    );
    let entry = recording.to_entry(Some(&[true, false]), None).unwrap();
    assert_eq!(entry.battle_scenes.len(), 1);
    assert_eq!(entry.battle_scenes[0].turns.len(), 2);
    let entry = recording.to_entry(Some(&[]), None).unwrap();
    assert!(entry.battle_scenes.is_empty());
}

#[test]
fn missing_support_can_be_corrected_and_incomplete_records_leave_an_editable_lineup() {
    let mut data = sample();
    data["team"]["onFieldSvts"][2]["supportType"] = json!("none");
    data["actions"][4] = json!({"type":"unknown"});
    let (entry, info) = convert(
        serde_json::from_value(data.clone()).unwrap(),
        None,
        Server::Cn,
        None,
        &TestSkills,
    )
    .unwrap();
    assert_eq!(info.support_slot, 3);
    assert!(info.warnings.iter().any(|w| w.contains("unknown")));
    assert!(entry.turns.is_empty());
    data.as_object_mut().unwrap().remove("actions");
    let (entry, info) = convert(
        serde_json::from_value(data).unwrap(),
        None,
        Server::Cn,
        Some(1),
        &TestSkills,
    )
    .unwrap();
    assert_eq!(entry.project.slots[0].kind, "support");
    assert_eq!(entry.project.slots[2].servant_id, Some(2));
    assert!(info.turns.is_empty());
}

#[test]
fn missing_or_invalid_swap_is_not_replaced_with_an_unrelated_target() {
    for indices in [json!([]), json!([[2, 9]]), json!([[0, 1]])] {
        let mut data = sample();
        data["delegate"]["replaceMemberIndexes"] = indices;
        let (entry, info) = convert(
            serde_json::from_value(data).unwrap(),
            None,
            Server::Cn,
            None,
            &TestSkills,
        )
        .unwrap();
        assert!(entry.turns.is_empty());
        assert!(info.warnings.iter().any(|w| w.contains("未导入战斗指令")));
    }
}

pub(crate) fn converted_fixture() -> Recording {
    preview_fixture(&sample(), Server::Cn).0
}

pub(crate) fn id_fixture(data: &Value, team_id: u64) -> (Recording, Preview) {
    let cache = Cache::default();
    let payload = json!({"id":team_id, "data":format!("G{}", URL_SAFE.encode(packed(data)))});
    let response = hyper::Response::new(payload.to_string()).into();
    cache.read_response(team_id, response).unwrap();
    let (share, id) = cache.read(source::Source::Id(team_id)).unwrap();
    convert(share, id, Server::Jp, None, &TestSkills).unwrap()
}

pub(crate) fn preview_fixture(data: &Value, server: Server) -> (Recording, Preview) {
    let input = format!(
        "https://link.chaldea.center/laplace/share/?data=G{}",
        URL_SAFE.encode(packed(data))
    );
    let (data, id) = Cache::default()
        .read(source::parse(&input).unwrap().unwrap())
        .unwrap();
    convert(data, id, server, None, &TestSkills).unwrap()
}

#[test]
fn shared_essence_without_tw_bonus_data_resolves_to_the_picker_id() {
    let id = catalog::essence_collection_number(Server::Tw, 9400430).unwrap();
    assert_eq!(id, Some(43));
    assert!(catalog::craft_essences_for_server(Server::Tw)
        .unwrap()
        .iter()
        .any(|ce| Some(ce.id) == id));
}

#[test]
fn unsupported_resources_are_reported_instead_of_using_atlas_ids_as_collection_numbers() {
    let mut data = sample();
    data["team"]["onFieldSvts"][0]["ceId"] = json!(99999999);
    data["team"]["backupSvts"][0]["svtId"] = json!(99999999);
    let (entry, info) = convert(
        serde_json::from_value(data).unwrap(),
        None,
        Server::Cn,
        None,
        &TestSkills,
    )
    .unwrap();
    assert!(entry.project.slots[0].craft_essence_id.is_none());
    assert!(entry.project.slots[3].servant_id.is_none());
    assert!(info.warnings.iter().any(|s| s.contains("礼装 #99999999")));
    assert!(info.warnings.iter().any(|s| s.contains("从者 #99999999")));
    assert!(entry.turns.is_empty());
}

#[test]
fn only_matching_teams_are_cached_and_rate_limits_still_allow_local_previews() {
    use source::Source;
    let cache = Cache::default();
    let data = format!("G{}", URL_SAFE.encode(packed(&sample())));
    let response = |status, id| {
        hyper::Response::builder()
            .status(status)
            .header("Retry-After", "60")
            .body(json!({"id":id, "data":data}).to_string())
            .unwrap()
            .into()
    };
    assert!(cache
        .read_response(1, response(404, 1))
        .err()
        .unwrap()
        .contains("未找到"));
    assert!(cache.read_response(1, response(200, 2)).is_err());
    assert!(cache.read_response(1, response(200, 1)).is_ok());
    assert!(cache.read_response(2, response(429, 2)).is_err());
    assert!(cache
        .read(Source::Id(2))
        .err()
        .unwrap()
        .contains("秒后重试"));
    assert_eq!(cache.read(Source::Id(1)).unwrap().1, Some(1));
    assert_eq!(cache.read(Source::Data(data)).unwrap().1, None);
}

#[test]
fn explicit_enemy_targets_follow_the_board_and_are_reapplied_on_later_turns() {
    let mut data = sample();
    for (step, index) in data["actions"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip([0, 0, 2, 2, 2])
    {
        step["options"]["enemyTarget"] = json!(index);
    }
    let (recording, _) = convert(
        serde_json::from_value(data).unwrap(),
        None,
        Server::Cn,
        None,
        &TestSkills,
    )
    .unwrap();
    let entry = recording.to_entry(None, None).unwrap();
    let targets: Vec<Vec<_>> = entry
        .battle_scenes
        .iter()
        .map(|scene| {
            scene.turns[0]
                .preparation_actions
                .iter()
                .filter_map(|action| match action {
                    Action::EnemyTarget { target, .. } => target.as_deref(),
                    _ => None,
                })
                .collect()
        })
        .collect();
    assert_eq!(targets, [vec!["enemy_3", "enemy_1"], vec![]]);
    assert_eq!(entry.battle_scenes[0].turns[0].enemy_target, None);
    assert_eq!(
        entry.battle_scenes[1].turns[0].enemy_target.as_deref(),
        Some("enemy_1")
    );
}

#[test]
fn changing_target_at_attack_keeps_the_original_skill_target() {
    let mut data = sample();
    data["actions"][0]["options"]["enemyTarget"] = json!(1);
    data["actions"][3]["options"]["enemyTarget"] = json!(0);
    let (recording, _) = convert(
        serde_json::from_value(data).unwrap(),
        None,
        Server::Cn,
        None,
        &TestSkills,
    )
    .unwrap();
    let entry = recording.to_entry(None, None).unwrap();
    let turn = &entry.battle_scenes[0].turns[0];
    assert!(
        matches!(&turn.preparation_actions[0], Action::EnemyTarget { target: Some(target), .. } if target == "enemy_2")
    );
    assert_eq!(turn.preparation_actions.len(), 4);
    assert_eq!(turn.enemy_target.as_deref(), Some("enemy_3"));
    assert_eq!(entry.battle_scenes[1].turns[0].enemy_target, None);
}

#[test]
fn support_scores_use_only_the_selected_class_and_unlocked_squares() {
    let mut data = sample();
    let support = &mut data["team"]["onFieldSvts"][2];
    support["grandSvt"] = json!(false);
    support["classBoardData"] = json!({
        "classStatistics":[{"classId":2,"type":1,"typeVal":62},{"classId":1,"type":2,"typeVal":18}],
        "classBoardSquares":[1,2,5,5], "grandClassBoardSquares":[1,2]
    });
    let import = |slot| {
        convert(
            serde_json::from_value(data.clone()).unwrap(),
            None,
            Server::Cn,
            Some(slot),
            &TestSkills,
        )
        .unwrap()
        .0
        .project
    };
    let project = import(3);
    assert_eq!(project.support_star_map_score_min, Some(3));
    assert_eq!(project.support_grand_star_map_score_min, None);
    let corrected = import(1);
    assert_eq!(corrected.support_star_map_score_min, None);
    assert_eq!(corrected.support_grand_star_map_score_min, None);
}

#[test]
fn both_modes_preserve_card_owners_targets_and_automatic_turns() {
    let mut data = sample();
    data["actions"] = json!([
        {"type":"skill","svt":0,"skill":1,"options":{"enemyTarget":1}},
        {"type":"attack","options":{"enemyTarget":0},"attacks":[
            {"svt":2,"isTD":true},{"svt":0,"cardType":1},{"svt":2,"cardType":3}]},
        {"type":"attack","attacks":[]}
    ]);
    data["delegate"] = json!({});
    let (recording, _) = convert(
        serde_json::from_value(data).unwrap(),
        None,
        Server::Cn,
        None,
        &TestSkills,
    )
    .unwrap();
    let normal = recording.to_entry(None, None).unwrap();
    let grand = recording.to_entry(None, Some(GrandClass::Saber)).unwrap();

    assert_eq!(normal.battle_scenes.len(), 2);
    let first = &normal.battle_scenes[0].turns[0];
    assert_eq!(first.enemy_target.as_deref(), Some("enemy_3"));
    let keys: Vec<_> = first
        .attack_priority
        .iter()
        .map(|c| c.card.as_deref().unwrap())
        .collect();
    assert_eq!(keys, ["servant_3_np", "servant_1_arts", "servant_3_quick"]);
    assert!(normal.battle_scenes[1].turns[0]
        .attack_priority
        .iter()
        .all(|c| c.card.is_none()));

    assert_eq!(grand.advanced_battle_scenes.len(), 1);
    let scene = &grand.advanced_battle_scenes[0];
    assert!(scene.enemy_target.is_none());
    assert_eq!(scene.turns.len(), 2);
    assert!(matches!(scene.turns[0].actions.as_slice(), [
        Action::EnemyTarget { target: Some(before), .. }, Action::Servant { .. },
        Action::EnemyTarget { target: Some(after), .. }
    ] if before == "enemy_2" && after == "enemy_3"));
    assert!(scene.turns[1].actions.is_empty());
    assert!(scene.turns[1].grand_card_strategy.is_none());
    let rule = &scene.turns[0]
        .grand_card_strategy
        .as_ref()
        .unwrap()
        .custom_rules[0];
    assert_eq!(rule.slots.len(), 3);
    for (i, (slot, kind, color)) in [
        (2, "np", "any"),
        (0, "command", "arts"),
        (2, "command", "quick"),
    ]
    .into_iter()
    .enumerate()
    {
        let card = &rule.slots[i];
        assert_eq!(card.kind, kind);
        assert_eq!(card.color, color);
        assert_eq!(card.slot_index, Some(slot as u32));
        assert_eq!(card.member_id.as_ref(), Some(&grand.project.slots[slot].id));
        assert_eq!(card.member_id, first.attack_priority[i].member_id);
        assert_eq!(card.is_support, slot == 2);
        assert_eq!(card.servant_id, Some(2));
    }
}
