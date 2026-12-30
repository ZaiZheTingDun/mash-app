import { describe, expect, it, vi } from "vitest";
import type { ComponentProps } from "react";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { listen, type Event } from "@tauri-apps/api/event";
import { battleSnapshot } from "../../../test/battleRun";
import type { BattleRunSnapshot } from "../../../types/battleRunStatus";
import { renderTaskWindow } from "../../../test/renderTaskWindow";
import type { AutomationControlSnapshot, SetAutomationRunPausedRequest } from "../../../types/automationControl";
import type { Project } from "../../../types/project";
import { RankUpQuestPage } from "../RankUpQuestPage";

const PROJECT: Project = {
  apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
  id: "team-1",
  name: "强化队伍",
  supportServantId: null,
  supportServantVariantKey: null,
  repeatMission: true,
  repeatMode: "count",
  repeatCount: 99,
  apRecoveryItems: ["gold"],
  apRecoveryLimits: { gold: 2 },
  slots: [
    { id: "owned-1", type: "servant", servantId: 1 },
    { id: "support-1", type: "support", servantId: null },
  ],
};

function mockCommands() {
  let run: BattleRunSnapshot | undefined;
  let control: AutomationControlSnapshot = { revision: 0, active: null };
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === "get_automation_status") return run ?? { status: "idle", runId: null, battleRevision: 0 };
    if (command === "get_automation_control") return control;
    if (command === "set_automation_run_paused" && control.active) {
      const { paused } = args as SetAutomationRunPausedRequest;
      control = {
        revision: control.revision + 1,
        active: { ...control.active, phase: paused ? "paused" : "running", manualPause: paused },
      };
      return control;
    }
    if (command === "stop_automation") control = { revision: control.revision + 1, active: null };
    if (command === "start_rank_up_quest_automation" || command === "start_interlude_automation") {
      run = battleSnapshot({
        source: command === "start_rank_up_quest_automation" ? "rankUpQuest" : "interlude",
        mode: (args as { workflow: { mode: "all" | "single" } }).workflow.mode,
      });
      control = {
        revision: control.revision + 1,
        active: { kind: "battle", runId: run.runId, phase: "starting", device: "available", manualPause: false },
      };
      return run.runId;
    }
    if (command === "get_server") return "CN";
    if (command === "capture_interlude_page") {
      return {
        captureId: "interlude-capture",
        imagePath: "/tmp/interlude.png",
        rows: [
          {
            candidateId: "shortcut",
            region: { x: 0.5, y: 0.2, w: 0.4, h: 0.18 },
            kind: "quickLink",
            actionable: true,
            restricted: false,
          },
          {
            candidateId: "restricted",
            region: { x: 0.5, y: 0.4, w: 0.4, h: 0.18 },
            kind: "quest",
            actionable: false,
            restricted: true,
          },
        ],
      };
    }
    if (command === "capture_rank_up_quest_page") {
      return {
        captureId: "capture-1",
        imagePath: "/tmp/rank-up.png",
        rows: [
          {
            candidateId: "capture-1:0",
            region: { x: 0.5, y: 0.2, w: 0.4, h: 0.18 },
            rankUpAnchor: { x: 0.61, y: 0.24, w: 0.06, h: 0.04, score: 0.95 },
            costAnchor: { x: 0.61, y: 0.3, w: 0.04, h: 0.03, score: 0.94 },
            signatureRegions: [
              { x: 0.51, y: 0.21, w: 0.09, h: 0.11 },
              { x: 0.62, y: 0.21, w: 0.25, h: 0.06 },
              { x: 0.94, y: 0.25, w: 0.03, h: 0.08 },
            ],
            actionable: true,
            anchorScore: 0.94,
            meanLuma: 145,
            meanSaturation: 100,
            meanValue: 170,
          },
          {
            candidateId: "capture-1:1",
            region: { x: 0.5, y: 0.42, w: 0.4, h: 0.18 },
            rankUpAnchor: null,
            costAnchor: { x: 0.61, y: 0.52, w: 0.04, h: 0.03, score: 0.9 },
            signatureRegions: [
              { x: 0.51, y: 0.43, w: 0.09, h: 0.11 },
              { x: 0.62, y: 0.43, w: 0.25, h: 0.06 },
              { x: 0.94, y: 0.47, w: 0.03, h: 0.08 },
            ],
            actionable: false,
            anchorScore: 0.9,
            meanLuma: 72,
            meanSaturation: 54,
            meanValue: 84,
          },
        ],
      };
    }
    return null;
  });
}

function renderPage(overrides: Partial<ComponentProps<typeof RankUpQuestPage>> = {}) {
  const callbacks = {
    onProjectSelect: vi.fn(),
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
  };
  const page = (props: Partial<ComponentProps<typeof RankUpQuestPage>> = {}) => (
    <RankUpQuestPage
      server="CN"
      projects={[PROJECT]}
      projectCatalog={{ schemaVersion: 1, groups: [], ungroupedProjectIds: [PROJECT.id] }}
      activeProjectId={PROJECT.id}
      {...callbacks}
      {...overrides}
      {...props}
    />
  );
  const view = renderTaskWindow(page());
  return {
    ...callbacks,
    leave: () => view.rerender(<></>),
    rerender: (props: Partial<ComponentProps<typeof RankUpQuestPage>>) => view.rerender(page(props)),
  };
}

function captureStatusEvents(source: BattleRunSnapshot["source"] = "rankUpQuest") {
  let revision = 1;
  type Payload = { status: "running" | "idle"; currentScreen: string; message: string };
  let handler: ((event: Event<Payload>) => void) | undefined;
  vi.mocked(listen).mockImplementation(async (event, callback) => {
    if (event === "automation-status") handler = callback as typeof handler;
    return () => {};
  });
  return (status: Payload["status"], currentScreen = "RankUpQuest") => act(() => handler?.({
    event: "automation-status", id: 1, payload: { ...battleSnapshot({source, status, currentScreen, battleRevision: ++revision}), status, message: "" },
  }));
}

describe("RankUpQuestPage", () => {
  it("shows the shared header with team selection and a footer status", async () => {
    mockCommands();
    const user = userEvent.setup();
    const callbacks = renderPage();

    expect(screen.getByRole("heading", { name: "强化任务", level: 1 })).toBeInTheDocument();
    expect(within(screen.getByRole("banner")).getByRole("button", { name: PROJECT.name })).toBeInTheDocument();
    expect(within(screen.getByRole("banner")).getByRole("button", { name: "队伍操作" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("请截图并选择强化任务");
    await user.click(screen.getByRole("button", { name: "返回" }));
    expect(callbacks.onBack).toHaveBeenCalledOnce();
  });

  it("uses the formation selector's grouped search and selection callbacks", async () => {
    mockCommands();
    const user = userEvent.setup();
    const secondProject = { ...PROJECT, id: "team-2", name: "第二强化队伍" };
    const callbacks = renderPage({
      projects: [PROJECT, secondProject],
      projectCatalog: {
        schemaVersion: 1,
        groups: [{ id: "group-1", name: "强化分组", projectIds: [secondProject.id] }],
        ungroupedProjectIds: [PROJECT.id],
      },
    });

    await user.click(screen.getByRole("button", { name: PROJECT.name }));
    expect(screen.getByRole("button", { name: /强化分组/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "管理所有队伍…" })).toBeInTheDocument();
    await user.type(screen.getByRole("textbox", { name: "搜索队伍" }), "第二");
    await user.click(screen.getByRole("button", { name: /第二强化队伍/ }));
    expect(callbacks.onProjectSelect).toHaveBeenCalledWith(secondProject.id);
  });

  it("opens the shared party operations menu", async () => {
    mockCommands();
    const user = userEvent.setup();
    const callbacks = renderPage();
    await user.click(screen.getByRole("button", { name: "队伍操作" }));
    await user.click(screen.getByRole("menuitem", { name: "队伍设置" }));
    expect(callbacks.onOpenProjectSettings).toHaveBeenCalledOnce();
  });

  it.each([null, "missing-team"])("does not run an unselected fallback party for %s", async (activeProjectId) => {
    mockCommands();
    const user = userEvent.setup();
    renderPage({ activeProjectId });
    expect(screen.getByRole("button", { name: "选择队伍" })).toBeEnabled();
    await user.click(screen.getByRole("radio", { name: "按顺序完成所有强化任务" }));
    expect(screen.getByRole("status")).toHaveTextContent("请选择战斗队伍");
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeDisabled();
  });

  it("refreshes the screenshot and only allows selecting an actionable row", async () => {
    mockCommands();
    const user = userEvent.setup();
    renderPage();

    await user.click(await screen.findByRole("button", { name: "截取游戏画面" }));

    expect(screen.getByRole("button", { name: "选择可强化任务" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "不可点击的强化任务" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "选择可强化任务" }));
    expect(screen.getByRole("button", { name: "选择可强化任务", pressed: true })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeEnabled();
    expect(screen.getByRole("status")).toHaveTextContent("已选择强化任务，可以开始");
  });

  it("starts single mode with candidate identity only and ignores project repeat count", async () => {
    mockCommands();
    const user = userEvent.setup();
    renderPage();

    await user.click(await screen.findByRole("button", { name: "截取游戏画面" }));
    await user.click(screen.getByRole("button", { name: "选择可强化任务" }));
    await user.click(screen.getByRole("button", { name: "开始强化任务" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("start_rank_up_quest_automation", {
        projectId: "team-1",
        overrides: {
          apRecoveryOrder: PROJECT.apRecoveryOrder, apRecoveryItems: ["gold"],
          apRecoveryLimits: { gold: 2 },
        },
        workflow: {
          mode: "single",
          captureId: "capture-1",
          candidateId: "capture-1:0",
        },
      });
    });
    const call = vi.mocked(invoke).mock.calls.find(
      ([command]) => command === "start_rank_up_quest_automation",
    );
    expect(call?.[1]).not.toHaveProperty("workflow.x");
    expect(call?.[1]).not.toHaveProperty("workflow.region");
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "返回" })).toBeDisabled();
    await user.click(await screen.findByRole("button", { name: "暂停任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", {
      kind: "battle", runId: "battle-1", paused: true,
    });
    expect(screen.getByRole("radio", { name: "完成指定强化任务" })).toBeChecked();
    expect(screen.getByRole("button", { name: "选择可强化任务" })).toBeDisabled();
  });

  it.each([false, true])("confirms the current quartz selection before starting, interlude=%s", async (interlude) => {
    mockCommands();
    const user = userEvent.setup();
    const title = interlude ? "幕间物语" : "强化任务";
    const command = interlude ? "start_interlude_automation" : "start_rank_up_quest_automation";
    const apRecoveryOrder: Project["apRecoveryOrder"] = ["rainbow", "copper", "gold", "bronze", "silver"];
    renderPage({ interlude, projects: [{ ...PROJECT, apRecoveryOrder, apRecoveryItems: ["gold", "rainbow"] }] });
    await user.click(screen.getByRole("radio", { name: "按顺序完成所有" + title }));
    const start = screen.getByRole("button", { name: "开始" + title });
    await user.click(start);
    expect(screen.getByRole("alertdialog")).toHaveTextContent("圣晶石");
    await user.click(screen.getByRole("button", { name: "取消" }));
    expect(invoke).not.toHaveBeenCalledWith(command, expect.anything());
    await user.click(start);
    await user.click(screen.getByRole("button", { name: "确认开始" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith(command, {
      projectId: PROJECT.id,
      overrides: { apRecoveryOrder, apRecoveryItems: ["gold", "rainbow"], apRecoveryLimits: { gold: 2 } },
      workflow: { mode: "all", captureId: null, candidateId: null },
    }));
  });

  it("keeps the selected row and original team limits through cancellation and refresh", async () => {
    mockCommands();
    const user = userEvent.setup();
    const { rerender } = renderPage({
      projects: [{ ...PROJECT, apRecoveryItems: ["rainbow"], apRecoveryLimits: { rainbow: 1 } }],
    });
    await user.click(screen.getByRole("button", { name: "截取游戏画面" }));
    await user.click(screen.getByRole("button", { name: "选择可强化任务" }));
    const start = screen.getByRole("button", { name: "开始强化任务" });
    await user.click(start);
    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "选择可强化任务", pressed: true })).toBeVisible();
    await user.click(start);
    rerender({ activeProjectId: "team-2", projects: [{ ...PROJECT, id: "team-2" }] });
    expect(invoke).not.toHaveBeenCalledWith("start_rank_up_quest_automation", expect.anything());
    await user.click(screen.getByRole("button", { name: "确认开始" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("start_rank_up_quest_automation", {
      projectId: PROJECT.id,
      overrides: { apRecoveryOrder: PROJECT.apRecoveryOrder, apRecoveryItems: ["rainbow"], apRecoveryLimits: { rainbow: 1 } },
      workflow: { mode: "single", captureId: "capture-1", candidateId: "capture-1:0" },
    }));
  });

  it("allows all mode to start without capturing or selecting a row", async () => {
    mockCommands();
    const user = userEvent.setup();
    renderPage();

    await user.click(await screen.findByText("按顺序完成所有强化任务"));
    expect(screen.getByRole("status")).toHaveTextContent("就绪，将按列表顺序执行");
    expect(screen.queryByRole("button", { name: "截取游戏画面" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "开始强化任务" }));

    expect(invoke).toHaveBeenCalledWith(
      "start_rank_up_quest_automation",
      expect.objectContaining({
        workflow: { mode: "all", captureId: null, candidateId: null },
      }),
    );
  });

  it("captures and starts a selected quest on the Japanese server", async () => {
    mockCommands();
    const user = userEvent.setup();
    renderPage({ server: "JP" });

    await user.click(screen.getByRole("button", { name: "截取游戏画面" }));
    await user.click(await screen.findByRole("button", { name: "选择可强化任务" }));
    await user.click(screen.getByRole("button", { name: "开始强化任务" }));
    expect(invoke).toHaveBeenCalledWith("start_rank_up_quest_automation", expect.objectContaining({
      workflow: { mode: "single", captureId: "capture-1", candidateId: "capture-1:0" },
    }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("starts all quests on the Japanese server without a capture", async () => {
    mockCommands();
    const user = userEvent.setup();
    renderPage({ server: "JP" });
    await user.click(screen.getByRole("radio", { name: "按顺序完成所有强化任务" }));
    await user.click(screen.getByRole("button", { name: "开始强化任务" }));
    expect(invoke).toHaveBeenCalledWith("start_rank_up_quest_automation", expect.objectContaining({
      workflow: { mode: "all", captureId: null, candidateId: null },
    }));
  });

  it("clears the selected screenshot after switching servers", async () => {
    mockCommands();
    const user = userEvent.setup();
    const page = renderPage();
    await user.click(screen.getByRole("button", { name: "截取游戏画面" }));
    await user.click(await screen.findByRole("button", { name: "选择可强化任务" }));
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeEnabled();
    page.rerender({ server: "JP" });
    expect(screen.queryByRole("img", { name: "强化任务截图" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "截取游戏画面" })).toBeEnabled();
  });

  it("ignores an old server's capture that completes after switching servers", async () => {
    let finishCapture!: (value: unknown) => void;
    vi.mocked(invoke).mockImplementation((command: string) => command === "capture_rank_up_quest_page"
      ? new Promise((resolve) => { finishCapture = resolve; })
      : Promise.resolve(null));
    const user = userEvent.setup();
    const page = renderPage();
    await user.click(screen.getByRole("button", { name: "截取游戏画面" }));
    page.rerender({ server: "JP" });
    await act(async () => { finishCapture({ captureId: "old", imagePath: "/tmp/old.png", rows: [] }); });
    expect(screen.queryByRole("img", { name: "强化任务截图" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "截取游戏画面" })).toBeEnabled();
  });

  it("keeps actions disabled until the backend server is known", () => {
    renderPage({ server: null });
    expect(screen.getByRole("status")).toHaveTextContent("正在读取服务器…");
    expect(screen.getByRole("button", { name: "截取游戏画面" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeDisabled();
  });

  it("shows capture errors in the footer and allows retrying", async () => {
    vi.mocked(invoke).mockImplementation(async (command: string) => {
      if (command === "get_server") return "CN";
      if (command === "capture_rank_up_quest_page") throw new Error("设备未连接");
      return null;
    });
    const user = userEvent.setup();
    renderPage();

    await user.click(await screen.findByRole("button", { name: "截取游戏画面" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("设备未连接");
    expect(screen.getByRole("button", { name: "截取游戏画面" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeDisabled();
  });

  it.each(["battle", "servantEnhancement"] as const)("does not claim an unrelated %s run", async kind => {
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === "get_automation_control") return {
        revision: 1, active: { kind, runId: "unrelated", phase: "running", device: "available", manualPause: false },
      } satisfies AutomationControlSnapshot;
      if (kind === "battle" && command === "get_automation_status") {
        return battleSnapshot({ runId: "unrelated", status: "running" });
      }
      if (kind === "servantEnhancement" && command === "get_enhancement_automation_status") return { status: "running" };
      return null;
    });
    const page = renderPage({ server: "JP" });
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("get_automation_control"));
    expect(screen.getByRole("button", { name: "返回" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "停止" })).toBeNull();
    expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
    page.rerender({ server: "JP", interlude: true });
    expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
    expect(screen.queryByRole("button", { name: "停止" })).toBeNull();
  });

  it.each([false, true])("restores only the active ordered workflow after returning to the page, interlude=%s", async interlude => {
    mockCommands();
    const emit = captureStatusEvents(interlude ? "interlude" : "rankUpQuest");
    const user = userEvent.setup();
    const page = renderPage({ interlude });
    const title = interlude ? "幕间物语" : "强化任务";
    const target = { kind: "battle", runId: "battle-1" };
    const all = () => screen.getByRole("radio", { name: "按顺序完成所有" + title });
    await user.click(all());
    await user.click(screen.getByRole("button", { name: "开始" + title }));
    await user.click(await screen.findByRole("button", { name: "暂停任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { ...target, paused: true });
    page.leave();
    emit("running", "Battle");

    page.rerender({ interlude: !interlude });
    expect(screen.getByRole("radio", { name: /^完成指定/ })).toBeChecked();
    expect(screen.queryByRole("button", { name: "停止" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "继续任务" })).not.toBeInTheDocument();

    page.leave();
    page.rerender({ interlude });
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
    expect(all()).toBeChecked();
    expect(all()).toBeDisabled();
    expect(screen.queryByRole("button", { name: "截取游戏画面" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "继续任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { ...target, paused: false });
    expect(all()).toBeChecked();
    await user.click(screen.getByRole("button", { name: "停止" }));
    expect(invoke).toHaveBeenCalledWith("stop_automation");

    page.leave();
    emit("idle");
    page.rerender({ interlude });
    expect(screen.getByRole("radio", { name: /^完成指定/ })).toBeChecked();
    expect(all()).toBeEnabled();
  });

  it("allows retry after a failed start without attributing the next battle to the failed workflow", async () => {
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === "start_rank_up_quest_automation") throw new Error("设备未连接");
      return null;
    });
    const emit = captureStatusEvents("battle");
    const user = userEvent.setup();
    const page = renderPage();
    await user.click(screen.getByRole("radio", { name: "按顺序完成所有强化任务" }));
    await user.click(screen.getByRole("button", { name: "开始强化任务" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("设备未连接");
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeEnabled();

    page.leave();
    emit("running", "Battle");
    page.rerender({});
    expect(screen.getByRole("radio", { name: "完成指定强化任务" })).toBeChecked();
    expect(screen.queryByRole("button", { name: "停止" })).not.toBeInTheDocument();
  });

  it("shows running status and restores controls after stopping", async () => {
    mockCommands();
    const emit = captureStatusEvents();
    const user = userEvent.setup();
    renderPage();
    await user.click(await screen.findByText("按顺序完成所有强化任务"));
    await user.click(screen.getByRole("button", { name: "开始强化任务" }));
    expect(screen.getByRole("status")).toHaveTextContent("当前页面：正在启动");
    expect(screen.getByRole("button", { name: PROJECT.name })).toBeDisabled();
    expect(screen.getByRole("button", { name: "队伍操作" })).toBeDisabled();

    emit("running");
    expect(screen.getByRole("status")).toHaveTextContent("当前页面：RankUpQuest");
    await user.click(screen.getByRole("button", { name: "停止" }));
    expect(invoke).toHaveBeenCalledWith("stop_automation");
    emit("idle");
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "返回" })).toBeEnabled();
    expect(screen.getByRole("button", { name: PROJECT.name })).toBeEnabled();
    expect(screen.getByRole("button", { name: "队伍操作" })).toBeEnabled();
  });
});

describe("Interlude automation", () => {
  it("offers only the specified and ordered modes, and starts ordered mode without a screenshot", async () => {
    mockCommands();
    const user = userEvent.setup();
    renderPage({ interlude: true });

    expect(screen.getAllByRole("radio")).toHaveLength(2);
    await user.click(screen.getByRole("radio", { name: "按顺序完成所有幕间物语" }));
    expect(screen.queryByRole("button", { name: "截取游戏画面" })).not.toBeInTheDocument();
    expect(screen.getByText("从幕间物语总列表启动批量执行")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("接手当前战斗时会在结算后停止");
    await user.click(screen.getByRole("button", { name: "开始幕间物语" }));
    expect(invoke).toHaveBeenCalledWith("start_interlude_automation", expect.objectContaining({
      workflow: { mode: "all", captureId: null, candidateId: null },
    }));
  });

  it.each([false, true])("disables restricted quests and starts the selected map shortcut, quartz=%s", async (quartz) => {
    mockCommands();
    const user = userEvent.setup();
    renderPage({ server: "JP", interlude: true,
      projects: [quartz ? { ...PROJECT, apRecoveryItems: ["rainbow"] } : PROJECT],
    });

    await user.click(screen.getByRole("button", { name: "截取游戏画面" }));
    expect(await screen.findByRole("button", { name: "有编成条件的幕间物语" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "选择幕间物语" }));
    await user.click(screen.getByRole("button", { name: "开始幕间物语" }));
    if (quartz) {
      expect(invoke).not.toHaveBeenCalledWith("start_interlude_automation", expect.anything());
      await user.click(screen.getByRole("button", { name: "确认开始" }));
    }
    expect(invoke).toHaveBeenCalledWith("start_interlude_automation", expect.objectContaining({
      workflow: { mode: "single", captureId: "interlude-capture", candidateId: "shortcut" },
    }));
    await user.click(await screen.findByRole("button", { name: "暂停任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", {
      kind: "battle", runId: "battle-1", paused: true,
    });
    expect(screen.getByRole("button", { name: "选择幕间物语" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
  });
});
