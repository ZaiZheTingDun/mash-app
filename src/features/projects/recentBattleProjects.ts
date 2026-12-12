import { invoke } from "../../tauri";
import type { RecentBattleProjects } from "../../types/appUiSettings";
import type { Project } from "../../types/project";

// Keep rapid edits in order, even when the settings page is closed and reopened.
let pendingSave = Promise.resolve();

export function setRecentBattleProjectLimit(limit: number) {
  const save = pendingSave.then(() => invoke<number>("set_recent_battle_project_limit", { limit }));
  pendingSave = save.then(() => {}, () => {});
  return save;
}

export async function getRecentBattleProjects(projects: Project[] = []) {
  await pendingSave;
  return invoke<RecentBattleProjects>("get_recent_battle_projects", {
    availableProjectIds: projects.map(({ id }) => id),
  });
}
