use super::*;

fn swap(from: usize, source: &str, to: usize, target: &str) -> Value {
    json!({
        "type":"swapCraftEssences",
        "from":{"slotId":format!("slot-{from}"), "position":source},
        "to":{"slotId":format!("slot-{to}"), "position":target}
    })
}

fn configure(root: &Path, edit: impl FnOnce(&mut Project)) -> Project {
    let mut project = reload(root);
    edit(&mut project);
    write_projects_to_path(&root.join("projects.json"), &[project]).unwrap();
    reload(root)
}

// Check the returned snapshot, disk state, and that reversing the drag
// restores every field, including hidden settings and unknown CE ids.
fn assert_exchange(root: &Path, change: Value, expected: Project) {
    let original = reload(root);
    assert_eq!(json!(save(root, change.clone())), json!(expected));
    assert_eq!(json!(reload(root)), json!(expected));
    save(
        root,
        json!({
            "type":"swapCraftEssences", "from":change["to"], "to":change["from"]
        }),
    );
    assert_eq!(json!(reload(root)), json!(original));
}

#[test]
fn ordinary_swap_carries_the_tier_even_for_two_copies_of_the_same_ce() {
    for id in [34, 2509] {
        let dir = fixture();
        let root = dir.path();
        let mut expected = configure(root, |p| {
            p.slots[0].owned_grand_mode = false;
            p.slots[1].servant_id = Some(555);
            p.slots[1].craft_essence_ids = vec![id];
            p.slots[1].craft_essence_id = Some(id);
            p.slots[1].owned_craft_essence_mlb = Some(false);
            p.slots.swap(0, 4);
        });
        expected.slots[4].craft_essence_id = Some(id);
        expected.slots[4].craft_essence_ids = vec![id];
        expected.slots[4].owned_craft_essence_mlb = Some(false);
        expected.slots[1].craft_essence_id = Some(2509);
        expected.slots[1].craft_essence_ids = vec![2509];
        expected.slots[1].owned_craft_essence_mlb = Some(true);
        assert_exchange(root, swap(0, "first", 1, "first"), expected);
    }
}

#[test]
fn owned_grand_first_and_third_swap_within_one_member_or_across_members() {
    for third in [0, 1] {
        let dir = fixture();
        let root = dir.path();
        let mut expected = configure(root, |p| {
            p.slots[1].servant_id = Some(555);
            p.slots[1].owned_grand_mode = true;
            p.slots[1].owned_grand_bond_craft_essence_id = Some(191);
            p.slots[1].owned_grand_craft_essence_id = Some(987654);
        });
        let id = expected.slots[third].owned_grand_craft_essence_id.unwrap();
        expected.slots[0].craft_essence_id = Some(id);
        expected.slots[0].craft_essence_ids = vec![id];
        expected.slots[0].owned_craft_essence_mlb = None;
        expected.slots[third].owned_grand_craft_essence_id = Some(2509);
        expected.slots[third].owned_grand_craft_essence_mlb = Some(true);
        assert_exchange(root, swap(0, "first", third, "third"), expected);
    }
}

#[test]
fn moving_into_an_empty_ordinary_slot_keeps_its_hidden_grand_settings() {
    let dir = fixture();
    let root = dir.path();
    let mut expected = configure(root, |p| {
        p.slots[0].owned_grand_craft_essence_mlb = Some(false);
        let other = &mut p.slots[1];
        other.servant_id = Some(555);
        other.craft_essence_id = None;
        other.craft_essence_ids.clear();
        other.owned_grand_bond_craft_essence_id = Some(191);
        other.owned_grand_craft_essence_id = Some(20);
        other.owned_grand_craft_essence_mlb = Some(true);
    });
    expected.slots[0].owned_grand_craft_essence_id = None;
    expected.slots[0].owned_grand_craft_essence_mlb = None;
    expected.slots[1].craft_essence_id = Some(2223);
    expected.slots[1].craft_essence_ids = vec![2223];
    expected.slots[1].owned_craft_essence_mlb = Some(false);
    assert_exchange(root, swap(0, "third", 1, "first"), expected);
}

#[test]
fn grand_support_swaps_ordered_alternatives_and_requirements_even_for_empty_groups() {
    for (first, third) in [
        (vec![2509, 34, 987654, 3, 5, 1, 7, 9, 4, 6], vec![2223]),
        (vec![2509, 34], vec![2223, 10, 34]),
        (vec![], vec![2223, 10]),
    ] {
        let dir = fixture();
        let root = dir.path();
        let from_third = first.is_empty();
        let mut expected = configure(root, |p| {
            p.support_grand_mode = true;
            p.support_grand_craft_essence_ids =
                [first.first().copied(), Some(191), third.first().copied()];
            p.support_grand_craft_essence_id_lists = [first.clone(), vec![191], third.clone()];
            p.support_grand_craft_essence_mlb_required = [!from_third, false, from_third];
            p.support_grand_bond_ce_mode = SupportGrandBondCeMode::BondNp;
        });
        expected.support_grand_craft_essence_ids =
            [third.first().copied(), Some(191), first.first().copied()];
        expected.support_grand_craft_essence_id_lists = [third, vec![191], first];
        expected.support_grand_craft_essence_mlb_required = [from_third, false, !from_third];
        let change = if from_third {
            swap(2, "third", 2, "first")
        } else {
            swap(2, "first", 2, "third")
        };
        assert_exchange(root, change, expected);
    }
}

#[test]
fn grand_support_accepts_legacy_preferred_ids_without_lists() {
    let dir = fixture();
    let root = dir.path();
    let mut raw = json!(reload(root));
    raw["supportGrandMode"] = json!(true);
    raw["supportGrandCraftEssenceIds"] = json!([2223, null, 34]);
    raw.as_object_mut()
        .unwrap()
        .remove("supportGrandCraftEssenceIdLists");
    write_json_atomic(&root.join("projects.json"), &[raw], "测试编队").unwrap();
    let mut expected = reload(root);
    expected.support_grand_craft_essence_ids = [Some(34), None, Some(2223)];
    expected.support_grand_craft_essence_id_lists = [vec![34], vec![], vec![2223]];
    assert_exchange(root, swap(2, "first", 2, "third"), expected);
}

#[test]
fn unavailable_or_incompatible_positions_cannot_change_saved_equipment() {
    for change in [swap(0, "second", 0, "first"), swap(2, "third", 2, "second")] {
        assert!(serde_json::from_value::<FormationChange>(change).is_err());
    }
    let dir = fixture();
    let root = dir.path();
    configure(root, |p| {
        p.slots[1].servant_id = Some(555);
        p.slots[1].owned_grand_craft_essence_id = Some(20);
        p.support_grand_mode = true;
    });
    let assert_rejected = |change| {
        let path = root.join("projects.json");
        let before = fs::read(&path).unwrap();
        let edit = serde_json::from_value(change).unwrap();
        assert!(mutate_formation_at(root, "team", edit, |_| Ok(()), publish).is_err());
        assert_eq!(fs::read(path).unwrap(), before);
    };
    for change in [
        swap(0, "first", 0, "first"),
        swap(0, "first", 1, "third"),
        swap(1, "third", 0, "first"),
        swap(0, "first", 2, "third"),
        swap(2, "first", 0, "first"),
        swap(0, "first", 3, "first"),
        swap(0, "first", 9, "first"),
        swap(2, "first", 2, "first"),
    ] {
        assert_rejected(change);
    }
    configure(root, |p| p.support_grand_mode = false);
    assert_rejected(swap(2, "first", 2, "third"));
}

#[test]
fn failed_exchange_leaves_both_ends_intact_and_retries_in_one_project_write() {
    for index in [0, 2] {
        let dir = fixture();
        let root = dir.path();
        let [normal, advanced, projects] = with_scenes(root);
        let other_account = fixture();
        let other_path = other_account.path().join("projects.json");
        let mut team = reload(root);
        team.support_grand_mode = true;
        let mut other = team.clone();
        other.id = "other".into();
        write_projects_to_path(&projects, &[team, other.clone()]).unwrap();
        let read = || [&normal, &advanced, &other_path].map(|path| fs::read(path).unwrap());
        let before = read();
        let saved = fs::read(&projects).unwrap();
        let change = swap(index, "first", index, "third");
        let error = mutate_formation_at(
            root,
            "team",
            serde_json::from_value(change.clone()).unwrap(),
            |_| Ok(()),
            |path, _| {
                assert_eq!(path, projects);
                Err("模拟写入失败".into())
            },
        )
        .unwrap_err();
        assert!(error.contains("模拟写入失败"));
        assert_eq!(fs::read(&projects).unwrap(), saved);
        assert_eq!(read(), before);
        save(root, change);
        let teams = read_projects_from_path(&projects).unwrap();
        if index == 0 {
            assert_eq!(teams[0].slots[0].craft_essence_id, Some(2223));
            assert_eq!(teams[0].slots[0].owned_grand_craft_essence_id, Some(2509));
        } else {
            assert!(teams[0].support_grand_craft_essence_id_lists[0].is_empty());
            assert_eq!(teams[0].support_grand_craft_essence_id_lists[2], [2509, 34]);
        }
        assert_eq!(json!(teams[1]), json!(other));
        assert_eq!(read(), before);
    }
}
