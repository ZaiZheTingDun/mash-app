import { useEffect, useMemo, useState } from "react";
import type { Project } from "../../types/project";
import { getRecentBattleProjects } from "./recentBattleProjects";

export function useRecentBattleProjects(open: boolean, projects: Project[]) {
  const [ids, setIds] = useState<string[] | null>(null);

  useEffect(() => {
    if (!open) return;

    let active = true;
    void getRecentBattleProjects(projects).then((result) => {
      if (active) setIds(result?.projectIds ?? []);
    }).catch((error) => {
      if (!active) return;
      setIds(null);
      console.warn("读取最近使用的队伍失败", error);
    });
    return () => {
      active = false;
      setIds(null);
    };
  }, [open, projects]);

  return useMemo(() => {
    if (!ids?.length) return [];
    const byId = new Map(projects.map((project) => [project.id, project]));
    return ids.flatMap((id) => byId.get(id) ?? []);
  }, [ids, projects]);
}
