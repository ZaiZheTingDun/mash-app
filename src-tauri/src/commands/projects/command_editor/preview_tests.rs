use super::*;

fn project_root(advanced: bool, first_id: u32) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let mut project = new_project("预览".into(), advanced, GrandClass::Rider);
    project.id = "same-id".into();
    project.slots[0].servant_id = Some(first_id);
    project.slots[3].servant_id = Some(65);
    write_projects_to_path(&root.path().join("projects.json"), &[project]).unwrap();
    let path = if advanced {
        project_advanced_battle_scenes_path_in_root(root.path(), "same-id")
    } else {
        project_battle_scenes_path_in_root(root.path(), "same-id")
    };
    let scenes = json!([{"id":"wave","turns":[
        {"id":"one","attackMode":"normal","attackPriority":[{"id":"np","card":"servant_1_np"}]},
        {"id":"two"}
    ]}]);
    write_json_atomic(&path, &scenes, "指令配置").unwrap();
    root
}

#[test]
fn both_editors_recompute_positions_on_load_and_edit_without_persisting_them() {
    for advanced in [true, false] {
        let arash = project_root(advanced, 16);
        let other = project_root(advanced, 1);
        let update = |root: &Path, turn: Option<Value>| {
            let edit = turn.map(|turn| (CommandEditorMutation::UpdateTurn { turn }, 0, 0));
            let state = update_editor_from_root(root, "same-id", advanced, edit).unwrap();
            serde_json::to_value(state).unwrap()
        };
        let loaded = update(arash.path(), None);
        assert_eq!(loaded["partyPreview"][0]["turns"][1]["actions"][0][0], 3);
        let independent = update(other.path(), None);
        assert_eq!(independent["partyPreview"][0]["turns"][1]["start"][0], 0);

        let mut turn = loaded["scenes"][0]["turns"][0].clone();
        turn["attackPriority"] = json!([]);
        turn["partyPreview"] = json!("ignored");
        let removed = update(arash.path(), Some(turn.clone()));
        assert_eq!(removed["partyPreview"][0]["turns"][1]["start"][0], 0);

        turn[if advanced {
            "actions"
        } else {
            "preparationActions"
        }] = json!([{
            "id":"swap","type":"equipment","skill":"skill_3",
            "orderChange":{"front":"servant_1","back":"servant_4"}
        }]);
        let swapped = update(arash.path(), Some(turn));
        let first = &swapped["partyPreview"][0]["turns"][0];
        assert_eq!(first["actions"][0][0], 0);
        assert_eq!(first["actions"][1][0], 3);
        assert_eq!(first["attack"][0], 3);
        assert_eq!(swapped["partyPreview"][0]["turns"][1]["start"][0], 3);
        let path = if advanced {
            project_advanced_battle_scenes_path_in_root(arash.path(), "same-id")
        } else {
            project_battle_scenes_path_in_root(arash.path(), "same-id")
        };
        let stored: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(stored, swapped["scenes"]);
        assert!(!stored.to_string().contains("partyPreview"));
        for snapshot in [
            read_desktop_snapshot_from_root,
            read_config_snapshot_from_root,
        ] {
            let entry = snapshot(arash.path(), "same-id").unwrap();
            assert!(!serde_json::to_string(&entry)
                .unwrap()
                .contains("partyPreview"));
        }
    }
}
