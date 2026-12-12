import { invoke } from "../../tauri";
import type { RecentBattleProjects } from "../../types/appUiSettings";
import type { Project } from "../../types/project";

export function getRecentBattleProjects(projects: Project[] = []) {
  return invoke<RecentBattleProjects>("get_recent_battle_projects", {
    availableProjectIds: projects.map(({ id }) => id),
  });
}
