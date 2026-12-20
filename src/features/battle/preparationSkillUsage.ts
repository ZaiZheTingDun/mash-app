import type { BattleScene, PartyOrder, PreparationAction, ScenePartyPreview } from "../../types/command";
import { membersInOrder } from "./partyPreview";
import { resolveMemberRefIndex, type PartyMember } from "../team/partyServants";

/** Display-only history, rebuilt from the configured actions rather than stored separately. */
export type PreparationSkillUsage = ReadonlySet<string>;

export function servantSkillUsageKey(member: PartyMember, skill: string): string {
  const identity = member.memberId ?? `${member.servant?.variantKey}:${member.isSupport}`;
  return `servant:${identity}:${skill}`;
}

export function equipmentSkillUsageKey(skill: string): string {
  return `equipment:${skill}`;
}

export function collectPreparationSkillUsage(initialMembers: PartyMember[], actions: PreparationAction[], orders?: PartyOrder[], previous?: PreparationSkillUsage): PreparationSkillUsage {
  const used = new Set(previous);
  for (const [row, action] of actions.entries()) {
    if (action.type === "equipment" && action.skill) used.add(equipmentSkillUsageKey(action.skill));
    if (action.type === "servant" && action.skill) {
      const members = membersInOrder(initialMembers, orders?.[row]);
      const index = resolveMemberRefIndex(members, action.servant, action.servantMemberId, action.servantId, action.servantIsSupport);
      const member = index == null ? null : members[index];
      if (member?.servant) used.add(servantSkillUsageKey(member, action.skill));
    }
  }
  return used;
}

export function preparationSkillUsageBeforeTurn(initialMembers: PartyMember[], scenes: BattleScene[], wave: number, turn: number, previews?: ScenePartyPreview[]): PreparationSkillUsage {
  let used: PreparationSkillUsage = new Set();
  for (let waveIndex = 0; waveIndex <= wave; waveIndex += 1) {
    const turns = scenes[waveIndex].turns;
    const end = waveIndex === wave ? turn : turns.length;
    for (let turnIndex = 0; turnIndex < end; turnIndex += 1) {
      const current = turns[turnIndex];
      const orders = previews?.[waveIndex]?.turns[turnIndex]?.actions;
      const actions = current.preparationActions ?? [...current.servantActions, ...current.equipmentActions, ...current.commandSpellActions];
      used = collectPreparationSkillUsage(initialMembers, actions, orders, used);
    }
  }
  return used;
}
