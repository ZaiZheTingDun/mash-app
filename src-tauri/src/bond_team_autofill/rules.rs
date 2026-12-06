use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BondState {
    Earning,
    Capped,
    Unknown,
}

pub(crate) fn bond_state(mash: bool, rank: Option<u64>, exceed: Option<u64>) -> BondState {
    let (Some(rank), Some(exceed)) = (rank, exceed) else {
        return BondState::Unknown;
    };
    if mash && rank < 10 {
        // Story gates can cap Mash partway through the displayed rank.
        return BondState::Unknown;
    }
    let base: u64 = if mash { 5 } else { 10 };
    let cap = base.saturating_add(exceed);
    match rank.cmp(&cap) {
        Ordering::Less => BondState::Earning,
        Ordering::Equal => BondState::Capped,
        Ordering::Greater => BondState::Unknown,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Effect {
    /// Parts per ten thousand (10% = 1000).
    pub rate: u32,
    pub wearer_any: Vec<u32>,
    pub target_any: Vec<u32>,
    pub target_groups: Vec<Vec<u32>>,
    pub target_individuality: Option<u32>,
    pub self_only: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Member {
    pub id: u32,
    pub variant: Option<String>,
    pub cost: u32,
    pub class: String,
    pub traits: Vec<u32>,
    pub earning: BondState,
    pub guidance: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Equipment {
    pub id: u32,
    pub mlb: bool,
    pub cost: u32,
    pub effects: Vec<Effect>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Seat<'a> {
    pub member: Option<&'a Member>,
    pub equipment: Option<&'a Equipment>,
}

pub(crate) fn matches_traits(traits: &[u32], any: &[u32]) -> bool {
    any.is_empty() || any.iter().any(|id| traits.contains(id))
}

impl Effect {
    pub(super) fn accepts_target(&self, traits: &[u32]) -> bool {
        matches_traits(traits, &self.target_any)
            && (self.target_groups.is_empty()
                || self
                    .target_groups
                    .iter()
                    .any(|g| g.iter().all(|t| traits.contains(t))))
            && self
                .target_individuality
                .is_none_or(|t| traits.contains(&t))
    }
    pub(super) fn accepts_wearer(&self, traits: &[u32]) -> bool {
        matches_traits(traits, &self.wearer_any)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BonusSource<'a> {
    Equipment(usize, &'a Effect),
    BorrowedEffect(usize),
    Guidance(usize),
    Frontline,
    StartingSupport,
}

/// One baseline earning member has score 1_000_000. Report the same matched
/// rates used by the search in basis points, only collecting them for the final team.
pub(crate) fn member_score<'a>(
    seats: &[Seat<'a>],
    i: usize,
    support: usize,
    borrowed: &'a [Effect],
    mut record: impl FnMut(BonusSource<'a>, u32),
) -> u64 {
    let Some(member) = seats[i].member else {
        return 0;
    };
    if i == support || member.earning != BondState::Earning {
        return 0;
    }
    let mut rate = 10000u64;
    for (j, seat) in seats.iter().enumerate() {
        if j != support && seat.member.is_some_and(|m| m.guidance) {
            rate += 2500;
            record(BonusSource::Guidance(j), 2500);
        }
        let effects = if j == support {
            borrowed
        } else {
            seat.equipment.map_or(&[][..], |e| e.effects.as_slice())
        };
        for (index, e) in effects.iter().enumerate() {
            if (!e.self_only || i == j)
                && e.accepts_target(&member.traits)
                && (j == support || seat.member.is_some())
                && e.accepts_wearer(seat.member.map_or(&[], |m| m.traits.as_slice()))
            {
                rate += u64::from(e.rate);
                record(
                    if j == support {
                        BonusSource::BorrowedEffect(index)
                    } else {
                        BonusSource::Equipment(j, e)
                    },
                    e.rate,
                );
            }
        }
    }
    let mut position = 100;
    if i < 3 {
        position += 20;
        record(BonusSource::Frontline, 2000);
    }
    if support < 3 {
        position += 4;
        record(BonusSource::StartingSupport, 400);
    }
    rate * position
}

pub(crate) fn breakdown(seats: &[Seat], support: usize, borrowed: &[Effect]) -> Vec<u64> {
    (0..seats.len())
        .map(|i| member_score(seats, i, support, borrowed, |_, _| {}))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Merit {
    pub score: u64,
    pub count: usize,
    pub cost: std::cmp::Reverse<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caps_and_guidance_are_independent() {
        assert_eq!(bond_state(false, Some(10), Some(0)), BondState::Capped);
        assert_eq!(bond_state(false, Some(10), Some(1)), BondState::Earning);
        assert_eq!(bond_state(false, Some(15), Some(6)), BondState::Earning);
        assert_eq!(bond_state(true, Some(3), Some(0)), BondState::Unknown);
        assert_eq!(bond_state(true, Some(10), Some(5)), BondState::Capped);
        assert_eq!(bond_state(false, None, Some(0)), BondState::Unknown);
    }
    #[test]
    fn credits_only_eligible_owned_members_and_keeps_capped_wearers_effects() {
        let a = Member {
            id: 1,
            variant: None,
            cost: 0,
            class: "shielder".into(),
            traits: vec![10],
            earning: BondState::Capped,
            guidance: true,
        };
        let b = Member {
            id: 2,
            traits: vec![20],
            earning: BondState::Earning,
            guidance: false,
            ..a.clone()
        };
        let e = Equipment {
            effects: vec![Effect {
                rate: 1000,
                wearer_any: vec![10],
                target_any: vec![20],
                ..Default::default()
            }],
            ..Default::default()
        };
        let borrowed = [Effect {
            rate: 1500,
            ..Default::default()
        }];
        let team = [
            Seat {
                member: Some(&a),
                equipment: Some(&e),
            },
            Seat {
                member: Some(&b),
                equipment: None,
            },
            Seat {
                member: Some(&a),
                equipment: None,
            },
            Seat {
                member: Some(&b),
                equipment: None,
            },
        ];
        let mut sources = Vec::new();
        let value = member_score(&team, 1, 2, &borrowed, |source, rate| {
            sources.push((source, rate))
        });
        assert_eq!(value, 1_860_000);
        assert_eq!(
            sources,
            vec![
                (BonusSource::Guidance(0), 2500),
                (BonusSource::Equipment(0, &e.effects[0]), 1000),
                (BonusSource::BorrowedEffect(0), 1500),
                (BonusSource::Frontline, 2000),
                (BonusSource::StartingSupport, 400),
            ]
        );
        assert_eq!(
            member_score(&team, 2, 2, &borrowed, |_, _| panic!("support cannot earn")),
            0
        );
        assert_eq!(
            breakdown(&team, 2, &borrowed),
            [0, 15000 * 124, 0, 15000 * 104]
        );
    }
}
