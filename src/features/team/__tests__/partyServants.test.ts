import { describe, it, expect } from "vitest";
import { membersInOrder } from "../../battle/partyPreview";
import {
  derivePartyMembers,
  derivePartyLineup,
  derivePartyServants,
  relocatePreparationActionMembers,
  relocateAdvancedBattleSceneMembers,
  relocateBattleSceneMembers,
} from "../partyServants";
import type { SlotItem } from "../ContentGrid";
import { createInitialProjectSlots } from "../projectSlots";
import type { BattleScene, BattleTurn } from "../../../types/command";
import type { Project } from "../../../types/project";
import type { Servant } from "../../../types/servant";

const MASH: Servant = {
  id: 1,
  variantKey: "1",
  name_cn: "玛修",
  name_jp: "マシュ・キリエライト",
  name_en: "Mash Kyrielight",
  class: "Shielder",
  rarity: 4,
};

const ALTRIA: Servant = {
  id: 100,
  variantKey: "100",
  name_cn: "阿尔托莉雅",
  name_jp: "アルトリア",
  name_en: "Altria",
  class: "Saber",
  rarity: 5,
};

const MERLIN: Servant = {
  id: 150,
  variantKey: "150",
  name_cn: "梅林",
  name_jp: "マーリン",
  name_en: "Merlin",
  class: "Caster",
  rarity: 5,
};

const WAVER: Servant = {
  id: 200,
  variantKey: "200",
  name_cn: "韦伯",
  name_jp: "ウェイバー",
  name_en: "Waver",
  class: "Caster",
  rarity: 5,
};

const ARASH: Servant = {
  id: 16,
  variantKey: "16",
  name_cn: "阿拉什",
  name_jp: "アーラシュ",
  name_en: "Arash",
  class: "Archer",
  rarity: 1,
};

const CHLOE: Servant = {
  id: 388,
  variantKey: "388",
  name_cn: "克洛伊",
  name_jp: "クロエ",
  name_en: "Chloe",
  class: "Archer",
  rarity: 4,
};

const ULTIMATE_ELISABETH: Servant = {
  id: 458,
  variantKey: "458",
  name_cn: "终结之伊丽莎白",
  name_jp: "終わりのエリザベート",
  name_en: "Ultimate Elisabeth",
  class: "Avenger",
  rarity: 4,
};

const SERVANTS: Servant[] = [
  MASH,
  ALTRIA,
  MERLIN,
  WAVER,
  ARASH,
  CHLOE,
  ULTIMATE_ELISABETH,
];

function makeSlots(
  layout: ReadonlyArray<{ type: "servant" | "support"; servant: Servant | null }>
): SlotItem[] {
  return createInitialProjectSlots()
    .slice(0, layout.length)
    .map((s, i) => ({
      id: s.id,
      type: layout[i].type,
      servant: layout[i].servant,
      craftEssence: null,
    }));
}

function makeProject(supportServantId: number | null): Project {
  return {
    apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
    id: "p1",
    name: "Test",
    supportServantId,
    slots: createInitialProjectSlots(),
    repeatMission: false,
  };
}

function makeScene(overrides: Partial<BattleTurn> & { id?: string } = {}): BattleScene {
  const { id = "scene_1", ...turnOverrides } = overrides;
  return {
    id,
    turns: [
      {
        id: `${id}_turn_1`,
        preparationActions: [],
        servantActions: [],
        equipmentActions: [],
        commandSpellActions: [],
        attackPriority: [
          { id: "atk_0", card: null },
          { id: "atk_1", card: null },
          { id: "atk_2", card: null },
        ],
        ...turnOverrides,
      },
    ],
  };
}

describe("membersInOrder", () => {
  it("maps projected slots to the right copy of a servant and keeps empty positions", () => {
    const members = derivePartyMembers(makeSlots([
      { type: "servant", servant: MERLIN },
      { type: "servant", servant: WAVER },
      { type: "support", servant: null },
      { type: "servant", servant: MASH },
    ]), makeProject(MERLIN.id), SERVANTS);
    const projected = membersInOrder(members, [2, 3, 0, null, null, null]);
    expect(projected[0]).toBe(members[2]);
    expect(projected[0].isSupport).toBe(true);
    expect(projected[1].servant).toBe(MASH);
    expect(projected[2]).toBe(members[0]);
    expect(projected[2].isSupport).toBe(false);
    expect(projected[3]).toEqual({ servant: null, isSupport: false });
    expect(membersInOrder(members)).toBe(members);
  });
});

describe("derivePartyServants", () => {
  it("uses the pinned support servant when support sits at position 3", () => {
    // Default layout: [servant, servant, support, servant, servant, servant]
    const slots = makeSlots([
      { type: "servant", servant: ALTRIA },
      { type: "servant", servant: MERLIN },
      { type: "support", servant: null },
      { type: "servant", servant: WAVER },
      { type: "servant", servant: null },
      { type: "servant", servant: null },
    ]);
    const project = makeProject(MASH.id);

    const party = derivePartyServants(slots, project, SERVANTS);

    // Position 3 should resolve to the pinned support (Mash), NOT to the
    // 4th slot's servant (Waver) — that was the regression.
    expect(party).toEqual([ALTRIA, MERLIN, MASH]);
  });

  it("returns null at the support position when no support is pinned", () => {
    const slots = makeSlots([
      { type: "servant", servant: ALTRIA },
      { type: "servant", servant: MERLIN },
      { type: "support", servant: null },
      { type: "servant", servant: WAVER },
    ]);
    const project = makeProject(null);

    expect(derivePartyServants(slots, project, SERVANTS)).toEqual([
      ALTRIA,
      MERLIN,
      null,
    ]);
  });

  it("honours support placed at position 1", () => {
    const slots = makeSlots([
      { type: "support", servant: null },
      { type: "servant", servant: ALTRIA },
      { type: "servant", servant: MERLIN },
      { type: "servant", servant: WAVER },
    ]);
    const project = makeProject(MASH.id);

    expect(derivePartyServants(slots, project, SERVANTS)).toEqual([
      MASH,
      ALTRIA,
      MERLIN,
    ]);
  });

  it("ignores the support servant when support sits beyond position 3", () => {
    // Support dragged to position 5 — front-line is just the first 3
    // party slots and the pinned support never enters the team.
    const slots = makeSlots([
      { type: "servant", servant: ALTRIA },
      { type: "servant", servant: MERLIN },
      { type: "servant", servant: WAVER },
      { type: "servant", servant: null },
      { type: "support", servant: null },
      { type: "servant", servant: null },
    ]);
    const project = makeProject(MASH.id);

    expect(derivePartyServants(slots, project, SERVANTS)).toEqual([
      ALTRIA,
      MERLIN,
      WAVER,
    ]);
  });

  it("returns nulls when no project is active", () => {
    const slots = makeSlots([
      { type: "servant", servant: null },
      { type: "servant", servant: null },
      { type: "support", servant: null },
    ]);

    expect(derivePartyServants(slots, null, SERVANTS)).toEqual([
      null,
      null,
      null,
    ]);
  });
});

describe("derivePartyMembers", () => {
  it("marks only the support slot when owned and support servants match", () => {
    const slots = makeSlots([
      { type: "servant", servant: ALTRIA },
      { type: "support", servant: null },
      { type: "servant", servant: MERLIN },
    ]);
    const members = derivePartyMembers(slots, makeProject(ALTRIA.id), SERVANTS);

    expect(members.map((member) => member.servant)).toEqual([ALTRIA, ALTRIA, MERLIN]);
    expect(members.map((member) => member.isSupport)).toEqual([false, true, false]);
  });

  it("derives the full lineup with a pinned support before scene simulation", () => {
    const slots = makeSlots([
      { type: "servant", servant: ARASH },
      { type: "servant", servant: MERLIN },
      { type: "support", servant: null },
      { type: "servant", servant: ALTRIA },
    ]);

    expect(derivePartyLineup(slots, makeProject(MASH.id), SERVANTS)).toEqual([
      ARASH,
      MERLIN,
      MASH,
      ALTRIA,
    ]);
  });

});

describe("relocating member references", () => {
  it("relocates legacy startup actions to the same member after team reorder", () => {
    const previousMembers = [
      { memberId: "slot-a", servant: ARASH, isSupport: false },
      { memberId: "slot-b", servant: MERLIN, isSupport: false },
    ];
    const nextMembers = [
      { memberId: "slot-b", servant: MERLIN, isSupport: false },
      { memberId: "slot-a", servant: ARASH, isSupport: false },
    ];
    const scene = {
      id: "advanced_scene_1",
      startupActions: [
        {
          type: "servant" as const,
          id: "sa_1",
          servant: "servant_1",
          skill: "skill_1",
          target: null,
        },
      ],
      rules: [],
    };

    const relocated = relocateAdvancedBattleSceneMembers(scene, previousMembers, nextMembers);

    expect(relocated.startupActions?.[0]).toMatchObject({
      servant: "servant_2",
      servantMemberId: "slot-a",
      servantId: ARASH.id,
      servantIsSupport: false,
    });
  });

  it("refreshes action servant ids when a configured slot replaces its servant", () => {
    const previousMembers = [
      { memberId: "slot-1", servant: ARASH, isSupport: false },
      { memberId: "slot-2", servant: MERLIN, isSupport: false },
      { memberId: "slot-3", servant: ULTIMATE_ELISABETH, isSupport: false },
    ];
    const nextMembers = [
      { memberId: "slot-1", servant: ARASH, isSupport: false },
      { memberId: "slot-2", servant: MERLIN, isSupport: false },
      { memberId: "slot-3", servant: CHLOE, isSupport: false },
    ];
    const action = {
      type: "servant" as const,
      id: "sa_replace",
      servant: "servant_2",
      servantMemberId: "slot-2",
      servantId: MERLIN.id,
      servantIsSupport: false,
      skill: "skill_1",
      target: "servant_3",
      targetMemberId: "slot-3",
      targetServantId: ULTIMATE_ELISABETH.id,
      targetIsSupport: false,
    };

    const relocated = relocatePreparationActionMembers(action, previousMembers, nextMembers);

    expect(relocated).toMatchObject({
      servant: "servant_2",
      servantId: MERLIN.id,
      target: "servant_3",
      targetMemberId: "slot-3",
      targetServantId: CHLOE.id,
    });
  });

  it("relocates normal battle attack cards to the same member after team reorder", () => {
    const previousMembers = [
      { memberId: "slot-a", servant: ARASH, isSupport: false },
      { memberId: "slot-b", servant: MERLIN, isSupport: false },
      { memberId: "slot-c", servant: MASH, isSupport: true },
    ];
    const nextMembers = [
      { memberId: "slot-b", servant: MERLIN, isSupport: false },
      { memberId: "slot-c", servant: MASH, isSupport: true },
      { memberId: "slot-a", servant: ARASH, isSupport: false },
    ];
    const scene: BattleScene = makeScene({
      attackPriority: [
        { id: "atk_1", card: "servant_1_np" },
        { id: "atk_2", card: "servant_3_buster" },
      ],
    });

    const relocated = relocateBattleSceneMembers(scene, previousMembers, nextMembers);

    expect(relocated.turns[0].attackPriority).toMatchObject([
      {
        card: "servant_3_np",
        memberId: "slot-a",
        servantId: ARASH.id,
        isSupport: false,
      },
      {
        card: "servant_2_buster",
        memberId: "slot-c",
        servantId: MASH.id,
        isSupport: true,
      },
    ]);
  });

  it("relocates per-turn critical priorities and advanced rules by member identity", () => {
    const previousMembers = [
      { memberId: "slot-a", servant: ARASH, isSupport: false },
      { memberId: "slot-b", servant: MERLIN, isSupport: false },
      { memberId: "slot-c", servant: MASH, isSupport: true },
    ];
    const nextMembers = [
      { memberId: "slot-b", servant: MERLIN, isSupport: false },
      { memberId: "slot-c", servant: MASH, isSupport: true },
      { memberId: "slot-a", servant: ARASH, isSupport: false },
    ];
    const scene = makeScene({
      attackMode: "critical",
      criticalStrategy: {
        memberPriority: [
          { memberId: "slot-a", slotIndex: 0, servantId: ARASH.id, isSupport: false },
          { memberId: "slot-c", slotIndex: 2, servantId: MASH.id, isSupport: true },
        ],
        chainPriority: ["mighty", "buster", "arts", "quick"],
      },
      advancedCardStrategy: {
        customRules: [{
          id: "rule-1",
          name: "成员规则",
          slots: [
            { memberId: "slot-a", slotIndex: 0, servantId: ARASH.id, isSupport: false, kind: "command", color: "buster" },
            { memberId: "slot-c", slotIndex: 2, servantId: MASH.id, isSupport: true, kind: "command", color: "arts" },
            { memberId: null, slotIndex: null, servantId: null, isSupport: false, kind: "any", color: "any" },
          ],
        }],
      },
    });

    const relocated = relocateBattleSceneMembers(scene, previousMembers, nextMembers);

    expect(relocated.turns[0].criticalStrategy?.memberPriority).toMatchObject([
      { memberId: "slot-a", slotIndex: 2, servantId: ARASH.id, isSupport: false },
      { memberId: "slot-c", slotIndex: 1, servantId: MASH.id, isSupport: true },
      { memberId: "slot-b", slotIndex: 0, servantId: MERLIN.id, isSupport: false },
    ]);
    expect(relocated.turns[0].advancedCardStrategy?.customRules[0].slots).toMatchObject([
      { memberId: "slot-a", slotIndex: 2, servantId: ARASH.id, isSupport: false },
      { memberId: "slot-c", slotIndex: 1, servantId: MASH.id, isSupport: true },
      { memberId: null, slotIndex: null, servantId: null },
    ]);
  });

  it("relocates advanced output, conditions, and rule attacks to the same member after team reorder", () => {
    const previousMembers = [
      { memberId: "slot-a", servant: ARASH, isSupport: false },
      { memberId: "slot-b", servant: MERLIN, isSupport: false },
      { memberId: "slot-c", servant: MASH, isSupport: true },
    ];
    const nextMembers = [
      { memberId: "slot-b", servant: MERLIN, isSupport: false },
      { memberId: "slot-c", servant: MASH, isSupport: true },
      { memberId: "slot-a", servant: ARASH, isSupport: false },
    ];

    const relocated = relocateAdvancedBattleSceneMembers(
      {
        id: "advanced_scene_1",
        mainOutput: {
          servant: "servant_1",
          outputType: "np",
          npCard: "auto",
        },
        commandConditions: [
          {
            slot: 0,
            servant: "servant_3",
            suit: "buster",
            minCritChance: null,
          },
        ],
        startupActions: [],
        turns: [{
          id: "turn-1",
          actions: [],
          attackMode: "grand",
          attackPriority: [{
            id: "hidden",
            card: "servant_3_arts",
            commandCodeId: 7,
            memberId: "slot-c",
          }],
        }],
        rules: [
          {
            id: "rule_1",
            npConditionGroups: [
              {
                id: "np_1",
                slots: [{ servant: "servant_1", ready: true }],
              },
            ],
            commandConditionGroups: [
              {
                id: "cmd_1",
                cards: [
                  {
                    slot: 0,
                    servant: "servant_3",
                    suit: "arts",
                    minCritChance: null,
                  },
                ],
              },
            ],
            actions: [{ type: "attack", id: "atk_1", card: "servant_3_np" }],
          },
        ],
      },
      previousMembers,
      nextMembers
    );

    expect(relocated.mainOutput).toMatchObject({
      servant: "servant_3",
      memberId: "slot-a",
      servantId: ARASH.id,
      isSupport: false,
    });
    expect(relocated.turns?.[0].attackPriority?.[0]).toMatchObject({
      card: "servant_2_arts", commandCodeId: 7, memberId: "slot-c",
      servantId: MASH.id, isSupport: true,
    });
    expect(relocated.commandConditions?.[0]).toMatchObject({
      servant: "servant_2",
      memberId: "slot-c",
      servantId: MASH.id,
      isSupport: true,
    });
    expect(relocated.rules[0].npConditionGroups[0].slots[0]).toMatchObject({
      servant: "servant_3",
      memberId: "slot-a",
      servantId: ARASH.id,
      isSupport: false,
    });
    expect(relocated.rules[0].commandConditionGroups[0].cards[0]).toMatchObject({
      servant: "servant_2",
      memberId: "slot-c",
      servantId: MASH.id,
      isSupport: true,
    });
    expect(relocated.rules[0].actions[0]).toMatchObject({
      card: "servant_2_np",
      memberId: "slot-c",
      servantId: MASH.id,
      isSupport: true,
    });
  });
});
