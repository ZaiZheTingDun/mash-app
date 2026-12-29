use super::*;

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChangeOrderRule {
    pub(super) servant_id: u32,
    pub(super) trigger: ChangeOrderTrigger,
    pub(super) effect: ChangeOrderEffect,
    #[serde(default)]
    timing: ChangeOrderTiming,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ChangeOrderTiming {
    #[default]
    Immediate,
    EndOfTurn,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum ChangeOrderTrigger {
    AttackCard {
        #[serde(rename = "card")]
        card: String,
        #[serde(default)]
        #[serde(rename = "activationUseCount")]
        activation_use_count: Option<u32>,
    },
    ServantSkill {
        skill: String,
    },
    ServantSkillThenNp {
        skill: String,
        selection: crate::SkillSelection,
        #[serde(rename = "durationTurns")]
        duration_turns: u32,
    },
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum ChangeOrderEffect {
    RemoveSelf,
    RemoveFirstAlly,
    WithdrawSelfToBack,
}

pub(crate) fn change_order_rules() -> &'static [ChangeOrderRule] {
    static RULES: OnceLock<Vec<ChangeOrderRule>> = OnceLock::new();
    RULES
        .get_or_init(|| {
            serde_json::from_str(include_str!("../../resources/change_order_servants.json"))
                .unwrap_or_default()
        })
        .as_slice()
}

/// Resolve departures in effect order, then fill only the slots vacated in this batch.
pub(super) struct LineupChanges<'a, T> {
    members: &'a mut [Option<T>; 6],
    vacated: [bool; 3],
    withdrawn: Vec<T>,
}

impl<'a, T: PartialEq> LineupChanges<'a, T> {
    pub(super) fn new(members: &'a mut [Option<T>; 6]) -> Self {
        Self {
            members,
            vacated: [false; 3],
            withdrawn: Vec::new(),
        }
    }

    pub(super) fn front_index(&self, source: &T) -> Option<usize> {
        self.members[..3]
            .iter()
            .position(|m| m.as_ref() == Some(source))
    }

    pub(super) fn is_reserve(&self, member: &T) -> bool {
        self.members[3..].iter().flatten().any(|m| m == member) || self.withdrawn.contains(member)
    }

    fn can_withdraw(&self, timing: ChangeOrderTiming) -> bool {
        if self.members[..3].iter().flatten().count() <= 1 {
            return false;
        }
        if timing == ChangeOrderTiming::EndOfTurn {
            return true;
        }
        // Keep the conservative NP prediction until we can tell whether a
        // previous card cleared the wave before Crane's NP could fire.
        let vacancies = self.vacated.iter().filter(|&&vacant| vacant).count();
        let reserves = self.members[3..].iter().flatten().count() + self.withdrawn.len();
        reserves > vacancies
    }

    pub(super) fn apply(
        &mut self,
        source: usize,
        effect: &ChangeOrderEffect,
        timing: ChangeOrderTiming,
    ) {
        // A previous effect may have removed the caster of a follow-up effect.
        if source >= 3 || self.members[source].is_none() {
            return;
        }
        let target = match effect {
            ChangeOrderEffect::WithdrawSelfToBack if !self.can_withdraw(timing) => return,
            ChangeOrderEffect::RemoveSelf | ChangeOrderEffect::WithdrawSelfToBack => source,
            ChangeOrderEffect::RemoveFirstAlly => {
                let Some(ally) = (0..3).find(|&i| i != source && self.members[i].is_some()) else {
                    return;
                };
                ally
            }
        };
        if let Some(member) = self.members[target].take() {
            self.vacated[target] = true;
            if matches!(effect, ChangeOrderEffect::WithdrawSelfToBack) {
                self.withdrawn.push(member);
            }
        }
    }

    pub(super) fn refill(self) {
        if !self.vacated.contains(&true) {
            return;
        }
        let (front, back) = self.members.split_at_mut(3);
        let mut reserves = back
            .iter_mut()
            .filter_map(Option::take)
            .collect::<Vec<_>>()
            .into_iter()
            .chain(self.withdrawn);
        for (slot, vacated) in front.iter_mut().zip(self.vacated) {
            if vacated {
                *slot = reserves.next();
            }
        }
        for slot in back {
            *slot = reserves.next();
        }
    }
}

fn apply_change_order_effect<T: PartialEq>(
    members: &mut [Option<T>; 6],
    source_index: usize,
    effect: &ChangeOrderEffect,
    timing: ChangeOrderTiming,
) {
    let mut changes = LineupChanges::new(members);
    changes.apply(source_index, effect, timing);
    changes.refill();
}

#[cfg(test)]
pub(crate) fn apply_party_lineup_change(ids: &mut [Option<u32>; 6], action: &Action) {
    apply_party_lineup_change_at(ids, action, ChangeOrderTiming::Immediate);
}

#[cfg(test)]
pub(crate) fn apply_party_lineup_change_at(
    ids: &mut [Option<u32>; 6],
    action: &Action,
    timing: ChangeOrderTiming,
) {
    if timing == ChangeOrderTiming::EndOfTurn && !matches!(action, Action::Servant { .. }) {
        return;
    }

    if let Action::Equipment {
        order_change: Some(order_change),
        ..
    } = action
    {
        let Some(front) = order_change
            .front
            .as_deref()
            .and_then(|value| parse_index(value, "servant_"))
        else {
            return;
        };
        let Some(back) = order_change
            .back
            .as_deref()
            .and_then(|value| parse_index(value, "servant_"))
        else {
            return;
        };
        if front < 3 && back < 6 && ids[front].is_some() && ids[back].is_some() {
            ids.swap(front, back);
        }
        return;
    }

    let Action::Servant { servant, skill, .. } = action else {
        return;
    };
    let Some(source_index) = servant
        .as_deref()
        .and_then(|value| parse_index(value, "servant_"))
        .filter(|index| *index < 3)
    else {
        return;
    };
    let (Some(servant_id), Some(skill)) = (ids[source_index], skill.as_deref()) else {
        return;
    };
    for rule in change_order_rules() {
        if rule.servant_id != servant_id {
            continue;
        }
        if rule.timing != timing {
            continue;
        }
        if let ChangeOrderTrigger::ServantSkill {
            skill: trigger_skill,
        } = &rule.trigger
        {
            if trigger_skill == skill {
                apply_change_order_effect(ids, source_index, &rule.effect, timing);
                return;
            }
        }
    }
}

pub(crate) fn apply_party_member_lineup_change(
    members: &mut [Option<PartyMemberRuntime>; 6],
    action: &Action,
) {
    apply_party_member_lineup_change_at(members, action, ChangeOrderTiming::Immediate);
}

pub(crate) fn apply_party_member_lineup_change_at(
    members: &mut [Option<PartyMemberRuntime>; 6],
    action: &Action,
    timing: ChangeOrderTiming,
) {
    if timing == ChangeOrderTiming::EndOfTurn && !matches!(action, Action::Servant { .. }) {
        return;
    }

    if let Action::Equipment {
        order_change: Some(order_change),
        ..
    } = action
    {
        let Some(front) = order_change
            .front
            .as_deref()
            .and_then(|value| parse_index(value, "servant_"))
        else {
            return;
        };
        let Some(back) = order_change
            .back
            .as_deref()
            .and_then(|value| parse_index(value, "servant_"))
        else {
            return;
        };
        if front < 3 && back < 6 && members[front].is_some() && members[back].is_some() {
            members.swap(front, back);
        }
        return;
    }

    if let Some((index, effect)) = servant_skill_lineup_effect(members, action, timing) {
        apply_change_order_effect(members, index, effect, timing);
    }
}

pub(super) fn servant_skill_lineup_effect(
    members: &[Option<PartyMemberRuntime>; 6],
    action: &Action,
    timing: ChangeOrderTiming,
) -> Option<(usize, &'static ChangeOrderEffect)> {
    let Action::Servant {
        servant: Some(servant),
        skill: Some(skill),
        ..
    } = action
    else {
        return None;
    };
    let index = parse_index(servant, "servant_").filter(|i| *i < 3)?;
    let id = members[index].as_ref()?.servant_id?;
    let rule = change_order_rules().iter().find(|rule| {
        rule.servant_id == id && rule.timing == timing &&
            matches!(&rule.trigger, ChangeOrderTrigger::ServantSkill { skill: trigger } if trigger == skill)
    })?;
    Some((index, &rule.effect))
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn apply_attack_card_lineup_change(
    ids: &mut [Option<u32>; 6],
    card: &AttackCard,
    np_use_counts: &mut HashMap<u32, u32>,
) {
    let Some(source_index) = card
        .card
        .as_deref()
        .and_then(|value| value.strip_suffix("_np"))
        .and_then(|value| parse_index(value, "servant_"))
        .filter(|index| *index < 3)
    else {
        return;
    };
    let Some(servant_id) = ids[source_index] else {
        return;
    };
    let next_count = np_use_counts.get(&servant_id).copied().unwrap_or(0) + 1;
    np_use_counts.insert(servant_id, next_count);

    for rule in change_order_rules() {
        if rule.servant_id != servant_id {
            continue;
        }
        if rule.timing != ChangeOrderTiming::Immediate {
            continue;
        }
        if let ChangeOrderTrigger::AttackCard {
            card: trigger_card,
            activation_use_count,
        } = &rule.trigger
        {
            let count_matches = activation_use_count
                .map(|count| count == next_count)
                .unwrap_or(true);
            if trigger_card == "np" && count_matches {
                apply_change_order_effect(ids, source_index, &rule.effect, rule.timing);
                return;
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn apply_attack_card_member_lineup_change(
    members: &mut [Option<PartyMemberRuntime>; 6],
    card: &AttackCard,
    np_use_counts: &mut HashMap<PartyMemberRuntime, u32>,
) {
    let Some(source_index) = card
        .card
        .as_deref()
        .and_then(|value| value.strip_suffix("_np"))
        .and_then(|value| parse_index(value, "servant_"))
        .filter(|index| *index < 3)
    else {
        return;
    };
    if let Some(effect) = members[source_index]
        .as_ref()
        .and_then(|member| record_np_use(member, np_use_counts))
    {
        apply_change_order_effect(members, source_index, effect, ChangeOrderTiming::Immediate);
    }
}

pub(super) fn record_np_use(
    member: &PartyMemberRuntime,
    np_use_counts: &mut HashMap<PartyMemberRuntime, u32>,
) -> Option<&'static ChangeOrderEffect> {
    let next_count = np_use_counts.entry(member.clone()).or_default();
    *next_count += 1;

    for rule in change_order_rules() {
        if Some(rule.servant_id) != member.servant_id {
            continue;
        }
        if rule.timing != ChangeOrderTiming::Immediate {
            continue;
        }
        if let ChangeOrderTrigger::AttackCard {
            card: trigger_card,
            activation_use_count,
        } = &rule.trigger
        {
            let count_matches = activation_use_count
                .map(|count| count == *next_count)
                .unwrap_or(true);
            if trigger_card == "np" && count_matches {
                return Some(&rule.effect);
            }
        }
    }
    None
}
