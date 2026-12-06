use super::*;
use rules::{breakdown, BondState, Effect, Equipment, Member, Merit, Seat};
use std::cmp::Reverse;

fn member(id: u32, cost: u32) -> Member {
    Member {
        id,
        variant: None,
        cost,
        class: "Saber".into(),
        traits: vec![id % 3],
        earning: BondState::Earning,
        guidance: false,
    }
}
fn gear(id: u32, rate: u32, cost: u32) -> Copy {
    Copy {
        instance: u64::from(id),
        equipment: Equipment {
            id,
            cost,
            effects: vec![Effect {
                rate,
                ..Default::default()
            }],
            ..Default::default()
        },
    }
}
fn empty() -> SolveInput {
    SolveInput {
        slots: (0..6)
            .map(|i| Slot {
                id: format!("slot-{i}"),
                ..Default::default()
            })
            .collect(),
        support: 2,
        borrowed: vec![],
        members: vec![],
        copies: vec![],
        grand: None,
        cap: 99,
    }
}

// Independent slot-by-slot enumeration: try all remaining instances/identities and
// no addition, without sorting, merging equivalent effects or bounding scores.
fn oracle(input: &SolveInput) -> (Merit, Vec<(u32, u32, u32, u32, bool, u64)>) {
    type Answer = (Merit, Vec<(u32, u32, u32, u32, bool, u64)>);
    fn visit(i: usize, input: &SolveInput, slots: &mut [Slot], best: &mut Option<Answer>) {
        if i == slots.len() {
            let cost = slots
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != input.support)
                .map(|(_, s)| {
                    s.member.as_ref().map_or(0, |m| m.cost)
                        + s.equipment.as_ref().map_or(0, |c| c.equipment.cost)
                })
                .sum();
            if cost > input.cap {
                return;
            }
            let seats: Vec<_> = slots
                .iter()
                .map(|s| Seat {
                    member: s.member.as_ref(),
                    equipment: s.equipment.as_ref().map(|c| &c.equipment),
                })
                .collect();
            let merit = Merit {
                score: breakdown(&seats, input.support, &input.borrowed)
                    .iter()
                    .sum(),
                cost: Reverse(cost),
                count: seats.iter().filter(|s| s.member.is_some()).count(),
            };
            let key = slot_keys(slots);
            if best
                .as_ref()
                .is_none_or(|(a, k)| merit > *a || (merit == *a && key < *k))
            {
                *best = Some((merit, key))
            }
            return;
        }
        if i == input.support {
            visit(i + 1, input, slots, best);
            return;
        }
        let mut members = vec![slots[i].member.clone()];
        if slots[i].member.is_none() {
            members.extend(
                input
                    .members
                    .iter()
                    .filter(|m| {
                        allowed(input.grand, m)
                            && !slots
                                .iter()
                                .any(|s| s.member.as_ref().is_some_and(|x| x.id == m.id))
                    })
                    .cloned()
                    .map(Some),
            )
        }
        for m in members {
            slots[i].member = m;
            let mut ces = vec![slots[i].equipment.clone()];
            if slots[i].member.is_some() && slots[i].equipment.is_none() {
                ces.extend(
                    input
                        .copies
                        .iter()
                        .filter(|c| {
                            !slots.iter().any(|s| {
                                s.equipment
                                    .as_ref()
                                    .is_some_and(|x| x.instance == c.instance)
                            })
                        })
                        .cloned()
                        .map(Some),
                )
            }
            for ce in ces {
                slots[i].equipment = ce;
                visit(i + 1, input, slots, best)
            }
            slots[i].equipment = input.slots[i].equipment.clone();
        }
        slots[i] = input.slots[i].clone();
    }
    let mut best = None;
    visit(0, input, &mut input.slots.clone(), &mut best);
    best.unwrap()
}
fn slot_keys(slots: &[Slot]) -> Vec<(u32, u32, u32, u32, bool, u64)> {
    slots
        .iter()
        .map(|s| {
            let (mc, mi) = s
                .member
                .as_ref()
                .map_or((u32::MAX, u32::MAX), |m| (m.cost, m.id));
            let (ec, ei, t, id) =
                s.equipment
                    .as_ref()
                    .map_or((u32::MAX, u32::MAX, false, u64::MAX), |c| {
                        (
                            c.equipment.cost,
                            c.equipment.id,
                            c.equipment.mlb,
                            c.instance,
                        )
                    });
            (mc, mi, ec, ei, t, id)
        })
        .collect()
}
fn check(input: &SolveInput) -> SolveResult {
    let result = solve(input);
    let mut slots = input.slots.clone();
    for (s, c) in slots.iter_mut().zip(&result.changes) {
        assert_eq!(s.id, c.slot);
        if c.member.is_some() {
            s.member = c.member.clone()
        }
        if c.equipment.is_some() {
            s.equipment = c.equipment.clone()
        }
    }
    let (merit, key) = oracle(input);
    assert_eq!(
        merit.score,
        result.changes.iter().map(|s| s.after).sum::<u64>()
    );
    assert_eq!(merit.cost, Reverse(result.after_cost));
    assert_eq!(key, slot_keys(&slots));
    result
}
#[test]
fn combined_search_matches_exhaustive_with_partial_teams_and_stable_ties() {
    let mut input = empty();
    input.members = (1..=4).map(|id| member(id, id % 3)).collect();
    input.members[3].earning = BondState::Capped;
    input.members[3].guidance = true;
    input.copies = vec![gear(10, 500, 2), gear(11, 1000, 2)];
    input.copies[1].equipment.effects[0].wearer_any = vec![1];
    input.copies[1].equipment.effects[0].target_any = vec![2];
    for cap in [0, 2, 6, 25] {
        input.cap = cap;
        check(&input);
    }
    input.slots[0].equipment = Some(input.copies[1].clone());
    input.slots[0].member = Some(input.members[0].clone());
    let a = check(&input);
    input.members.reverse();
    input.copies.reverse();
    let b = check(&input);
    assert_eq!(a.after_cost, b.after_cost);
    assert_eq!(a.changes[0].before, b.changes[0].before);
}
#[test]
fn matching_wearer_can_use_gear_for_a_different_recipient() {
    let mut input = empty();
    let mut ce = gear(1, 1000, 1);
    ce.equipment.effects[0].wearer_any = vec![1];
    ce.equipment.effects[0].target_any = vec![2];
    input.slots[0].member = Some(member(1, 0));
    input.members.push(member(2, 0));
    input.copies.push(ce);
    let r = check(&input);
    assert!(r.changes[0].equipment.is_some());
    assert_eq!(r.changes[1].after, 11000 * 124);
}
#[test]
fn wider_five_percent_wins_and_locked_tier_is_reserved() {
    let mut input = empty();
    for i in [0, 1, 3, 4, 5] {
        input.slots[i].member = Some(member(i as u32 + 1, 0));
        if i != 0 {
            input.slots[i].equipment = Some(gear(80 + i as u32, 0, 0));
        }
    }
    let mut narrow = gear(101, 1000, 1);
    narrow.equipment.effects[0].self_only = true;
    let wide = gear(102, 500, 1);
    let mut locked = wide.clone();
    locked.instance = 200;
    locked.equipment.mlb = true;
    input.slots[1].equipment = Some(locked.clone());
    input.copies = vec![narrow, wide, locked];
    assert_eq!(
        check(&input).changes[0]
            .equipment
            .as_ref()
            .unwrap()
            .instance,
        102
    );
}
#[test]
fn class_groups_and_conflicts_preserve_existing_members() {
    for class in GrandClass::ALL {
        let mut input = empty();
        input.grand = Some(class);
        input.slots[0].member = Some(member(9, 0));
        for (i, c) in [
            "Saber",
            "Archer",
            "Lancer",
            "Rider",
            "Caster",
            "Assassin",
            "Berserker",
            "Shielder",
            "Avenger",
            "Ruler",
            "Moon Cancer",
            "Alterego",
            "Beast",
            "Pretender",
            "Foreigner",
        ]
        .into_iter()
        .enumerate()
        {
            let mut m = member(i as u32 + 20, 0);
            m.class = c.into();
            input.members.push(m);
        }
        let r = solve(&input);
        assert_eq!(r.conflicts.is_empty(), class == GrandClass::Saber);
        let selected: Vec<_> = r.changes.iter().filter_map(|s| s.member.as_ref()).collect();
        assert_eq!(
            selected.len(),
            if matches!(
                class,
                GrandClass::Extra1Earth
                    | GrandClass::Extra1Fire
                    | GrandClass::Extra2Wind
                    | GrandClass::Extra2Water
            ) {
                4
            } else {
                1
            }
        );
        assert!(selected.iter().all(|m| allowed(Some(class), m)));
    }
}

#[test]
#[ignore = "requires a directory of deidentified login records and an installed regional catalog"]
fn benchmark_regional_inventory() {
    use crate::{commands::catalog, packet_capture::HistoryStore, Server};
    use std::{collections::BTreeSet, path::PathBuf, time::Instant};
    let assets = PathBuf::from(std::env::var("MASH_BOND_ASSETS").unwrap());
    catalog::initialize_catalogs(assets.clone());
    let catalog = catalog::autofill::planner_catalog().unwrap();
    let store = HistoryStore::new(std::env::var("MASH_BOND_SAMPLES").unwrap().into());
    for server in [Server::Cn, Server::Jp] {
        let record = &store.autofill_sources(server).unwrap()[0].id;
        let start = Instant::now();
        let inv = store.account_inventory(record, server).unwrap();
        let cold = start.elapsed();
        let start = Instant::now();
        let cached = store.account_inventory(record, server).unwrap();
        let warm = start.elapsed();
        assert!(std::sync::Arc::ptr_eq(&inv, &cached));
        let mut input = empty();
        input.cap = inv.cost_max.unwrap() as u32;
        let mut seen = BTreeSet::new();
        for (&instance, card) in &inv.cards {
            if let Some(s) = catalog.servants.get(&card.master_id) {
                if !seen.insert(s.id) {
                    continue;
                }
                let f = s.facts(server, &[], 1780000000);
                let Some(cost) = f.cost else { continue };
                let bond = inv.bonds.get(&s.id);
                let rank = bond.and_then(|b| b.rank);
                input.members.push(Member {
                    id: s.collection_no,
                    variant: None,
                    cost,
                    class: s.class_name.clone(),
                    traits: f.traits,
                    earning: rules::bond_state(false, rank, bond.and_then(|b| b.exceed)),
                    guidance: rank.is_some_and(|r| r >= 15),
                });
            } else if let Some(ce) = catalog.ces.get(&card.master_id) {
                if let Some((equipment, _)) = ce.equipment(
                    Some(&assets.join("ces")),
                    server,
                    card.limit_count == Some(4),
                    false,
                ) {
                    if !equipment.effects.is_empty() {
                        input.copies.push(Copy {
                            instance,
                            equipment,
                        })
                    }
                }
            }
        }
        let start = Instant::now();
        let plan = solve(&input);
        println!("{server:?} members={} copies={} cold={cold:?} warm={warm:?} solve={:?} visited={} pruned={}",input.members.len(),input.copies.len(),start.elapsed(),plan.visited,plan.pruned);
    }
    let mut large = empty();
    large.members = (1..=480).map(|id| member(id, id % 17)).collect();
    large.copies = (1..=1000)
        .map(|id| gear(id, if id % 5 == 0 { 1000 } else { 500 }, 12))
        .collect();
    let start = Instant::now();
    let plan = solve(&large);
    println!(
        "large 480/1000 solve={:?} visited={} pruned={}",
        start.elapsed(),
        plan.visited,
        plan.pruned
    );
}

#[test]
fn separate_borrowed_copy_of_owned_identity_cannot_reduce_the_score_ceiling() {
    let mut input = empty();
    input.slots[2].member = Some(Member {
        earning: BondState::Capped,
        ..member(2, 1)
    });
    input.members = vec![member(2, 1), member(3, 3)];
    input.copies.push(gear(7, 500, 2));
    let r = solve(&input);
    assert_eq!(r.changes.iter().filter(|c| c.member.is_some()).count(), 2);
    assert_eq!(
        r.changes.iter().map(|c| c.after).sum::<u64>(),
        2 * 10500 * 124
    );
}
