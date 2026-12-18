import { useServantSkillData, type SkillRequest } from "../team/useServantSkillData";
import { invoke } from "../../tauri";
import { skillSlotIndex } from "./battleSceneModel";
import type { SkillSelectionType } from "../../types/command";
import type { Servant } from "../../types/servant";

export interface ServantSkillSelectionOption {
  index: number;
  label: string;
}

export interface ServantSkillSelectionEntry {
  servantCollectionNo: number;
  skillId: number;
  skillNum: number;
  selectionType: SkillSelectionType;
  supplementaryTypes: SkillSelectionType[];
  options: ServantSkillSelectionOption[];
}

async function loadSelections(request: SkillRequest) {
  try {
    const entries = await invoke<ServantSkillSelectionEntry[]>("get_servant_skill_selection", request);
    const bySkillNum = new Map<number, ServantSkillSelectionEntry>();
    for (const entry of entries) {
      if (entry.skillNum >= 1 && entry.skillNum <= 3) {
        bySkillNum.set(entry.skillNum, entry);
      }
    }
    return bySkillNum;
  } catch {
    return null;
  }
}

export function useServantSkillSelections(servants: (Servant | null)[]) {
  const selections = useServantSkillData(servants, loadSelections);

  const selectionFor = (
    servant: Servant | null,
    skill: string | null | undefined
  ): ServantSkillSelectionEntry | null => {
    if (!servant) return null;
    const skillIndex = skillSlotIndex(skill);
    if (skillIndex < 0) return null;
    const bySkillNum = selections[servant.variantKey];
    if (!bySkillNum) return null;
    return bySkillNum.get(skillIndex + 1) ?? null;
  };
  return Object.assign(selectionFor, {
    isLoading: (servant: Servant | null) => Boolean(servant && selections[servant.variantKey] === undefined),
  });
}
