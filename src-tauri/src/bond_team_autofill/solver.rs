//! Enumerate multisets of CE effects, then complete each selection with owned
//! servants. Teamwide effects independent of their wearer can be placed last.
use super::*;
use rules::{breakdown, BondState, Merit, Seat};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

type Key = (u32, u32, u32, u32, bool, u64);
fn member_key(m: &Member) -> (u32, u32) {
    (m.cost, m.id)
}
fn copy_key(c: &Copy) -> (u32, u32, bool, u64) {
    (
        c.equipment.cost,
        c.equipment.id,
        c.equipment.mlb,
        c.instance,
    )
}
fn independent(c: &Copy) -> bool {
    c.equipment
        .effects
        .iter()
        .all(|e| !e.self_only && e.wearer_any.is_empty())
}
fn rate(c: &Copy) -> u64 {
    c.equipment.effects.iter().map(|e| u64::from(e.rate)).sum()
}

// Relax wearer, position and remaining budget constraints. A capped guide may
// improve everyone else's score, but must occupy a non-earning seat herself.
struct Ceiling {
    rates: BTreeMap<u32, u64>,
    max_rate: u64,
    earning_guides: usize,
    other_guides: usize,
}
struct Search<'a> {
    input: &'a SolveInput,
    choices: Vec<Vec<&'a Copy>>,
    members: Vec<&'a Member>,
    seats: Vec<Option<&'a Member>>,
    gear: Vec<Option<&'a Copy>>,
    best: Merit,
    best_key: Vec<Key>,
    result: SolveResult,
}

pub(super) fn search(input: &SolveInput) -> SolveResult {
    let owned = input
        .slots
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != input.support)
        .map(|(_, s)| s)
        .collect::<Vec<_>>();
    let reserved: BTreeSet<_> = owned
        .iter()
        .filter_map(|s| s.equipment.as_ref().map(|c| c.instance))
        .collect();
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for c in &input.copies {
        if !reserved.contains(&c.instance) && !c.equipment.effects.is_empty() {
            groups.entry(&c.equipment.effects).or_default().push(c);
        }
    }
    let vacancies = owned.iter().filter(|s| s.equipment.is_none()).count();
    let mut choices: Vec<_> = groups.into_values().collect();
    for copies in &mut choices {
        copies.sort_by_key(|c| copy_key(c));
        copies.truncate(vacancies);
    }
    choices.retain(|g| !g.is_empty());
    choices.sort_by_key(|g| (independent(g[0]), Reverse(rate(g[0])), copy_key(g[0])));
    let fixed: BTreeSet<_> = owned
        .iter()
        .filter_map(|s| s.member.as_ref().map(|m| m.id))
        .collect();
    let mut members: Vec<_> = input
        .members
        .iter()
        .filter(|m| allowed(input.grand, m) && !fixed.contains(&m.id))
        .collect();
    members.sort_by_key(|m| (member_key(m), &m.variant));
    let mut seen = BTreeSet::new();
    members.retain(|m| seen.insert(m.id));
    let before_cost = owned
        .iter()
        .map(|s| {
            s.member.as_ref().map_or(0, |m| m.cost)
                + s.equipment.as_ref().map_or(0, |c| c.equipment.cost)
        })
        .sum();
    let conflicts = owned
        .iter()
        .filter(|s| s.member.as_ref().is_some_and(|m| !allowed(input.grand, m)))
        .map(|s| s.id.clone())
        .collect();
    let mut search = Search {
        input,
        choices,
        members,
        seats: input.slots.iter().map(|s| s.member.as_ref()).collect(),
        gear: input.slots.iter().map(|s| s.equipment.as_ref()).collect(),
        best: Merit {
            score: 0,
            count: 0,
            cost: Reverse(before_cost),
        },
        best_key: vec![],
        result: SolveResult {
            before_cost,
            after_cost: before_cost,
            conflicts,
            ..Default::default()
        },
    };
    let before = search.scores();
    search.result.changes = input
        .slots
        .iter()
        .zip(&before)
        .map(|(s, &b)| Change {
            slot: s.id.clone(),
            before: b,
            after: b,
            ..Default::default()
        })
        .collect();
    search.best.score = before.iter().sum();
    if before_cost <= input.cap {
        search.equipment_sets(0, vacancies, before_cost, &mut vec![]);
    }
    search.result
}

impl<'a> Search<'a> {
    fn scores(&self) -> Vec<u64> {
        let seats: Vec<_> = self
            .seats
            .iter()
            .zip(&self.gear)
            .map(|(&member, &c)| Seat {
                member,
                equipment: c.map(|c| &c.equipment),
            })
            .collect();
        breakdown(&seats, self.input.support, &self.input.borrowed)
    }

    fn equipment_sets(
        &mut self,
        group: usize,
        remaining: usize,
        cost: u32,
        picked: &mut Vec<&'a Copy>,
    ) {
        self.result.visited += 1;
        if group == self.choices.len() || remaining == 0 {
            self.complete(picked, cost);
            return;
        }
        let max = self.choices[group].len().min(remaining);
        let start = picked.len();
        let mut budget = cost;
        for i in 0..max {
            let c = self.choices[group][i];
            if c.equipment.cost > self.input.cap - budget {
                self.result.pruned += 1;
                break;
            }
            picked.push(c);
            budget += c.equipment.cost;
        }
        loop {
            let used = picked.len() - start;
            self.equipment_sets(group + 1, remaining - used, budget, picked);
            if used == 0 {
                break;
            }
            budget -= picked.pop().unwrap().equipment.cost;
        }
    }

    fn complete(&mut self, picked: &[&'a Copy], cost: u32) {
        let effects: Vec<_> = self
            .gear
            .iter()
            .flatten()
            .flat_map(|c| &c.equipment.effects)
            .chain(&self.input.borrowed)
            .chain(picked.iter().flat_map(|c| &c.equipment.effects))
            .collect();
        // Equivalent candidates have identical wearer and recipient predicates for every
        // selected effect. The cheapest k identities suffice for any k seats in a group.
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for &m in &self.members {
            if m.cost <= self.input.cap - cost {
                let profile: Vec<_> = effects
                    .iter()
                    .map(|e| (e.accepts_wearer(&m.traits), e.accepts_target(&m.traits)))
                    .collect();
                groups
                    .entry((m.earning == BondState::Earning, m.guidance, profile))
                    .or_default()
                    .push(m);
            }
        }
        let mut groups: Vec<_> = groups.into_values().collect();
        groups.sort_by_key(|g| {
            let m = g[0];
            let matched: u64 = effects
                .iter()
                .filter(|e| e.accepts_target(&m.traits) && e.accepts_wearer(&m.traits))
                .map(|e| u64::from(e.rate))
                .sum();
            (
                Reverse(m.earning == BondState::Earning),
                Reverse(m.guidance),
                Reverse(matched),
                member_key(m),
            )
        });
        let rates: BTreeMap<_, _> = groups
            .iter()
            .flatten()
            .copied()
            .chain(
                self.seats
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != self.input.support)
                    .filter_map(|(_, m)| *m),
            )
            .map(|m| {
                let rate = if m.earning == BondState::Earning {
                    10000
                        + effects
                            .iter()
                            .filter(|e| e.accepts_target(&m.traits))
                            .map(|e| u64::from(e.rate))
                            .sum::<u64>()
                } else {
                    0
                };
                (m.id, rate)
            })
            .collect();
        let bound = Ceiling {
            max_rate: groups.iter().map(|g| rates[&g[0].id]).max().unwrap_or(0),
            earning_guides: groups
                .iter()
                .flatten()
                .filter(|m| m.earning == BondState::Earning && m.guidance)
                .count(),
            other_guides: groups
                .iter()
                .flatten()
                .filter(|m| m.earning != BondState::Earning && m.guidance)
                .count(),
            rates,
        };
        let (dependent, mut free): (Vec<_>, Vec<_>) =
            picked.iter().copied().partition(|c| !independent(c));
        free.sort_by_key(|c| copy_key(c));
        self.place(&dependent, 0, &free, &groups, cost, &bound);
    }

    fn place(
        &mut self,
        dep: &[&'a Copy],
        index: usize,
        free: &[&'a Copy],
        groups: &[Vec<&'a Member>],
        cost: u32,
        bound: &Ceiling,
    ) {
        if index == dep.len() {
            self.fill(0, cost, free, groups, &mut vec![0; groups.len()], bound);
            return;
        }
        for i in 0..self.seats.len() {
            if i == self.input.support || self.gear[i].is_some() {
                continue;
            }
            self.gear[i] = Some(dep[index]);
            self.place(dep, index + 1, free, groups, cost, bound);
            self.gear[i] = None;
        }
    }

    fn fill(
        &mut self,
        slot: usize,
        cost: u32,
        free: &[&'a Copy],
        groups: &[Vec<&'a Member>],
        used: &mut [usize],
        bound: &Ceiling,
    ) {
        self.result.visited += 1;
        if self.upper(slot, bound) < self.best.score {
            self.result.pruned += 1;
            return;
        }
        if slot == self.seats.len() {
            let open: Vec<_> = (0..slot)
                .filter(|&i| {
                    i != self.input.support && self.seats[i].is_some() && self.gear[i].is_none()
                })
                .take(free.len())
                .collect();
            if open.len() != free.len() {
                self.result.pruned += 1;
                return;
            }
            for (&i, &c) in open.iter().zip(free) {
                self.gear[i] = Some(c)
            }
            self.consider(cost);
            for i in open {
                self.gear[i] = None
            }
        } else if slot == self.input.support || self.seats[slot].is_some() {
            self.fill(slot + 1, cost, free, groups, used, bound);
        } else {
            for (g, group) in groups.iter().enumerate() {
                let Some(&m) = group.get(used[g]) else {
                    continue;
                };
                if m.cost > self.input.cap - cost {
                    self.result.pruned += 1;
                    continue;
                }
                used[g] += 1;
                self.seats[slot] = Some(m);
                self.fill(slot + 1, cost + m.cost, free, groups, used, bound);
                used[g] -= 1;
            }
            self.seats[slot] = None;
            if self.gear[slot].is_none() || self.input.slots[slot].equipment.is_some() {
                self.fill(slot + 1, cost, free, groups, used, bound);
            }
        }
    }

    fn upper(&self, next: usize, b: &Ceiling) -> u64 {
        let mut score = 0;
        let mut weights = 0;
        let mut open = 0;
        let mut back = 0;
        let mut guides = 0;
        for (i, &seat) in self.seats.iter().enumerate() {
            if i == self.input.support {
                continue;
            }
            let weight = 100 + u64::from(i < 3) * 20 + u64::from(self.input.support < 3) * 4;
            if let Some(m) = seat {
                guides += u64::from(m.guidance);
                if m.earning == BondState::Earning {
                    weights += weight;
                    score += b.rates[&m.id] * weight;
                }
            } else if i >= next {
                open += 1;
                back += usize::from(i >= 3);
                weights += weight;
                score += b.max_rate * weight;
            }
        }
        let base = 100 + u64::from(self.input.support < 3) * 4;
        (0..=open.min(b.other_guides))
            .map(|k| {
                let loss = k as u64 * base + k.saturating_sub(back) as u64 * 20;
                let guidance = guides + (open - k).min(b.earning_guides) as u64 + k as u64;
                score - loss * b.max_rate + (weights - loss) * 2500 * guidance
            })
            .max()
            .unwrap_or(score)
    }

    fn consider(&mut self, cost: u32) {
        let scores = self.scores();
        let merit = Merit {
            score: scores.iter().sum(),
            count: self.seats.iter().flatten().count(),
            cost: Reverse(cost),
        };
        if merit < self.best {
            return;
        }
        let key: Vec<Key> = self
            .seats
            .iter()
            .zip(&self.gear)
            .map(|(m, c)| {
                let (mc, mi) = m.map_or((u32::MAX, u32::MAX), member_key);
                let (ec, ei, t, id) = c.map_or((u32::MAX, u32::MAX, false, u64::MAX), copy_key);
                (mc, mi, ec, ei, t, id)
            })
            .collect();
        if merit == self.best && !self.best_key.is_empty() && key >= self.best_key {
            return;
        }
        self.best = merit;
        self.best_key = key;
        self.result.after_cost = cost;
        for (i, c) in self.result.changes.iter_mut().enumerate() {
            c.after = scores[i];
            c.member = self.seats[i]
                .filter(|_| self.input.slots[i].member.is_none())
                .cloned();
            c.equipment = self.gear[i]
                .filter(|_| self.input.slots[i].equipment.is_none())
                .cloned();
        }
    }
}
