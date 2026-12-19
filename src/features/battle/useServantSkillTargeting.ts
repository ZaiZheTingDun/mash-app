import { useServantSkillData, type SkillRequest } from "../team/useServantSkillData";
import { invoke } from "../../tauri";
import { skillSlotIndex } from "./battleSceneModel";
import type { Servant } from "../../types/servant";

export type SkillTargetStatus = "needsTarget" | "noTarget" | "mixed" | "unknown";

export interface ServantSkillTargetingEntry {
  servantCollectionNo: number;
  skillId: number;
  skillNum: number;
  funcTargetTypes: ("ptOne" | "ptOneOther")[];
  targetingMode?: SkillTargetStatus;
}

async function loadTargeting(request: SkillRequest) {
  try {
    const entries = await invoke<ServantSkillTargetingEntry[]>("get_servant_skill_targeting", request);
    const statuses = new Map<number, SkillTargetStatus>([
      [1, "noTarget"],
      [2, "noTarget"],
      [3, "noTarget"],
    ]);
    for (const entry of entries) {
      if (entry.skillNum < 1 || entry.skillNum > 3) continue;
      statuses.set(
        entry.skillNum,
        entry.targetingMode ??
          (entry.funcTargetTypes.length > 0 ? "needsTarget" : "noTarget")
      );
    }
    return statuses;
  } catch {
    return null;
  }
}

export function useServantSkillTargeting(servants: (Servant | null)[]) {
  const targeting = useServantSkillData(servants, loadTargeting);

  const statusFor = (servant: Servant | null, skill: string): SkillTargetStatus => {
    if (!servant) return "unknown";
    const skillIndex = skillSlotIndex(skill);
    if (skillIndex < 0) return "unknown";
    const statuses = targeting[servant.variantKey];
    if (statuses === undefined || statuses === null) return "unknown";
    return statuses.get(skillIndex + 1) ?? "noTarget";
  };
  return Object.assign(statusFor, {
    isLoading: (servant: Servant | null) => Boolean(servant && targeting[servant.variantKey] === undefined),
  });
}
