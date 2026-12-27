use super::*;

#[test]
fn priorities_match_only_existing_owned_slots_and_preview_uses_camel_case() {
    let (inv, catalog, mut project, forms) = fixture(Some(5));
    project.slots[0].servant_id = Some(2);
    project.support_servant_id = Some(2);
    let materials = Materials {
        inventory: &inv,
        catalog: &catalog,
        forms: &forms,
        ce_root: None,
        server: Server::Cn,
        now: 0,
    };
    let default: Confirmations = serde_json::from_value(json!({"rewardTiers": {}})).unwrap();
    let prepared = materials.prepare(&project, &default);
    assert!(prepared.input.priority.is_empty());
    let answers = serde_json::from_value(json!({"priorityMembers": [
        {"slotId":"slot-0","servantId":2}, {"slotId":"slot-0","servantId":2},
        {"slotId":"slot-1","servantId":1}, {"slotId":"slot-2","servantId":2},
        {"slotId":"slot-4","servantId":2}
    ]}))
    .unwrap();
    let (view, _) = present(&project, materials.prepare(&project, &answers));
    let json = serde_json::to_value(&view).unwrap();
    let rows = json["slots"].as_array().unwrap();
    assert_eq!(rows.len(), 6);
    assert_eq!(json["priorityCount"], 1);
    assert_eq!(json["priorityBefore"], rows[0]["before"]);
    assert_eq!(json["priorityAfter"], rows[0]["after"]);
    assert_eq!(rows[0]["priority"], true);
    assert_eq!(rows[0]["addedCe"], true);
    assert_eq!(
        rows[0]["bond"],
        json!({
            "captured":2,"rank":2,"cap":10,"manual":false,"state":"earning"
        })
    );
    assert_eq!(rows[2]["servantId"], 2);
    assert!(rows[1..].iter().all(|row| row["priority"] == false));
    assert!(rows
        .iter()
        .filter(|row| row["support"] == true || row["servantId"].is_null())
        .all(|row| row.get("bond").is_some_and(|b| b.is_null())));
    assert!(json.get("exclusions").is_none());
    assert!(json.get("candidates").is_none());
    let mash = view
        .slots
        .iter()
        .find(|row| row.added_member)
        .unwrap()
        .bond
        .unwrap();
    assert_eq!(
        (mash.rank, mash.cap, mash.state),
        (Some(7), None, BondState::Unknown)
    );

    project.slots[0].servant_id = Some(1);
    let (replaced, _) = present(&project, materials.prepare(&project, &answers));
    assert_eq!(replaced.priority_count, 0);
}

#[test]
fn exclusions_use_regional_catalog_costs_without_a_capture_and_survive_missing_assets() {
    let (_, catalog, _, _) = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for server in [Server::Cn, Server::Jp] {
        exclusions::set(root, server, 999, true).unwrap();
        exclusions::set(root, server, 2, true).unwrap();
        let saved = exclusions::set(root, server, 1, true).unwrap();
        assert_eq!(saved, exclusions::read(root, server).unwrap());
        // The list keeps Mash's ordinary Cost even with her 16 Cost CN costume.
        let rows = exclusions::present(saved, server, Some(&catalog));
        assert_eq!(
            serde_json::to_value(rows).unwrap(),
            json!([
                {"servantId":1,"cost":0},
                {"servantId":2,"cost":3},
                {"servantId":999,"cost":null}
            ])
        );
        let updated = exclusions::set(root, server, 2, false).unwrap();
        let rows = exclusions::present(updated, server, None);
        assert_eq!(
            serde_json::to_value(rows).unwrap(),
            json!([{"servantId":1,"cost":null},{"servantId":999,"cost":null}])
        );
        assert_eq!(
            exclusions::set(root, server, 999, false).unwrap(),
            BTreeSet::from([1])
        );
    }
}

#[test]
fn excluding_and_restoring_a_crowned_candidate_keeps_its_corrected_rank() {
    let (mut inventory, catalog, mut project, forms) = fixture(Some(3));
    inventory.grand_masters.insert(200);
    inventory.grand_complete = true;
    inventory.bonds.get_mut(&200).unwrap().exceed = Some(5);
    project.slots[0].empty_grand_mode = EmptyGrandMode::Grand;
    project.slots[1].servant_id = Some(1);
    let materials = Materials {
        inventory: &inventory,
        catalog: &catalog,
        forms: &forms,
        ce_root: None,
        server: Server::Cn,
        now: 0,
    };
    let preview = |excluded| {
        let prefs = Preferences {
            excluded,
            overrides: BTreeMap::from([(2, 15)]),
        };
        let prepared = materials.prepare_with(&project, &Confirmations::default(), &prefs);
        present(&project, prepared).0
    };
    let excluded = preview(BTreeSet::from([2]));
    assert!(excluded.slots.iter().all(|slot| !slot.added_member));
    let restored = preview(BTreeSet::new());
    let slot = &restored.slots[0];
    assert!(slot.added_grand && slot.added_member);
    assert_eq!(slot.servant_id, Some(2));
    let bond = slot.bond.unwrap();
    assert_eq!(
        (bond.captured, bond.rank, bond.state),
        (Some(2), Some(15), BondState::Capped)
    );
    assert_eq!(slot.after, 0);
}

#[test]
fn exclusions_preserve_ownership_and_equipment_even_if_no_candidates_remain() {
    let (mut inv, catalog, mut project, forms) = fixture(Some(25));
    project.slots[0].servant_id = Some(2);
    project.support_servant_id = Some(2);
    let mut answers = Confirmations::default();
    let prefs = Preferences {
        excluded: BTreeSet::from([1, 2, 999]),
        ..Default::default()
    };
    let preview = |inv: &AccountInventory, project: &Project, answers: &Confirmations| {
        let materials = Materials {
            inventory: inv,
            catalog: &catalog,
            forms: &forms,
            ce_root: None,
            server: Server::Cn,
            now: 0,
        };
        let prepared = materials.prepare_with(project, answers, &prefs);
        assert!(prepared.input.members.is_empty());
        present(project, prepared).0
    };
    for form in ["1:1", "1:3"] {
        answers.forms.insert(1, form.into());
        let view = preview(&inv, &project, &answers);
        assert!(view.blockers.is_empty());
        assert_eq!((view.before_cost, view.after_cost), (Some(3), Some(5)));
        assert_eq!(view.slots[0].servant_id, Some(2));
        assert_eq!(view.slots[2].servant_id, Some(2));
        assert!(view.slots[0].added_ce);
        assert!(view.slots.iter().all(|s| !s.added_member));
    }
    inv.cards.remove(&1002);
    assert!(preview(&inv, &project, &answers)
        .blockers
        .iter()
        .any(|b| b.contains("持有")));
}

#[test]
fn manual_mash_rank_neither_erases_a_known_cap_nor_unlocks_a_story_gate() {
    let (mut inv, catalog, mut project, forms) = fixture(Some(3));
    project.slots[0].servant_id = Some(1);
    let answers = serde_json::from_value(json!({"priorityMembers": [
        {"slotId":"slot-0","servantId":1}
    ]}))
    .unwrap();
    let preview = |inventory: &AccountInventory, overrides| {
        let materials = Materials {
            inventory,
            catalog: &catalog,
            forms: &forms,
            ce_root: None,
            server: Server::Cn,
            now: 0,
        };
        let prefs = Preferences {
            overrides,
            ..Default::default()
        };
        let prepared = materials.prepare_with(&project, &answers, &prefs);
        present(&project, prepared).0
    };

    let mash = inv.bonds.get_mut(&100).unwrap();
    mash.rank = Some(14);
    mash.exceed = Some(10);
    let corrected = preview(&inv, BTreeMap::from([(1, 9)]));
    let bond = corrected.slots[0].bond.unwrap();
    assert_eq!(
        (bond.captured, bond.rank, bond.cap),
        (Some(14), Some(9), Some(15))
    );
    assert_eq!(bond.state, BondState::Earning);
    assert!(bond.manual && corrected.priority_after > 0);
    let restored = preview(&inv, BTreeMap::new());
    assert_eq!(corrected.priority_before, restored.priority_before);
    assert_eq!(corrected.priority_after, restored.priority_after);
    assert_eq!(restored.slots[0].bond.unwrap().rank, Some(14));

    let mash = inv.bonds.get_mut(&100).unwrap();
    mash.rank = Some(9);
    mash.exceed = Some(5);
    let unknown = preview(&inv, BTreeMap::from([(1, 10)]));
    let bond = unknown.slots[0].bond.unwrap();
    assert_eq!(
        (bond.rank, bond.cap, bond.state),
        (Some(10), None, BondState::Unknown)
    );
    assert_eq!(unknown.priority_after, 0);
}

#[test]
fn effective_ranks_drive_personal_and_team_guidance_in_both_directions() {
    let (mut inv, catalog, mut project, forms) = fixture(Some(3));
    project.slots[0].servant_id = Some(2);
    project.slots[1].servant_id = Some(1);
    inv.bonds.get_mut(&100).unwrap().exceed = Some(10);
    inv.bonds.get_mut(&100).unwrap().rank = Some(14);
    let answers = serde_json::from_value(json!({"priorityMembers": [
        {"slotId":"slot-1","servantId":1},{"slotId":"slot-0","servantId":2}
    ]}))
    .unwrap();
    let preview = |inv: &AccountInventory, overrides| {
        let materials = Materials {
            inventory: inv,
            catalog: &catalog,
            forms: &forms,
            ce_root: None,
            server: Server::Cn,
            now: 0,
        };
        let prefs = Preferences {
            overrides,
            ..Default::default()
        };
        let (view, _) = present(&project, materials.prepare_with(&project, &answers, &prefs));
        assert_eq!(view.priority_count, 2);
        assert_eq!(
            view.priority_before,
            view.slots[0].before + view.slots[1].before
        );
        assert_eq!(
            view.priority_after,
            view.slots[0].after + view.slots[1].after
        );
        assert!(view.blockers.is_empty());
        view
    };
    let guidance = |view: &Preview| {
        view.slots[0]
            .bonuses
            .iter()
            .any(|b| b.source == PreviewSource::Guidance { slot: 1 } && b.rate == 2500)
    };
    let capped = preview(&inv, BTreeMap::from([(1, 15)]));
    assert!(guidance(&capped));
    assert_eq!(capped.slots[1].after, 0);
    let restored = preview(&inv, BTreeMap::new());
    assert!(!guidance(&restored));
    assert!(restored.slots[1].after > 0);
    assert!(restored.slots[0].after < capped.slots[0].after);
    for (exceed, rank, state) in [
        (Some(0), Some(10), BondState::Capped),
        (Some(1), Some(10), BondState::Earning),
        (Some(0), Some(11), BondState::Unknown),
        (Some(0), None, BondState::Unknown),
        (None, Some(8), BondState::Unknown),
    ] {
        let b = inv.bonds.get_mut(&200).unwrap();
        b.rank = rank;
        b.exceed = exceed;
        let view = preview(&inv, BTreeMap::new());
        let bond = view.slots[0].bond.unwrap();
        assert_eq!((bond.rank, bond.state), (rank, state));
        assert_eq!(view.slots[0].after > 0, state == BondState::Earning);
    }
    inv.bonds.get_mut(&100).unwrap().exceed = Some(5);
    let unknown = preview(&inv, BTreeMap::from([(1, 15)]));
    let bond = unknown.slots[1].bond.unwrap();
    assert_eq!(
        (bond.rank, bond.cap, bond.state),
        (Some(15), Some(10), BondState::Unknown)
    );
    assert!(bond.manual);
}
