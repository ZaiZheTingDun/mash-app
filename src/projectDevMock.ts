// Browser preview only. Desktop edits and scene updates are owned by Rust.
import { relocateGrandServants, relocateGrandCardStrategySlots } from "./features/advanced/grandRuleSlots";
import { relocateBattleSceneMembers, relocateAdvancedBattleSceneMembers } from "./features/team/partyServants";
import {
  normalizeSupportGrandCraftEssenceIdLists, normalizeSupportGrandCraftEssenceMlbRequired,
} from "./features/team/supportSettingsModel";
import type { AdvancedBattleScene, BattleScene } from "./types/command";
import {
  DUPLICATE_OWNED_SERVANT, type CraftEssenceEndpoint, type FormationChange, type OwnedGrandSlotChange,
  type Project, type ProjectPatch, type ProjectSlot,
} from "./types/project";

type EditCommand = "patch_project" | "mutate_formation" | "delete_slot_servant" | "update_owned_grand_slot";
type SlotEdit = FormationChange | { type: "clearServant"; slotId: string };

interface PreviewStore {
  projects: Project[];
  battleScenesByProject: Map<string, BattleScene[]>;
  advancedBattleScenesByProject: Map<string, AdvancedBattleScene[]>;
  bondCeId: (servantId?: number | null) => number | undefined;
}

function patchProject(project: Project, { apRecoveryLimits, recognitionSettings, ...patch }: ProjectPatch) {
  Object.assign(project, patch);
  if (patch.repeatMode) {
    project.repeatMission = patch.repeatMode !== "single";
    if (patch.repeatMode !== "count") project.repeatCount = null;
  }
  if (apRecoveryLimits) {
    project.apRecoveryLimits = {
      gold: null, silver: null, bronze: null, copper: null, rainbow: null,
      ...project.apRecoveryLimits, ...apRecoveryLimits,
    };
  }
  if (recognitionSettings) {
    const values = { ...project.recognitionSettings, ...recognitionSettings };
    project.recognitionSettings = Object.fromEntries(Object.entries(values).filter(([, value]) => value != null));
  }
}

function updateGrand(project: Project, slotId: unknown, servantId: unknown, change: OwnedGrandSlotChange) {
  const slot = project.slots.find(item => item.id === slotId && item.type === "servant" && item.servantId === servantId);
  if (!slot) throw new Error("从者已更换，请重新打开编队设置");
  if (change.type === "mode") slot.ownedGrandMode = change.enabled;
  else if (change.type === "bondCraftEssence") slot.ownedGrandBondCraftEssenceId = change.craftEssenceId;
  else {
    if (slot.ownedGrandCraftEssenceId !== change.craftEssenceId) slot.ownedGrandCraftEssenceMlb = null;
    slot.ownedGrandCraftEssenceId = change.craftEssenceId;
  }
}

function setEquipment(slot: ProjectSlot, ids: number[]) {
  const previous = slot.craftEssenceId;
  slot.craftEssenceIds = [...new Set(ids)].slice(0, slot.type === "support" ? 10 : 1);
  slot.craftEssenceId = slot.craftEssenceIds[0] ?? null;
  slot.craftEssenceMultiSelect = slot.craftEssenceIds.length > 1;
  if (slot.craftEssenceId !== previous) delete slot.ownedCraftEssenceMlb;
}

function swapCraftEssences(project: Project, from: CraftEssenceEndpoint, to: CraftEssenceEndpoint) {
  const error = "礼装位置已变化，请重新拖动";
  const source = project.slots.find(slot => slot.id === from.slotId);
  const target = project.slots.find(slot => slot.id === to.slotId);
  if (!source || !target || source.type !== target.type ||
      (source === target && from.position === to.position) ||
      [from, to].some(end => end.position !== "first" && end.position !== "third")) {
    throw new Error(error);
  }
  if (source.type === "support") {
    if (source !== target || !project.supportGrandMode) throw new Error(error);
    const [first, bond, third] = normalizeSupportGrandCraftEssenceIdLists(
      project.supportGrandCraftEssenceIdLists, project.supportGrandCraftEssenceIds,
    );
    const [firstMlb, bondMlb, thirdMlb] = normalizeSupportGrandCraftEssenceMlbRequired(
      project.supportGrandCraftEssenceMlbRequired,
    );
    project.supportGrandCraftEssenceIdLists = [third, bond, first];
    project.supportGrandCraftEssenceIds = [third[0] ?? null, bond[0] ?? null, first[0] ?? null];
    project.supportGrandCraftEssenceMlbRequired = [thirdMlb, bondMlb, firstMlb];
    return;
  }

  function read(slot: ProjectSlot, position: CraftEssenceEndpoint["position"]) {
    if (position === "third") {
      if (!slot.ownedGrandMode) throw new Error(error);
      return { id: slot.ownedGrandCraftEssenceId, mlb: slot.ownedGrandCraftEssenceMlb };
    }
    const id = slot.craftEssenceId ?? slot.craftEssenceIds?.[0];
    if (slot.servantId == null && id == null) throw new Error(error);
    return { id, mlb: slot.ownedCraftEssenceMlb };
  }
  function write(slot: ProjectSlot, position: CraftEssenceEndpoint["position"], ce: ReturnType<typeof read>) {
    if (position === "third") {
      slot.ownedGrandCraftEssenceId = ce.id ?? null;
      slot.ownedGrandCraftEssenceMlb = ce.mlb ?? null;
    } else {
      setEquipment(slot, ce.id == null ? [] : [ce.id]);
      if (ce.mlb == null) delete slot.ownedCraftEssenceMlb;
      else slot.ownedCraftEssenceMlb = ce.mlb;
    }
  }
  const left = read(source, from.position);
  const right = read(target, to.position);
  write(source, from.position, right);
  write(target, to.position, left);
}

function applySlotEdit(project: Project, change: SlotEdit) {
  if (change.type === "swapCraftEssences") {
    return swapCraftEssences(project, change.from, change.to);
  }
  if (change.type === "reorder") {
    const remaining = new Map(project.slots.map(slot => [slot.id, slot]));
    const error = "编队位置已变化，请重新排列";
    if (change.slotIds.length !== project.slots.length) throw new Error(error);
    project.slots = change.slotIds.map(id => {
      const slot = remaining.get(id);
      if (!slot) throw new Error(error);
      remaining.delete(id);
      return slot;
    });
    return;
  }
  const slot = project.slots.find(item => item.id === change.slotId);
  if (!slot) throw new Error("槽位不存在");
  if (change.type === "setEmptyGrandMode") {
    if (slot.type !== "servant" || slot.servantId != null) throw new Error("位置已变化，请重新选择自有空槽");
    slot.emptyGrandMode = change.mode;
    return;
  }
  if (change.type === "setMlbRequired") {
    slot.craftEssenceMlbRequired = change.required;
    return;
  }
  if (change.type === "setBondLimitTarget") {
    if (slot.type !== "servant" || slot.servantId !== change.servantId) throw new Error("从者已更换，请重新设置梦火");
    slot.bondLimitTarget = change.target;
    return;
  }
  if (change.type === "setCraftEssences") {
    setEquipment(slot, change.craftEssenceIds);
    return;
  }
  if (change.type === "clearServant") {
    setEquipment(slot, []);
    slot.craftEssenceMlbRequired = true;
    if (slot.type === "support") {
      project.supportServantLevelMin = project.supportNoblePhantasmLevelMin = null;
      project.supportStarMapScoreMin = project.supportGrandStarMapScoreMin = null;
      project.supportSkillLevelMins = [null, null, null];
      project.supportAppendSkillLevelMins = [null, null, null, null, null];
      project.supportGrandMode = false;
      project.supportGrandCraftEssenceIds = [null, null, null];
      project.supportGrandCraftEssenceIdLists = [[], [], []];
      project.supportGrandCraftEssenceMlbRequired = [true, true, true];
      project.supportGrandBondCeMode = "any";
    }
  }
  const id = change.type === "setServant" ? change.servantId : null;
  const key = change.type === "setServant" ? change.servantVariantKey : null;
  if (slot.type === "support") {
    project.supportServantId = id;
    project.supportServantVariantKey = key;
  } else {
    if (slot.servantId !== id) {
      if (id != null && project.slots.some(other =>
        other.type === "servant" && other.id !== slot.id && other.servantId === id
      )) {
        throw DUPLICATE_OWNED_SERVANT;
      }
      slot.ownedGrandMode = slot.servantId == null && id != null && slot.emptyGrandMode === "grand";
      delete slot.emptyGrandMode;
      slot.bondLimitTarget = null;
      slot.ownedGrandBondCraftEssenceId = slot.ownedGrandCraftEssenceId = null;
      slot.ownedGrandCraftEssenceMlb = null;
    }
    slot.servantId = id;
    slot.servantVariantKey = key;
  }
}

// Use raw IDs even if the current preview catalog cannot display the member.
function identities(project: Project) {
  return project.slots.map(({ id, type, servantId }) => {
    const isSupport = type === "support";
    const actor = isSupport ? project.supportServantId : servantId;
    return { id, type, memberId: id, isSupport, servant: actor == null ? null : { id: actor } };
  });
}

function relocate(previous: Project, project: Project, store: PreviewStore) {
  const oldMembers = identities(previous);
  const members = identities(project);
  const support = project.supportServantId;
  const grand = project.grandServants?.map(config => ({
    ...config, memberId: config.memberId ?? previous.slots[config.slotIndex]?.id,
  }));
  project.grandServants = relocateGrandServants(grand, members, support);
  project.grandCardStrategy = relocateGrandCardStrategySlots(project.grandCardStrategy, members, support);
  const normal = store.battleScenesByProject.get(project.id)?.map(scene =>
    relocateBattleSceneMembers(scene, oldMembers, members));
  const advanced = store.advancedBattleScenesByProject.get(project.id)?.map(scene => {
    const moved = relocateAdvancedBattleSceneMembers(scene, oldMembers, members);
    return { ...moved, turns: moved.turns?.map(turn => ({
      ...turn, grandCardStrategy: relocateGrandCardStrategySlots(turn.grandCardStrategy, members, support),
    })) };
  });
  if (normal) store.battleScenesByProject.set(project.id, normal);
  if (advanced) store.advancedBattleScenesByProject.set(project.id, advanced);
}

export function editPreviewProject(cmd: EditCommand, args: Record<string, unknown>, store: PreviewStore) {
  const index = store.projects.findIndex(item => item.id === args.projectId);
  if (index < 0) throw new Error("队伍不存在");
  const previous = store.projects[index];
  const project = structuredClone(previous);
  if (cmd === "patch_project") {
    patchProject(project, args.patch as ProjectPatch);
  } else if (cmd === "update_owned_grand_slot") {
    updateGrand(project, args.slotId, args.servantId, args.change as OwnedGrandSlotChange);
  } else {
    const change: SlotEdit = cmd === "delete_slot_servant"
      ? { type: "clearServant", slotId: String(args.slotId) }
      : args.change as FormationChange;
    applySlotEdit(project, change);
    if (change.type === "reorder" || change.type === "setServant" || change.type === "clearServant") {
      relocate(previous, project, store);
    }
  }
  const bond = project.supportGrandCraftEssenceIds?.[1];
  if (bond != null && (previous.supportServantId !== project.supportServantId ||
      previous.supportGrandCraftEssenceIds?.[1] !== bond) && bond !== store.bondCeId(project.supportServantId)) {
    project.supportGrandCraftEssenceIds![1] = null;
    if (project.supportGrandCraftEssenceIdLists) project.supportGrandCraftEssenceIdLists[1] = [];
    project.supportGrandBondCeMode = "any";
  }
  store.projects[index] = project;
  return structuredClone(cmd === "delete_slot_servant" ? { project } : project);
}
