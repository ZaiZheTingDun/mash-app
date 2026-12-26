import { createInitialProjectSlots } from "../src/features/team/projectSlots";
import type { AutofillBond, AutofillExclusion, AutofillPreview, AutofillSlot, BondBonus, PriorityMember } from "../src/types/bondAutofill";
import type { Project } from "../src/types/project";
import type { Servant } from "../src/types/servant";
import type { Server } from "../src/types/server";

// Collection number, names, class, rarity, Cost, captured rank, known cap.
const roster = [
  [2, "阿尔托莉雅·潘德拉贡", "アルトリア・ペンドラゴン", "Saber", 5, 16, 8, 10],
  [150, "梅林", "マーリン", "Caster", 5, 16, 10, 11],
  [284, "阿尔托莉雅·卡斯特", "アルトリア・キャスター", "Caster", 5, 0, 0, 0],
  [258, "陈宫", "陳宮", "Caster", 2, 4, 9, 10],
  [16, "阿拉什", "アーラシュ", "Archer", 1, 3, 15, 15],
  [17, "库·丘林", "クー・フーリン", "Lancer", 3, 7, 7, 10],
  [11, "卫宫", "エミヤ", "Archer", 4, 12, 9, 10],
  [316, "奥伯龙", "オベロン", "Pretender", 5, 16, 15, 15],
  [37, "诸葛孔明〔埃尔梅罗Ⅱ世〕", "諸葛孔明〔エルメロイⅡ世〕", "Caster", 5, 16, 14, 15],
  [215, "斯卡哈·斯卡蒂", "スカサハ＝スカディ", "Caster", 5, 16, 8, 10],
  [1, "玛修·基列莱特", "マシュ・キリエライト", "Shielder", 4, 0, 7, null],
] as const;
const stats = new Map<number, { cost: number; rank: number; cap: number | null }>(
  roster.map(([id, , , , , cost, rank, cap]) => [id, { cost, rank, cap }]),
);

export interface AutofillArgs {
  server?: Server;
  captureId?: string;
  servantId?: number;
  excluded?: boolean;
  rank?: number | null;
  confirmations?: { priorityMembers?: PriorityMember[]; forms?: Record<number, string> };
}

export function createAutofillMock(server: Server = "CN", grandSlots = false) {
  const servants: Servant[] = roster.map(([id, name, name_jp, cls, rarity]) => ({
    id, variantKey: id + ":1", name_cn: server === "CN" ? name : "", name_jp, name_en: "", class: cls, rarity,
  }));
  const fixed = grandSlots ? [2, 150, 284] : [2, 150, 284, 258];
  const project: Project = {
    id: "0", name: "日常周回", supportServantId: 284, repeatMission: false,
    apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
    slots: createInitialProjectSlots().map((slot, i) => {
      const craftEssenceId = [330, 1080, 910][i] ?? null;
      return {
        ...slot, servantId: i === 2 ? null : fixed[i] ?? null, ownedGrandMode: i === 0,
        emptyGrandMode: grandSlots && i >= fixed.length ? (i === 4 ? "grand" : "auto") : "normal",
        craftEssenceId, craftEssenceIds: craftEssenceId ? [craftEssenceId] : [],
      };
    }),
  };
  const excluded = new Set([316]);
  const edits = new Map<string, number>();
  const sources = ["recent", "older"].map((id, i) => ({
    id, server, capturedAt: i === 0 ? new Date(2026, 11, 25, 20, 36).getTime() : new Date(2026, 11, 24, 9, 20).getTime(),
  }));

  function listExclusions(): AutofillExclusion[] {
    return [...excluded].sort((a, b) => a - b).map(servantId => ({
      servantId, cost: stats.get(servantId)?.cost ?? null,
    }));
  }

  function preview({ captureId, confirmations }: AutofillArgs): AutofillPreview {
    const mash = server === "JP" || captureId === "older";
    const paladin = confirmations?.forms?.[1] === "1:3";
    const priority = confirmations?.priorityMembers ?? [];
    const bond = (id: number): AutofillBond => {
      const { rank: raw, cap } = stats.get(id)!;
      const captured = captureId === "older" ? raw - 1 : raw;
      const rank = edits.get(captureId + ":" + id) ?? captured;
      const state = cap == null || rank > cap ? "unknown" : rank === cap ? "capped" : "earning";
      return { captured, rank, cap, manual: rank !== captured, state };
    };
    // In the Grand sample Chen Gong is proposed for the first open slot.
    // Show a guidance provider for priorities and Mash in the alternate capture.
    const pool = mash ? [1, 37, 17, 11, 215, 16, 316] : [17, 11, 37, 215, 16, 316];
    if (grandSlots) pool.unshift(258);
    const cost = (id: number) => id === 1 && paladin ? 16 : stats.get(id)!.cost;
    const open = pool.filter(id => !excluded.has(id));
    const guidesTeam = (id: number) => (bond(id).rank ?? 0) >= 15;
    if (priority.some(p => bond(p.servantId).state === "earning")) {
      open.sort((a, b) => Number(guidesTeam(b)) - Number(guidesTeam(a)));
    }
    const team = fixed.concat(open.slice(0, project.slots.length - fixed.length));
    const beforeCost = grandSlots ? 56 : 60;
    const equippedGrand = grandSlots && team[4] != null;
    const guides = team.flatMap((id, slot) => slot !== 2 && guidesTeam(id) ? [slot] : []);
    const originalBonus = guides.filter(slot => slot < fixed.length).length * 2500;
    const slots = project.slots.map((slot, i): AutofillSlot => {
      const servantId = team[i] ?? null;
      const support = slot.type === "support";
      const addedGrand = grandSlots && i >= 4 && servantId != null;
      const addedCe = addedGrand && i === 4;
      const ceId = addedCe ? 1149 : slot.craftEssenceId ?? null;
      const progress = servantId && !support ? bond(servantId) : null;
      const earning = progress?.state === "earning";
      const bonuses: BondBonus[] = [
        { kind: "equipment", slot: 0, rate: 1000 }, { kind: "equipment", slot: 1, rate: 500 },
        { kind: "borrowed", ids: [910], rate: 1500 }, { kind: "rewardEquipment", slot: 0, id: 1121, rate: 500 },
        ...guides.map(slot => ({ kind: "guidance" as const, slot, rate: 2500 })),
        { kind: "startingSupport", rate: 400 },
      ];
      if (equippedGrand) bonuses.push(
        { kind: "equipment", slot: 4, rate: 500 }, { kind: "rewardEquipment", slot: 4, id: 910, rate: 500 },
      );
      if (i < 3) bonuses.push({ kind: "frontline", rate: 2000 });
      const position = i < 3 ? 124 : 104;
      return {
        id: slot.id, servantId, support, bond: progress,
        priority: priority.some(p => p.slotId === slot.id && p.servantId === servantId),
        variant: servantId ? servantId + (servantId === 1 && paladin ? ":3" : ":1") : null,
        ceId, mlb: ceId ? true : null, addedCe, addedGrand,
        grandNotice: grandSlots && i === 3 ? "抓包中的戴冠资料不完整" : null,
        addedMember: !!servantId && i >= fixed.length, note: null,
        reward: i === 0 ? { ceId: 1121, mlb: true, added: true }
          : addedCe ? { ceId: 910, mlb: true, added: true }
          : addedGrand ? { ceId: null, mlb: null, added: false } : undefined,
        before: earning && i < fixed.length ? (13000 + originalBonus) * position : 0,
        after: earning ? (13500 + (equippedGrand ? 1000 : 0) + guides.length * 2500) * position : 0,
        bonuses: earning ? bonuses : [],
      };
    });
    const sum = (rows: AutofillSlot[], key: "before" | "after") => rows.reduce((total, row) => total + row[key], 0);
    const selected = slots.filter(row => row.priority);
    return {
      previewId: "preview", beforeCost, cap: 112,
      afterCost: team.slice(fixed.length).reduce((total, id) => total + cost(id), beforeCost + (equippedGrand ? 12 : 0)),
      before: sum(slots, "before"), after: sum(slots, "after"), priorityCount: selected.length,
      priorityBefore: sum(selected, "before"), priorityAfter: sum(selected, "after"),
      slots, forms: [], tiers: [], rewardTiers: [], blockers: [], warnings: [],
    };
  }
  return { server, servants, project, sources, preview, listExclusions, excluded, edits };
}
