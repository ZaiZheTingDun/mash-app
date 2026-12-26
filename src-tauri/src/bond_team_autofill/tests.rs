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
            cost: Some(cost),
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
        priority: Default::default(),
        borrowed: vec![],
        members: vec![],
        crowned: Default::default(),
        copies: vec![],
        grand: None,
        cap: 99,
    }
}

// Independent slot-by-slot enumeration: try all remaining instances/identities and
// no addition, without sorting, merging equivalent effects or bounding scores.
type CopyKey = (u32, u32, bool, u64);
type TeamKey = (Vec<((u32, u32), CopyKey)>, Vec<CopyKey>);

fn oracle(input: &SolveInput) -> (Merit, TeamKey) {
    type Answer = (Merit, TeamKey);
    fn available<'a>(input: &'a SolveInput, slots: &[Slot]) -> Vec<&'a Copy> {
        input
            .copies
            .iter()
            .filter(|copy| {
                !copy.equipment.effects.is_empty()
                    && slots.iter().all(|slot| {
                        slot.equipment
                            .iter()
                            .chain(&slot.reward)
                            .all(|used| used.instance != copy.instance)
                    })
            })
            .collect()
    }
    fn visit(i: usize, input: &SolveInput, slots: &mut [Slot], best: &mut Option<Answer>) {
        if i == slots.len() {
            let cost = slots
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != input.support)
                .map(|(_, s)| {
                    s.member.as_ref().map_or(0, |m| m.cost)
                        + s.equipment
                            .as_ref()
                            .and_then(|c| c.equipment.cost)
                            .unwrap_or(0)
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
                    reward: s.reward.as_ref().map(|c| &c.equipment),
                })
                .collect();
            let scores = breakdown(&seats, input.support, &input.borrowed);
            let merit = Merit {
                priority: priority_total(input, &scores),
                score: scores.iter().sum(),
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
                            && (slots[i].empty_mode != EmptyGrandMode::Grand
                                || input.crowned.contains(&m.id))
                            && !slots.iter().enumerate().any(|(j, s)| {
                                j != input.support
                                    && s.member.as_ref().is_some_and(|x| x.id == m.id)
                            })
                    })
                    .cloned()
                    .map(Some),
            )
        }
        for m in members {
            if input.slots[i].member.is_none() {
                slots[i].reward_open = slots[i].empty_mode != EmptyGrandMode::Normal
                    && m.as_ref().is_some_and(|m| input.crowned.contains(&m.id));
            }
            slots[i].member = m;
            let mut ces = vec![slots[i].equipment.clone()];
            if slots[i].member.is_some() && slots[i].equipment.is_none() {
                ces.extend(
                    available(input, slots)
                        .into_iter()
                        .filter(|c| c.equipment.cost.is_some())
                        .cloned()
                        .map(Some),
                );
            }
            for ce in ces {
                slots[i].equipment = ce;
                visit(i + 1, input, slots, best);
                if slots[i].reward_open && slots[i].member.is_some() && slots[i].reward.is_none() {
                    for copy in available(input, slots)
                        .into_iter()
                        .filter(|c| c.equipment.reward_eligible)
                    {
                        slots[i].reward = Some(copy.clone());
                        visit(i + 1, input, slots, best);
                    }
                    slots[i].reward = None;
                }
            }
            slots[i].equipment = input.slots[i].equipment.clone();
        }
        slots[i] = input.slots[i].clone();
    }
    let mut best = None;
    visit(0, input, &mut input.slots.clone(), &mut best);
    best.unwrap()
}

fn priority_total(input: &SolveInput, scores: &[u64]) -> u64 {
    input
        .priority
        .iter()
        .copied()
        .filter(|&i| i != input.support && input.slots[i].member.is_some())
        .map(|i| scores[i])
        .sum()
}

fn slot_keys(slots: &[Slot]) -> TeamKey {
    let key = |ce: Option<&Copy>| {
        ce.map_or((u32::MAX, u32::MAX, false, u64::MAX), |c| {
            (
                c.equipment.cost.unwrap_or(u32::MAX),
                c.equipment.id,
                c.equipment.mlb,
                c.instance,
            )
        })
    };
    (
        slots
            .iter()
            .map(|s| {
                (
                    s.member
                        .as_ref()
                        .map_or((u32::MAX, u32::MAX), |m| (m.cost, m.id)),
                    key(s.equipment.as_ref()),
                )
            })
            .collect(),
        slots.iter().map(|s| key(s.reward.as_ref())).collect(),
    )
}
fn check(input: &SolveInput) -> SolveResult {
    let result = solve(input);
    let mut slots = input.slots.clone();
    for (s, c) in slots.iter_mut().zip(&result.changes) {
        assert_eq!(s.id, c.slot);
        assert_eq!(
            c.added_grand,
            s.empty_mode != EmptyGrandMode::Normal
                && c.member
                    .as_ref()
                    .is_some_and(|m| input.crowned.contains(&m.id))
        );
        if s.member.is_none() && c.member.is_none() {
            assert!(c.reward.is_none() && c.equipment.is_none());
        }
        if c.member.is_some() {
            s.member = c.member.clone()
        }
        if c.equipment.is_some() {
            s.equipment = c.equipment.clone()
        }
        if c.reward.is_some() {
            s.reward = c.reward.clone()
        }
    }
    let (merit, key) = oracle(input);
    let scores: Vec<_> = result.changes.iter().map(|s| s.after).collect();
    assert_eq!(merit.priority, priority_total(input, &scores));
    assert_eq!(merit.score, scores.iter().sum::<u64>());
    assert_eq!(merit.cost, Reverse(result.after_cost));
    assert_eq!(
        merit.count,
        slots.iter().filter(|s| s.member.is_some()).count()
    );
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
fn priority_can_trade_team_score_for_guidance_from_the_last_seat() {
    let mut input = empty();
    input.slots[0].member = Some(member(1, 0));
    input.slots[1].member = Some(member(2, 0));
    // The borrowed copy has the same identity as the first owned member.
    input.slots[2].member = Some(member(1, 0));
    for i in [3, 4] {
        input.slots[i].member = Some(Member {
            earning: BondState::Capped,
            ..member(i as u32, 0)
        });
    }
    input.members = vec![
        member(5, 1),
        Member {
            earning: BondState::Capped,
            guidance: true,
            ..member(6, 1)
        },
    ];
    input.priority.insert(0);
    let guided = check(&input);
    assert_eq!(guided.changes[5].member.as_ref().unwrap().id, 6);
    assert_eq!(guided.changes[0].before, 1_240_000);
    assert_eq!(guided.changes[0].after, 1_550_000);
    assert_eq!(guided.changes[2].after, 0);
    assert_eq!(
        guided.changes.iter().map(|s| s.after).sum::<u64>(),
        3_100_000
    );

    input.priority.clear();
    let ordinary = check(&input);
    assert_eq!(ordinary.changes[5].member.as_ref().unwrap().id, 5);
    assert_eq!(ordinary.changes[0].after, 1_240_000);
    assert_eq!(
        ordinary.changes.iter().map(|s| s.after).sum::<u64>(),
        3_520_000
    );
}

#[test]
fn priority_sum_beats_a_higher_individual_and_team_score_in_either_equipment_slot() {
    let mut input = empty();
    for (i, id) in [(0, 1), (1, 2), (3, 3)] {
        input.slots[i].member = Some(member(id, 0));
    }
    input.cap = 1;
    let mut first_and_back = gear(101, 1500, 1);
    first_and_back.equipment.effects[0].target_any = vec![1, 0];
    let mut both_front = gear(102, 1000, 1);
    both_front.equipment.effects[0].target_any = vec![1, 2];
    input.copies = vec![first_and_back, both_front];
    for reward in [false, true] {
        if reward {
            input.cap = 0;
            input.slots[0].reward_open = true;
            for copy in &mut input.copies {
                copy.equipment.reward_eligible = true;
            }
        }
        input.priority = [0].into();
        let single = check(&input);
        assert_eq!(single.changes[0].after, 1_426_000);
        assert_eq!(single.changes[1].after, 1_240_000);
        assert_eq!(single.changes[3].after, 1_196_000);
        for order in [[0, 1], [1, 0]] {
            input.priority = order.into();
            input.copies.reverse();
            let both = check(&input);
            assert_eq!(both.changes[0].after, 1_364_000);
            assert_eq!(both.changes[1].after, 1_364_000);
            assert_eq!(both.changes[3].after, 1_040_000);
            assert_eq!(both.changes[0].reward.is_some(), reward);
            assert_eq!(both.changes[0].equipment.is_some(), !reward);
        }
    }
}

#[test]
fn equal_priority_earnings_favor_larger_team_benefits() {
    let mut input = empty();
    for (i, id) in [(0, 1), (1, 2), (3, 3)] {
        input.slots[i].member = Some(member(id, 0));
        if i != 0 {
            input.slots[i].equipment = Some(gear(80 + id, 0, 0));
        }
    }
    let mut personal = gear(101, 1000, 1);
    personal.equipment.effects[0].self_only = true;
    input.copies = vec![personal, gear(102, 500, 1)];
    input.priority = [0, 1].into();
    let wide = check(&input);
    assert_eq!(wide.changes[0].equipment.as_ref().unwrap().instance, 102);
    input.priority.remove(&1);
    let narrow = check(&input);
    assert_eq!(narrow.changes[0].equipment.as_ref().unwrap().instance, 101);
    for plan in [wide, narrow] {
        assert_eq!(plan.changes[0].after + plan.changes[1].after, 2_604_000);
    }
}

#[test]
fn non_earning_priorities_preserve_team_count_cost_and_stable_ties() {
    let mut input = empty();
    for (i, earning) in [(0, BondState::Capped), (1, BondState::Unknown)] {
        input.slots[i].member = Some(Member {
            earning,
            ..member(i as u32 + 1, 0)
        });
    }
    input.priority = [0, 1].into();
    input.members = vec![member(3, 1), member(4, 1)];
    for (id, cost) in [(7, 2), (6, 1), (5, 1)] {
        input.members.push(Member {
            earning: BondState::Capped,
            ..member(id, cost)
        });
    }
    input.copies.push(gear(101, 1000, 1));
    for _ in 0..2 {
        let plan = check(&input);
        assert_eq!(plan.changes[0].after + plan.changes[1].after, 0);
        assert_eq!(plan.after_cost, 4);
        assert_eq!(plan.changes[3].after + plan.changes[4].after, 2_288_000);
        assert_eq!(plan.changes[5].member.as_ref().unwrap().id, 5);
        input.members.reverse();
    }
}

#[test]
fn prioritized_joint_search_matches_exhaustive_with_conditional_wearers_and_guides() {
    let mut input = empty();
    input.slots[0].member = Some(member(1, 0));
    input.slots[0].reward_open = true;
    input.slots[3].member = Some(member(2, 0));
    input.slots[2].member = Some(member(3, 0));
    input.members = vec![
        member(3, 3),
        member(4, 1),
        Member {
            earning: BondState::Capped,
            guidance: true,
            ..member(5, 2)
        },
    ];
    let mut conditional = gear(101, 1000, 2);
    conditional.equipment.effects[0].wearer_any = vec![0];
    conditional.equipment.effects[0].target_any = vec![1];
    let mut wide = gear(102, 500, 1);
    wide.equipment.reward_eligible = true;
    input.copies = vec![conditional, wide];
    for priorities in [vec![], vec![0], vec![3], vec![0, 3]] {
        input.priority = priorities.into_iter().collect();
        for cap in [1, 3, 5, 7, 8] {
            input.cap = cap;
            check(&input);
            input.members.reverse();
            input.copies.reverse();
            check(&input);
        }
    }
}

#[test]
fn owned_grand_formations_match_exhaustive_search() {
    let mut input = empty();
    input.grand = Some(GrandClass::Saber);
    input.slots[0].member = Some(member(1, 3));
    input.slots[0].reward_open = true;
    input.slots[1].member = Some(member(2, 0));
    input.members = vec![member(3, 0), member(4, 4), member(5, 5)];
    input.members[2].class = "Archer".into();
    let mut cheap = gear(10, 500, 3);
    cheap.equipment.reward_eligible = true;
    let mut high = gear(11, 1000, 12);
    high.equipment.reward_eligible = true;
    input.copies = vec![cheap, high];
    input.cap = 6;
    let split = check(&input);
    assert_eq!(
        split.changes[0].equipment.as_ref().unwrap().equipment.id,
        10
    );
    assert_eq!(split.changes[0].reward.as_ref().unwrap().equipment.id, 11);
    assert_eq!(split.after_cost, 6);
    assert_eq!(
        split.changes.iter().map(|s| s.after).sum::<u64>(),
        4_048_000
    );

    input.cap = 3;
    input.copies[1].equipment.cost = None;
    let at_cap = check(&input);
    assert_eq!(at_cap.changes[0].reward.as_ref().unwrap().equipment.id, 11);
    assert!(at_cap
        .changes
        .iter()
        .all(|change| change.equipment.is_none()));
    assert_eq!(at_cap.after_cost, 3);
    assert_eq!(
        at_cap.changes.iter().map(|s| s.after).sum::<u64>(),
        3_872_000
    );

    // Enumerate a finite family that includes two marked own Grand servants,
    // condition-dependent wearers, equal effects, reserved copies and ties.
    input.slots[1].reward_open = true;
    input.slots[2].member = Some(member(1, 0));
    input.borrowed = vec![Effect {
        rate: 1500,
        target_any: vec![1],
        ..Default::default()
    }];
    input.copies.push(gear(12, 1500, 2));
    input.copies.push(gear(13, 500, 3));
    input.copies[3].equipment.reward_eligible = true;
    for existing in [false, true] {
        input.slots[1].reward = existing.then(|| input.copies[0].clone());
        for wearer_matters in [false, true] {
            input.copies[1].equipment.effects[0].wearer_any =
                if wearer_matters { vec![1] } else { vec![] };
            for cap in [3, 5, 6, 8, 12, 25] {
                input.cap = cap;
                let expected = check(&input);
                input.members.reverse();
                input.copies.reverse();
                let reversed = check(&input);
                assert_eq!(expected.after_cost, reversed.after_cost);
                input.copies.reverse();
                input.members.reverse();
            }
        }
    }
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
                let cap = rules::bond_cap(s.collection_no == 1, rank, bond.and_then(|b| b.exceed));
                input.members.push(Member {
                    id: s.collection_no,
                    variant: None,
                    cost,
                    class: s.class_name.clone(),
                    traits: f.traits,
                    earning: rules::bond_state(rank, cap),
                    guidance: rank.is_some_and(|r| r >= 15),
                });
            } else if let Some(ce) = catalog.ces.get(&card.master_id) {
                let (equipment, _) = ce.equipment(
                    Some(&assets.join("ces")),
                    server,
                    card.limit_count == Some(4),
                    false,
                );
                if !equipment.effects.is_empty() {
                    input.copies.push(Copy {
                        instance,
                        equipment,
                    });
                }
            }
        }
        let start = Instant::now();
        let plan = solve(&input);
        println!("{server:?} members={} copies={} cold={cold:?} warm={warm:?} solve={:?} visited={} pruned={}",input.members.len(),input.copies.len(),start.elapsed(),plan.visited,plan.pruned);
        for seat in [0, 1] {
            let Some(member) = plan.changes[seat].member.as_ref() else {
                break;
            };
            input.slots[seat].member = Some(member.clone());
            input.slots[seat].reward_open = true;
            let start = Instant::now();
            let grand = solve(&input);
            assert!(grand.after_cost <= input.cap);
            println!(
                "{server:?} owned_grands={} solve={:?} visited={} reward_positions_filled={}",
                seat + 1,
                start.elapsed(),
                grand.visited,
                grand
                    .changes
                    .iter()
                    .filter(|change| change.reward.is_some())
                    .count()
            );
        }
    }
}
#[test]
#[ignore = "synthetic inventory timing"]
fn benchmark_empty_modes() {
    use std::time::Instant;
    let mut large = empty();
    large.members = (1..=480).map(|id| member(id, id % 17)).collect();
    large.copies = (1..=1000)
        .map(|id| gear(id, if id % 5 == 0 { 1000 } else { 500 }, 12))
        .collect();
    for c in &mut large.copies {
        c.equipment.reward_eligible = true;
    }
    large.crowned = (1..=9).map(|id| id * 17 - 1).collect();
    for mode in ["normal", "mixed", "auto"] {
        for (i, slot) in large.slots.iter_mut().enumerate() {
            if i == large.support {
                continue;
            }
            slot.empty_mode = match (mode, i) {
                ("mixed", 0) => EmptyGrandMode::Grand,
                ("mixed", 1) | ("auto", _) => EmptyGrandMode::Auto,
                _ => EmptyGrandMode::Normal,
            };
        }
        let start = Instant::now();
        let plan = solve(&large);
        println!(
            "{mode} 480/1000 solve={:?} branches={} visited={} pruned={}",
            start.elapsed(),
            plan.branches,
            plan.visited,
            plan.pruned
        );
        assert!(plan.after_cost <= large.cap);
        assert_eq!(
            plan.branches,
            match mode {
                "normal" => 1,
                "mixed" => 4,
                _ => 32,
            }
        );
    }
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
    let r = check(&input);
    assert_eq!(r.changes.iter().filter(|c| c.member.is_some()).count(), 2);
    assert_eq!(
        r.changes.iter().map(|c| c.after).sum::<u64>(),
        2 * 10500 * 124
    );
}

#[test]
fn empty_modes_match_independent_enumeration() {
    use EmptyGrandMode::*;
    let mut input = empty();
    input.slots.truncate(4);
    input.members = vec![member(1, 4), member(2, 1), member(3, 3)];
    input.crowned.insert(1);
    input.copies = vec![gear(10, 500, 2), gear(11, 1000, 12)];
    input.copies[1].equipment.reward_eligible = true;
    for mode in [Normal, Grand, Auto] {
        input.slots[0].empty_mode = mode;
        for other in [Grand, Auto, Normal] {
            input.slots[1].empty_mode = other;
            input.slots[3].empty_mode = Auto;
            for cap in [1, 4, 6, 8, 10] {
                input.cap = cap;
                for wearer in [vec![], vec![1], vec![2]] {
                    input.copies[1].equipment.effects[0].wearer_any = wearer;
                    check(&input);
                }
            }
        }
    }
}

#[test]
fn auto_slot_keeps_the_lower_team_score_when_a_guide_benefits_the_priority_member() {
    let mut input = empty();
    input.slots.truncate(3);
    input.slots[0].member = Some(member(1, 0));
    input.slots[1].empty_mode = EmptyGrandMode::Auto;
    input.cap = 3;
    input.members = vec![
        member(2, 3),
        Member {
            earning: BondState::Capped,
            guidance: true,
            ..member(3, 3)
        },
    ];
    input.crowned.insert(2);
    let mut reward = gear(10, 1000, 12);
    reward.equipment.reward_eligible = true;
    input.copies.push(reward);

    // The crowned layout is searched first and earns more for the whole team.
    let team = check(&input);
    assert!(team.changes[1].added_grand);
    assert_eq!(team.changes[1].reward.as_ref().unwrap().instance, 10);
    assert_eq!(team.changes[0].after, 1_364_000);
    input.priority.insert(0);
    let guided = check(&input);
    assert_eq!(guided.changes[1].member.as_ref().unwrap().id, 3);
    assert!(!guided.changes[1].added_grand);
    assert!(guided.changes[1].reward.is_none());
    assert_eq!(guided.changes[0].after, 1_550_000);

    input.slots[1].empty_mode = EmptyGrandMode::Grand;
    assert!(check(&input).changes[1].added_grand);
}

#[test]
fn grand_slot_does_not_take_priority_and_auto_can_choose_either() {
    use EmptyGrandMode::*;
    let mut input = empty();
    input.slots.truncate(3);
    input.cap = 5;
    input.slots[0].empty_mode = Grand;
    input.members = vec![member(1, 5), member(2, 3)];
    input.crowned.insert(1);
    // Same score and count. Cheaper member wins even with a feasible Grand slot.
    assert!(check(&input).changes[0].member.is_none());
    input.copies = vec![gear(3, 1500, 2), gear(4, 1000, 12)];
    input.copies[1].equipment.reward_eligible = true;
    assert!(check(&input).changes[0].member.is_none());
    input.slots[0].empty_mode = Auto;
    input.slots[1].empty_mode = Grand;
    let normal = check(&input);
    assert_eq!(normal.changes[0].member.as_ref().unwrap().id, 2);
    input.copies[0].equipment.effects[0].rate = 500;
    let grand = check(&input);
    assert!(grand.changes[0].added_grand);
    assert_eq!(grand.changes[0].reward.as_ref().unwrap().instance, 4);
    input.cap = 7;
    let both = check(&input);
    assert_eq!(both.after_cost, 7);
    assert_eq!(both.changes[0].equipment.as_ref().unwrap().instance, 3);
    assert_eq!(both.changes[0].reward.as_ref().unwrap().instance, 4);
    input.slots[0].empty_mode = Normal;
    input.members.truncate(1);
    input.copies.clear();
    assert!(!check(&input).changes[0].added_grand);
    input.slots[0].empty_mode = Auto;
    assert!(check(&input).changes[0].added_grand);
    input.grand = Some(GrandClass::Extra1Earth);
    assert!(check(&input).changes.iter().all(|c| c.member.is_none()));
    input.members[0].class = "Ruler".into();
    assert!(check(&input).changes[0].added_grand);
    input.grand = Some(GrandClass::Saber);
    assert!(check(&input).changes.iter().all(|c| c.member.is_none()));
}

#[test]
fn shared_capacity_search_matches_oracle_for_mixed_slots_and_guides() {
    use EmptyGrandMode::*;
    let mut input = empty();
    input.slots.truncate(4);
    input.slots[0].empty_mode = Auto;
    input.slots[1].empty_mode = Grand;
    input.slots[3].empty_mode = Auto;
    input.slots[2].member = Some(member(1, 0));
    input.crowned.extend([1, 2]);
    input.members = vec![member(1, 2), member(2, 1), member(3, 0), member(4, 3)];
    input.members[1].earning = BondState::Capped;
    input.members[1].guidance = true;
    input.copies = vec![gear(10, 500, 3), gear(11, 500, 5), gear(12, 1000, 3)];
    for c in &mut input.copies {
        c.equipment.reward_eligible = true;
    }
    input.copies[2].equipment.effects[0].target_groups = vec![vec![1], vec![0]];
    // One ordinary position may already be occupied. The layouts with
    // one crown do not necessarily have equal usable ordinary capacity.
    for locked in [None, Some(gear(20, 200, 1))] {
        input.slots[0].equipment = locked;
        for pricing in [Some(3), Some(0), None] {
            input.copies[0].equipment.cost = pricing;
            for wearer in [vec![], vec![2]] {
                input.copies[2].equipment.effects[0].wearer_any = wearer;
                for cap in [2, 5, 9, 15] {
                    input.cap = cap;
                    check(&input);
                }
            }
        }
    }
}

#[test]
fn interchangeable_gear_preserves_cost_and_normal_first_tie_breaks() {
    let mut input = empty();
    input.slots.truncate(3);
    input.slots[0].empty_mode = EmptyGrandMode::Grand;
    input.crowned.insert(1);
    input.members = vec![member(1, 0), member(2, 0)];
    input.copies = vec![gear(12, 1000, 8), gear(11, 500, 8), gear(10, 250, 1)];
    for c in &mut input.copies {
        c.equipment.reward_eligible = true;
    }
    let result = check(&input);
    assert_eq!(result.after_cost, 9);
    assert_eq!(result.changes[0].reward.as_ref().unwrap().instance, 12);
    input.copies.reverse();
    check(&input);
}

#[test]
#[ignore = "synthetic inventory timing with diverse target conditions"]
fn benchmark_diverse_empty_modes() {
    use std::time::Instant;
    let mut input = empty();
    input.cap = 112;
    input.members = (1..=204)
        .map(|id| {
            let mut m = member(id, [4, 7, 12, 16][id as usize % 4]);
            m.traits = (0..8).filter(|bit| id & (1 << bit) != 0).collect();
            m
        })
        .collect();
    input.copies = [1000, 500, 500, 500, 500, 500, 250, 250, 250]
        .into_iter()
        .chain([2000; 8])
        .enumerate()
        .map(|(i, rate)| {
            let mut c = gear(i as u32 + 1, rate, 12);
            c.equipment.reward_eligible = true;
            if i >= 9 {
                c.equipment.effects[0].target_any = vec![(i - 9) as u32];
            }
            c
        })
        .collect();
    for count in [7, 12] {
        input.crowned = (1..=count).map(|i| i * 17).collect();
        for auto in [0, 1, 2, 5] {
            for (i, slot) in [0, 1, 3, 4, 5].into_iter().enumerate() {
                input.slots[slot].empty_mode = if i < auto {
                    EmptyGrandMode::Auto
                } else {
                    EmptyGrandMode::Normal
                };
            }
            let start = Instant::now();
            let result = solve(&input);
            println!(
                "{count} crowns, {auto} auto: {:?}, visited={}, pruned={}, score={}, cost={}",
                start.elapsed(),
                result.visited,
                result.pruned,
                result.changes.iter().map(|c| c.after).sum::<u64>(),
                result.after_cost
            );
            assert!(result.after_cost <= input.cap);
        }
    }
}
