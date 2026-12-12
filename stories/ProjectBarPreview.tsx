import { useState } from "react";
import { fn } from "storybook/test";
import { ProjectBar } from "../src/features/projects/ProjectBar";
import { createInitialProjectSlots } from "../src/features/team/projectSlots";
import type { Project } from "../src/types/project";

const projects: Project[] = [
  "日常周回",
  "活动高难度副本 · 六加成换人队伍（前排双辅助）",
  "素材收集",
].map((name, i) => ({
  id: String(i), name, advancedMode: false, supportServantId: null,
  slots: createInitialProjectSlots(), repeatMission: false,
}));

const actions = {
  onCreateProject: fn(),
  onRenameProject: fn(),
  onDuplicateProject: fn(async () => {}),
  onDeleteProject: fn(),
  onCreateProjectGroup: fn(async () => {}),
  onRenameProjectGroup: fn(async () => {}),
  onDeleteProjectGroup: fn(async () => {}),
  onMoveProjectToGroup: fn(async () => {}),
  onReorderProjectGroups: fn(async () => {}),
  onReorderProjectsInGroup: fn(async () => {}),
  onOpenProjectSettings: fn(),
};

export function ProjectBarPreview({ longName = false, disabled = false }) {
  const [selected, setSelected] = useState(longName ? "1" : "0");
  return (
    <ProjectBar
      {...actions}
      projects={projects}
      projectCatalog={{
        schemaVersion: 1,
        groups: [{ id: "event", name: "活动", projectIds: ["1"] }],
        ungroupedProjectIds: ["0", "2"],
      }}
      activeProjectId={selected}
      headerStyle
      disabled={disabled}
      onProjectSelect={setSelected}
    />
  );
}
