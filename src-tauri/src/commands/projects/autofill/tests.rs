mod preferences;
mod workflow;

use super::*;
use crate::{
    commands::catalog::autofill::{PlannerCatalog, PlannerCe, PlannerServant},
    packet_capture::AccountInventory,
};
use serde_json::json;

fn fixture(
    cap: Option<u32>,
) -> (
    AccountInventory,
    PlannerCatalog,
    Project,
    BTreeMap<u32, Vec<Vec<u32>>>,
) {
    let capture = json!({"cache":{"replaced":{"userGame":[{"costMax":cap}],"userSvt":[{"id":"1001","svtId":"100","limitCount":"4"},{"id":1002,"svtId":200,"limitCount":0},{"id":1003,"svtId":300,"limitCount":0},{"id":1004,"svtId":300,"limitCount":4}],
        "userSvtCollection":[{"svtId":100,"friendshipRank":7,"friendshipExceedCount":0},{"svtId":200,"friendshipRank":2,"friendshipExceedCount":0}]}}});
    let servants:Vec<PlannerServant>=serde_json::from_value(json!([{"id":100,"collectionNo":1,"type":"heroine","cost":0,"className":"shielder","traits":{"CN":[]},"costOverrides":{"CN":{"costume":{"800190":16}}}},{"id":200,"collectionNo":2,"type":"normal","cost":3,"className":"saber","traits":{"CN":[]}}])).unwrap();
    let ce:PlannerCe=serde_json::from_value(json!({"id":300,"collectionNo":17,"cost":2,"regions":{"CN":{"bondBonuses":[{"functionId":90,"limitBreak":0,"values":[{"percent":5}]},{"functionId":90,"limitBreak":4,"values":[{"percent":10}]}]}}})).unwrap();
    (
        AccountInventory::parse(&capture.to_string(), Server::Cn).unwrap(),
        PlannerCatalog {
            servants: servants.into_iter().map(|s| (s.id, s)).collect(),
            ces: BTreeMap::from([(300, ce)]),
        },
        new_project("预览".into(), false, GrandClass::Saber),
        BTreeMap::from([(1, vec![vec![1], vec![800140], vec![800190]])]),
    )
}

#[test]
fn owned_grand_autofill_applies_and_reloads_both_equipment_positions() {
    let (mut inventory, mut catalog, mut project, forms) = fixture(Some(5));
    project.slots[0].servant_id = Some(2);
    project.slots[0].owned_grand_mode = true;
    project.slots[0].owned_grand_bond_craft_essence_id = Some(400);
    let reward = json!({
        "id": 330, "collectionNo": 330, "flag": "svtEquipManaExchange",
        "regions": {"CN": {"bondBonuses": [
            {"functionId":90,"limitBreak":4,"values":[{"percent":10}]}
        ]}}
    });
    catalog
        .ces
        .insert(330, serde_json::from_value(reward).unwrap());
    let copy = inventory.cards.entry(1005).or_default();
    copy.master_id = 330;
    copy.limit_count = Some(4);
    let materials = Materials {
        inventory: &inventory,
        catalog: &catalog,
        forms: &forms,
        ce_root: None,
        server: Server::Cn,
        now: 0,
    };
    let view = |project: &Project| {
        present(
            project,
            materials.prepare(project, &Confirmations::default()),
        )
    };
    let (preview, plan) = view(&project);
    assert_eq!(preview.before_cost, Some(3));
    assert_eq!(preview.after_cost, Some(5));
    assert!(preview.blockers.is_empty());
    assert_eq!(preview.slots[0].ce_id, Some(17));
    assert!(preview.slots[0].added_ce);
    let reward = preview.slots[0].reward.as_ref().unwrap();
    assert_eq!(reward.ce_id, Some(330));
    assert_eq!(reward.mlb, Some(true));
    assert!(reward.added);
    assert!(preview.slots[0].bonuses.iter().any(|b| {
        b.source == (PreviewSource::RewardEquipment { slot: 0, id: 330 }) && b.rate == 1000
    }));
    let pending = Pending {
        capture: "capture".into(),
        server: Server::Cn,
        generation: 1,
        asset_revision: None,
        formation: formation(&project),
        preferences: Preferences::default(),
        plan,
    };
    let mut edited = project.clone();
    edited.slots[0].owned_grand_mode = false;
    assert!(pending
        .apply(&mut edited, Server::Cn, 1, &BTreeSet::new())
        .is_err());
    edited.slots[0].owned_grand_mode = true;
    edited.slots[0].owned_grand_craft_essence_id = Some(988);
    assert!(pending
        .apply(&mut edited, Server::Cn, 1, &BTreeSet::new())
        .is_err());
    pending
        .apply(&mut project, Server::Cn, 1, &BTreeSet::new())
        .unwrap();
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("projects.json");
    super::super::write_projects_to_path(&path, &[project]).unwrap();
    let mut saved = super::super::read_projects_from_path(&path)
        .unwrap()
        .remove(0);
    assert_eq!(saved.slots[0].craft_essence_id, Some(17));
    assert_eq!(saved.slots[0].owned_grand_craft_essence_id, Some(330));
    assert_eq!(saved.slots[0].owned_grand_craft_essence_mlb, Some(true));
    assert_eq!(saved.slots[0].owned_grand_bond_craft_essence_id, Some(400));
    let (locked, next) = view(&saved);
    assert_eq!(locked.before_cost, Some(5));
    assert_eq!(locked.after, preview.after);
    assert!(next.changes.iter().all(|change| change.reward.is_none()));
    assert!(locked.blockers.is_empty());
    saved.slots[0].owned_grand_mode = false;
    let (closed, _) = view(&saved);
    assert!(closed.slots[0].reward.is_none());
    assert!(closed.before < locked.before);
    assert_eq!(closed.before_cost, locked.before_cost);
    assert_eq!(saved.slots[0].owned_grand_craft_essence_id, Some(330));
}

#[test]
fn owned_grand_reward_only_preview_can_be_applied_at_the_cost_cap() {
    let (mut inventory, mut catalog, mut project, forms) = fixture(Some(3));
    inventory.cards.remove(&1001);
    project.slots[0].servant_id = Some(2);
    project.slots[0].owned_grand_mode = true;
    project.slots[0].owned_grand_bond_craft_essence_id = Some(400);

    let reward = json!({
        "id": 9311310, "collectionNo": 2512, "cost":9, "flag":"svtEquipCampaign",
        "regions":{"JP":{"bondBonuses":[
            {"functionId":5136,"limitBreak":0,"values":[{"percent":2}]}
        ]}}
    });
    catalog
        .ces
        .insert(9311310, serde_json::from_value(reward).unwrap());
    let card = inventory.cards.entry(1005).or_default();
    card.master_id = 9311310;
    card.limit_count = Some(4);
    let materials = Materials {
        inventory: &inventory,
        catalog: &catalog,
        forms: &forms,
        ce_root: None,
        server: Server::Jp,
        now: 0,
    };
    let (preview, plan) = present(
        &project,
        materials.prepare(&project, &Confirmations::default()),
    );
    assert_eq!(preview.before_cost, Some(3));
    assert_eq!(preview.after_cost, Some(3));
    assert!(preview.after > preview.before);
    assert!(plan
        .changes
        .iter()
        .all(|change| change.member.is_none() && change.equipment.is_none()));
    assert_eq!(plan.changes[0].reward.as_ref().unwrap().equipment.id, 2512);

    let mut request = Request {
        token: "reward-only".into(),
        pending: None,
    };
    let make_plan = |plan| Pending {
        capture: "capture".into(),
        server: Server::Jp,
        generation: 1,
        asset_revision: None,
        formation: formation(&project),
        preferences: Preferences::default(),
        plan,
    };
    let published = publish_preview(preview, plan, |plan| {
        request.publish("reward-only".into(), make_plan(plan))
    })
    .unwrap();
    assert_eq!(published.preview_id.as_deref(), Some("reward-only"));
    let stale = solve(&materials.prepare(&project, &Confirmations::default()).input);
    assert_eq!(
        request
            .publish("older".into(), make_plan(stale))
            .unwrap_err(),
        STALE
    );
    let pending = request.pending.unwrap();

    // Saving a different bond CE while the preview is open should not change
    // the plan or replace the newly selected bond CE when applying.
    project.slots[0].owned_grand_bond_craft_essence_id = Some(401);
    project.support_grand_craft_essence_id_lists[1] = vec![286];
    project.support_grand_bond_ce_mode = SupportGrandBondCeMode::BondNp;
    pending
        .apply(&mut project, Server::Jp, 1, &BTreeSet::new())
        .unwrap();
    assert_eq!(project.slots[0].craft_essence_id, None);
    assert_eq!(project.slots[0].owned_grand_craft_essence_id, Some(2512));
    assert_eq!(project.slots[0].owned_grand_craft_essence_mlb, Some(true));
    assert_eq!(
        project.slots[0].owned_grand_bond_craft_essence_id,
        Some(401)
    );
    assert_eq!(project.support_grand_craft_essence_id_lists[1], vec![286]);
}

#[test]
fn grand_support_reward_group_uses_its_own_tiers_without_using_owned_copies() {
    let (inventory, mut catalog, mut project, forms) = fixture(Some(5));
    project.slots[0].servant_id = Some(2);
    project.support_servant_id = Some(2);
    project.support_grand_mode = true;
    project.support_grand_craft_essence_id_lists[2] = vec![910];
    for (id, rates) in [(286_u64, [8, 40]), (910, [3, 15]), (2052, [4, 20])] {
        let row = json!({"id": id, "collectionNo": id, "cost": 12, "regions": {"CN": {
            "bondBonuses": [
                {"functionId":90,"limitBreak":0,"values":[{"percent":1}],"supportValues":[{"percent":rates[0]}]},
                {"functionId":90,"limitBreak":4,"values":[{"percent":5}],"supportValues":[{"percent":rates[1]}]}
            ]
        }}});
        catalog.ces.insert(id, serde_json::from_value(row).unwrap());
    }
    let adapter = Materials {
        inventory: &inventory,
        catalog: &catalog,
        forms: &forms,
        ce_root: None,
        server: Server::Cn,
        now: 0,
    };
    let view = |project: &Project, ids: Vec<u32>, rate| {
        let prepared = adapter.prepare(project, &Confirmations::default());
        assert_eq!(prepared.input.copies.len(), 1);
        assert_eq!(prepared.input.copies[0].equipment.id, 17);
        let (preview, _) = present(project, prepared);
        assert_eq!(preview.before_cost, Some(3));
        assert_eq!(preview.after_cost, Some(5));
        assert!(preview.blockers.is_empty());
        assert!(preview.slots[0].bonuses.iter().any(|b| {
            b.source == (PreviewSource::Borrowed { ids: ids.clone() }) && b.rate == rate
        }));
        preview.slots[0].after
    };
    let full = view(&project, vec![910], 1500);
    project.support_grand_craft_essence_id_lists[1] = vec![286];
    assert_eq!(full, view(&project, vec![910], 1500));
    project.support_grand_craft_essence_id_lists[2].push(2052);
    assert_eq!(full, view(&project, vec![910, 2052], 1500));
    project.support_grand_craft_essence_mlb_required[2] = false;
    let confirmed_min = view(&project, vec![910, 2052], 300);
    assert_eq!(full - confirmed_min, 1200 * 124);
}
#[test]
fn preview_and_application_keep_stable_slots_and_bind_to_the_inputs() {
    let (inv, catalog, mut p, forms) = fixture(Some(7));
    p.slots[3].servant_id = Some(2);
    p.slots[3].owned_grand_mode = true;
    p.slots[3].owned_grand_bond_craft_essence_id = Some(20);
    p.slots[3].owned_grand_craft_essence_id = Some(30);
    let slot_id = p.slots[3].id.clone();
    let adapter = Materials {
        inventory: &inv,
        catalog: &catalog,
        forms: &forms,
        ce_root: None,
        server: Server::Cn,
        now: 0,
    };
    let prepared = adapter.prepare(&p, &Confirmations::default());
    let direct = solve(&prepared.input);
    let initial = formation(&p);
    let (preview, plan) = present(&p, prepared);
    assert_eq!(formation(&p), initial);
    assert_eq!(preview.after_cost, Some(5));
    assert_eq!(preview.before_cost, Some(3));
    assert_eq!(
        preview.after,
        direct.changes.iter().map(|c| c.after).sum::<u64>()
    );
    assert_eq!(preview.slots[3].id, slot_id);
    assert_eq!(preview.slots[3].servant_id, Some(2));
    assert!(preview
        .slots
        .iter()
        .any(|s| s.note.as_deref().is_some_and(|s| s.contains("剧情"))));
    assert!(!serde_json::to_string(&preview)
        .unwrap()
        .contains("instance"));
    let pending = Pending {
        capture: "capture".into(),
        server: Server::Cn,
        generation: 1,
        asset_revision: None,
        formation: initial,
        preferences: Preferences::default(),
        plan,
    };
    assert!(pending
        .apply(&mut p, Server::Jp, 1, &BTreeSet::new())
        .is_err());
    assert!(pending
        .apply(&mut p, Server::Cn, 2, &BTreeSet::new())
        .is_err());
    let mut edited = p.clone();
    assert_eq!(
        pending
            .apply(&mut edited, Server::Cn, 1, &BTreeSet::from([1]))
            .unwrap_err(),
        STALE
    );
    assert_eq!(formation(&edited), formation(&p));
    edited.slots.swap(0, 1);
    assert!(pending
        .apply(&mut edited, Server::Cn, 1, &BTreeSet::new())
        .is_err());
    p.name = "改名".into();
    pending
        .apply(&mut p, Server::Cn, 1, &BTreeSet::new())
        .unwrap();
    assert_eq!(p.name, "改名");
    assert_eq!(p.slots[3].id, slot_id);
    assert_eq!(p.slots[3].servant_id, Some(2));
    assert!(p.slots[3].owned_grand_mode);
    assert_eq!(p.slots[3].owned_grand_bond_craft_essence_id, Some(20));
    assert_eq!(p.slots[3].owned_grand_craft_essence_id, Some(30));
    assert!(p
        .slots
        .iter()
        .filter(|s| s.craft_essence_id.is_some())
        .all(|s| s.owned_craft_essence_mlb == Some(true)));
    assert!(pending
        .apply(&mut p, Server::Cn, 1, &BTreeSet::new())
        .is_err());
}

#[test]
fn autofill_only_adds_confirmed_mlb_copies_after_reserving_equipped_copies() {
    let (mut inventory, catalog, mut project, forms) = fixture(Some(7));
    project.slots[0].servant_id = Some(2);
    project.slots[0].craft_essence_id = Some(17);
    project.slots[0].owned_craft_essence_mlb = Some(false);
    inventory.cards.get_mut(&1004).unwrap().limit_count = Some(3);
    inventory.cards.entry(1005).or_default().master_id = 300;
    let preview = |inventory: &AccountInventory, project: &Project| {
        let materials = Materials {
            inventory,
            catalog: &catalog,
            forms: &forms,
            ce_root: None,
            server: Server::Cn,
            now: 0,
        };
        present(
            project,
            materials.prepare(project, &Confirmations::default()),
        )
    };

    // The existing ordinary copy still costs 2 and provides its 5% bonus.
    // A spare ordinary copy and a copy with unknown tier cannot fill empty slots.
    let (ordinary_only, _) = preview(&inventory, &project);
    assert!(ordinary_only.blockers.is_empty());
    assert_eq!(ordinary_only.before_cost, Some(5));
    assert_eq!(ordinary_only.after_cost, Some(5));
    assert_eq!(ordinary_only.slots[0].ce_id, Some(17));
    assert_eq!(ordinary_only.slots[0].mlb, Some(false));
    assert!(ordinary_only.slots[0]
        .bonuses
        .iter()
        .any(|line| { line.source == PreviewSource::Equipment { slot: 0 } && line.rate == 500 }));
    assert!(ordinary_only.slots.iter().all(|slot| !slot.added_ce));

    inventory.cards.get_mut(&1004).unwrap().limit_count = Some(4);
    let (with_mlb, plan) = preview(&inventory, &project);
    assert_eq!(with_mlb.after_cost, Some(7));
    let mut additions = with_mlb
        .slots
        .iter()
        .enumerate()
        .filter(|(_, s)| s.added_ce);
    let (index, added) = additions.next().unwrap();
    assert_eq!(added.mlb, Some(true));
    assert!(additions.next().is_none());
    let mut applied = project.clone();
    Pending {
        capture: "capture".into(),
        server: Server::Cn,
        generation: 1,
        asset_revision: None,
        formation: formation(&project),
        preferences: Preferences::default(),
        plan,
    }
    .apply(&mut applied, Server::Cn, 1, &BTreeSet::new())
    .unwrap();
    assert_eq!(applied.slots[0].craft_essence_id, Some(17));
    assert_eq!(applied.slots[0].owned_craft_essence_mlb, Some(false));
    assert_eq!(applied.slots[index].owned_craft_essence_mlb, Some(true));

    // If the only MLB copy is already equipped, it cannot also fill an empty slot.
    project.slots[0].owned_craft_essence_mlb = Some(true);
    let (reserved, _) = preview(&inventory, &project);
    assert!(reserved.blockers.is_empty());
    assert_eq!(reserved.after_cost, Some(5));
    assert!(reserved.slots.iter().all(|slot| !slot.added_ce));
}
#[test]
fn missing_cost_tier_and_form_degrade_at_the_item_that_needs_confirmation() {
    let (mut inv, mut catalog, mut p, forms) = fixture(None);
    let view =
        |inv: &AccountInventory, cat: &PlannerCatalog, p: &Project, answers: &Confirmations| {
            let a = Materials {
                inventory: inv,
                catalog: cat,
                forms: &forms,
                ce_root: None,
                server: Server::Cn,
                now: 0,
            };
            present(p, a.prepare(p, answers)).0
        };
    let mut answers = Confirmations::default();
    let first = view(&inv, &catalog, &p, &answers);
    assert!(first.cap.is_none());
    assert!(!first.blockers.is_empty());
    inv.cost_max = Some(7);
    let without = view(&inv, &catalog, &p, &answers);
    assert!(without.blockers.is_empty());
    assert!(without.forms.is_empty());
    assert!(without
        .slots
        .iter()
        .any(|slot| slot.added_member && slot.variant.as_deref() == Some("1:1")));
    answers.forms.insert(1, "1:3".into());
    assert!(!view(&inv, &catalog, &p, &answers)
        .slots
        .iter()
        .any(|s| s.servant_id == Some(1)));
    answers.forms.insert(1, "1:1".into());
    assert!(view(&inv, &catalog, &p, &answers)
        .slots
        .iter()
        .any(|s| s.servant_id == Some(1)));
    p.slots[0].servant_id = Some(2);
    p.slots[0].craft_essence_id = Some(17);
    let ambiguous = view(&inv, &catalog, &p, &answers);
    assert_eq!(ambiguous.tiers, vec![p.slots[0].id.clone()]);
    assert!(ambiguous.blockers.is_empty());
    assert!(!ambiguous.slots.iter().any(|s| s.added_ce));
    answers.tiers.insert(p.slots[0].id.clone(), false);
    assert!(view(&inv, &catalog, &p, &answers)
        .slots
        .iter()
        .any(|s| s.added_ce && s.mlb == Some(true)));
    catalog.ces.get_mut(&300).unwrap().cost = None;
    let blocked = view(&inv, &catalog, &p, &answers);
    assert!(blocked.before_cost.is_none());
    assert!(!blocked.blockers.is_empty());
    p.slots[0].craft_essence_id = None;
    let old = view(&inv, &catalog, &p, &answers);
    assert!(old.blockers.is_empty());
    assert!(old.slots.iter().any(|s| s.added_member));
    assert!(!old.warnings.is_empty());
    inv.cost_max = Some(0);
    p.slots[0].servant_id = None;
    assert_eq!(view(&inv, &catalog, &p, &answers).after_cost, Some(0));
}
#[test]
fn mash_cost_follows_the_saved_form_or_the_confirmed_candidate_form() {
    let (mut inv, catalog, mut project, forms) = fixture(Some(16));
    inv.cards.retain(|_, card| card.master_id == 100);
    let materials = Materials {
        inventory: &inv,
        catalog: &catalog,
        forms: &forms,
        ce_root: None,
        server: Server::Cn,
        now: 0,
    };
    let mut answers = Confirmations::default();
    answers.forms.insert(1, "1:3".into());
    for (saved, expected) in [
        (None, 0),
        (Some("1"), 0),
        (Some("1:1"), 0),
        (Some("1:2"), 0),
        (Some("1:3"), 16),
    ] {
        project.slots[0].servant_id = Some(1);
        project.slots[0].servant_variant_key = saved.map(str::to_owned);
        let (preview, _) = present(&project, materials.prepare(&project, &answers));
        assert_eq!(preview.before_cost, Some(expected));
        assert!(!preview.slots[0].added_member);
        assert!(preview.forms.is_empty());
    }
    project.slots[0].servant_id = None;
    project.slots[0].servant_variant_key = None;
    let prepared = materials.prepare(&project, &answers);
    let (preview, plan) = present(&project, prepared);
    assert_eq!(preview.after_cost, Some(16));
    let slot = preview
        .slots
        .iter()
        .position(|s| s.added_member && s.variant.as_deref() == Some("1:3"))
        .unwrap();
    let pending = Pending {
        capture: "capture".into(),
        server: Server::Cn,
        generation: 1,
        asset_revision: None,
        formation: formation(&project),
        preferences: Preferences::default(),
        plan,
    };
    pending
        .apply(&mut project, Server::Cn, 1, &BTreeSet::new())
        .unwrap();
    assert_eq!(
        project.slots[slot].servant_variant_key.as_deref(),
        Some("1:3")
    );
}

#[test]
fn preview_attributes_owned_and_borrowed_copies_to_their_actual_sources() {
    let (inv, catalog, mut project, forms) = fixture(Some(7));
    project.slots[0].servant_id = Some(2);
    project.slots[0].craft_essence_id = Some(17);
    project.slots[0].owned_craft_essence_mlb = Some(false);
    let support = project
        .slots
        .iter_mut()
        .find(|s| s.kind == "support")
        .unwrap();
    support.craft_essence_ids = vec![17];
    support.craft_essence_mlb_required = true;
    let materials = Materials {
        inventory: &inv,
        catalog: &catalog,
        forms: &forms,
        ce_root: None,
        server: Server::Cn,
        now: 0,
    };
    let mut prepared = materials.prepare(&project, &Confirmations::default());
    let first = &mut prepared.input.slots[0];
    first.member.as_mut().unwrap().traits = vec![300, 303, 203];
    first
        .equipment
        .as_mut()
        .unwrap()
        .equipment
        .effects
        .push(Effect {
            rate: 2000,
            target_groups: vec![vec![300, 303], vec![203, 304]],
            ..Default::default()
        });
    prepared.input.borrowed[0].target_any = vec![304, 203];
    let (preview, _) = present(&project, prepared);
    let lines = serde_json::to_value(&preview.slots[0].bonuses).unwrap();
    let lines = lines.as_array().unwrap();
    assert!(lines.contains(&json!({"kind":"equipment","slot":0,"rate":500})));
    assert!(lines
        .contains(&json!({"kind":"equipment","slot":0,"rate":2000,"traitLabels":["秩序","善"]})));
    assert!(lines.contains(&json!({"kind":"borrowed","ids":[17],"rate":1000,"traitLabels":["星"]})));
    assert!(lines.contains(&json!({"kind":"frontline","rate":2000})));
    assert!(lines.contains(&json!({"kind":"startingSupport","rate":400})));
    assert!(preview
        .slots
        .iter()
        .find(|s| s.support)
        .unwrap()
        .bonuses
        .is_empty());
}

#[test]
fn owned_tier_follows_slot_identity_until_equipment_is_changed() {
    let (_, _, mut p, _) = fixture(Some(100));
    p.slots[0].craft_essence_id = Some(17);
    p.slots[0].craft_essence_ids = vec![17];
    p.slots[0].owned_craft_essence_mlb = Some(false);
    let mut moved = p.clone();
    moved.slots.swap(0, 3);
    moved.slots[3].owned_craft_essence_mlb = None;
    let moved = super::super::update_preserving_slot_equipment(&p, moved);
    assert_eq!(moved.slots[3].owned_craft_essence_mlb, Some(false));
    for id in [Some(18), None] {
        let mut next = moved.clone();
        next.slots[3].craft_essence_id = id;
        next.slots[3].craft_essence_ids = id.into_iter().collect();
        assert_eq!(
            super::super::update_preserving_slot_equipment(&moved, next).slots[3]
                .owned_craft_essence_mlb,
            None
        );
    }
}

#[test]
fn event_ce_warning_uses_the_catalog_name_even_when_the_card_is_only_in_inventory() {
    let capture = json!({"cache": {"replaced": {
        "userGame": [{"costMax": 112}],
        "userSvtCollection": [],
        "userSvt": [{"id": 1, "svtId": 9408830, "limitCount": 4}]
    }}});
    let inventory = AccountInventory::parse(&capture.to_string(), Server::Cn).unwrap();
    let ce: PlannerCe = serde_json::from_value(json!({
        "id": 9408830, "collectionNo": 2440, "cost": 5,
        "name": "クイーンズ・ボヤージュ", "name_cn": "女王的航海",
        "regions": {"CN": {"bondBonuses": [{"functionId": 22974, "limitBreak": 4,
            "values": [{"percent": 15, "conditions": {"EventId": 80559}}]}]}}
    }))
    .unwrap();
    let catalog = PlannerCatalog {
        servants: BTreeMap::new(),
        ces: BTreeMap::from([(ce.id, ce)]),
    };
    let project = new_project("预览".into(), false, GrandClass::Saber);
    let materials = Materials {
        inventory: &inventory,
        catalog: &catalog,
        forms: &BTreeMap::new(),
        ce_root: None,
        server: Server::Cn,
        now: 0,
    };
    let (preview, _) = present(
        &project,
        materials.prepare(&project, &Confirmations::default()),
    );
    assert!(
        preview
            .warnings
            .iter()
            .any(|w| w == "礼装「女王的航海」的部分效果待核实"),
        "{:?}",
        preview.warnings
    );
    assert!(preview.slots.iter().all(|slot| slot.ce_id != Some(2440)));
}

#[test]
fn grand_eligibility_survives_either_copy_order() {
    let (_, catalog, project, forms) = fixture(Some(5));
    for instance in [1, 2] {
        let raw = json!({"cache":{"replaced":{
            "userGame":[{"costMax":5}],
            "userSvt":[{"id":1,"svtId":200},{"id":2,"svtId":200}],
            "userSvtGrand":[{"grandGraphId":1,"userSvtId":instance,"svtId":200}]
        }}});
        let inventory = AccountInventory::parse(&raw.to_string(), Server::Cn).unwrap();
        let prepared = Materials {
            inventory: &inventory,
            catalog: &catalog,
            forms: &forms,
            server: Server::Cn,
            ce_root: None,
            now: 0,
        }
        .prepare(&project, &Confirmations::default());
        assert_eq!(prepared.input.members.len(), 1);
        assert!(prepared.input.crowned.contains(&2));
        assert!(prepared.grand_complete);
    }
}

#[test]
fn empty_modes_bind_preview_to_eligibility_and_persist_resolved_slots() {
    let (mut inventory, mut catalog, mut project, forms) = fixture(Some(5));
    project.slots[0].empty_grand_mode = EmptyGrandMode::Auto;
    project.slots[1].empty_grand_mode = EmptyGrandMode::Grand;
    project.slots[3].servant_id = Some(1);
    let original = formation(&project);
    let view = |inv: &AccountInventory, p: &Project| {
        let materials = Materials {
            inventory: inv,
            catalog: &catalog,
            forms: &forms,
            server: Server::Cn,
            ce_root: None,
            now: 0,
        };
        present(p, materials.prepare(p, &Confirmations::default())).0
    };
    let missing = view(&inventory, &project);
    assert!(missing.blockers.is_empty());
    assert_eq!(missing.slots[0].servant_id, Some(2));
    assert!(!missing.slots[0].added_grand);
    assert!(missing.slots[0].grand_notice.is_some());
    assert!(missing.slots[1].grand_notice.is_some());
    assert!(missing.slots[1].servant_id.is_none());
    assert!(missing.slots[2..].iter().all(|s| s.grand_notice.is_none()));
    inventory.grand_complete = true;
    let known_empty = view(&inventory, &project);
    assert!(known_empty.slots.iter().all(|s| s.grand_notice.is_none()));
    inventory.grand_masters.insert(200);
    let without_reward = view(&inventory, &project);
    assert!(without_reward.slots[0].added_grand);
    assert!(without_reward.slots[0]
        .reward
        .as_ref()
        .unwrap()
        .ce_id
        .is_none());
    assert_eq!(original, formation(&project));

    catalog.ces.insert(330, serde_json::from_value(json!({
        "id":330, "collectionNo":330, "flag":"svtEquipManaExchange",
        "regions":{"CN":{"bondBonuses":[{"functionId":90,"limitBreak":4,"values":[{"percent":10}]}]}}
    })).unwrap());
    let card = inventory.cards.entry(1005).or_default();
    card.master_id = 330;
    card.limit_count = Some(4);
    let materials = Materials {
        inventory: &inventory,
        catalog: &catalog,
        forms: &forms,
        server: Server::Cn,
        ce_root: None,
        now: 0,
    };
    let (preview, plan) = present(
        &project,
        materials.prepare(&project, &Confirmations::default()),
    );
    assert_eq!(preview.after_cost, Some(5));
    let first = &preview.slots[0];
    assert!(first.added_grand && first.added_member && first.added_ce);
    assert_eq!(first.ce_id, Some(17));
    assert_eq!(first.reward.as_ref().unwrap().ce_id, Some(330));
    assert!(first
        .bonuses
        .iter()
        .any(|b| b.source == PreviewSource::RewardEquipment { slot: 0, id: 330 }));
    let pending = Pending {
        capture: "record".into(),
        server: Server::Cn,
        generation: 1,
        asset_revision: None,
        formation: original,
        preferences: Preferences::default(),
        plan,
    };
    let mut stale = project.clone();
    stale.slots[0].empty_grand_mode = EmptyGrandMode::Normal;
    let edited = formation(&stale);
    assert!(pending
        .apply(&mut stale, Server::Cn, 1, &BTreeSet::new())
        .is_err());
    assert_eq!(formation(&stale), edited);
    pending
        .apply(&mut project, Server::Cn, 1, &BTreeSet::new())
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("projects.json");
    super::super::write_projects_to_path(&path, &[project]).unwrap();
    let saved = super::super::read_projects_from_path(&path)
        .unwrap()
        .remove(0);
    let added = &saved.slots[0];
    assert!(added.owned_grand_mode);
    assert_eq!(added.empty_grand_mode, EmptyGrandMode::Normal);
    assert_eq!(added.servant_id, Some(2));
    assert_eq!(added.craft_essence_id, Some(17));
    assert_eq!(added.owned_grand_craft_essence_id, Some(330));
    assert_eq!(added.owned_grand_craft_essence_mlb, Some(true));
    assert_eq!(saved.slots[1].empty_grand_mode, EmptyGrandMode::Grand);
    assert_eq!(saved.slots[3].servant_id, Some(1));
    let (next, _) = present(&saved, materials.prepare(&saved, &Confirmations::default()));
    assert_eq!(next.before, preview.after);
    assert_eq!(next.before_cost, preview.after_cost);
}
