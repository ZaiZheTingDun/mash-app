//! Runtime lineup driven by successful skills and the attack actually submitted.

use super::*;

pub(crate) struct ObservedPartyState {
    pub(crate) members: [Option<PartyMemberRuntime>; 6],
    conditional: ConditionalRetreatState,
    np_counts: HashMap<PartyMemberRuntime, u32>,
    end_of_turn_skills: Vec<(PartyMemberRuntime, &'static ChangeOrderEffect)>,
    submitted_nps: Option<Vec<PartyMemberRuntime>>,
}

impl ObservedPartyState {
    pub(crate) fn new(members: [Option<PartyMemberRuntime>; 6]) -> Self {
        Self {
            members,
            conditional: ConditionalRetreatState::default(),
            np_counts: HashMap::new(),
            end_of_turn_skills: Vec::new(),
            submitted_nps: None,
        }
    }

    pub(crate) fn apply_action(&mut self, action: &Action) -> bool {
        let armed = self.conditional.observe_skill(&self.members, action);
        if let Some((index, effect)) =
            servant_skill_lineup_effect(&self.members, action, ChangeOrderTiming::EndOfTurn)
        {
            if let Some(source) = &self.members[index] {
                self.end_of_turn_skills.push((source.clone(), effect));
            }
        }
        apply_party_member_lineup_change(&mut self.members, action);
        armed
    }

    pub(crate) fn submit_picks(&mut self, picks: &[Pick]) {
        self.submit_attack(picks.iter().filter_map(|pick| match pick {
            Pick::Np { slot, .. } => Some(*slot as usize),
            _ => None,
        }));
    }

    pub(crate) fn submit_attack(&mut self, np_slots: impl Iterator<Item = usize>) {
        // Retrying a stuck selection replaces this plan; it never resolves it.
        self.submitted_nps = Some(
            np_slots
                .filter(|slot| *slot < 3)
                .filter_map(|slot| self.members[slot].clone())
                .collect(),
        );
    }

    pub(crate) fn resolve_attack(&mut self) {
        let Some(nps) = self.submitted_nps.take() else {
            return;
        };
        let mut changes = LineupChanges::new(&mut self.members);
        for source in nps {
            let Some(index) = changes.front_index(&source) else {
                continue;
            };
            let effects = record_np_use(&source, &mut self.np_counts)
                .into_iter()
                .chain(self.conditional.take_np_effects(&source));
            for effect in effects {
                changes.apply(index, effect, ChangeOrderTiming::Immediate);
            }
        }

        // Withdrawals resolve in field order. Members dying at turn end still
        // occupy their slots until all these withdrawals have been checked.
        self.end_of_turn_skills.sort_by_key(|(source, effect)| {
            (
                matches!(effect, ChangeOrderEffect::RemoveSelf),
                changes.front_index(source),
            )
        });
        self.end_of_turn_skills.retain(|(source, effect)| {
            let Some(index) = changes.front_index(source) else {
                return changes.is_reserve(source);
            };
            changes.apply(index, effect, ChangeOrderTiming::EndOfTurn);
            false
        });

        // Replacements enter next turn and must not spend a turn of their buffs yet.
        self.conditional.end_turn(&changes);
        changes.refill();
    }
}

#[cfg(test)]
mod tests;
