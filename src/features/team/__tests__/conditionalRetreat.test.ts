import { describe, expect, it } from "vitest";
import {
  createPartyReplay,
  deriveReplayAfterAttackCards,
  deriveReplayAfterPreparationActions,
  deriveTurnPartyReplay,
  type PartyMember,
} from "../partyServants";
import type { BattleScene, BattleTurn, PreparationAction, SkillSelection } from "../../../types/command";
import type { Servant } from "../../../types/servant";

const servant = (id: number): Servant => ({ id, variantKey: `${id}`, name_cn: `${id}`, name_jp: `${id}`, name_en: `${id}`, class: "Rider", rarity: 5 });
const members: PartyMember[] = [478, 150, 37, 478, 1, 2].map((id, index) => ({
  memberId: `slot-${index}`, servant: servant(id), isSupport: index === 3,
}));
const np = [{ card: "servant_1_np" }];
const choice: SkillSelection = { type: "SelectAddInfo", index: 1, optionCount: 2 };
const skill = (selection: SkillSelection | null = choice): PreparationAction => ({
  type: "servant", id: "lilith-s3", servant: "servant_1", skill: "skill_3", target: null, skillSelection: selection,
});
const swap = (): PreparationAction => ({
  type: "equipment", id: "swap", skill: "skill_3", target: null,
  orderChange: { front: "servant_1", back: "servant_5" },
});
const turn = (actions: PreparationAction[] = [], attack = false): BattleTurn => ({
  id: "turn", preparationActions: actions, servantActions: [], equipmentActions: [], commandSpellActions: [],
  attackPriority: attack ? [{ id: "np", card: "servant_1_np" }] : [],
});
const scenes = (turns: BattleTurn[]): BattleScene[] => [{ id: "wave", turns }];

describe("Summer Lilith conditional retreat", () => {
  it.each([
    null,
    { ...choice, index: 0 },
    { ...choice, optionCount: null },
    { ...choice, type: "selectTreasureDeviceInfo" as const },
  ])("does not arm self-destruction for a missing or different choice: %j", (selection) => {
    const ready = deriveReplayAfterPreparationActions(createPartyReplay(members), [skill(selection)]);
    expect(deriveReplayAfterAttackCards(ready, np).members).toEqual(members);
  });

  it("waits for the caster's NP, consumes once, and leaves the support copy alive", () => {
    const start = createPartyReplay(members);
    const ready = deriveReplayAfterPreparationActions(start, [skill()]);
    expect(ready.members).toEqual(members);
    expect(deriveReplayAfterAttackCards(ready, [{ card: "servant_2_np" }, { card: "servant_1_buster" }]).members).toEqual(members);
    const after = deriveReplayAfterAttackCards(ready, np);
    expect(after.members.map((member) => member.memberId)).toEqual(["slot-3", "slot-1", "slot-2", "slot-4", "slot-5", null]);
    expect(deriveReplayAfterAttackCards(after, np).members).toEqual(after.members);
    expect(deriveReplayAfterAttackCards(start, np).members).toEqual(members);
    // Independent preview branches must not consume the source snapshot.
    expect(deriveReplayAfterAttackCards(ready, np).members).toEqual(after.members);
  });

  it.each([0, 1, 2, 3])("keeps the effect for exactly three front-line turns (NP at turn index %i)", (npTurn) => {
    const turns = Array.from({ length: npTurn + 2 }, (_, index) => turn(index === 0 ? [skill()] : [], index === npTurn));
    const replay = deriveTurnPartyReplay(members, scenes(turns), 0, npTurn + 1);
    expect(replay.members[0].memberId).toBe(npTurn < 3 ? "slot-3" : "slot-0");
  });

  it("carries the armed effect across waves and into the current attack preview", () => {
    const waves: BattleScene[] = [{ id: "wave-1", turns: [turn([skill()])] }, { id: "wave-2", turns: [turn()] }];
    const replay = deriveTurnPartyReplay(members, waves, 1, 0);
    expect(replay.members).toEqual(members);
    expect(deriveReplayAfterAttackCards(replay, np).members[0]).toEqual(members[3]);
  });

  it("keeps the buff attached to the member while in reserve and after swapping back", () => {
    const turns = [turn([skill(), swap()]), turn(), turn(), turn(), turn([swap()], true), turn()];
    const replay = deriveTurnPartyReplay(members, scenes(turns), 0, 5);
    expect(replay.members[0]).toEqual(members[3]);
    expect(replay.members.slice(0, 3)).not.toContainEqual(members[0]);
  });

  it("never assigns another NP in the same chain to a substitute", () => {
    const lineup = members.map((member, index) => index === 3 ? { ...member, servant: servant(16) } : member);
    const first = turn([skill()], true);
    first.attackPriority.push({ id: "again", card: "servant_1_np", memberId: "slot-3", servantId: 16 });
    const after = deriveTurnPartyReplay(lineup, scenes([first, turn()]), 0, 1);
    expect(after.members[0]).toEqual(lineup[3]);
    expect(after.members[3]).toEqual(lineup[4]);
  });

  it("does not transfer a sacrificed ally's queued NP to the new frontliner", () => {
    const lineup = members.map((member, index) => ({ ...member, servant: servant([258, 478, 37, 16, 1, 2][index]) }));
    const after = deriveReplayAfterAttackCards(createPartyReplay(lineup), [{ card: "servant_1_np" }, { card: "servant_2_np" }]);
    expect(after.members[1]).toEqual(lineup[3]);
  });

  it("keeps a conditional retreat armed across a critical turn with an inactive normal NP", () => {
    const first = { ...turn([skill()], true), attackMode: "critical" as const };
    const waves = scenes([first, turn([], true), turn()]);
    expect(deriveTurnPartyReplay(members, waves, 0, 1).members).toEqual(members);
    expect(deriveTurnPartyReplay(members, waves, 0, 2).members[0]).toEqual(members[3]);
  });

  it("does not cancel an existing effect when choosing not to apply it again", () => {
    const replay = deriveReplayAfterPreparationActions(createPartyReplay(members), [skill(), skill({ ...choice, index: 0 })]);
    expect(deriveReplayAfterAttackCards(replay, np).members[0]).toEqual(members[3]);
  });
});
