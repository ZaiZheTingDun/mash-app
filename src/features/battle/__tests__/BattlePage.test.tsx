import { describe, expect, it, vi } from "vitest";
import { act, screen, waitFor, within } from "@testing-library/react";
import { Theme } from "@radix-ui/themes";
import { invokeDevMock } from "../../../devMock";
import { SettingsDataManagementPage } from "../../settings/SettingsDataManagementPage";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { BattlePage } from "../BattlePage";
import type { Project, RunSettingsPatch } from "../../../types/project";
import { usePendingRunSettings } from "../usePendingRunSettings";
import type { GrandClassDefinition } from "../../../types/project";
import { listen, type Event } from "@tauri-apps/api/event";
import { useWindowTasks, WindowTasks } from "../../status/useWindowTasks";
import { battleSnapshot } from "../../../test/battleRun";
import type { AutomationControlPhase, AutomationControlSnapshot, SetAutomationRunPausedRequest } from "../../../types/automationControl";
import type { BattleRunSnapshot } from "../../../types/battleRunStatus";

const GRAND_CLASS_DEFINITIONS: GrandClassDefinition[] = [
  {
    id: "saber", label: "剑阶冠位", servantClass: "Saber",
    roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }],
    cardPriorityEnabled: true, autoOrderChangeRoles: ["main"], validationMessage: "戴冠战需要选择 1 到 2 名冠位从者",
  },
  {
    id: "lancer", label: "枪阶冠位", servantClass: "Lancer",
    roles: [{ role: "single", label: "单体", required: true }, { role: "aoe", label: "光炮", required: true }],
    cardPriorityEnabled: false, autoOrderChangeRoles: ["single", "aoe"], validationMessage: "枪阶戴冠战需要分别选择单体和光炮从者",
  },
  {
    id: "berserker", label: "狂阶冠位", servantClass: "Berserker",
    roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }],
    cardPriorityEnabled: true, autoOrderChangeRoles: ["main"], validationMessage: "戴冠战需要选择 1 到 2 名冠位从者",
  },
];
import type { Servant } from "../../../types/servant";

const SABER: Servant = {
  id: 1,
  variantKey: "1",
  name_cn: "剑阶甲",
  name_jp: "剑阶甲",
  name_en: "Saber A",
  class: "Saber",
  rarity: 5,
};

const BERSERKER: Servant = {
  id: 2,
  variantKey: "2",
  name_cn: "狂阶乙",
  name_jp: "狂阶乙",
  name_en: "Berserker B",
  class: "Berserker",
  rarity: 5,
};

const CASTER: Servant = {
  id: 3,
  variantKey: "3",
  name_cn: "术阶丙",
  name_jp: "术阶丙",
  name_en: "Caster C",
  class: "Caster",
  rarity: 5,
};

const PROJECT: Project = {
  apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
  id: "project-1",
  name: "project 1",
  supportServantId: null,
  supportServantVariantKey: null,
  repeatMission: false,
  repeatMode: "single",
  repeatCount: null,
  apRecoveryItems: [],
  slots: [
    { id: "slot-0", type: "servant", servantId: null },
    { id: "slot-1", type: "servant", servantId: null },
    { id: "slot-2", type: "support", servantId: null, craftEssenceId: 1485 },
    { id: "slot-3", type: "servant", servantId: null },
    { id: "slot-4", type: "servant", servantId: null },
    { id: "slot-5", type: "servant", servantId: null },
  ],
};

function mockProjectCommands() {
  vi.mocked(invoke).mockResolvedValue(null);
}

function latestStartRequest() {
  return vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "start_automation").pop()?.[1];
}

function mockBattleControl() {
  let runNumber = 0;
  const run = () => ({ kind: "battle", runId: `battle-${runNumber}` } as const);
  let snapshot: AutomationControlSnapshot = { revision: 0, active: null };
  let accept!: (withControl: boolean) => void;
  function update(phase: AutomationControlPhase) {
    snapshot = {
      revision: snapshot.revision + 1,
      active: { ...run(), phase, device: "available", manualPause: phase === "pausing" || phase === "paused" },
    };
    return snapshot;
  }
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === "get_automation_control") return snapshot;
    if (cmd === "start_automation") return new Promise<string>(resolve => {
      accept = withControl => {
        runNumber += 1;
        if (withControl) update("starting");
        resolve(run().runId);
      };
    });
    if (cmd === "set_automation_run_paused") {
      return update((args as SetAutomationRunPausedRequest).paused ? "pausing" : "running");
    }
    return null;
  });
  return {
    get run() { return run(); },
    accept: (withControl = true) => act(async () => accept(withControl)),
    emit: (phase?: AutomationControlPhase) => act(() => {
      const payload = phase ? update(phase) : snapshot;
      for (const [event, handler] of vi.mocked(listen).mock.calls) {
        if (event === "automation-control-changed") handler({ event, id: 1, payload });
      }
    }),
  };
}

function holdSaves() {
  const saves: Array<(error?: string) => void> = [];
  vi.mocked(invoke).mockImplementation((cmd) => cmd === "patch_project"
    ? new Promise<void>((resolve, reject) => {
        saves.push((error) => error ? reject(error) : resolve());
      })
    : Promise.resolve(null));
  return (error?: string) => act(async () => { saves.shift()!(error); });
}

function renderBattlePage(
  initialProject: Project,
  servants: Servant[] = [SABER, BERSERKER, CASTER],
  initialRun: BattleRunSnapshot | null = null,
  appearance: "light" | "dark" = "light",
  otherTeams: Project[] = [],
) {
  const callbacks = {
    onCreateProject: vi.fn(),
    onRenameProject: vi.fn(),
    onDuplicateProject: vi.fn(),
    onDeleteProject: vi.fn(),
    onCreateProjectGroup: vi.fn(async () => {}),
    onRenameProjectGroup: vi.fn(async () => {}),
    onDeleteProjectGroup: vi.fn(async () => {}),
    onMoveProjectToGroup: vi.fn(async () => {}),
    onReorderProjectGroups: vi.fn(async () => {}),
    onReorderProjectsInGroup: vi.fn(async () => {}),
    onOpenProjectSettings: vi.fn(),
    onBack: vi.fn(),
    onAutomationStart: vi.fn(),
    onLogEntry: vi.fn(),
  };

  let run = initialRun;
  let revision = initialRun?.battleRevision ?? 0;
  let publish: (event: Event<BattleRunSnapshot>) => void;
  vi.mocked(listen).mockImplementation(async (name, callback) => {
    if (name === "automation-status") publish = callback as typeof publish;
    return () => {};
  });
  const commands = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === "get_automation_status") return run ?? { runId: null, status: "idle", battleRevision: 0 };
    const result = await commands(command, args);
    if (command !== "start_automation") return result;
    const { overrides } = args as { overrides: RunSettingsPatch };
    run = battleSnapshot({
      runId: typeof result === "string" ? result : `test-${revision}`,
      battleRevision: ++revision,
      maxRuns: overrides.repeatMode === "count" ? overrides.repeatCount : null,
    });
    publish({ event: "automation-status", id: 1, payload: run });
    return run.runId;
  });
  const finishRun = (phase: "paused" | "stopped" | "finished" | "error" = "stopped") => {
    if (!run) throw new Error("Missing registered battle");
    run = {
      ...run, battleRevision: ++revision, status: phase === "stopped" ? "idle" : phase,
      endedAtMs: phase === "paused" ? null : Date.now(),
    };
    publish({ event: "automation-status", id: 1, payload: run });
  };
  let refreshProjects: (projects: Project[]) => void;
  function Harness() {
    const tasks = useWindowTasks(callbacks.onLogEntry, { onStart: callbacks.onAutomationStart });
    const [projects, setProjects] = useState<Project[]>([initialProject, ...otherTeams]);
    useEffect(() => {
      refreshProjects = setProjects;
    }, []);
    const [activeProjectId, setActiveProjectId] = useState<string | null>(initialProject.id);
    const handleUpdateProject = async (projectId: string, patch: RunSettingsPatch) => {
      await invoke("patch_project", { projectId, patch });
      setProjects((prev) => prev.map((item) => item.id === projectId ? {
        ...item, ...patch, apRecoveryLimits: { ...item.apRecoveryLimits, ...patch.apRecoveryLimits },
      } : item));
    };
    const { runProjects, updateRunSettings, runSettingsSaveError } =
      usePendingRunSettings(projects, handleUpdateProject, activeProjectId);

    return (
      <WindowTasks.Provider value={tasks}>
        <BattlePage
          projects={runProjects}
          projectCatalog={{
            schemaVersion: 1,
            groups: [],
            ungroupedProjectIds: projects.map((project) => project.id),
          }}
          grandClassDefinitions={GRAND_CLASS_DEFINITIONS}
          servants={servants}
          activeProjectId={activeProjectId}
          onProjectSelect={setActiveProjectId}
          onCreateProject={callbacks.onCreateProject}
          onRenameProject={callbacks.onRenameProject}
          onDuplicateProject={callbacks.onDuplicateProject}
          onDeleteProject={callbacks.onDeleteProject}
          onCreateProjectGroup={callbacks.onCreateProjectGroup}
          onRenameProjectGroup={callbacks.onRenameProjectGroup}
          onDeleteProjectGroup={callbacks.onDeleteProjectGroup}
          onMoveProjectToGroup={callbacks.onMoveProjectToGroup}
          onReorderProjectGroups={callbacks.onReorderProjectGroups}
          onReorderProjectsInGroup={callbacks.onReorderProjectsInGroup}
          onOpenProjectSettings={callbacks.onOpenProjectSettings}
          onUpdateProject={updateRunSettings}
          runSettingsSaveError={runSettingsSaveError}
          onBack={callbacks.onBack}
          onLogEntry={callbacks.onLogEntry}
        />
      </WindowTasks.Provider>
    );
  }

  renderWithTheme(appearance === "dark" ? <Theme appearance="dark"><Harness /></Theme> : <Harness />);
  return {
    ...callbacks,
    finishRun,
    refreshProjects: (projects: Project[]) => refreshProjects(projects),
  };
}

describe("BattlePage", () => {
  it("moves an unchecked quartz to the front without changing selection or limits", async () => {
    mockProjectCommands();
    const user = userEvent.setup();
    renderBattlePage({ ...PROJECT, apRecoveryItems: ["gold"], apRecoveryLimits: { gold: 2 } });
    const quartz = screen.getByRole("checkbox", { name: /圣晶石/ });
    quartz.focus();
    await user.keyboard("{ArrowLeft>4/}");
    expect(screen.getAllByRole("checkbox")[0]).toBe(quartz);
    expect(quartz).toHaveFocus();
    expect(quartz).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: /黄金果实/ })).toBeChecked();
    expect(screen.getByRole("spinbutton", { name: "黄金果实使用数量" })).toHaveValue(2);
    const edits = vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "patch_project");
    expect(edits).toHaveLength(4);
    expect(edits[3][1]).toEqual({
      projectId: PROJECT.id,
      patch: { apRecoveryOrder: ["rainbow", "gold", "silver", "bronze", "copper"] },
    });
    await user.keyboard("{ArrowLeft} ");
    expect(quartz).toBeChecked();
    expect(invoke).toHaveBeenLastCalledWith("patch_project", {
      projectId: PROJECT.id, patch: { apRecoveryItems: ["gold", "rainbow"] },
    });
  });

  it("uses the current order immediately and skips confirmation for unchecked quartz", async () => {
    const user = userEvent.setup();
    const saveNext = holdSaves();
    renderBattlePage({
      ...PROJECT, apRecoveryOrder: ["gold", "rainbow", "bronze", "copper", "silver"],
      apRecoveryItems: ["bronze", "gold"],
    });
    screen.getByRole("checkbox", { name: /黄金果实/ }).focus();
    await user.keyboard("{ArrowRight>2/}");
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    expect(latestStartRequest()).toEqual({
      projectId: PROJECT.id,
      overrides: expect.objectContaining({
        apRecoveryOrder: ["rainbow", "bronze", "gold", "copper", "silver"],
        apRecoveryItems: ["bronze", "gold"],
      }),
    });
    await saveNext();
    await saveNext();
  });

  it.each(["取消", "确认开始"])("keeps a failed reorder while confirming quartz and allows retry (%s)", async action => {
    const user = userEvent.setup();
    const saveNext = holdSaves();
    renderBattlePage({
      ...PROJECT, apRecoveryOrder: ["gold", "rainbow", "bronze", "copper", "silver"],
      apRecoveryItems: ["gold", "rainbow"], apRecoveryLimits: { rainbow: 1 },
    });
    const apRecoveryOrder = ["rainbow", "gold", "bronze", "copper", "silver"];
    screen.getByRole("checkbox", { name: /圣晶石/ }).focus();
    await user.keyboard("{ArrowLeft}");
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    await saveNext("顺序写入失败");
    const dialog = within(screen.getByRole("alertdialog"));
    expect(dialog.getByRole("alert")).toHaveTextContent("顺序写入失败");
    await user.click(dialog.getByRole("button", { name: action }));
    if (action === "取消") {
      expect(invoke).not.toHaveBeenCalledWith("start_automation", expect.anything());
      await user.click(screen.getByRole("button", { name: "增加圣晶石使用数量" }));
      await saveNext();
    } else {
      expect(invoke).toHaveBeenCalledWith("start_automation", {
        projectId: PROJECT.id,
        overrides: expect.objectContaining({ apRecoveryOrder, apRecoveryLimits: { rainbow: 1 } }),
      });
    }
    expect(screen.getAllByRole("checkbox")[0]).toHaveAccessibleName(/圣晶石/);
    await user.click(screen.getByRole("button", { name: "重试保存" }));
    expect(invoke).toHaveBeenLastCalledWith("patch_project", {
      projectId: PROJECT.id, patch: { apRecoveryOrder },
    });
    await saveNext();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("keeps the gold limit when count is changed before either save returns", async () => {
    const user = userEvent.setup();
    const saveNext = holdSaves();
    const { finishRun } = renderBattlePage({
      ...PROJECT, repeatMode: "count", repeatCount: 2, apRecoveryItems: ["gold"],
    });

    await user.click(screen.getByRole("button", { name: "黄金果实当前无限使用，点击设置数量" }));
    await user.click(screen.getByRole("button", { name: "增加重复次数" }));
    expect(screen.getByRole("spinbutton", { name: "黄金果实使用数量" })).toHaveValue(1);
    expect(screen.getByRole("spinbutton", { name: "重复次数" })).toHaveValue(3);
    const start = async () => {
      await user.click(screen.getByRole("button", { name: "开始任务" }));
      expect(latestStartRequest()).toEqual({
        projectId: PROJECT.id,
        overrides: { repeatMode: "count", repeatCount: 3, apRecoveryOrder: PROJECT.apRecoveryOrder, apRecoveryItems: ["gold"], apRecoveryLimits: { gold: 1 } },
      });
    };
    await start();
    await saveNext();
    await saveNext();
    act(() => finishRun());
    await start();
  });

  it("keeps the pending count when gold is selected before saving", async () => {
    const user = userEvent.setup();
    const saveNext = holdSaves();
    renderBattlePage({ ...PROJECT, repeatMode: "count", repeatCount: 2 });
    await user.click(screen.getByRole("button", { name: "增加重复次数" }));
    await user.click(screen.getByRole("checkbox", { name: /黄金果实/ }));
    expect(screen.getByRole("spinbutton", { name: "重复次数" })).toHaveValue(3);
    expect(screen.getByRole("checkbox", { name: /黄金果实/ })).toBeChecked();
    await saveNext();
    await saveNext();
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    expect(latestStartRequest()).toEqual({
      projectId: PROJECT.id,
      overrides: expect.objectContaining({ repeatCount: 3, apRecoveryItems: ["gold"] }),
    });
  });

  it.each(["标题", "单选控件"])("commits count mode exactly once through %s", async (entry) => {
    const user = userEvent.setup();
    mockProjectCommands();
    renderBattlePage(PROJECT);
    await user.click(entry === "标题" ? screen.getByText("设置次数") : screen.getByRole("radio", { name: /设置次数/ }));
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "patch_project")).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "增加重复次数" }));
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "patch_project")).toHaveLength(2);
    expect(screen.getByRole("spinbutton", { name: "重复次数" })).toHaveValue(2);
  });

  it.each(["light", "dark"] as const)("reopens the picker after a battle and applies the saved limit in %s mode", async (appearance) => {
    const user = userEvent.setup();
    const project = await invokeDevMock<Project>("create_project", { name: "最近出战测试" });
    await vi.mocked(invoke).withImplementation(
      async (command, args) => invokeDevMock(command, args as Record<string, unknown>),
      async () => {
        const page = renderBattlePage(project, [], null, appearance);
        const open = () => user.click(screen.getByRole("button", { name: /最近出战测试/ }));
        await open();
        expect(screen.queryByText("最近使用")).toBeNull();
        await user.keyboard("{Escape}");
        await user.click(screen.getByRole("button", { name: "开始任务" }));
        await act(async () => {
          await invokeDevMock("stop_automation");
          page.finishRun("finished");
        });
        await open();
        const recent = await screen.findByRole("group", { name: "最近使用" });
        await user.click(within(recent).getByText(project.name));

        for (const limit of ["0", "5"]) {
          const settings = renderWithTheme(<Theme appearance={appearance}><SettingsDataManagementPage /></Theme>);
          const input = await screen.findByRole("spinbutton", { name: "最近使用的队伍数量" });
          await user.clear(input);
          await user.type(input, limit);
          expect(await screen.findByText("已自动保存")).toBeInTheDocument();
          settings.unmount();
          await open();
          if (limit === "0") expect(screen.queryByText("最近使用")).toBeNull();
          else expect(await screen.findByRole("group", { name: "最近使用" })).toHaveTextContent(project.name);
          await user.keyboard("{Escape}");
        }
      },
    );
    await invokeDevMock("delete_project", { id: project.id });
  });

  it("explains AP recovery limits from the heading help icon", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    renderBattlePage(PROJECT);

    await user.hover(await screen.findByRole("button", { name: "行动力恢复说明" }));

    expect(await screen.findByRole("tooltip")).toHaveTextContent(
      "某种道具达到上限后会继续尝试其他已选道具"
    );
  });

  it("passes the selected apples and repeat count without rebuilding the saved team", async () => {
    const user = userEvent.setup();
    const project = {
      ...PROJECT,
      repeatMission: true,
      repeatMode: "count",
      repeatCount: 100,
      apRecoveryItems: ["rainbow", "copper", "gold"],
      apRecoveryLimits: { rainbow: 3, copper: null, gold: 2 },
    } satisfies Project;
    mockProjectCommands();
    renderBattlePage(project);

    await user.click(await screen.findByRole("button", { name: "开始任务" }));
    await user.click(screen.getByRole("button", { name: "确认开始" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("start_automation", {
        projectId: PROJECT.id,
        overrides: {
          repeatMode: "count",
          repeatCount: 100,
          apRecoveryOrder: PROJECT.apRecoveryOrder, apRecoveryItems: project.apRecoveryItems,
          apRecoveryLimits: project.apRecoveryLimits,
        },
      });
    });
  });

  it("requests the shared operation log after start", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    const callbacks = renderBattlePage(PROJECT);

    await user.click(await screen.findByRole("button", { name: "开始任务" }));

    expect(callbacks.onAutomationStart).toHaveBeenCalledTimes(1);
  });

  it("recovers the start button when shared status reports a startup error", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    const { finishRun } = renderBattlePage(PROJECT);

    await user.click(await screen.findByRole("button", { name: "开始任务" }));
    expect(screen.getByRole("button", { name: "停止任务" })).toBeEnabled();

    act(() => finishRun("error"));

    expect(screen.getByRole("button", { name: "开始任务" })).toBeEnabled();
  });

  it("blocks grand battle start until at least one grand servant is selected", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    const callbacks = renderBattlePage({
      ...PROJECT,
      advancedMode: true,
      grandServants: [],
    });

    await user.click(await screen.findByRole("button", { name: "开始任务" }));

    expect(screen.getByText("无法开始战斗")).toBeInTheDocument();
    expect(screen.getByText("戴冠战需要选择 1 到 2 名冠位从者")).toBeInTheDocument();
    expect(callbacks.onAutomationStart).not.toHaveBeenCalled();
    expect(vi.mocked(invoke).mock.calls.some(([cmd]) => cmd === "start_automation")).toBe(false);
  });

  it("requires both single and aoe roles before starting a lancer grand battle", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    const callbacks = renderBattlePage({
      ...PROJECT,
      advancedMode: true,
      grandClass: "lancer",
      grandServants: [
        { slotIndex: 0, npCard: "auto", priority: "damage", lancerRole: "single" },
      ],
    });

    await user.click(await screen.findByRole("button", { name: "开始任务" }));

    expect(screen.getByText("枪阶戴冠战需要分别选择单体和光炮从者")).toBeInTheDocument();
    expect(callbacks.onAutomationStart).not.toHaveBeenCalled();
  });

  it("defaults legacy grand battle projects to saber without blocking other classes", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    renderBattlePage({
      ...PROJECT,
      advancedMode: true,
      grandServants: [{ slotIndex: 0, npCard: "auto", priority: "damage" }],
      slots: [
        { id: "slot-0", type: "servant", servantId: CASTER.id },
        { id: "slot-1", type: "servant", servantId: null },
        { id: "slot-2", type: "support", servantId: null },
        { id: "slot-3", type: "servant", servantId: null },
        { id: "slot-4", type: "servant", servantId: null },
        { id: "slot-5", type: "servant", servantId: null },
      ],
    });

    await user.click(await screen.findByRole("button", { name: "开始任务" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("start_automation", {
        projectId: PROJECT.id,
        overrides: expect.objectContaining({ repeatMode: "single" }),
      });
    });
  });

  it("starts berserker grand battle even when a grand servant slot is not berserker", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    renderBattlePage({
      ...PROJECT,
      advancedMode: true,
      grandClass: "berserker",
      grandServants: [{ slotIndex: 0, npCard: "auto", priority: "damage" }],
      slots: [
        { id: "slot-0", type: "servant", servantId: SABER.id },
        { id: "slot-1", type: "servant", servantId: null },
        { id: "slot-2", type: "support", servantId: null },
        { id: "slot-3", type: "servant", servantId: null },
        { id: "slot-4", type: "servant", servantId: null },
        { id: "slot-5", type: "servant", servantId: null },
      ],
    });

    await user.click(await screen.findByRole("button", { name: "开始任务" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("start_automation", {
        projectId: PROJECT.id,
        overrides: expect.objectContaining({ repeatMode: "single" }),
      });
    });
  });

  it("starts berserker grand battle when all selected servants match", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    renderBattlePage({
      ...PROJECT,
      advancedMode: true,
      grandClass: "berserker",
      supportServantId: BERSERKER.id,
      grandServants: [{ slotIndex: 0, npCard: "auto", priority: "damage" }],
      slots: [
        { id: "slot-0", type: "servant", servantId: BERSERKER.id },
        { id: "slot-1", type: "servant", servantId: null },
        { id: "slot-2", type: "support", servantId: null },
        { id: "slot-3", type: "servant", servantId: null },
        { id: "slot-4", type: "servant", servantId: null },
        { id: "slot-5", type: "servant", servantId: null },
      ],
    });

    await user.click(await screen.findByRole("button", { name: "开始任务" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("start_automation", {
        projectId: PROJECT.id,
        overrides: expect.objectContaining({ repeatMode: "single" }),
      });
    });
  });

  it("persists count mode and repeat count from the inline stepper", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    renderBattlePage({
      ...PROJECT,
      repeatMission: true,
      repeatMode: "count",
      repeatCount: 11,
    });

    await user.click(await screen.findByRole("button", { name: "增加重复次数" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("patch_project", {
        projectId: PROJECT.id,
        patch: expect.objectContaining({
          repeatMode: "count",
          repeatCount: 12,
        }),
      });
    });
  });

  it("shows run progress in the count control and footer while running", async () => {
    mockProjectCommands();
    renderBattlePage(
      {
        ...PROJECT,
        repeatMission: true,
        repeatMode: "count",
        repeatCount: 10,
      },
      [SABER, BERSERKER, CASTER],
      battleSnapshot({
        status: "running",
        startedAtMs: 0,
        endedAtMs: null,
        lastCompletedAtMs: 1_000,
        completedRuns: 1,
        maxRuns: 10,
        apRecoveryUsage: { gold: 0, silver: 0, bronze: 0, copper: 0, rainbow: 0 },
      }),
    );

    expect(await screen.findByText("1/10")).toBeInTheDocument();
    expect(screen.queryByRole("spinbutton", { name: "重复次数" })).not.toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: /圣晶石/ })).toBeDisabled();
    expect(screen.queryByRole("button", { name: "开始任务" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "停止任务" })).toBeEnabled();
  });

  it("removes the standalone advanced settings entry", () => {
    mockProjectCommands();
    renderBattlePage(PROJECT);
    expect(screen.queryByRole("button", { name: "高级设置" })).not.toBeInTheDocument();
  });

  it("saves saint quartz on switch toggle and warns before start", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    renderBattlePage(PROJECT);

    await user.click(await screen.findByRole("checkbox", { name: /圣晶石/ }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("patch_project", {
        projectId: PROJECT.id,
        patch: expect.objectContaining({
          apRecoveryItems: ["rainbow"],
        }),
      });
    });

    await user.click(screen.getByRole("button", { name: "开始任务" }));

    expect(screen.getByText("确认开始任务")).toBeInTheDocument();
    expect(vi.mocked(invoke).mock.calls.some(([cmd]) => cmd === "start_automation")).toBe(false);

    await user.click(screen.getByRole("button", { name: "取消" }));
    expect(invoke).not.toHaveBeenCalledWith("start_automation", expect.anything());
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    await user.click(screen.getByRole("button", { name: "确认开始" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("start_automation", {
        projectId: PROJECT.id,
        overrides: expect.objectContaining({
          apRecoveryItems: ["rainbow"],
        }),
      });
    });
  });

  it.each(["light", "dark"] as const)("keeps the quartz cap when saving fails during confirmation in %s mode", async (appearance) => {
    const user = userEvent.setup();
    const saveNext = holdSaves();
    renderBattlePage({
      ...PROJECT, repeatMode: "infinite", repeatMission: true, apRecoveryItems: ["rainbow"],
      apRecoveryLimits: { rainbow: null },
    }, [], null, appearance);

    await user.click(screen.getByRole("button", { name: "圣晶石当前无限使用，点击设置数量" }));
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    await saveNext("替换项目失败");
    const dialog = within(screen.getByRole("alertdialog"));
    expect(dialog.getByRole("alert")).toHaveTextContent("替换项目失败");
    expect(invoke).not.toHaveBeenCalledWith("start_automation", expect.anything());
    await user.click(dialog.getByRole("button", { name: "确认开始" }));
    expect(invoke).toHaveBeenCalledWith("start_automation", {
      projectId: PROJECT.id,
      overrides: {
        repeatMode: "infinite", repeatCount: null, apRecoveryOrder: PROJECT.apRecoveryOrder, apRecoveryItems: ["rainbow"],
        apRecoveryLimits: { rainbow: 1 },
      },
    });
    expect(screen.getByRole("alert")).toHaveTextContent("替换项目失败");
    await user.click(screen.getByRole("button", { name: "重试保存" }));
    expect(invoke).toHaveBeenLastCalledWith("patch_project", {
      projectId: PROJECT.id, patch: { apRecoveryLimits: { rainbow: 1 } },
    });
    await saveNext();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("spinbutton", { name: "圣晶石使用数量" })).toHaveValue(1);
    expect(screen.getByRole("button", { name: "停止任务" })).toBeEnabled();
  });

  it("uses the settings shown when opening quartz confirmation even after a project refresh", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    const project: Project = {
      ...PROJECT, repeatMode: "count", repeatCount: 3, apRecoveryItems: ["rainbow"],
      apRecoveryLimits: { rainbow: 1 },
    };
    const page = renderBattlePage(project);
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    act(() => page.refreshProjects([{ ...project, repeatCount: 10, apRecoveryLimits: { rainbow: null } }]));
    await user.click(screen.getByRole("button", { name: "确认开始" }));
    expect(await screen.findByText("0/3")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("start_automation", {
      projectId: project.id,
      overrides: {
        repeatMode: "count", repeatCount: 3, apRecoveryOrder: PROJECT.apRecoveryOrder, apRecoveryItems: ["rainbow"], apRecoveryLimits: { rainbow: 1 },
      },
    });
  });

  it("keeps a failed cap on its team after cancellation and retries only outstanding changes", async () => {
    const user = userEvent.setup();
    const saveNext = holdSaves();
    const other = { ...PROJECT, id: "team-2", name: "other team" };
    renderBattlePage({ ...PROJECT, apRecoveryItems: ["rainbow", "gold"] }, [], null, "light", [other]);
    await user.click(screen.getByRole("button", { name: "圣晶石当前无限使用，点击设置数量" }));
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    await saveNext("无法保存限额");
    await user.click(screen.getByRole("button", { name: "取消" }));
    expect(invoke).not.toHaveBeenCalledWith("start_automation", expect.anything());
    await user.click(screen.getByRole("button", { name: "黄金果实当前无限使用，点击设置数量" }));
    await saveNext();
    await user.click(screen.getByRole("button", { name: /project 1/ }));
    await user.click(await screen.findByText("other team"));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("checkbox", { name: /圣晶石/ })).not.toBeChecked();
    await user.click(screen.getByRole("button", { name: /other team/ }));
    await user.click(await screen.findByText("project 1"));
    expect(screen.getByRole("spinbutton", { name: "圣晶石使用数量" })).toHaveValue(1);
    expect(screen.getByRole("alert")).toHaveTextContent("无法保存限额");
    await user.click(screen.getByRole("button", { name: "重试保存" }));
    expect(invoke).toHaveBeenLastCalledWith("patch_project", {
      projectId: PROJECT.id, patch: { apRecoveryLimits: { rainbow: 1 } },
    });
    await user.click(screen.getByRole("button", { name: "增加圣晶石使用数量" }));
    await saveNext("旧限额重试失败");
    expect(screen.queryByRole("alert")).toBeNull();
    await saveNext();
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    await user.click(screen.getByRole("button", { name: "确认开始" }));
    expect(invoke).toHaveBeenCalledWith("start_automation", {
      projectId: PROJECT.id,
      overrides: expect.objectContaining({ apRecoveryLimits: { gold: 1, rainbow: 2 } }),
    });
  });

  it("shows and persists a per-apple limit with unlimited as the default", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    renderBattlePage({
      ...PROJECT,
      apRecoveryItems: ["gold"],
    });

    const unlimited = await screen.findByRole("button", {
      name: "黄金果实当前无限使用，点击设置数量",
    });
    expect(unlimited).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByRole("button", { name: "黄金果实无限使用" })).toHaveAttribute("aria-pressed", "true");
    expect(
      screen.queryByRole("spinbutton", { name: "黄金果实使用数量" })
    ).not.toBeInTheDocument();

    await user.click(unlimited);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("patch_project", {
        projectId: PROJECT.id,
        patch: expect.objectContaining({
          apRecoveryLimits: expect.objectContaining({ gold: 1 }),
        }),
      });
    });
    const quantity = await screen.findByRole("spinbutton", {
      name: "黄金果实使用数量",
    });
    expect(
      screen.getByRole("button", { name: "黄金果实当前限量使用，点击改为无限" })
    ).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByRole("button", { name: "黄金果实数量使用" })).toHaveAttribute("aria-pressed", "true");
    expect(quantity).toBeEnabled();
    expect(quantity).toHaveValue(1);

    await user.click(screen.getByRole("button", { name: "增加黄金果实使用数量" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("patch_project", {
        projectId: PROJECT.id,
        patch: expect.objectContaining({
          apRecoveryLimits: expect.objectContaining({ gold: 2 }),
        }),
      });
    });
    expect(quantity).toHaveValue(2);
  });

  it("keeps only the latest count and an explicit unlimited override across saves", async () => {
    const user = userEvent.setup();
    const saveNext = holdSaves();
    renderBattlePage({
      ...PROJECT, repeatMode: "count", repeatCount: 2,
      apRecoveryItems: ["gold"], apRecoveryLimits: { gold: 1, silver: 2 },
    });
    await user.click(screen.getByRole("button", { name: "黄金果实当前限量使用，点击改为无限" }));
    await user.click(screen.getByRole("button", { name: "增加重复次数" }));
    await user.click(screen.getByRole("button", { name: "增加重复次数" }));
    await saveNext();
    await saveNext();
    expect(screen.getByRole("spinbutton", { name: "重复次数" })).toHaveValue(4);
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    expect(invoke).toHaveBeenCalledWith("start_automation", {
      projectId: PROJECT.id,
      overrides: {
        repeatMode: "count", repeatCount: 4, apRecoveryOrder: PROJECT.apRecoveryOrder, apRecoveryItems: ["gold"], apRecoveryLimits: { gold: null, silver: 2 },
      },
    });
    await saveNext();
  });

  it("keeps pending settings attached to their team when switching before a save returns", async () => {
    const user = userEvent.setup();
    const saveNext = holdSaves();
    const second = { ...PROJECT, id: "team-2", name: "other team" };
    const { finishRun } = renderBattlePage(
      { ...PROJECT, repeatMode: "count", repeatCount: 2 }, [], null, "light", [second],
    );
    await user.click(screen.getByRole("button", { name: "增加重复次数" }));
    await user.click(screen.getByRole("button", { name: /project 1/ }));
    await user.click(await screen.findByText("other team"));
    await saveNext();
    expect(screen.getByRole("radio", { name: "不重复" })).toBeChecked();
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    expect(invoke).toHaveBeenCalledWith("start_automation", {
      projectId: second.id,
      overrides: expect.objectContaining({ repeatMode: "single", repeatCount: null }),
    });
    act(() => finishRun());
    await user.click(screen.getByRole("button", { name: /other team/ }));
    await user.click(await screen.findByText("project 1"));
    expect(screen.getByRole("spinbutton", { name: "重复次数" })).toHaveValue(3);
  });

  it("shows stop-after-current only while running and selects it after a successful request", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    const { finishRun } = renderBattlePage(PROJECT);

    expect(screen.queryByRole("button", { name: "运行完当前轮次后停止" })).not.toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "开始任务" }));
    expect(screen.getByRole("button", { name: "返回" })).toBeDisabled();
    const stopAfterCurrentButton = screen.getByRole("button", {
      name: "运行完当前轮次后停止",
    });
    await user.click(stopAfterCurrentButton);

    await waitFor(() => {
      expect(stopAfterCurrentButton).toBeDisabled();
      expect(stopAfterCurrentButton).toHaveAccessibleName("本轮结束后将停止");
      expect(stopAfterCurrentButton).toHaveAttribute("aria-pressed", "true");
      expect(invoke).toHaveBeenCalledWith("stop_automation_after_current");
    });

    await user.click(screen.getByRole("button", { name: "停止任务" }));
    act(() => finishRun());
    await screen.findByRole("button", { name: "开始任务" });
    expect(screen.queryByRole("button", { name: "本轮结束后将停止" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "开始任务" }));
    expect(screen.getByRole("button", { name: "运行完当前轮次后停止" })).toBeEnabled();
  });

  it("waits for a confirmed run ID and allows stopping but not withdrawing a startup pause", async () => {
    const control = mockBattleControl();
    const user = userEvent.setup();
    const { onLogEntry } = renderBattlePage(PROJECT);
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    expect(screen.queryByRole("button", { name: "停止任务" })).toBeNull();
    expect(screen.queryByRole("button", { name: "暂停任务" })).not.toBeInTheDocument();

    await control.accept(false);
    expect(screen.getByRole("button", { name: "停止任务" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
    control.emit("starting");
    await user.click(await screen.findByRole("button", { name: "暂停任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { ...control.run, paused: true });
    control.emit();
    expect(onLogEntry).toHaveBeenCalledExactlyOnceWith(
      "已请求暂停，当前操作完成后生效", "info", undefined, undefined, { runId: control.run.runId },
    );
    const pausing = screen.getByText("正在暂停");
    expect(pausing).toBeVisible();
    expect(screen.queryByRole("button", { name: /暂停任务|撤回暂停|继续任务/ })).not.toBeInTheDocument();
    await user.hover(pausing);
    await user.click(screen.getByRole("button", { name: "停止任务" }));
    expect(invoke).toHaveBeenCalledWith("stop_automation");
    expect(invoke).not.toHaveBeenCalledWith("set_automation_run_paused", { ...control.run, paused: false });
  });

  it("does not target the previous run during preflight if its idle event has not arrived", async () => {
    const control = mockBattleControl();
    const user = userEvent.setup();
    const { finishRun } = renderBattlePage(PROJECT);
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    await control.accept();
    const previous = control.run;
    await user.click(screen.getByRole("button", { name: "停止任务" }));
    act(() => finishRun());

    await user.click(screen.getByRole("button", { name: "开始任务" }));
    expect(screen.queryByRole("button", { name: "停止任务" })).toBeNull();
    expect(screen.queryByRole("button", { name: "暂停任务" })).not.toBeInTheDocument();
    control.emit("running");
    expect(screen.queryByRole("button", { name: "暂停任务" })).not.toBeInTheDocument();
    await control.accept(false);
    expect(screen.getByRole("button", { name: "停止任务" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
    control.emit("starting");
    await user.click(await screen.findByRole("button", { name: "暂停任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { ...control.run, paused: true });
    expect(invoke).not.toHaveBeenCalledWith("set_automation_run_paused", expect.objectContaining(previous));
  });

  it("preserves the round stop through pause and resume and can stop directly while paused", async () => {
    const control = mockBattleControl();
    const user = userEvent.setup();
    const { finishRun } = renderBattlePage(PROJECT);
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    await control.accept();
    control.emit("running");
    await user.click(screen.getByRole("button", { name: "运行完当前轮次后停止" }));
    await user.click(screen.getByRole("button", { name: "暂停任务" }));
    control.emit("paused");
    expect(screen.getByRole("button", { name: "本轮结束后将停止" })).toHaveAttribute("aria-pressed", "true");
    await user.click(screen.getByRole("button", { name: "继续任务" }));

    act(() => finishRun("paused"));
    expect(screen.getByRole("button", { name: "本轮结束后将停止" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "暂停任务" }));
    control.emit("paused");
    expect(screen.getByRole("button", { name: "停止任务" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "停止任务" }));
    expect(invoke).toHaveBeenCalledWith("stop_automation");
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "set_automation_run_paused")).toEqual([
      ["set_automation_run_paused", { ...control.run, paused: true }],
      ["set_automation_run_paused", { ...control.run, paused: false }],
      ["set_automation_run_paused", { ...control.run, paused: true }],
    ]);
  });

  it.each(["mcp", "rankUpQuest", "interlude"] as const)("checks the registered %s source before offering battle controls", async source => {
    const run = battleSnapshot({ source, status: "running" });
    vi.mocked(invoke).mockImplementation(async cmd => cmd === "get_automation_control" ? {
      revision: 1,
      active: { kind: "battle", runId: run.runId, phase: "running", device: "available", manualPause: false },
    } satisfies AutomationControlSnapshot : null);
    renderBattlePage(PROJECT, [], run);
    expect(await screen.findByRole("button", { name: "停止任务" })).toBeEnabled();
    if (source === "mcp") {
      expect(screen.getByRole("button", { name: "暂停任务" })).toBeEnabled();
    } else {
      expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
    }
  });

  it.each(["stop_automation", "stop_automation_after_current"])("ignores a late %s acknowledgement after a new start", async command => {
    let acknowledge!: () => void;
    vi.mocked(invoke).mockImplementation(async cmd =>
      cmd === command ? new Promise<void>(resolve => { acknowledge = resolve; }) : null);
    const user = userEvent.setup();
    const { finishRun, onLogEntry } = renderBattlePage(PROJECT);
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    const name = command === "stop_automation" ? "停止任务" : "运行完当前轮次后停止";
    await user.click(screen.getByRole("button", { name }));
    act(() => finishRun());
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    await act(async () => acknowledge());
    expect(screen.getByRole("button", { name: "运行完当前轮次后停止" })).toBeEnabled();
    expect(onLogEntry).not.toHaveBeenCalled();
  });

  it("hides the selected stop-after-current action when the task completes", async () => {
    mockProjectCommands();
    const user = userEvent.setup();
    const { finishRun } = renderBattlePage(PROJECT);
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    await user.click(screen.getByRole("button", { name: "运行完当前轮次后停止" }));
    await screen.findByRole("button", { name: "本轮结束后将停止" });

    act(() => finishRun("finished"));

    expect(screen.getByRole("button", { name: "开始任务" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "本轮结束后将停止" })).not.toBeInTheDocument();
  });

  it("keeps the task active until the backend confirms the stop", async () => {
    const user = userEvent.setup();
    mockProjectCommands();
    const callbacks = renderBattlePage(PROJECT);

    await user.click(await screen.findByRole("button", { name: "开始任务" }));
    await user.click(screen.getByRole("button", { name: "停止任务" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("stop_automation");
      expect(callbacks.onLogEntry).toHaveBeenCalledWith("已请求停止自动化");
      expect(screen.getByRole("button", { name: "返回" })).toBeDisabled();
    });
  });
});
