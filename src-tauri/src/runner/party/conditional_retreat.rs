//! Member-scoped, skill-armed effects consumed by the next NP.

use super::*;

struct PendingNpRetreat {
    member: PartyMemberRuntime,
    rule: &'static ChangeOrderRule,
    remaining_turns: u32,
}

#[derive(Default)]
pub(crate) struct ConditionalRetreatState {
    pending: Vec<PendingNpRetreat>,
}

impl ConditionalRetreatState {
    pub(crate) fn observe_skill(
        &mut self,
        members: &[Option<PartyMemberRuntime>; 6],
        action: &Action,
    ) -> bool {
        let Action::Servant {
            servant,
            skill,
            skill_selection: Some(chosen),
            ..
        } = action
        else {
            return false;
        };
        let Some(member) = servant
            .as_deref()
            .and_then(|value| parse_index(value, "servant_"))
            .filter(|index| *index < 3)
            .and_then(|index| members[index].as_ref())
        else {
            return false;
        };
        let mut armed = false;
        for rule in change_order_rules() {
            let ChangeOrderTrigger::ServantSkillThenNp {
                skill: required_skill,
                selection,
                duration_turns,
            } = &rule.trigger
            else {
                continue;
            };
            if member.servant_id != Some(rule.servant_id)
                || skill.as_ref() != Some(required_skill)
                || chosen.selection_type != selection.selection_type
                || chosen.index != selection.index
                || chosen.option_count != selection.option_count
            {
                continue;
            }
            // Reapplying the effect refreshes its lifetime. Choosing the other
            // option later does not remove an already-active buff.
            self.pending
                .retain(|pending| pending.member != *member || !std::ptr::eq(pending.rule, rule));
            self.pending.push(PendingNpRetreat {
                member: member.clone(),
                rule,
                remaining_turns: *duration_turns,
            });
            armed = true;
        }
        armed
    }

    pub(crate) fn apply_np(
        &mut self,
        members: &mut [Option<PartyMemberRuntime>; 6],
        index: usize,
        np_use_counts: &mut HashMap<PartyMemberRuntime, u32>,
    ) {
        let Some(source) = members[index].clone() else {
            return;
        };
        apply_np_member_lineup_change(members, index, np_use_counts);
        let mut effects = Vec::new();
        self.pending.retain(|pending| {
            if pending.member == source {
                effects.push(pending.rule.effect.clone());
                false
            } else {
                true
            }
        });
        for effect in effects {
            // Never apply an effect to a replacement which entered the same slot.
            if let Some(index) = members[..3]
                .iter()
                .position(|member| member.as_ref() == Some(&source))
            {
                apply_member_change_order_effect(members, index, &effect);
            }
        }
    }

    pub(crate) fn end_turn(&mut self, members: &[Option<PartyMemberRuntime>; 6]) {
        self.pending.retain_mut(|pending| {
            if members[..3]
                .iter()
                .flatten()
                .any(|member| *member == pending.member)
            {
                pending.remaining_turns = pending.remaining_turns.saturating_sub(1);
            }
            pending.remaining_turns > 0
                && members
                    .iter()
                    .flatten()
                    .any(|member| *member == pending.member)
        });
    }
}

#[cfg(test)]
mod tests;
