//! Party lineup mutation, Order Change, and frontline availability helpers.

use super::*;

// ---------------------------------------------------------------------------
// Position mapping helpers
// ---------------------------------------------------------------------------

pub(crate) fn parse_index(s: &str, prefix: &str) -> Option<usize> {
    s.strip_prefix(prefix)
        .and_then(|n| n.parse::<usize>().ok())
        .map(|n| n.saturating_sub(1))
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PartyMemberRuntime {
    pub(crate) member_id: Option<String>,
    pub(crate) slot_index: usize,
    pub(crate) servant_id: Option<u32>,
    pub(crate) is_support: bool,
}

pub(crate) fn party_member_ids(members: &[Option<PartyMemberRuntime>; 6]) -> [Option<u32>; 6] {
    std::array::from_fn(|index| members[index].as_ref().and_then(|member| member.servant_id))
}

pub(crate) fn frontline_party_members(
    members: &[Option<PartyMemberRuntime>; 6],
) -> [Option<PartyMemberRuntime>; 3] {
    [members[0].clone(), members[1].clone(), members[2].clone()]
}

pub(crate) fn frontline_party_ids_and_supports(
    members: &[Option<PartyMemberRuntime>; 3],
) -> ([Option<u32>; 3], [bool; 3]) {
    (
        [
            members[0].as_ref().and_then(|member| member.servant_id),
            members[1].as_ref().and_then(|member| member.servant_id),
            members[2].as_ref().and_then(|member| member.servant_id),
        ],
        [
            members[0].as_ref().is_some_and(|member| member.is_support),
            members[1].as_ref().is_some_and(|member| member.is_support),
            members[2].as_ref().is_some_and(|member| member.is_support),
        ],
    )
}

#[derive(Debug)]
pub(crate) struct AmbiguousCardCounts;

fn front_slot_with_most_cards_excluding(
    cards: &[CommandCardMatch],
    party_ids: &[Option<u32>; 3],
    party_supports: &[bool; 3],
    excluded: &HashSet<(u32, bool)>,
) -> Result<Option<usize>, AmbiguousCardCounts> {
    let mut counts = [0usize; 3];
    let mut unknown = 0;
    for card in cards {
        let owner = card.servant_id.and_then(|id| {
            (0..3).find(|&index| {
                party_ids[index] == Some(id) && party_supports[index] == card.is_support
            })
        });
        if let Some(index) = owner {
            counts[index] += 1;
        } else {
            unknown += 1;
        }
    }

    let mut eligible = (0..3).filter(|&index| {
        party_ids[index].is_some_and(|id| !excluded.contains(&(id, party_supports[index])))
    });
    let rank = |index: usize, extra: usize| (counts[index] + extra, std::cmp::Reverse(index));
    let Some(winner) = eligible.clone().max_by_key(|&index| rank(index, 0)) else {
        return Ok(None);
    };
    // Keep the leftmost tie break. The winner is certain only if even giving
    // every unknown card to one competitor cannot change the result.
    if eligible.any(|other| other != winner && rank(other, unknown) > rank(winner, 0)) {
        return Err(AmbiguousCardCounts);
    }
    Ok(Some(winner))
}

pub(crate) fn grand_auto_order_change_action(
    cards: &[CommandCardMatch],
    party_ids: &[Option<u32>; 3],
    party_supports: &[bool; 3],
    grand_servants: &[GrandServantRuntimeConfig],
    grand_class: GrandClass,
) -> Result<Option<Action>, AmbiguousCardCounts> {
    let Some(target) = grand_strategy(grand_class).auto_order_change_target(grand_servants) else {
        return Ok(None);
    };
    let protected_front: HashSet<(u32, bool)> = grand_servants
        .iter()
        .filter(|config| config.slot_index < 3)
        .map(|config| (config.servant_id, config.is_support))
        .collect();
    let Some(front_index) =
        front_slot_with_most_cards_excluding(cards, party_ids, party_supports, &protected_front)?
    else {
        return Ok(None);
    };
    Ok(Some(Action::Equipment {
        id: "auto_grand_order_change".into(),
        skill: Some("skill_3".into()),
        target: None,
        target_member_id: None,
        target_servant_id: None,
        target_is_support: false,
        order_change: Some(crate::OrderChangeSelection {
            front: Some(format!("servant_{}", front_index + 1)),
            front_member_id: None,
            front_servant_id: party_ids[front_index],
            front_is_support: party_supports[front_index],
            back: Some(format!("servant_{}", target.slot_index + 1)),
            back_member_id: None,
            back_servant_id: Some(target.servant_id),
            back_is_support: target.is_support,
        }),
    }))
}

/// Parse a template-key style servant name like ``"servant_215"`` into its
/// numeric id. Returns ``None`` for any other string shape so callers can
/// gracefully drop unknown supports instead of erroring.
pub(crate) fn parse_servant_name_id(name: &str) -> Option<u32> {
    name.strip_prefix("servant_")?.parse::<u32>().ok()
}

mod lineup;
pub(crate) use lineup::*;
mod resolution;
pub(crate) use resolution::*;
mod replay;
pub(crate) use replay::*;
mod runtime;
pub(crate) use runtime::build_party_members;
