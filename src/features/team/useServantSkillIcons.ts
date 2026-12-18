import { convertFileSrc, invoke } from "../../tauri";
import type { Servant } from "../../types/servant";
import { useServantSkillData, type SkillRequest } from "./useServantSkillData";

export type SkillEntry = { src: string | null; name: string };
export type SkillIcons = [SkillEntry, SkillEntry, SkillEntry];

type SkillIcon = { path: string | null; name: string };

async function loadIcons(request: SkillRequest): Promise<SkillIcons> {
  try {
    const icons = await invoke<[SkillIcon, SkillIcon, SkillIcon]>("get_skill_icon_paths", request);
    const entry = ({ path, name }: SkillIcon) => ({ src: path ? convertFileSrc(path) : null, name });
    return [entry(icons[0]), entry(icons[1]), entry(icons[2])];
  } catch {
    return [{ src: null, name: "" }, { src: null, name: "" }, { src: null, name: "" }];
  }
}

export function useServantSkillIcons(servants: (Servant | null)[]) {
  return useServantSkillData(servants, loadIcons);
}
