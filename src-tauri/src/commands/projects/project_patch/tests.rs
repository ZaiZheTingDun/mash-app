use super::*;
use serde_json::{json, Value};

#[test]
fn legacy_zero_counts_are_unset_in_both_the_editor_and_the_runner() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let legacy = json!([{
        "id": "legacy", "name": "旧队伍", "repeatMode": "count", "repeatCount": 0,
        "apRecoveryItems": ["gold", "silver"], "apRecoveryLimits": {"gold": 0, "silver": 4}
    }]);
    std::fs::write(&path, legacy.to_string()).unwrap();
    let projects = read_projects_from_path(&path).unwrap();
    let project = &projects[0];
    assert_eq!(project.repeat_count, None);
    assert_eq!(project.ap_recovery_limits.gold, None);
    assert_eq!(project.ap_recovery_limits.silver, Some(4));
    assert_eq!(
        json!(project.ap_recovery_order),
        json!(["gold", "silver", "bronze", "copper", "rainbow"])
    );
    let run = crate::runner::RunConfig::from_project(project);
    assert_eq!(run.max_mission_runs, project.repeat_count);
    assert_eq!(run.ap_recovery_limits, project.ap_recovery_limits);
    assert_eq!(std::fs::read_to_string(path).unwrap(), legacy.to_string());
}

#[test]
fn complete_order_survives_reload_without_enabling_items_or_leaking_to_another_profile() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let other = dir.path().join("other.json");
    let project = new_project("队伍".into(), false, GrandClass::Saber);
    for file in [&path, &other] {
        write_projects_to_path(file, std::slice::from_ref(&project)).unwrap();
    }
    let edit = |change| {
        save_patch(
            &path,
            &project.id,
            serde_json::from_value(change).unwrap(),
            |_| unreachable!(),
        )
        .unwrap()
    };
    edit(json!({"apRecoveryOrder": ["bronze", "gold", "bronze", "copper", "rainbow"]}));
    let saved = read_projects_from_path(&path).unwrap().remove(0);
    let order = json!(["bronze", "gold", "copper", "rainbow", "silver"]);
    assert_eq!(json!(saved.ap_recovery_order), order);
    assert!(saved.ap_recovery_items.is_empty());
    edit(json!({"apRecoveryItems": ["gold", "bronze"]}));
    edit(json!({"apRecoveryLimits": {"gold": 3}}));
    let updated = edit(json!({"repeatMode": "count", "repeatCount": 2}));
    assert_eq!(json!(updated.ap_recovery_order), order);
    assert_eq!(updated.ap_recovery_items.len(), 2);
    assert_eq!(updated.ap_recovery_limits.gold, Some(3));
    assert_eq!(updated.repeat_count, Some(2));
    assert_eq!(
        read_projects_from_path(&other).unwrap()[0].ap_recovery_order,
        project.ap_recovery_order
    );
}

#[test]
fn saves_only_the_requested_project_fields_across_reloads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let mut a = new_project("甲".into(), false, GrandClass::Saber);
    let b = new_project("乙".into(), false, GrandClass::Saber);
    a.repeat_mode = Some(ProjectRepeatMode::Count);
    a.repeat_count = Some(2);
    a.ap_recovery_items = vec![ApRecoveryItem::Gold];
    a.ap_recovery_limits.silver = Some(3);
    a.slots[0].craft_essence_id = Some(2509);
    a.recognition_settings = Some(ProjectRecognitionSettings {
        support_ce_threshold: Some(0.85),
        verify_skill_activation: Some(true),
        ..Default::default()
    });
    write_projects_to_path(&path, &[a.clone(), b.clone()]).unwrap();
    let patch = |changes: Value| {
        save_patch(
            &path,
            &a.id,
            serde_json::from_value(changes).unwrap(),
            |_| panic!("unrelated edits must not revalidate the bond CE against another server"),
        )
        .unwrap()
    };
    patch(json!({"apRecoveryOrder": ["silver", "gold"]}));
    patch(json!({"apRecoveryLimits": {"gold": 1}}));
    patch(json!({"repeatMode": "count", "repeatCount": 3}));
    patch(json!({"name": "重命名"}));
    patch(json!({"recognitionSettings": {"verifySkillActivation": null}}));
    let saved = read_projects_from_path(&path).unwrap();
    assert_eq!(saved[0].ap_recovery_limits.gold, Some(1));
    assert_eq!(saved[0].ap_recovery_limits.silver, Some(3));
    assert_eq!(saved[0].repeat_count, Some(3));
    assert_eq!(saved[0].name, "重命名");
    assert_eq!(saved[0].slots[0].craft_essence_id, Some(2509));
    let recognition = saved[0].recognition_settings.unwrap();
    assert_eq!(recognition.verify_skill_activation, None);
    assert_eq!(recognition.support_ce_threshold, Some(0.85));
    assert_eq!(saved[1].id, b.id);
    assert_ne!(saved[0].ap_recovery_order, saved[1].ap_recovery_order);
    assert_eq!(saved[1].ap_recovery_order, b.ap_recovery_order);
    assert_eq!(saved[1].ap_recovery_limits.gold, None);
    assert_eq!(saved[1].repeat_count, None);
    patch(json!({"apRecoveryLimits": {"gold": null}}));
    patch(json!({"repeatMode": "infinite", "repeatCount": null}));
    let saved = read_projects_from_path(&path).unwrap();
    assert_eq!(saved[0].ap_recovery_limits.gold, None);
    assert_eq!(saved[0].ap_recovery_limits.silver, Some(3));
    assert!(saved[0].repeat_mission);
    assert_eq!(saved[0].repeat_count, None);
}

#[test]
fn support_scroll_limit_preserves_zero_and_can_be_cleared_independently() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let project = new_project("助战".into(), false, GrandClass::Saber);
    write_projects_to_path(&path, std::slice::from_ref(&project)).unwrap();
    let patch = |settings: Value| {
        let edit = serde_json::from_value(json!({"recognitionSettings": settings})).unwrap();
        save_patch(&path, &project.id, edit, |_| Ok(())).unwrap();
        read_projects_from_path(&path).unwrap()[0]
            .recognition_settings
            .unwrap_or_default()
    };
    assert_eq!(
        patch(json!({"maxSupportScrolls": 0})).max_support_scrolls,
        Some(0)
    );
    let saved = patch(json!({"supportClassFilterMode": "both"}));
    assert_eq!(saved.max_support_scrolls, Some(0));
    let cleared = patch(json!({"maxSupportScrolls": null}));
    assert_eq!(cleared.max_support_scrolls, None);
    assert_eq!(
        cleared.support_class_filter_mode,
        Some(SupportClassFilterMode::Both)
    );
}

#[test]
fn preserves_untouched_grand_equipment_and_checks_only_changed_bond_ce() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let mut project = new_project("甲".into(), false, GrandClass::Saber);
    project.support_servant_id = Some(12);
    project.support_grand_craft_essence_ids = [Some(123), Some(456), Some(789)];
    project.support_servant_level_min = Some(99);
    write_projects_to_path(&path, std::slice::from_ref(&project)).unwrap();
    let patch = serde_json::from_value(json!({
        "supportServantLevelMin": null,
        "supportGrandCraftEssenceMlbRequired": [false, false, true]
    }))
    .unwrap();
    let saved = save_patch(&path, &project.id, patch, |_| {
        panic!("unexpected bond check")
    })
    .unwrap();
    assert_eq!(saved.support_servant_level_min, None);
    assert_eq!(
        saved.support_grand_craft_essence_ids,
        project.support_grand_craft_essence_ids
    );
    assert_eq!(
        saved.support_grand_craft_essence_mlb_required,
        [false, false, true]
    );
    let patch = serde_json::from_value(json!({
        "supportGrandCraftEssenceIds": [123, 900, 789],
        "supportGrandCraftEssenceIdLists": [[123], [900], [789]]
    }))
    .unwrap();
    assert!(save_patch(&path, &project.id, patch, |_| Err("catalog error".into())).is_err());
    let saved = read_projects_from_path(&path).unwrap();
    assert_eq!(
        saved[0].support_grand_craft_essence_ids,
        project.support_grand_craft_essence_ids
    );
}

#[test]
fn project_patch_cannot_replace_the_formation_or_bypass_threshold_validation() {
    for changes in [
        json!({"slots": []}),
        json!({"id": "other-team"}),
        json!({"supportServantId": 2}),
        json!({"recognitionSettings": {"supportCeThreshold": 0.1}}),
    ] {
        assert!(serde_json::from_value::<ProjectPatch>(changes).is_err());
    }
}
