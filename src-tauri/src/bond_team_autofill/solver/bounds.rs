//! Precompute trait matches once, then bound a CE selection before assigning slots.
use super::*;

// Relax wearer, position and remaining budget constraints. A capped guide may
// improve everyone else's score, but must occupy a non-earning seat herself.
pub(super) struct Ceiling {
    rates: Vec<u64>,
    // Highest distinct candidate rates for ordinary, uncrowned and crowned seats.
    top: [Vec<u64>; 3],
    earning_guides: usize,
    other_guides: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct TraitMatch {
    wearer: bool,
    target: bool,
}

// Rows are shared by equal effects, including copies at different positions.
// Candidate columns come first, followed by fixed owned members (never support).
pub(super) struct Matches<'a> {
    crowned: Vec<bool>,
    rows: BTreeMap<&'a Effect, Vec<TraitMatch>>,
    index: BTreeMap<u32, usize>,
    members: Vec<&'a Member>,
}

impl<'a> Matches<'a> {
    pub(super) fn new(
        input: &'a SolveInput,
        candidates: &[&'a Member],
        choices: &[Vec<&'a Copy>],
    ) -> Self {
        let mut members = candidates.to_vec();
        members.extend(
            input
                .slots
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != input.support)
                .filter_map(|(_, s)| s.member.as_ref()),
        );
        let index = members.iter().enumerate().map(|(i, m)| (m.id, i)).collect();
        let mut rows = BTreeMap::new();
        let locked = input
            .slots
            .iter()
            .flat_map(|s| s.equipment.iter().chain(&s.reward));
        for e in locked
            .chain(choices.iter().map(|g| g[0]))
            .flat_map(|c| &c.equipment.effects)
            .chain(&input.borrowed)
        {
            rows.entry(e).or_insert_with(|| {
                members
                    .iter()
                    .map(|m| TraitMatch {
                        wearer: e.accepts_wearer(&m.traits),
                        target: e.accepts_target(&m.traits),
                    })
                    .collect()
            });
        }
        Self {
            crowned: candidates
                .iter()
                .map(|m| input.crowned.contains(&m.id))
                .collect(),
            rows,
            index,
            members,
        }
    }
}

impl<'a> Search<'a> {
    fn ceiling(&self, rows: &[(u64, &[TraitMatch])], limit: u32) -> Ceiling {
        let mut bound = Ceiling {
            rates: Vec::with_capacity(self.matches.members.len()),
            top: std::array::from_fn(|_| Vec::with_capacity(self.seats.len() + 1)),
            earning_guides: 0,
            other_guides: 0,
        };
        for (i, m) in self.matches.members.iter().enumerate() {
            let earning = m.earning == BondState::Earning;
            let rate = if earning {
                10000
                    + rows
                        .iter()
                        .filter(|(_, r)| r[i].target)
                        .map(|(n, _)| n)
                        .sum::<u64>()
            } else {
                0
            };
            bound.rates.push(rate);
            if i >= self.members.len() || m.cost > limit {
                continue;
            }
            if m.guidance {
                bound.earning_guides += usize::from(earning);
                bound.other_guides += usize::from(!earning);
            }
            for category in [0, 1 + usize::from(self.matches.crowned[i])] {
                let top = &mut bound.top[category];
                let pos = top.partition_point(|&other| other >= rate);
                if pos < self.seats.len() {
                    top.insert(pos, rate);
                    top.truncate(self.seats.len());
                }
            }
        }
        bound
    }

    pub(super) fn candidate_groups(
        &self,
        picked: &[&'a Copy],
        pending: &[&'a Copy],
        cost: u32,
    ) -> Option<(Vec<Vec<&'a Member>>, Ceiling)> {
        let rows: Vec<_> = self
            .gear
            .iter()
            .chain(&self.rewards)
            .flatten()
            .flat_map(|c| &c.equipment.effects)
            .chain(&self.input.borrowed)
            .chain(
                picked
                    .iter()
                    .chain(pending)
                    .flat_map(|c| &c.equipment.effects),
            )
            .map(|e| (u64::from(e.rate), self.matches.rows[e].as_slice()))
            .collect();
        let limit = self.input.cap - cost;
        let bound = self.ceiling(&rows, limit);
        // Reject the whole selection before constructing candidate groups.
        if self
            .layouts
            .iter()
            .all(|layout| self.cannot_match_best(0, &bound, layout))
        {
            return None;
        }
        // Equivalent candidates have identical wearer and recipient predicates
        // for every selected effect. Keep them in ascending Cost and ID order.
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (i, &m) in self.members.iter().enumerate() {
            if m.cost > limit {
                break;
            }
            let profile: Vec<_> = rows.iter().map(|(_, r)| r[i]).collect();
            groups
                .entry((
                    m.earning == BondState::Earning,
                    m.guidance,
                    self.matches.crowned[i],
                    profile,
                ))
                .or_default()
                .push(m);
        }
        let mut groups: Vec<_> = groups.into_values().collect();
        groups.sort_by_key(|g| {
            let m = g[0];
            (
                Reverse(m.earning == BondState::Earning),
                Reverse(m.guidance),
                Reverse(bound.rates[self.matches.index[&m.id]]),
                member_key(m),
            )
        });
        Some((groups, bound))
    }

    pub(super) fn cannot_match_best(&self, next: usize, b: &Ceiling, layout: &[bool]) -> bool {
        let mut priority_score = 0;
        let mut priority_weights = 0;
        let mut score = 0;
        let mut weights = 0;
        let mut open = 0;
        let mut back = 0;
        let mut guides = 0;
        let mut counts = [0; 3];
        let mut lowest = u64::MAX;
        for (i, &seat) in self.seats.iter().enumerate() {
            if i == self.input.support {
                continue;
            }
            let weight = 100 + u64::from(i < 3) * 20 + u64::from(self.input.support < 3) * 4;
            if let Some(m) = seat {
                guides += u64::from(m.guidance);
                if m.earning == BondState::Earning {
                    let value = b.rates[self.matches.index[&m.id]] * weight;
                    weights += weight;
                    score += value;
                    if self.is_priority(i) {
                        priority_weights += weight;
                        priority_score += value;
                    }
                }
            } else if i >= next {
                let category = match self.input.slots[i].empty_mode {
                    EmptyGrandMode::Grand if !layout[i] => continue,
                    EmptyGrandMode::Normal => 0,
                    _ => 1 + usize::from(layout[i]),
                };
                // Seats are visited in descending weight. Within each category
                // no candidate can be used twice. Ignore overlap across categories
                // and already filled seats to keep this an upper bound.
                let rate = b.top[category].get(counts[category]).copied().unwrap_or(0);
                counts[category] += 1;
                lowest = lowest.min(rate);
                open += 1;
                back += usize::from(i >= 3);
                weights += weight;
                score += rate * weight;
            }
        }
        // For k additional capped guides, remove only the cheapest k
        // position weights at the lowest open rate. Losing any other
        // earning positions can only reduce the attainable score further.
        let base = 100 + u64::from(self.input.support < 3) * 4;
        // Priority recipients are fixed, so sacrificing an open seat for
        // guidance never reduces their position weights. Keep ties for the
        // secondary comparisons of member count, Cost and stable keys.
        (0..=open.min(b.other_guides)).all(|k| {
            let loss = k as u64 * base + k.saturating_sub(back) as u64 * 20;
            let guidance = (guides + (open - k).min(b.earning_guides) as u64 + k as u64) * 2500;
            let upper = (
                priority_score + priority_weights * guidance,
                score - loss * lowest + (weights - loss) * guidance,
            );
            upper < (self.best.priority, self.best.score)
        })
    }
}
