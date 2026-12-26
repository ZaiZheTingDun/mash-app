//! Enumerate multisets of CE effects, then complete each selection with owned
//! servants. Teamwide effects independent of their wearer can be placed last.
use super::*;
use rules::{breakdown, BondState, Merit, Seat};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

type CopyKey = (u32, u32, bool, u64);
type Key = (Vec<((u32, u32), CopyKey)>, Vec<CopyKey>);
const EMPTY_COPY: CopyKey = (u32::MAX, u32::MAX, false, u64::MAX);
fn member_key(m: &Member) -> (u32, u32) {
    (m.cost, m.id)
}
fn copy_key(c: &Copy) -> CopyKey {
    (
        c.equipment.cost.unwrap_or(u32::MAX),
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
    rewards: Vec<Option<&'a Copy>>,
    best: Merit,
    best_key: Option<Key>,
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
        .flat_map(|s| s.equipment.iter().chain(&s.reward).map(|c| c.instance))
        .collect();
    let normal_open = owned.iter().filter(|s| s.equipment.is_none()).count();
    let reward_open = owned
        .iter()
        .filter(|s| s.reward_open && s.member.is_some() && s.reward.is_none())
        .count();
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for c in &input.copies {
        let normal = c.equipment.cost.is_some();
        let reward = reward_open > 0 && c.equipment.reward_eligible;
        if (normal || reward) && !reserved.contains(&c.instance) && !c.equipment.effects.is_empty()
        {
            groups
                .entry((&c.equipment.effects, normal, reward))
                .or_default()
                .push(c);
        }
    }
    let mut choices: Vec<_> = groups
        .into_iter()
        .map(|((_, normal, reward), mut copies)| {
            copies.sort_by_key(|c| copy_key(c));
            copies.truncate(usize::from(normal) * normal_open + usize::from(reward) * reward_open);
            copies
        })
        .collect();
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
                + s.equipment
                    .as_ref()
                    .and_then(|c| c.equipment.cost)
                    .unwrap_or(0)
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
        rewards: input.slots.iter().map(|s| s.reward.as_ref()).collect(),
        best: Merit {
            priority: 0,
            score: 0,
            count: 0,
            cost: Reverse(before_cost),
        },
        best_key: None,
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
    search.best.priority = search.priority_score(&before);
    search.best.score = before.iter().sum();
    if before_cost <= input.cap {
        search.equipment_sets(
            0,
            [normal_open, reward_open],
            before_cost,
            &mut vec![],
            &mut vec![],
        );
    }
    search.result
}

impl<'a> Search<'a> {
    fn is_priority(&self, i: usize) -> bool {
        i != self.input.support
            && self.input.slots[i].member.is_some()
            && self.input.priority.contains(&i)
    }

    fn priority_score(&self, scores: &[u64]) -> u64 {
        scores
            .iter()
            .enumerate()
            .filter(|(i, _)| self.is_priority(*i))
            .map(|(_, score)| score)
            .sum()
    }

    fn scores(&self) -> Vec<u64> {
        let seats: Vec<_> = self
            .seats
            .iter()
            .zip(&self.gear)
            .zip(&self.rewards)
            .map(|((&member, &c), &reward)| Seat {
                member,
                equipment: c.map(|c| &c.equipment),
                reward: reward.map(|c| &c.equipment),
            })
            .collect();
        breakdown(&seats, self.input.support, &self.input.borrowed)
    }

    fn equipment_sets(
        &mut self,
        group: usize,
        remaining: [usize; 2],
        cost: u32,
        picked: &mut Vec<&'a Copy>,
        rewards: &mut Vec<&'a Copy>,
    ) {
        self.result.visited += 1;
        if group == self.choices.len() || remaining == [0, 0] {
            let mut rewards = rewards.clone();
            rewards.sort_by_key(|c| (independent(c), copy_key(c)));
            self.place_rewards(&rewards, picked, cost);
            return;
        }
        let max = self.choices[group].len().min(remaining[0]);
        let start = picked.len();
        let mut budget = cost;
        for i in 0..max {
            let c = self.choices[group][i];
            let Some(price) = c.equipment.cost else { break };
            if price > self.input.cap - budget {
                self.result.pruned += 1;
                break;
            }
            picked.push(c);
            budget += price;
        }
        // All copies in this group have identical effects and slot eligibility.
        // Use the cheapest normal copies, then the first unused copies for reward
        // slots. This minimizes Cost and preserves the stable normal-first key.
        let reward_start = rewards.len();
        loop {
            let used = picked.len() - start;
            if self.choices[group][0].equipment.reward_eligible {
                rewards.extend(
                    self.choices[group]
                        .iter()
                        .copied()
                        .skip(used)
                        .take(remaining[1]),
                );
            }
            loop {
                let used_rewards = rewards.len() - reward_start;
                self.equipment_sets(
                    group + 1,
                    [remaining[0] - used, remaining[1] - used_rewards],
                    budget,
                    picked,
                    rewards,
                );
                if used_rewards == 0 {
                    break;
                }
                rewards.pop();
            }
            if used == 0 {
                break;
            }
            budget -= picked.pop().unwrap().equipment.cost.unwrap();
        }
    }

    fn place_rewards(&mut self, pending: &[&'a Copy], picked: &[&'a Copy], cost: u32) {
        let Some((&copy, rest)) = pending.split_first() else {
            self.complete(picked, cost);
            return;
        };
        let open = |i: usize, search: &Self| {
            i != search.input.support
                && search.input.slots[i].reward_open
                && search.seats[i].is_some()
                && search.rewards[i].is_none()
        };
        if independent(copy) {
            let positions: Vec<_> = (0..self.seats.len())
                .filter(|&i| open(i, self))
                .take(pending.len())
                .collect();
            if positions.len() == pending.len() {
                for (&i, &copy) in positions.iter().zip(pending) {
                    self.rewards[i] = Some(copy);
                }
                self.complete(picked, cost);
                for i in positions {
                    self.rewards[i] = None;
                }
            }
        } else {
            for i in 0..self.seats.len() {
                if open(i, self) {
                    self.rewards[i] = Some(copy);
                    self.place_rewards(rest, picked, cost);
                    self.rewards[i] = None;
                }
            }
        }
    }

    fn complete(&mut self, picked: &[&'a Copy], cost: u32) {
        let effects: Vec<_> = self
            .gear
            .iter()
            .chain(&self.rewards)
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
        if self.upper(slot, bound) < (self.best.priority, self.best.score) {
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

    fn upper(&self, next: usize, b: &Ceiling) -> (u64, u64) {
        let mut priority_score = 0;
        let mut priority_weights = 0;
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
                    let value = b.rates[&m.id] * weight;
                    weights += weight;
                    score += value;
                    if self.is_priority(i) {
                        priority_weights += weight;
                        priority_score += value;
                    }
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
                let guidance = (guides + (open - k).min(b.earning_guides) as u64 + k as u64) * 2500;
                // Only open seats can be sacrificed for guides. All priority
                // recipients are fixed, so they keep their full position weights.
                (
                    priority_score + priority_weights * guidance,
                    score - loss * b.max_rate + (weights - loss) * guidance,
                )
            })
            .max()
            .unwrap_or((priority_score, score))
    }

    fn consider(&mut self, cost: u32) {
        let scores = self.scores();
        let merit = Merit {
            priority: self.priority_score(&scores),
            score: scores.iter().sum(),
            count: self.seats.iter().flatten().count(),
            cost: Reverse(cost),
        };
        if merit < self.best {
            return;
        }
        let team_key = self
            .seats
            .iter()
            .zip(&self.gear)
            .map(|(m, c)| {
                (
                    m.map_or((u32::MAX, u32::MAX), member_key),
                    c.map_or(EMPTY_COPY, copy_key),
                )
            })
            .collect();
        let key = (
            team_key,
            self.rewards
                .iter()
                .map(|c| c.map_or(EMPTY_COPY, copy_key))
                .collect(),
        );
        if merit == self.best && self.best_key.as_ref().is_some_and(|best| key >= *best) {
            return;
        }
        self.best = merit;
        self.best_key = Some(key);
        self.result.after_cost = cost;
        for (i, c) in self.result.changes.iter_mut().enumerate() {
            c.after = scores[i];
            c.member = self.seats[i]
                .filter(|_| self.input.slots[i].member.is_none())
                .cloned();
            c.equipment = self.gear[i]
                .filter(|_| self.input.slots[i].equipment.is_none())
                .cloned();
            c.reward = self.rewards[i]
                .filter(|_| self.input.slots[i].reward.is_none())
                .cloned();
        }
    }
}
