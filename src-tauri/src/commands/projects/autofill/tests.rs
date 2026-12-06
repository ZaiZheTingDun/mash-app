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
        AccountInventory::parse(&capture.to_string()).unwrap(),
        PlannerCatalog {
            servants: servants.into_iter().map(|s| (s.id, s)).collect(),
            ces: BTreeMap::from([(300, ce)]),
        },
        new_project("预览".into(), false, GrandClass::Saber),
        BTreeMap::from([(1, vec![vec![1], vec![800140], vec![800190]])]),
    )
}
#[test]
fn preview_and_application_keep_stable_slots_and_bind_to_the_inputs() {
    let (inv, catalog, mut p, forms) = fixture(Some(7));
    p.slots[3].servant_id = Some(2);
    let slot_id = p.slots[3].id.clone();
    let adapter = Materials {
        inventory: &inv,
        catalog: &catalog,
        forms: &forms,
        ce_root: None,
        server: Server::Cn,
        now: 0,
    };
    let mut answers = Confirmations::default();
    answers.forms.insert(1, "1:2".into());
    let prepared = adapter.prepare(&p, &answers);
    let direct = solve(&prepared.input);
    let initial = formation(&p);
    let (preview, plan) = present(&p, prepared);
    assert_eq!(formation(&p), initial);
    assert_eq!(preview.after_cost, Some(7));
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
        token: "one".into(),
        capture: "capture".into(),
        server: Server::Cn,
        generation: 1,
        asset_revision: None,
        formation: initial,
        plan: Some(plan),
    };
    assert!(pending.apply(&mut p, Server::Jp, 1).is_err());
    assert!(pending.apply(&mut p, Server::Cn, 2).is_err());
    let mut edited = p.clone();
    edited.slots.swap(0, 1);
    assert!(pending.apply(&mut edited, Server::Cn, 1).is_err());
    p.name = "改名".into();
    pending.apply(&mut p, Server::Cn, 1).unwrap();
    assert_eq!(p.name, "改名");
    assert_eq!(p.slots[3].id, slot_id);
    assert_eq!(p.slots[3].servant_id, Some(2));
    assert!(p
        .slots
        .iter()
        .filter(|s| s.craft_essence_id.is_some())
        .all(|s| s.owned_craft_essence_mlb.is_some()));
    assert!(pending.apply(&mut p, Server::Cn, 1).is_err());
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
    assert_eq!(without.forms.len(), 1);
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
fn owned_tier_follows_slot_identity_until_equipment_is_changed() {
    let (_, _, mut p, _) = fixture(Some(100));
    p.slots[0].craft_essence_id = Some(17);
    p.slots[0].craft_essence_ids = vec![17];
    p.slots[0].owned_craft_essence_mlb = Some(false);
    let mut moved = p.clone();
    moved.slots.swap(0, 3);
    moved.slots[3].owned_craft_essence_mlb = None;
    let moved = super::super::update_preserving_ce_tiers(&p, moved);
    assert_eq!(moved.slots[3].owned_craft_essence_mlb, Some(false));
    for id in [Some(18), None] {
        let mut next = moved.clone();
        next.slots[3].craft_essence_id = id;
        next.slots[3].craft_essence_ids = id.into_iter().collect();
        assert_eq!(
            super::super::update_preserving_ce_tiers(&moved, next).slots[3].owned_craft_essence_mlb,
            None
        );
    }
}
