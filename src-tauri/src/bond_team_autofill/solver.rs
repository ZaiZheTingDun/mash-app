//! Enumerate multisets of CE effects, then complete each selection with owned
//! servants. Teamwide effects independent of their wearer can be placed last.
mod bounds;

use super::*;
use bounds::{Ceiling, Matches};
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

// Slot identities matter only when placing equipment. Share the multiset
// search among all arrangements with the same usable capacities.
type Layouts = BTreeMap<(usize, usize), Vec<Vec<bool>>>;

struct Search<'a> {
    input: &'a SolveInput,
    choices: Vec<Vec<&'a Copy>>,
    members: Vec<&'a Member>,
    matches: Matches<'a>,
    seats: Vec<Option<&'a Member>>,
    gear: Vec<Option<&'a Copy>>,
    rewards: Vec<Option<&'a Copy>>,
    // True only for a currently empty slot that MUST receive a crowned member.
    fill_grand: Vec<bool>,
    min_member_cost: u32,
    layouts: Vec<Vec<bool>>,
    flexible_start: usize,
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
    let optional: Vec<_> = input
        .slots
        .iter()
        .enumerate()
        .filter(|(i, s)| {
            *i != input.support && s.member.is_none() && s.empty_mode != EmptyGrandMode::Normal
        })
        .map(|(i, _)| i)
        .collect();
    let reward_open = owned
        .iter()
        .filter(|s| s.reward_open && s.member.is_some() && s.reward.is_none())
        .count();
    let normal_open = owned.iter().filter(|s| s.equipment.is_none()).count();
    let max_rewards = reward_open + optional.len();
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for c in &input.copies {
        let normal = c.equipment.cost.is_some();
        let reward = max_rewards > 0 && c.equipment.reward_eligible;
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
            copies.truncate(usize::from(normal) * normal_open + usize::from(reward) * max_rewards);
            copies
        })
        .collect();
    choices.retain(|g| !g.is_empty());
    // Positive-cost, wearer-independent copies can be moved to a free
    // reward slot without changing anyone's score. Zero-cost copies stay
    // in the explicit search: putting one in either slot can tie on Cost.
    let flexible = |g: &[&Copy]| {
        max_rewards > 0
            && independent(g[0])
            && g[0].equipment.reward_eligible
            && g[0].equipment.cost.is_some_and(|cost| cost > 0)
    };
    choices.sort_by_key(|g| {
        (
            flexible(g),
            independent(g[0]),
            Reverse(rate(g[0])),
            copy_key(g[0]),
        )
    });
    let flexible_start = choices.partition_point(|g| !flexible(g));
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
        matches: Matches::new(input, &members, &choices),
        choices,
        members,
        seats: input.slots.iter().map(|s| s.member.as_ref()).collect(),
        gear: input.slots.iter().map(|s| s.equipment.as_ref()).collect(),
        rewards: input.slots.iter().map(|s| s.reward.as_ref()).collect(),
        fill_grand: vec![false; input.slots.len()],
        min_member_cost: 0,
        layouts: Vec::new(),
        flexible_start,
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
        // Members are already sorted by Cost and deduplicated. Reserve the
        // cheapest possible cost of the required crowns before choosing CEs.
        let mut minimum = vec![0u32];
        for m in search
            .members
            .iter()
            .filter(|m| input.crowned.contains(&m.id))
            .take(optional.len())
        {
            minimum.push(minimum.last().unwrap().saturating_add(m.cost));
        }
        let mut batches = Layouts::new();
        search.modes(&optional, &minimum, 0, normal_open, &mut batches);
        for ((count, normal), layouts) in batches.into_iter().rev() {
            search.min_member_cost = minimum[count];
            search.layouts = layouts;
            search.equipment_sets(
                0,
                [normal, reward_open + count],
                before_cost,
                &mut vec![],
                &mut vec![],
            );
        }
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

    fn modes(
        &mut self,
        slots: &[usize],
        minimum: &[u32],
        count: usize,
        normal: usize,
        batches: &mut Layouts,
    ) {
        if count >= minimum.len() || minimum[count] > self.input.cap - self.result.before_cost {
            return;
        }
        let Some((&i, rest)) = slots.split_first() else {
            self.result.branches += 1;
            batches
                .entry((count, normal))
                .or_default()
                .push(self.fill_grand.clone());
            return;
        };
        self.fill_grand[i] = true;
        self.modes(rest, minimum, count + 1, normal, batches);
        self.fill_grand[i] = false;
        let unavailable = self.leave_empty(i) && self.gear[i].is_none();
        self.modes(
            rest,
            minimum,
            count,
            normal - usize::from(unavailable),
            batches,
        );
    }

    fn leave_empty(&self, i: usize) -> bool {
        let slot = &self.input.slots[i];
        slot.member.is_none() && slot.empty_mode == EmptyGrandMode::Grand && !self.fill_grand[i]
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
        if group == self.flexible_start || remaining == [0, 0] {
            // Even the cheapest flexible copy must fit the remaining budget
            // outside the reward positions. Avoid enumerating unaffordable sets.
            let budget = self.input.cap - self.min_member_cost - cost;
            let mut capacity = remaining;
            if let Some(affordable) = self.choices[self.flexible_start..]
                .iter()
                .filter_map(|g| g[0].equipment.cost)
                .min()
                .and_then(|price| budget.checked_div(price))
            {
                capacity[0] = remaining[0].min(affordable as usize);
            }
            self.flexible_sets(group, capacity, cost, picked, rewards, &mut vec![]);
            return;
        }
        let max = self.choices[group].len().min(remaining[0]);
        let start = picked.len();
        let mut budget = cost;
        for i in 0..max {
            let c = self.choices[group][i];
            let Some(price) = c.equipment.cost else { break };
            if price > self.input.cap - self.min_member_cost - budget {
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

    fn flexible_sets(
        &mut self,
        group: usize,
        remaining: [usize; 2],
        cost: u32,
        picked: &mut Vec<&'a Copy>,
        rewards: &[&'a Copy],
        flexible: &mut Vec<&'a Copy>,
    ) {
        self.result.visited += 1;
        let capacity = remaining[0] + remaining[1];
        if group < self.choices.len() && flexible.len() < capacity {
            let start = flexible.len();
            let copies = &self.choices[group];
            flexible.extend_from_slice(&copies[..copies.len().min(capacity - start)]);
            loop {
                self.flexible_sets(group + 1, remaining, cost, picked, rewards, flexible);
                if flexible.len() == start {
                    break;
                }
                flexible.pop();
            }
            return;
        }
        // For each selected copy the effect is unchanged by the position.
        // Leave the most expensive copies in the free reward slots. Among
        // equal prices the ordinary key is compared before the reward key.
        let mut sorted = flexible.clone();
        sorted.sort_unstable_by_key(|c| copy_key(c));
        let (normal, extra) = sorted.split_at(sorted.len().saturating_sub(remaining[1]));
        let mut budget = cost;
        for c in normal {
            let price = c.equipment.cost.unwrap();
            if price > self.input.cap - self.min_member_cost - budget {
                self.result.pruned += 1;
                return;
            }
            budget += price;
        }
        let start = picked.len();
        picked.extend_from_slice(normal);
        let mut pending = rewards.to_vec();
        pending.extend_from_slice(extra);
        pending.sort_by_key(|c| (independent(c), copy_key(c)));
        self.complete(picked, &pending, budget);
        picked.truncate(start);
    }

    fn place_rewards(
        &mut self,
        pending: &[&'a Copy],
        dep: &[&'a Copy],
        free: &[&'a Copy],
        groups: &[Vec<&'a Member>],
        cost: u32,
        bound: &Ceiling,
    ) {
        let Some((&copy, rest)) = pending.split_first() else {
            self.place(dep, 0, free, groups, cost, bound);
            return;
        };
        let open = |i: usize, search: &Self| {
            i != search.input.support
                && (search.fill_grand[i]
                    || (search.input.slots[i].reward_open && search.seats[i].is_some()))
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
                self.place(dep, 0, free, groups, cost, bound);
                for i in positions {
                    self.rewards[i] = None;
                }
            }
        } else {
            for i in 0..self.seats.len() {
                if open(i, self) {
                    self.rewards[i] = Some(copy);
                    self.place_rewards(rest, dep, free, groups, cost, bound);
                    self.rewards[i] = None;
                }
            }
        }
    }

    fn complete(&mut self, picked: &[&'a Copy], pending: &[&'a Copy], cost: u32) {
        let Some((groups, bound)) = self.candidate_groups(picked, pending, cost) else {
            self.result.pruned += 1;
            return;
        };
        let (dependent, mut free): (Vec<_>, Vec<_>) =
            picked.iter().copied().partition(|c| !independent(c));
        free.sort_by_key(|c| copy_key(c));
        for i in 0..self.layouts.len() {
            self.fill_grand.clone_from(&self.layouts[i]);
            if self.cannot_match_best(0, &bound, &self.fill_grand) {
                self.result.pruned += 1;
                continue;
            }
            self.place_rewards(pending, &dependent, &free, &groups, cost, &bound);
        }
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
            if i == self.input.support || self.gear[i].is_some() || self.leave_empty(i) {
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
        if self.cannot_match_best(slot, bound, &self.fill_grand) {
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
        } else if slot == self.input.support || self.seats[slot].is_some() || self.leave_empty(slot)
        {
            self.fill(slot + 1, cost, free, groups, used, bound);
        } else {
            for (g, group) in groups.iter().enumerate() {
                let Some(&m) = group.get(used[g]) else {
                    continue;
                };
                if self.input.slots[slot].empty_mode != EmptyGrandMode::Normal
                    && self.fill_grand[slot] != self.input.crowned.contains(&m.id)
                {
                    continue;
                }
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
            if !self.fill_grand[slot]
                && (self.gear[slot].is_none() || self.input.slots[slot].equipment.is_some())
            {
                self.fill(slot + 1, cost, free, groups, used, bound);
            }
        }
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
            c.added_grand = self.fill_grand[i];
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
