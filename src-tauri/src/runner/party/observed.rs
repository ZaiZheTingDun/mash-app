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
        for source in nps {
            let Some(index) = self.members[..3]
                .iter()
                .position(|member| member.as_ref() == Some(&source))
            else {
                continue;
            };
            self.conditional
                .apply_np(&mut self.members, index, &mut self.np_counts);
        }
        for (source, effect) in self.end_of_turn_skills.drain(..) {
            let Some(index) = self.members[..3]
                .iter()
                .position(|member| member.as_ref() == Some(&source))
            else {
                continue;
            };
            apply_member_change_order_effect(&mut self.members, index, effect);
        }
        self.conditional.end_turn(&self.members);
    }
}

#[cfg(test)]
mod tests;
