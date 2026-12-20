//! Command editor mutations stay backend-owned.
use super::*;
use crate::runner::{grand_party_preview, normal_party_preview, RunConfig, ScenePartyPreview};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommandEditorState {
    #[serde(flatten)]
    document: CommandDocument,
    party_preview: Vec<ScenePartyPreview>,
}

#[derive(serde::Serialize)]
struct CommandDocument {
    scenes: Vec<Value>,
    wave: usize,
    turn: usize,
}

#[derive(serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum CommandEditorMutation {
    AddWave,
    DeleteWave,
    AddTurn,
    DeleteTurn,
    UpdateTurn { turn: Value },
    UpdateScene { scene: Value },
}

fn default_turn(advanced: bool) -> Value {
    let id = uuid::Uuid::new_v4().to_string();
    if advanced {
        json!({ "id": id, "actions": [] })
    } else {
        json!({ "id": id, "preparationActions": [], "enemyTarget": null,
            "attackPriority": (0..3).map(|_| AttackCard::empty()).collect::<Vec<_>>(),
            "attackMode":"normal", "criticalStrategy":{"memberPriority":[],"chainPriority":["mighty","buster","arts","quick"]},
            "advancedCardStrategy":{"customRules":[]} })
    }
}

fn default_scene(advanced: bool) -> Value {
    json!({ "id": uuid::Uuid::new_v4().to_string(), "turns": [default_turn(advanced)] })
}

// Editors target a row by ID within one action list. Imported lists may reuse
// an ID, so keep its first occurrence and repair only the subsequent rows.
fn normalize_action_ids(actions: &mut [Action]) {
    let mut seen = HashSet::with_capacity(actions.len());
    for action in actions {
        let id = match action {
            Action::Servant { id, .. }
            | Action::Equipment { id, .. }
            | Action::CommandSpell { id, .. }
            | Action::EnemyTarget { id, .. } => id,
        };
        while seen.contains(id.as_str()) {
            *id = uuid::Uuid::new_v4().to_string();
        }
        seen.insert(id.as_str());
    }
}

fn normalize_documents(scenes: Vec<Value>, advanced: bool) -> Result<Vec<Value>, String> {
    let scenes = if scenes.is_empty() {
        vec![default_scene(advanced)]
    } else {
        scenes
    };
    scenes
        .into_iter()
        .map(|scene| {
            if advanced {
                let mut scene: AdvancedBattleScene =
                    serde_json::from_value(scene).map_err(|e| e.to_string())?;
                if scene.turns.is_empty() {
                    scene.turns.push(AdvancedBattleTurn {
                        id: uuid::Uuid::new_v4().to_string(),
                        actions: std::mem::take(&mut scene.startup_actions),
                        attack_mode: GrandAttackMode::Grand,
                        attack_priority: Vec::new(),
                        grand_card_strategy: None,
                    });
                }
                scene.startup_actions.clear();
                normalize_action_ids(&mut scene.control_actions);
                for turn in &mut scene.turns {
                    normalize_action_ids(&mut turn.actions);
                    if turn.attack_mode == GrandAttackMode::Normal && turn.attack_priority.len() < 3
                    {
                        turn.attack_priority.resize_with(3, AttackCard::empty);
                    }
                }
                for slot in 0..5 {
                    if !scene
                        .command_conditions
                        .iter()
                        .any(|card| card.slot == slot)
                    {
                        scene.command_conditions.push(
                            serde_json::from_value(
                                json!({"slot":slot,"servant":"any","suit":"any"}),
                            )
                            .map_err(|e| e.to_string())?,
                        );
                    }
                }
                scene.command_conditions.sort_by_key(|card| card.slot);
                serde_json::to_value(scene).map_err(|e| e.to_string())
            } else {
                let scene: BattleScene =
                    serde_json::from_value(scene).map_err(|e| e.to_string())?;
                let mut scene = scene.normalize_turns();
                for turn in &mut scene.turns {
                    normalize_action_ids(&mut turn.preparation_actions);
                    if turn.attack_priority.len() < 3 {
                        turn.attack_priority.resize_with(3, AttackCard::empty);
                    }
                }
                serde_json::to_value(scene).map_err(|e| e.to_string())
            }
        })
        .collect()
}

pub(super) fn read_document_from_root(
    root: &Path,
    project_id: &str,
    advanced: bool,
) -> Result<Vec<Value>, String> {
    let values = if advanced {
        load_advanced_battle_scenes_from_root(root, project_id)?
            .into_iter()
            .map(serde_json::to_value)
            .collect::<Result<Vec<_>, _>>()
    } else {
        load_battle_scenes_from_root(root, project_id)?
            .into_iter()
            .map(serde_json::to_value)
            .collect::<Result<Vec<_>, _>>()
    }
    .map_err(|e| e.to_string())?;
    normalize_documents(values, advanced)
}

pub(super) fn update_editor_from_root(
    root: &Path,
    project_id: &str,
    advanced: bool,
    edit: Option<(CommandEditorMutation, usize, usize)>,
) -> Result<CommandEditorState, String> {
    let scenes = read_document_from_root(root, project_id, advanced)?;
    let project = read_projects_from_path(&root.join("projects.json"))?
        .into_iter()
        .find(|project| project.id == project_id);
    let document = if let Some((mutation, wave, turn)) = edit {
        let mut next = mutate_document(scenes, advanced, mutation, wave, turn)?;
        next.scenes = super::member_references::normalize_member_metadata_for_project(
            project.as_ref(),
            next.scenes,
            advanced,
        )?;
        next
    } else {
        CommandDocument {
            scenes,
            wave: 0,
            turn: 0,
        }
    };
    // Derive from the normalized document that will be written. Never accept a
    // projection from a mutation or persist it in either command file.
    let party_preview = if let Some(project) = project {
        let config = RunConfig::from_project(&project);
        if advanced {
            let scenes = document
                .scenes
                .iter()
                .map(AdvancedBattleScene::deserialize)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            grand_party_preview(&config, &scenes)
        } else {
            let scenes = document
                .scenes
                .iter()
                .map(BattleScene::deserialize)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            normal_party_preview(&config, &scenes)
        }
    } else {
        Vec::new()
    };
    // Persist backend defaults on load so subsequent edits use the same identities.
    let path = if advanced {
        project_advanced_battle_scenes_path_in_root(root, project_id)
    } else {
        project_battle_scenes_path_in_root(root, project_id)
    };
    write_json_atomic(&path, &document.scenes, "指令配置")?;
    Ok(CommandEditorState {
        document,
        party_preview,
    })
}

fn mutate_document(
    mut scenes: Vec<Value>,
    advanced: bool,
    mutation: CommandEditorMutation,
    wave: usize,
    turn: usize,
) -> Result<CommandDocument, String> {
    if wave >= scenes.len() {
        return Err("当前面已不存在，请重新加载".into());
    }
    let turns = scenes[wave]["turns"].as_array().ok_or("回合配置无效")?;
    if turn >= turns.len() {
        return Err("当前回合已不存在，请重新加载".into());
    }
    let mut next_wave = wave;
    let mut next_turn = turn;
    match mutation {
        CommandEditorMutation::AddWave => {
            if advanced {
                return Err("冠位任务仅配置一面战斗".into());
            }
            scenes.push(default_scene(advanced));
            next_wave = scenes.len() - 1;
            next_turn = 0;
        }
        CommandEditorMutation::DeleteWave => {
            if advanced || scenes.len() <= 1 {
                return Err("至少保留一面战斗".into());
            }
            scenes.remove(wave);
            next_wave = wave.min(scenes.len() - 1);
            next_turn = 0;
        }
        CommandEditorMutation::AddTurn => {
            let turns = scenes[wave]["turns"].as_array_mut().ok_or("回合配置无效")?;
            let mut added = default_turn(advanced);
            if advanced {
                added["grandCardStrategy"] = json!(GrandCardStrategy::default());
            }
            turns.push(added);
            next_turn = turns.len() - 1;
        }
        CommandEditorMutation::DeleteTurn => {
            let turns = scenes[wave]["turns"].as_array_mut().ok_or("回合配置无效")?;
            if turns.len() <= 1 {
                return Err("至少保留一个回合".into());
            }
            turns.remove(turn);
            next_turn = turn.min(turns.len() - 1);
        }
        CommandEditorMutation::UpdateTurn { turn: updated } => {
            if updated["id"] != scenes[wave]["turns"][turn]["id"] {
                return Err("回合身份不匹配".into());
            }
            scenes[wave]["turns"][turn] = updated;
        }
        CommandEditorMutation::UpdateScene { scene } => {
            if scene["id"] != scenes[wave]["id"] {
                return Err("场景身份不匹配".into());
            }
            scenes[wave] = scene;
        }
    }
    Ok(CommandDocument {
        scenes: normalize_documents(scenes, advanced)?,
        wave: next_wave,
        turn: next_turn,
    })
}

#[tauri::command]
pub(crate) fn load_command_editor(
    app: crate::ProfileApp,
    editor_lock: crate::ProfileState<ProjectStoreLock>,
    project_id: String,
    advanced: bool,
) -> Result<CommandEditorState, String> {
    let _guard = editor_lock.lock()?;
    update_editor_from_root(&profile_data_dir(&app), &project_id, advanced, None)
}

#[tauri::command]
pub(crate) fn mutate_command_editor(
    app: crate::ProfileApp,
    editor_lock: crate::ProfileState<ProjectStoreLock>,
    project_id: String,
    advanced: bool,
    mutation: CommandEditorMutation,
    wave: usize,
    turn: usize,
) -> Result<CommandEditorState, String> {
    let _guard = editor_lock.lock()?;
    update_editor_from_root(
        &profile_data_dir(&app),
        &project_id,
        advanced,
        Some((mutation, wave, turn)),
    )
}

#[cfg(test)]
mod preview_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_legacy_turns_are_normalized() {
        let normal = normalize_documents(vec![], false).unwrap();
        assert_eq!(
            normal[0]["turns"][0]["attackPriority"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        let advanced = normalize_documents(vec![json!({"id":"a", "startupActions":[{"type":"enemyTarget","id":"t","target":"enemy_1"}]})], true).unwrap();
        assert_eq!(
            advanced[0]["turns"][0]["actions"].as_array().unwrap().len(),
            1
        );
        assert!(advanced[0]["startupActions"].as_array().unwrap().is_empty());
    }

    #[test]
    fn switching_grand_attack_mode_preserves_both_priorities_and_other_turns() {
        let scenes = normalize_documents(
            vec![json!({
                "id":"a", "turns":[{"id":"one","actions":[]}]
            })],
            true,
        )
        .unwrap();
        let added = mutate_document(scenes, true, CommandEditorMutation::AddTurn, 0, 0).unwrap();
        let old = added.scenes[0]["turns"][0].clone();
        assert_eq!(old, json!({"id":"one","actions":[]}));
        let mut turn = added.scenes[0]["turns"][1].clone();
        assert!(turn.get("attackMode").is_none());
        assert_eq!(turn["grandCardStrategy"]["customRules"], json!([]));
        turn["grandCardStrategy"]["customRules"] = json!([{
            "id":"custom", "name":"首发宝具", "slots":[{"kind":"np","color":"any"}]
        }]);
        turn["attackMode"] = json!("normal");
        let save = |scenes, turn| {
            mutate_document(
                scenes,
                true,
                CommandEditorMutation::UpdateTurn { turn },
                0,
                1,
            )
            .unwrap()
            .scenes
        };
        let scenes = save(added.scenes, turn);
        let mut turn = scenes[0]["turns"][1].clone();
        let priority = turn["attackPriority"].as_array_mut().unwrap();
        assert_eq!(priority.len(), 3);
        assert!(priority.iter().all(|row| row["card"].is_null()));
        assert_ne!(priority[0]["id"], priority[1]["id"]);
        priority[0]["card"] = json!("servant_1_np");
        priority.push(json!({"id":"fallback","card":"servant_2_arts","commandCodeId":12}));
        turn["attackMode"] = json!("grand");
        let scenes = save(scenes, turn);
        let mut restored = scenes[0]["turns"][1].clone();
        assert!(restored.get("attackMode").is_none());
        assert_eq!(
            restored["grandCardStrategy"]["customRules"][0]["id"],
            "custom"
        );
        let priority = restored["attackPriority"].clone();
        assert_eq!(priority[0]["card"], "servant_1_np");
        assert_eq!(priority[3]["commandCodeId"], 12);
        restored["attackMode"] = json!("normal");
        let reopened = normalize_documents(save(scenes, restored), true).unwrap();
        assert_eq!(reopened[0]["turns"][1]["attackPriority"], priority);
        assert_eq!(reopened[0]["turns"][0], old);
    }

    #[test]
    fn imported_actions_with_duplicate_ids_can_be_edited_independently() {
        let actions = json!([
            {"id":"a","type":"equipment","skill":"skill_2","target":"servant_2","targetMemberId":"support"},
            {"id":"a","type":"enemyTarget","target":"enemy_1"}
        ]);
        for advanced in [false, true] {
            let key = if advanced {
                "actions"
            } else {
                "preparationActions"
            };
            let mut scene = json!({"id":"scene","turns":[
                {"id":"first",key:actions},
                {"id":"second",key:[actions[1]]}
            ]});
            if advanced {
                scene["controlActions"] = actions.clone();
            }
            let scenes = normalize_documents(vec![scene], advanced).unwrap();
            let mut turn = scenes[0]["turns"][0].clone();
            let original = turn[key][0].clone();
            let edited_id = turn[key][1]["id"].clone();
            assert_eq!(original["id"], "a");
            assert_eq!(original["targetMemberId"], "support");
            assert_ne!(edited_id, original["id"]);
            assert_eq!(scenes[0]["turns"][1][key][0]["id"], "a");
            if advanced {
                let control = &scenes[0]["controlActions"];
                assert_eq!(control[0]["id"], "a");
                assert_ne!(control[1]["id"], control[0]["id"]);
            }

            for action in turn[key].as_array_mut().unwrap() {
                if action["id"] == edited_id {
                    action["target"] = json!("enemy_2");
                }
            }
            let saved = mutate_document(
                scenes,
                advanced,
                CommandEditorMutation::UpdateTurn { turn },
                0,
                0,
            )
            .unwrap();
            let reopened = normalize_documents(saved.scenes, advanced).unwrap();
            let restored = &reopened[0]["turns"][0][key];
            assert_eq!(restored[0], original);
            assert_eq!(restored[1]["id"], edited_id);
            assert_eq!(restored[1]["target"], "enemy_2");
        }
    }

    #[test]
    fn grand_attack_strategies_survive_turn_edits_and_formation_shares() {
        let scenes =
            normalize_documents(vec![json!({"id":"grand","turns":[{"id":"first"}]})], true)
                .unwrap();
        let added = mutate_document(scenes, true, CommandEditorMutation::AddTurn, 0, 0).unwrap();
        let mut second_turn = added.scenes[0]["turns"][1].clone();
        assert_eq!(second_turn["grandCardStrategy"]["customRules"], json!([]));
        second_turn["grandCardStrategy"]["customRules"] = json!([{
            "id":"rule", "name":"宝具优先", "slots":[{"kind":"np","color":"any"}]
        }]);
        let edited = mutate_document(
            added.scenes,
            true,
            CommandEditorMutation::UpdateTurn { turn: second_turn },
            0,
            1,
        )
        .unwrap();
        let slots: Vec<_> = (0..6)
            .map(|index| {
                let kind = if index == 2 { "support" } else { "servant" };
                json!({"id":format!("member-{index}"),"type":kind})
            })
            .collect();
        let shared = crate::formation_share::encode(&json!({
            "project":{"name":"冠位","slots":slots},
            "advancedBattleScenes":edited.scenes,
        }))
        .unwrap();
        let decoded = crate::formation_share::decode(&shared).unwrap();
        let scenes = normalize_documents(
            decoded["advancedBattleScenes"].as_array().unwrap().clone(),
            true,
        )
        .unwrap();
        let turns = &scenes[0]["turns"];
        assert!(turns[0].get("grandCardStrategy").is_none());
        assert_eq!(
            turns[1]["grandCardStrategy"]["customRules"][0]["slots"][0]["kind"],
            "np"
        );
    }

    #[test]
    fn selected_skill_forms_survive_document_round_trips_and_legacy_actions_stay_compatible() {
        for advanced in [false, true] {
            for form_id in [None, Some(2550_u32), Some(2477450_u32)] {
                let mut action = json!({"type":"servant","id":"mash-skill","servant":"servant_1","servantId":1,"skill":"skill_2","target":null});
                if let Some(id) = form_id {
                    action["skillFormId"] = json!(id);
                }
                let scene = if advanced {
                    json!({"id":"scene","turns":[{"id":"turn","actions":[action.clone()]}]})
                } else {
                    json!({"id":"scene","turns":[{"id":"turn","preparationActions":[action.clone()]}]})
                };
                let normalized = normalize_documents(vec![scene], advanced).unwrap();
                let saved = serde_json::to_string(&normalized).unwrap();
                let restored =
                    normalize_documents(serde_json::from_str(&saved).unwrap(), advanced).unwrap();
                let key = if advanced {
                    "actions"
                } else {
                    "preparationActions"
                };
                let restored_action = &restored[0]["turns"][0][key][0];
                assert_eq!(
                    restored_action.get("skillFormId"),
                    action.get("skillFormId")
                );
                assert!(restored_action["target"].is_null());
                let rule_action: AdvancedAction = serde_json::from_value(action.clone()).unwrap();
                let converted =
                    serde_json::to_value(rule_action.as_preparation_action().unwrap()).unwrap();
                assert_eq!(converted.get("skillFormId"), action.get("skillFormId"));
            }
        }
    }
    #[test]
    fn deleting_grand_turn_keeps_surviving_actions_members_and_command_codes() {
        let scene = json!({
            "id": "grand",
            "controlActions": [{"type":"equipment","id":"control","skill":"skill_1"}],
            "turns": [
                {"id":"first", "actions":[{"type":"enemyTarget","id":"old","target":"enemy_1"}]},
                {"id":"second","actions":[{
                    "type":"equipment","id":"kept","skill":"skill_2","target":"servant_2",
                    "targetMemberId":"support","targetServantId":444,"targetIsSupport":true
                }],"grandCardStrategy":{"customRules":[{"id":"rule","slots":[{
                    "kind":"command","color":"arts","commandCodeId":8400120,
                    "memberId":"owned","servantId":444,"slotIndex":0,"isSupport":false
                }]}]}},
                {"id":"third","actions":[]}
            ]
        });
        let scenes = normalize_documents(vec![scene], true).unwrap();
        let original = &scenes[0];
        let result = mutate_document(
            scenes.clone(),
            true,
            CommandEditorMutation::DeleteTurn,
            0,
            0,
        )
        .unwrap();
        assert_eq!(result.turn, 0);
        let reopened = normalize_documents(result.scenes, true).unwrap();
        assert_eq!(reopened[0]["controlActions"], original["controlActions"]);
        assert_eq!(
            reopened[0]["turns"],
            json!([original["turns"][1], original["turns"][2]])
        );
        let stale = CommandEditorMutation::UpdateTurn {
            turn: original["turns"][0].clone(),
        };
        assert!(mutate_document(reopened, true, stale, 0, 0).is_err());
    }

    #[test]
    fn deletes_first_or_last_turn_and_preserves_other_configuration() {
        let first = normalize_documents(vec![], false).unwrap();
        let first_id = first[0]["turns"][0]["id"].clone();
        let added = mutate_document(first, false, CommandEditorMutation::AddTurn, 0, 0).unwrap();
        assert_eq!(added.turn, 1);
        let second_id = added.scenes[0]["turns"][1]["id"].clone();
        let deleted = mutate_document(
            added.scenes.clone(),
            false,
            CommandEditorMutation::DeleteTurn,
            0,
            0,
        )
        .unwrap();
        assert_eq!(deleted.turn, 0);
        assert_eq!(deleted.scenes[0]["turns"][0]["id"], second_id);
        assert!(mutate_document(
            deleted.scenes,
            false,
            CommandEditorMutation::DeleteTurn,
            0,
            0
        )
        .is_err());
        let last =
            mutate_document(added.scenes, false, CommandEditorMutation::DeleteTurn, 0, 1).unwrap();
        assert_eq!(last.scenes[0]["turns"][0]["id"], first_id);
    }
    #[test]
    fn editor_state_has_no_undo_and_rejects_undo_mutations() {
        for advanced in [false, true] {
            let scenes = normalize_documents(vec![], advanced).unwrap();
            let added =
                mutate_document(scenes, advanced, CommandEditorMutation::AddTurn, 0, 0).unwrap();
            let state = serde_json::to_value(added).unwrap();
            assert!(state.get("canUndo").is_none());
            assert_eq!(state["turn"], 1);
            assert_eq!(state["scenes"][0]["turns"].as_array().unwrap().len(), 2);
        }
        assert!(serde_json::from_value::<CommandEditorMutation>(json!({"type": "undo"})).is_err());
    }
    #[test]
    fn wave_boundaries_and_scene_identity_are_checked() {
        let scenes = normalize_documents(vec![], false).unwrap();
        assert!(mutate_document(
            scenes.clone(),
            false,
            CommandEditorMutation::DeleteWave,
            0,
            0
        )
        .is_err());
        assert!(mutate_document(
            scenes.clone(),
            false,
            CommandEditorMutation::UpdateScene {
                scene: json!({"id":"wrong"})
            },
            0,
            0
        )
        .is_err());
        let added = mutate_document(scenes, false, CommandEditorMutation::AddWave, 0, 0).unwrap();
        assert_eq!(added.wave, 1);
        let removed =
            mutate_document(added.scenes, false, CommandEditorMutation::DeleteWave, 1, 0).unwrap();
        assert_eq!(removed.wave, 0);
        assert!(mutate_document(
            normalize_documents(vec![], true).unwrap(),
            true,
            CommandEditorMutation::AddWave,
            0,
            0
        )
        .is_err());
    }
}
