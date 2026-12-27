import { useState } from "react";
import { fn } from "storybook/test";
import { autofill, pickerCatalog } from "../.storybook/tauri";
import { ProjectSettingsDialog } from "../src/features/projects/ProjectSettingsDialog";
import { ProjectBar } from "../src/features/projects/ProjectBar";
import { createInitialProjectSlots } from "../src/features/team/projectSlots";
import type { Project } from "../src/types/project";

const sampleNames = [
  "极级种火 · 三回合", "宝物库 · 极级", "修炼场 · 剑", "修炼场 · 枪", "大神殿 · 羁绊", "冬木 · 骨",
  "活动周回 90++", "活动周回 90+", "剑阶", "术阶", "狂阶", "测试队伍",
];
const names = [
  "日常周回",
  "活动高难度副本 · 六加成换人队伍（前排双辅助）",
  "素材收集",
];
const makeProjects = (labels: string[]): Project[] => labels.map((name, i) => ({
  apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
  id: String(i), name, advancedMode: false, supportServantId: null,
  slots: createInitialProjectSlots(), repeatMission: false,
}));

const normalProjects = makeProjects(names);
const sampleProjects = makeProjects(sampleNames);
const sampleCatalog = {
  schemaVersion: 1 as const,
  groups: [
    { id: "daily", name: "日常周回", projectIds: ["0", "1", "2", "3", "4", "5"] },
    { id: "event", name: "活动", projectIds: ["6", "7"] },
    { id: "grand", name: "戴冠战", projectIds: ["8", "9", "10"] },
  ],
  ungroupedProjectIds: ["11"],
};

const actions = {
  onCreateProject: fn(),
  onFormationImported: fn(),
  onRenameProject: fn(),
  onDuplicateProject: fn(async () => {}),
  onDeleteProject: fn(),
  onCreateProjectGroup: fn(async () => {}),
  onRenameProjectGroup: fn(async () => {}),
  onDeleteProjectGroup: fn(async () => {}),
  onMoveProjectToGroup: fn(async () => {}),
  onReorderProjectGroups: fn(async () => {}),
  onReorderProjectsInGroup: fn(async () => {}),
};

export function ProjectBarPreview({ longName = false, disabled = false, sample = false, autofillSample = false }) {
  const projects = autofillSample ? [autofill.project, ...normalProjects.slice(1)] : sample ? sampleProjects : normalProjects;
  const [selected, setSelected] = useState(longName ? "1" : "0");
  const [settings, setSettings] = useState(false);
  return <>
    <ProjectBar
      {...actions}
      grandClassDefinitions={[
        { id: "saber", label: "剑阶冠位", servantClass: "Saber", roles: [], cardPriorityEnabled: true, autoOrderChangeRoles: [], validationMessage: "" },
      ]}
      onOpenProjectSettings={() => setSettings(true)}
      autofill={{
        server: autofill.server, assetRevision: 0, servants: autofill.servants, craftEssences: pickerCatalog,
        openCapture: fn(), applied: fn(),
      }}
      projects={projects}
      projectCatalog={sample ? sampleCatalog : {
        schemaVersion: 1,
        groups: [{ id: "event", name: "活动", projectIds: ["1"] }],
        ungroupedProjectIds: ["0", "2"],
      }}
      activeProjectId={selected}
      headerStyle
      disabled={disabled}
      onProjectSelect={setSelected}
    />
    <ProjectSettingsDialog open={settings} onOpenChange={setSettings}
      project={projects.find(p => p.id === selected) ?? null}
      onUpdateProject={fn(async () => {})} onSaveThreshold={fn(async () => {})} />
  </>;
}
