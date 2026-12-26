use super::*;
use crate::commands::projects::{read_projects_from_path, write_projects_to_path};

fn history(root: &Path) -> HistoryStore {
    HistoryStore::new(root.join("history"))
}

fn login(root: &Path, server: Server, time: u64, rank: u64) -> String {
    let n = |v: u64| {
        if server == Server::Cn {
            json!(v.to_string())
        } else {
            json!(v)
        }
    };
    let cache = json!({"replaced": {
        "userGame": [{"costMax": n(6)}],
        "userSvt": [
            {"id": n(1), "svtId": n(200)},
            {"id": n(2), "svtId": n(400)},
            {"id": n(3), "svtId": n(500)}
        ],
        "userSvtCollection": [
            {"svtId": n(200), "friendshipRank": n(rank), "friendshipExceedCount": n(0)},
            {"svtId": n(400), "friendshipRank": n(15), "friendshipExceedCount": n(5)},
            {"svtId": n(500), "friendshipRank": n(7), "friendshipExceedCount": n(0)}
        ]
    }});
    let body = match server {
        Server::Cn => json!({"cache": cache}),
        Server::Jp => json!({"response": [{"success": {"cache": cache}}]}),
        _ => unreachable!(),
    };
    history(root).sync_test_login(server, time, body.to_string())
}

fn recommendation(preview: &Preview) -> Option<u32> {
    preview.slots.iter().find(|s| s.added_member)?.servant_id
}

#[test]
fn preferences_follow_profile_server_and_live_capture_through_preview_and_apply() {
    let (_, mut catalog, mut project, forms) = fixture(Some(6));
    project.slots[0].servant_id = Some(2);
    for (id, number) in [(400, 3), (500, 4)] {
        let servant = json!({
            "id": id, "collectionNo": number, "type": "normal", "cost": 3,
            "className": "saber", "traits": {"CN": [], "JP": []}
        });
        catalog
            .servants
            .insert(id, serde_json::from_value(servant).unwrap());
    }

    // Reopen both stores on each preview, including after a cancelled dialog.
    let preview =
        |root: &Path, server: Server, id: &str, team: &Project, answers: &Confirmations| {
            let history = history(root);
            let preferences = Preferences::read(root, &history, id, server).unwrap();
            let inventory = history.account_inventory(id, server).unwrap();
            let materials = Materials {
                inventory: &inventory,
                catalog: &catalog,
                forms: &forms,
                ce_root: None,
                server,
                now: 0,
            };
            let (view, plan) = present(team, materials.prepare_with(team, answers, &preferences));
            assert!(view.blockers.is_empty(), "{:?}", view.blockers);
            let pending = Pending {
                capture: id.into(),
                server,
                generation: 1,
                asset_revision: None,
                formation: formation(team),
                preferences,
                plan,
            };
            (view, pending)
        };
    let ordinary = Confirmations::default();
    let priority = Confirmations {
        priority_members: vec![PriorityMember {
            slot_id: project.slots[0].id.clone(),
            servant_id: 2,
        }],
        ..Default::default()
    };
    for (server, other) in [(Server::Cn, Server::Jp), (Server::Jp, Server::Cn)] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("first");
        let second = temp.path().join("second");
        let path = root.join("projects.json");
        let another = new_project("第二队".into(), false, GrandClass::Saber);
        write_projects_to_path(&path, &[project.clone(), another.clone()]).unwrap();
        let id = login(&root, server, 1, 8);
        let raw = history(&root).body(&id).unwrap();

        // The budget fits either a guide or an earning member, never both.
        let (team, _) = preview(&root, server, &id, &project, &ordinary);
        assert_eq!(recommendation(&team), Some(4));
        let (guided, _) = preview(&root, server, &id, &project, &priority);
        assert_eq!(recommendation(&guided), Some(3));
        assert_eq!(guided.priority_count, 1);
        assert_eq!(guided.priority_before, 1_240_000);
        assert_eq!(guided.priority_after, 1_550_000);
        assert!(guided.after < team.after);

        // A correction follows the servant even when a recalculation picks
        // another member for the same seat.
        history(&root)
            .set_bond_override(&id, server, 4, Some(10))
            .unwrap();
        let (changed, _) = preview(&root, server, &id, &project, &ordinary);
        assert_eq!(recommendation(&changed), Some(3));
        exclusions::set(&root, server, 3, true).unwrap();
        let (back, _) = preview(&root, server, &id, &project, &ordinary);
        assert_eq!(recommendation(&back), Some(4));
        let corrected = back.slots.iter().find(|s| s.added_member).unwrap();
        assert_eq!(corrected.bond.unwrap().rank, Some(10));
        assert!(corrected.bond.unwrap().manual);
        assert_eq!(corrected.after, 0);
        history(&root)
            .set_bond_override(&id, server, 4, None)
            .unwrap();
        let (without_guide, _) = preview(&root, server, &id, &project, &priority);
        assert_eq!(recommendation(&without_guide), Some(4));
        history(&root)
            .set_bond_override(&id, server, 2, Some(10))
            .unwrap();
        let (edited, _) = preview(&root, server, &id, &project, &priority);
        assert!(edited.slots[0].priority);
        assert_eq!(edited.priority_after, 0);

        // Close without applying. The second team sees the same corrections
        // even though the edited member is now a new recommendation.
        let mut projects = read_projects_from_path(&path).unwrap();
        assert_eq!(formation(&projects[0]), formation(&project));
        let (reopened, _) = preview(&root, server, &id, &projects[1], &ordinary);
        assert_eq!(reopened.priority_count, 0);
        assert!(!reopened.slots.iter().any(|s| s.servant_id == Some(3)));
        let bond = reopened
            .slots
            .iter()
            .find(|s| s.servant_id == Some(2))
            .unwrap()
            .bond
            .unwrap();
        assert!(bond.manual);
        assert_eq!(
            (bond.captured, bond.rank, bond.cap),
            (Some(8), Some(10), Some(10))
        );

        for (profile, region) in [(&second, server), (&root, other)] {
            let isolated_id = login(profile, region, 2, 8);
            let (isolated, _) = preview(profile, region, &isolated_id, &project, &priority);
            assert_eq!(recommendation(&isolated), Some(3));
            assert!(!isolated.slots[0].bond.unwrap().manual);
        }
        assert_eq!(history(&root).bond_overrides(&id, server).unwrap()[&2], 10);

        let next = login(&root, server, 3, 9);
        assert_eq!(history(&root).body(&id).unwrap(), raw);
        let (old, _) = preview(&root, server, &id, &project, &ordinary);
        assert_eq!(old.slots[0].bond.unwrap().rank, Some(8));
        let (fresh, pending) = preview(&root, server, &next, &projects[0], &priority);
        assert_eq!(fresh.slots[0].bond.unwrap().rank, Some(9));
        assert!(!fresh.slots[0].bond.unwrap().manual);
        assert_eq!(recommendation(&fresh), Some(4));
        let excluded = exclusions::read(&root, server).unwrap();
        pending
            .apply(&mut projects[0], server, 1, &excluded)
            .unwrap();
        history(&root)
            .with_autofill_record(&next, server, &pending.preferences.overrides, || {
                write_projects_to_path(&path, &projects)
            })
            .unwrap();
        let saved = read_projects_from_path(&path).unwrap();
        let mut expected = project.clone();
        expected.slots[1].servant_id = Some(4);
        assert_eq!(formation(&saved[0]), formation(&expected));
        assert_eq!(formation(&saved[1]), formation(&another));
    }
}
