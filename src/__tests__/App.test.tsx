import { generalConnection, nativeConnection } from "../test/deviceConnection";
import { commandEditorDevBridge } from "../commandEditorDevMock";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Theme } from "@radix-ui/themes";
import { invoke } from "@tauri-apps/api/core";
import { emit as emitMenu, listen } from "@tauri-apps/api/event";
import { WindowTitlebar } from "../features/window/WindowTitlebar";
import type { DownloadEvent, Update } from "@tauri-apps/plugin-updater";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { battleSnapshot } from "../test/battleRun";
import { renderWithTheme } from "../test/renderWithTheme";
import { createInitialProjectSlots } from "../features/team/projectSlots";
import { EMPTY_AP_RECOVERY_USAGE, type BattleRunQuery, type BattleRunSnapshot } from "../types/battleRunStatus";
import type { AutomationControlPhase, AutomationControlSnapshot } from "../types/automationControl";
import type { Project, RunSettingsPatch } from "../types/project";
import type { RankUpQuestMode } from "../types/rankUpQuest";
import type { SelfCheckStatus } from "../types/selfCheck";
import type { PacketCaptureWorkspace } from "../types/packetCapture";
import type { LotteryDrawStatus } from "../types/lotteryDraw";
import { checkApplicationUpdate } from "../features/settings/applicationUpdate";

vi.mock("../features/settings/applicationUpdate", () => ({
  checkApplicationUpdate: vi.fn(async () => null),
}));

async function revealSettings(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("button", { name: "管理账号配置" }));
  return within(screen.getByRole("dialog", { name: "账号配置" })).getByRole("button", { name: "设置" });
}

function mockInvoke(handler: Parameters<typeof commandEditorDevBridge>[0]) {
  const adapted=commandEditorDevBridge((command,args)=>invoke(command,args));
  vi.mocked(invoke).mockImplementation(((command:string,args:Record<string,unknown>)=> command === "load_command_editor" || command === "mutate_command_editor" ? adapted(command,args) : handler(command,args)) as typeof invoke);
}

// Deliver the event to every listener, just like Tauri.
function mockWindowEvents() {
  const handlers = new Map<string, Set<Parameters<typeof listen>[1]>>();
  vi.mocked(listen).mockImplementation(async (event, handler) => {
    const listeners = handlers.get(event) ?? new Set<Parameters<typeof listen>[1]>();
    listeners.add(handler);
    handlers.set(event, listeners);
    return () => { listeners.delete(handler); };
  });
  return (event: string, id: number, payload: unknown = null) => {
    handlers.get(event)?.forEach((handler) => handler({ event, id, payload }));
  };
}

const projects: Project[] = [
  {
    apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
    id: "project-1",
    name: "第一套",
    slots: createInitialProjectSlots(),
  },
  {
    apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
    id: "project-2",
    name: "第二套",
    slots: createInitialProjectSlots(),
  },
];

const selfCheckStatus: SelfCheckStatus = {
  templates: [],
  appVersion: "0.5.4",
  cvRuntimeVersion: "2026.05.08-runtime1",
  cvRuntimeInstalled: true,
  assetVersion: 2,
  appAssetsVersion: 2,
  servants: { entries: 3, hasImage: true, hasJson: true },
  ces: { entries: 5, hasImage: true, hasJson: false },
};

function installAppMock(
  savedActiveProjectId: string | null,
  options: {
    selfCheckError?: string;
    resourcesInstalled?: boolean;
    runtimeInstalled?: boolean;
    assetVersion?: number;
    catalogError?: string;
    battleStartPanel?: "operationLog" | "runStatus" | "none";
    server?: "JP" | "CN";
    projectList?: Project[];
    serverChangeError?: string;
    beginApplicationUpdate?: () => Promise<void>;
    pendingRestartVersion?: string;
    finishApplicationUpdate?: (version: unknown) => string | null;
    restartAfterUpdate?: () => Promise<void>;
    shouldCheckUpdatesToday?: boolean;
  } = {},
) {
  let battle: BattleRunQuery = { battleRevision: 0, status: "idle", runId: null };
  let control: AutomationControlSnapshot = { revision: 0, active: null };
  const updateControl = (active: AutomationControlSnapshot["active"]) => {
    control = { revision: control.revision + 1, active };
    return control;
  };
  mockInvoke(async (cmd: string, args) => {
    switch (cmd) {
      case "get_automation_control":
        return control;
      case "set_automation_run_paused": {
        const { active } = control;
        if (!active || active.kind !== args.kind || active.runId !== args.runId) {
          throw { code: "runMismatch", message: "当前任务已更换" };
        }
        const paused = args.paused === true;
        return updateControl({ ...active, phase: paused ? "paused" : "running", manualPause: paused });
      }
      case "get_packet_capture_workspace":
        return { capture: { phase: "idle", serial: null, message: "", warnings: [], retryAfterMs: 1000 }, history: { revision: 0, records: [], defaultRecordId: null } };
      case "setup_packet_capture":
        return { serial: "device", packageName: "com.bilibili.fatego", reqableVersion: "3.3.5", message: "环境配置完成" };
      case "get_runtime_status":
        return { installed: options.runtimeInstalled ?? options.resourcesInstalled ?? true };
      case "get_asset_bundle_status":
        return {
          installed: options.resourcesInstalled ?? true,
          currentVersion: options.assetVersion ?? null,
          targetVersion: options.assetVersion != null && options.assetVersion < 19 ? 19 : null,
          updateAvailable: options.assetVersion != null && options.assetVersion < 19,
        };
      case "get_self_check_status":
        if (options.selfCheckError) {
          throw new Error(options.selfCheckError);
        }
        return selfCheckStatus;
      case "get_servants":
      case "get_craft_essences":
        if (options.catalogError) throw new Error(options.catalogError);
        return [];
      case "list_projects":
        return options.projectList ?? projects;
      case "get_grand_class_definitions":
        return [];
      case "get_active_project_id":
        return savedActiveProjectId;
      case "get_battle_start_panel":
        return options.battleStartPanel ?? "operationLog";
      case "get_automation_status":
        return battle;
      case "start_automation": {
        const overrides = args.overrides as RunSettingsPatch;
        battle = battleSnapshot({ maxRuns: overrides.repeatMode === "count" ? overrides.repeatCount ?? null : null });
        return battle.runId;
      }
      case "start_rank_up_quest_automation":
      case "start_interlude_automation":
        battle = battleSnapshot({
          source: cmd === "start_interlude_automation" ? "interlude" : "rankUpQuest",
          mode: (args.workflow as { mode: RankUpQuestMode }).mode,
        });
        return battle.runId;
      case "get_home_master_figure_id":
        return 470;
      case "get_device_connection": return generalConnection;
      case "check_device":
        return { connected: false, deviceName: null };
      case "get_device_resolution":
        return {
          serial: "emulator-5554", displayId: 0,
          physicalSize: { width: 1440, height: 2560 },
          overrideSize: { width: 720, height: 1280 },
          effectiveSize: { width: 720, height: 1280 },
        };
      case "get_server":
        return options.server ?? "JP";
      case "set_server":
        if (options.serverChangeError) throw new Error(options.serverChangeError);
        return null;
      case "should_check_updates_today":
        return options.shouldCheckUpdatesToday ?? false;
      case "begin_application_update":
        return options.beginApplicationUpdate?.() ?? null;
      case "finish_application_update":
        return options.finishApplicationUpdate?.(args?.installedVersion) ?? null;
      case "pending_restart_version":
        return options.pendingRestartVersion ?? null;
      case "restart_after_update":
        return options.restartAfterUpdate?.() ?? null;
      default:
        return null;
    }
  });
  return {
    updateControl,
    setBattle(snapshot: BattleRunSnapshot) {
      battle = snapshot.errorMessage ? { ...snapshot, message: snapshot.errorMessage } : snapshot;
    },
  };
}

function mockBattleWindow(battleStartPanel: "operationLog" | "runStatus" | "none", server: "JP" | "CN" = "JP") {
  const { setBattle, updateControl } = installAppMock("project-1", { battleStartPanel, server });
  const emit = mockWindowEvents();
  function control(run: BattleRunSnapshot | null, phase: AutomationControlPhase = "starting") {
    const snapshot = updateControl(run && {
      kind: "battle", runId: run.runId, phase, manualPause: phase === "pausing" || phase === "paused", device: "available",
    });
    emit("automation-control-changed", snapshot.revision, snapshot);
  }
  function publish(
    event: "battle-run-started" | "battle-run-progress" | "automation-status",
    run: BattleRunSnapshot,
    message?: string,
  ) {
    setBattle(run);
    const state = run.status[0].toUpperCase() + run.status.slice(1);
    emit(event, run.battleRevision, message ? { ...run, message, level: "info", state } : run);
  }
  return { emit, publish, control, setBattle, updateControl };
}

async function openRunSettings() {
  const user = userEvent.setup();
  const click = async (name: string | RegExp) => user.click(await screen.findByRole("button", { name }));
  renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
  await screen.findByText("第一套");
  await click("指令设置");
  await click("运行设置");
  return click;
}

async function openQuestWindow(panel: "operationLog" | "none", windows = false) {
  const { emit, publish, control, setBattle } = mockBattleWindow(panel, windows ? "CN" : "JP");
  const rank = battleSnapshot({ source: "rankUpQuest", runId: "rank", startedAtMs: Date.now() - 120_000 });
  const startInterlude = vi.fn<() => Promise<string>>();
  const original = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === "get_window_chrome") return { customTitlebar: windows, title: "Mash" };
    if (command === "start_rank_up_quest_automation") {
      publish("battle-run-started", rank);
      control(rank, "running");
      return rank.runId;
    }
    if (command === "start_interlude_automation") return startInterlude();
    return original(command, args);
  });
  const user = userEvent.setup();
  const click = async (name: string | RegExp) => user.click(await screen.findByRole("button", { name }));
  const openQuest = async (title: string) => {
    await click("战斗");
    await click(title);
    await user.click(await screen.findByRole("radio", { name: `按顺序完成所有${title}` }));
  };
  const switchFromRankUp = async (status: "running" | "paused") => {
    await openQuest("强化任务");
    await click("开始强化任务");
    if (status === "paused") await click("暂停任务");
    const active = { ...rank, status, battleRevision: 2, completedRuns: 2, lastCompletedAtMs: Date.now() - 10_000 };
    await act(async () => publish("automation-status", active, "强化任务已完成两轮"));
    if (panel === "operationLog") await click("关闭操作日志");
    if (windows) {
      vi.mocked(emitMenu).mockImplementationOnce(async (name, payload) => emit(name, 3, payload));
      await click("应用菜单");
      await user.click(await screen.findByRole("menuitem", { name: "抓包…" }));
    } else {
      await act(async () => emit("packet-capture-requested", 3));
    }
    await screen.findByRole("main", { name: "抓包" });
    await click("返回");
    await openQuest("幕间物语");
    return active;
  };
  renderWithTheme(<><WindowTitlebar ready /><App theme="light" themePreference="light" onThemeChange={vi.fn()} /></>);
  await screen.findByText("第一套");
  await click("主页");
  return { click, openQuest, switchFromRankUp, startInterlude, publish, emit, control, setBattle };
}

function captureManualUpdateCheck() {
  let onCheck: Parameters<typeof listen>[1] | undefined;
  vi.mocked(listen).mockImplementation(async (event, handler) => {
    if (event === "updater-check-requested") onCheck = handler;
    return () => {};
  });
  return () => onCheck?.({ event: "updater-check-requested", id: 0, payload: null });
}

describe("App active project restore", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    vi.mocked(listen).mockReset();
    vi.mocked(listen).mockResolvedValue(() => {});
    vi.mocked(checkApplicationUpdate).mockResolvedValue(null);
  });

  it("preserves CN-only equipment after clearing a different slot on TW and reopening on CN", async () => {
    const user = userEvent.setup();
    let saved = { ...projects[0], slots: createInitialProjectSlots() };
    Object.assign(saved.slots[0], { craftEssenceId: 2509, craftEssenceIds: [2509] });
    Object.assign(saved.slots[1], { craftEssenceId: 34, craftEssenceIds: [34] });
    const ces = [
      { id: 34, name: "万华镜", rarity: 5, category: "normal" },
      { id: 2509, name: "迦勒底之人", rarity: 5, category: "manaExchange" },
    ];
    let server = "CN";
    installAppMock(saved.id);
    const original = vi.mocked(invoke).getMockImplementation()!;
    mockInvoke(async (command, args) => {
      if (command === "get_server") return server;
      if (command === "set_server") { server = String(args.value); return; }
      if (command === "get_craft_essences") return server === "TW" ? [ces[0]] : ces;
      if (command === "list_projects") return [saved];
      if (command === "load_battle_scenes" || command === "load_advanced_battle_scenes") return [];
      if (command === "mutate_formation") {
        expect(args).toEqual({ projectId: saved.id, change: { type: "setCraftEssences", slotId: "slot-1", craftEssenceIds: [] } });
        const slots = saved.slots.slice();
        slots[1] = { ...slots[1], craftEssenceId: null, craftEssenceIds: [] };
        return saved = { ...saved, slots };
      }
      return original(command, args);
    });
    const app = <App theme="light" themePreference="light" onThemeChange={vi.fn()} />;
    const view = renderWithTheme(app);
    await screen.findByLabelText("礼装：迦勒底之人");
    await user.click(await screen.findByRole("button", { name: "国服" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "繁体字服" }));
    expect(await screen.findByLabelText("礼装：未识别 #2509")).toBeVisible();
    const second = await screen.findByLabelText("礼装：万华镜");
    await user.click(within(second).getByLabelText("清除礼装"));
    await waitFor(() => expect(saved.slots[1].craftEssenceId).toBeNull());
    expect(saved.slots[0].craftEssenceIds).toEqual([2509]);
    await user.click(screen.getByRole("button", { name: "繁体字服" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "国服" }));
    view.unmount();
    renderWithTheme(app);
    expect(await screen.findByLabelText("礼装：迦勒底之人")).toBeVisible();
    expect(screen.queryByLabelText("礼装：万华镜")).toBeNull();
    expect(invoke).not.toHaveBeenCalledWith("save_battle_scenes", expect.anything());
  });

  it("keeps the original support filters hidden until the returning team's pin is read", async () => {
    const user = userEvent.setup();
    const team = { ...projects[0], supportServantLevelMin: 90 };
    const pin = {
      masterName: "星星", servantName: "梅林", servantId: 150, variantKey: "150:1", avatarPng: "YXZhdGFy", warning: null,
    };
    let finish!: () => void;
    const returning = new Promise<typeof pin>(resolve => { finish = () => resolve(pin); });
    const read = vi.fn().mockResolvedValueOnce(pin).mockReturnValue(returning);
    installAppMock(team.id, { projectList: [team, projects[1]] });
    const base = vi.mocked(invoke).getMockImplementation()!;
    mockInvoke(async (command, args) => {
      if (command === "get_server") return "CN";
      if (command === "get_pinned_support" && args.projectId === team.id) return read();
      return base(command, args);
    });
    renderWithTheme(<App theme="dark" themePreference="dark" onThemeChange={vi.fn()} />);
    await screen.findByText("固定助战");
    await user.click(screen.getByRole("button", { name: "第一套" }));
    await user.click(await screen.findByRole("button", { name: /第二套/ }));
    await screen.findByRole("button", { name: "助战筛选设置" });
    await user.click(screen.getByRole("button", { name: "第二套" }));
    await user.click(await screen.findByRole("button", { name: /第一套/ }));
    expect(screen.getByText("正在读取助战…")).toBeVisible();
    expect(screen.queryByRole("button", { name: "编辑助战筛选设置" })).toBeNull();
    await act(async () => finish());
    const restored = await screen.findByText("固定助战");
    expect(screen.queryByRole("button", { name: "编辑助战筛选设置" })).toBeNull();
    await user.pointer({ keys: "[MouseRight]", target: restored });
    await user.click(await screen.findByRole("menuitem", { name: "解除固定" }));
    expect(await screen.findByLabelText("从者至少 90 级")).toBeVisible();
    expect(invoke).not.toHaveBeenCalledWith("patch_project", expect.anything());
  });

  it("reports a failed formation save and shares only after a successful retry", async () => {
    const user = userEvent.setup();
    const project = { ...projects[0], slots: createInitialProjectSlots() };
    Object.assign(project.slots[0], { craftEssenceId: 34 });
    installAppMock(project.id, { projectList: [project] });
    const base = vi.mocked(invoke).getMockImplementation()!;
    let fail = true;
    mockInvoke(async (command, args) => {
      if (command === "get_craft_essences") return [{ id: 34, name: "万华镜", rarity: 5, category: "normal" }];
      if (command === "mutate_formation") {
        if (fail) throw new Error("写入失败");
        return { ...project, slots: createInitialProjectSlots() };
      }
      if (command === "create_formation_share") return { code: "MASH", characters: 4, copied: true };
      return base(command, args);
    });
    renderWithTheme(<App theme="dark" themePreference="dark" onThemeChange={vi.fn()} />);
    const share = async () => {
      await user.click(screen.getByRole("button", { name: "队伍操作" }));
      await user.click(await screen.findByRole("menuitem", { name: "分享编队" }));
    };
    await user.click(await screen.findByLabelText("清除礼装"));
    expect(await screen.findByRole("alert")).toHaveTextContent("写入失败");
    await share();
    expect(await screen.findByText(/编队尚有保存失败/)).toBeVisible();
    expect(invoke).not.toHaveBeenCalledWith("create_formation_share", expect.anything());
    fail = false;
    await user.click(screen.getByLabelText("清除礼装"));
    await waitFor(() => expect(screen.queryByLabelText("清除礼装")).toBeNull());
    await share();
    expect(await screen.findByLabelText("可手动复制的分享码")).toHaveValue("MASH");
    expect(invoke).toHaveBeenCalledWith("create_formation_share", { projectId: project.id });
  });

  it.each(["toggle", "filters"])("shares after retrying a failed grand mode edit from the other control (%s first)", async firstControl => {
    const user = userEvent.setup();
    const project = projects[0];
    installAppMock(project.id);
    const base = vi.mocked(invoke).getMockImplementation()!;
    let first = true;
    mockInvoke(async (command, args) => {
      if (command === "patch_project") {
        if (first) {
          first = false;
          throw new Error("暂时写入失败");
        }
        return { ...project, ...args.patch as Partial<Project> };
      }
      if (command === "create_formation_share") return { code: "MASH", characters: 4, copied: true };
      return base(command, args);
    });
    const click = async (name: string) => user.click(await screen.findByRole("button", { name }));
    renderWithTheme(<App theme="dark" themePreference="dark" onThemeChange={vi.fn()} />);
    const toggle = () => click("开启冠位模式");
    const filters = async () => {
      await click("助战筛选设置");
      await user.click(await screen.findByLabelText("冠位从者"));
      if (firstControl === "toggle") {
        await user.type(screen.getByRole("spinbutton", { name: "从者等级" }), "120");
      }
      await click("应用并关闭");
    };
    const [initial, retry] = firstControl === "toggle" ? [toggle, filters] : [filters, toggle];
    await initial();
    expect(await screen.findByRole("alert")).toHaveTextContent("暂时写入失败");
    await retry();
    expect(await screen.findByRole("button", { name: "关闭冠位模式" })).toBeVisible();
    await click("队伍操作");
    await user.click(await screen.findByRole("menuitem", { name: "分享编队" }));
    expect(await screen.findByLabelText("可手动复制的分享码")).toHaveValue("MASH");
  });

  it.each([
    { field: "level", status: "pending" },
    { field: "level", status: "failed" },
    { field: "grand mode", status: "failed" },
    { field: "grand mode", status: "retrying" },
  ])("clears and shares support filters while the $field save is $status", async ({ field, status }) => {
    const user = userEvent.setup();
    let saved: Project = { ...projects[0], supportServantLevelMin: null };
    installAppMock(saved.id, { projectList: [saved] });
    const base = vi.mocked(invoke).getMockImplementation()!;
    let release!: () => void;
    const pending = new Promise<void>(resolve => { release = resolve; });
    let first = true;
    mockInvoke(async (command, args) => {
      if (command === "patch_project") {
        if (first) {
          first = false;
          if (status !== "pending") throw new Error("写入失败");
        }
        await pending;
        saved = { ...saved, ...args.patch as Partial<Project> };
        return saved;
      }
      if (command === "create_formation_share") return { code: "MASH", characters: 4, copied: true };
      return base(command, args);
    });
    const click = async (name: string) => user.click(await screen.findByRole("button", { name }));
    const theme = field === "level" ? "light" : "dark";
    renderWithTheme(<App theme={theme} themePreference={theme} onThemeChange={vi.fn()} />);
    await click("助战筛选设置");
    if (field === "grand mode") {
      await user.click(screen.getByRole("switch", { name: "冠位从者" }));
    } else {
      await user.type(screen.getByRole("spinbutton", { name: "从者等级" }), "120");
    }
    await click("应用并关闭");
    if (status !== "pending") expect(await screen.findByRole("alert")).toHaveTextContent("写入失败");
    if (status === "retrying") await click("开启冠位模式");
    await click("助战筛选设置");
    await click("清空配置");
    if (status !== "failed") {
      await user.type(screen.getByRole("spinbutton", { name: "星图分值" }), "40");
    }
    await click("应用并关闭");
    await act(async () => release());
    await click("队伍操作");
    await user.click(await screen.findByRole("menuitem", { name: "分享编队" }));
    expect(await screen.findByLabelText("可手动复制的分享码")).toHaveValue("MASH");
    expect(saved.supportServantLevelMin).toBeNull();
    expect(saved.supportGrandMode ?? false).toBe(status === "retrying");
    if (status !== "failed") expect(saved.supportStarMapScoreMin).toBe(40);
  });

  it("waits for resource installation before requesting catalogs", async () => {
    installAppMock(null, { resourcesInstalled: false });
    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );
    await screen.findByText("资源管理");
    expect(vi.mocked(invoke).mock.calls.some(([command]) =>
      command === "get_servants" || command === "get_craft_essences")).toBe(false);
  });

  it("blocks packet capture in native mode before initializing the workspace", async () => {
    const menu = new Map<string, () => void>();
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      menu.set(String(event), () => handler({ event, id: 0, payload: null } as Parameters<typeof handler>[0]));
      return () => {};
    });
    installAppMock(null, { resourcesInstalled: false, runtimeInstalled: false });
    const base = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (cmd, args) =>
      cmd === "get_device_connection" ? nativeConnection : base(cmd, args));
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("资源管理");
    await act(async () => menu.get("packet-capture-requested")?.());
    expect(await screen.findByText(/抓包功能很快会上线/)).toBeVisible();
    expect(invoke).not.toHaveBeenCalledWith("get_packet_capture_workspace");
    expect(invoke).not.toHaveBeenCalledWith("setup_packet_capture");
  });

  it("opens packet capture without resources or runtime and only configures the environment on click", async () => {
    let openTool: (() => void) | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "packet-capture-requested") {
        openTool = () => handler({ event, id: 0, payload: null } as Parameters<typeof handler>[0]);
      }
      return () => {};
    });
    installAppMock(null, { resourcesInstalled: false, runtimeInstalled: false });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("资源管理");
    expect(screen.getByRole("button", { name: "操作日志" })).toBeVisible();
    await act(async () => openTool?.());
    expect(await screen.findByRole("main", { name: "抓包" })).toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalledWith("setup_packet_capture");
    await user.click(screen.getByRole("button", { name: "环境配置" }));
    expect(invoke).toHaveBeenCalledWith("setup_packet_capture");
    expect(vi.mocked(invoke).mock.calls.some(([command]) =>
      command === "get_servants" || command === "get_craft_essences" || command === "get_mystic_codes")).toBe(false);
    await user.click(screen.getByRole("button", { name: "返回" }));
    expect(await screen.findByText("资源管理")).toBeInTheDocument();
  });

  it("opens the existing packet capture page from the home tools menu", async () => {
    installAppMock("project-1");
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "主页" }));
    await user.click(screen.getByRole("button", { name: "工具" }));
    await user.click(screen.getByRole("button", { name: "数据抓取" }));
    expect(await screen.findByRole("main", { name: "抓包" })).toBeVisible();
    expect(invoke).not.toHaveBeenCalledWith("start_packet_capture");
  });

  it("resumes a paused lottery draw from home and keeps selection and stop on return", async () => {
    let status: LotteryDrawStatus = { status: "idle" };
    const publish = mockWindowEvents();
    const { updateControl } = installAppMock("project-1");
    const lottery = { kind: "lotteryDraw", device: "available", manualPause: false } as const;
    let runs = 0;
    const appInvoke = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_lottery_draw_status") return status;
      if (command === "start_lottery_draw" || command === "stop_lottery_draw") {
        const phase = command === "start_lottery_draw" ? "starting" : "stopping";
        if (phase === "starting") runs++;
        status = { status: phase };
        publish("lottery-draw-status", 0, status);
        publish("automation-control-changed", 1, updateControl({ ...lottery, runId: `draw-${runs}`, phase }));
        return;
      }
      return appInvoke(command, args);
    });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "主页" }));
    const openLottery = async () => {
      await user.click(screen.getByRole("button", { name: "工具" }));
      await user.click(screen.getByRole("button", { name: "奖池抽取" }));
    };
    await openLottery();
    expect(screen.getByText(/打开游戏的无限池页面/)).toBeVisible();
    expect(invoke).not.toHaveBeenCalledWith("start_lottery_draw");
    await user.click(screen.getByRole("button", { name: "开始抽取" }));
    expect(invoke).not.toHaveBeenCalledWith("capture_lottery_draw_screen");
    expect(screen.getByRole("status")).toHaveTextContent("正在连接设备");
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();

    await act(async () => {
      status = { status: "running" };
      publish("lottery-draw-status", 0, status);
      publish("automation-control-changed", 1, updateControl({ ...lottery, runId: "draw-1", phase: "running" }));
    });
    expect(screen.getByRole("status")).toHaveTextContent("正在抽取");
    await user.click(screen.getByRole("button", { name: "暂停任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { kind: "lotteryDraw", runId: "draw-1", paused: true });
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getByRole("button", { name: "日服" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "返回" }));
    await user.click(screen.getByRole("button", { name: /运行状态.*已暂停/ }));
    expect(screen.getByRole("status")).toHaveTextContent("奖池抽取 · 已暂停");
    await user.click(screen.getByRole("button", { name: "继续任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { kind: "lotteryDraw", runId: "draw-1", paused: false });
    await user.click(screen.getByRole("button", { name: "关闭运行状态" }));
    await openLottery();
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("正在抽取"));
    expect(screen.getByRole("button", { name: "选择位置" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "暂停任务" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "停止" }));
    expect(invoke).toHaveBeenCalledWith("stop_lottery_draw");
    expect(screen.getByRole("button", { name: "正在停止…" })).toBeDisabled();

    await act(async () => {
      status = { status: "stopped" };
      publish("automation-control-changed", 1, updateControl(null));
      publish("lottery-draw-status", 0, status);
    });
    expect(screen.getByRole("status")).toHaveTextContent("已停止");
    expect(screen.getByRole("button", { name: "日服" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "开始抽取" }));
    await act(async () => {
      status = { status: "error", message: "设备已断开，请重新连接后开始" };
      publish("automation-control-changed", 1, updateControl(null));
      publish("lottery-draw-status", 0, status);
    });
    expect(screen.getByRole("alert")).toHaveTextContent("设备已断开，请重新连接后开始");
    expect(screen.getByRole("button", { name: "开始抽取" })).toBeEnabled();
  });

  it.each(["抓包已停止", "无法确认 Reqable 抓包已停止，请在设备上手动关闭抓包"])("restores navigation after the capture stop attempt ends with %s", async message => {
    const menu = new Map<string, () => void>();
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      menu.set(event, () => handler({ event, id: 0, payload: null } as Parameters<typeof handler>[0]));
      return () => {};
    });
    installAppMock("project-1");
    let workspace: PacketCaptureWorkspace = {
      capture: { phase: "waiting", serial: "device", message: "等待游戏响应", warnings: [], retryAfterMs: 1000 },
      history: { revision: 0, records: [], defaultRecordId: null },
    };
    const appInvoke = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_packet_capture_workspace") return workspace;
      if (command === "stop_packet_capture") {
        const stopped = message === "抓包已停止";
        workspace = { ...workspace, capture: { ...workspace.capture, phase: stopped ? "idle" : "error", serial: stopped ? null : "device", message } };
        if (!stopped) throw message;
        return;
      }
      return appInvoke(command, args);
    });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await act(async () => menu.get("packet-capture-requested")?.());
    expect(await screen.findByText("等待游戏响应")).toBeInTheDocument();
    for (const name of ["返回", "CV 调试"]) {
      expect(screen.getByRole("button", { name })).toBeDisabled();
      await user.click(screen.getByRole("button", { name }));
    }
    expect(await revealSettings(user)).toBeDisabled();
    await user.keyboard("{Escape}");
    await act(async () => menu.get("resource-manager-requested")?.());
    expect(screen.getByRole("main", { name: "抓包" })).toBeVisible();
    expect(screen.queryByText("资源管理")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "停止" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    await waitFor(() => {
      for (const name of ["返回", "CV 调试"]) expect(screen.getByRole("button", { name })).toBeEnabled();
    });
    expect(await revealSettings(user)).toBeEnabled();
    await user.keyboard("{Escape}");
    await act(async () => menu.get("resource-manager-requested")?.());
    expect(await screen.findByRole("button", { name: "资源管理" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "关闭设置" }));
    expect(screen.getByRole("main", { name: "抓包" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "返回" }));
    expect(screen.queryByRole("main", { name: "抓包" })).not.toBeInTheDocument();
  });

  it.each(["关闭设置", "Escape", "基础设置"])("releases %s when another profile finishes v24 despite late reads", async (exit) => {
    installAppMock("project-2");
    const base = vi.mocked(invoke).getMockImplementation()!;
    const events = new Map<string, () => void>();
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      events.set(event, () => handler({ event, id: 1, payload: null } as Parameters<typeof handler>[0]));
      return () => {};
    });
    let mode: "installed" | "partial" | "late" | "failure" = "installed";
    const partial = { installed: false, updateAvailable: true, currentVersion: 19, targetVersion: 24 };
    let finish!: () => void;
    mockInvoke(async (command, args) => {
      if (command === "get_asset_bundle_status") {
        if (mode === "partial") return partial;
        if (mode === "late") return new Promise((resolve) => { finish = () => resolve(partial); });
        if (mode === "failure") throw new Error("读取失败");
        return { installed: true, updateAvailable: false, currentVersion: 24 };
      }
      return base(command, args);
    });
    const emit = (event: string) => act(async () => { events.get(event)?.(); });
    const user = userEvent.setup();
    renderWithTheme(<App theme="dark" themePreference="dark" onThemeChange={vi.fn()} />);
    await screen.findByText("第二套");
    mode = "partial";
    await emit("resource-manager-requested");
    await screen.findByText(/v19 → v24/);
    expect(screen.getByRole("button", { name: "关闭设置" })).toBeDisabled();
    mode = "late";
    await emit("catalogs-updated");
    mode = exit === "关闭设置" ? "failure" : "installed";
    await emit("runtime-updated");
    if (mode === "failure") {
      expect(await screen.findByText(/检查失败.*读取失败/)).toBeVisible();
      mode = "installed";
      await user.click(screen.getByRole("button", { name: "重新检查" }));
    }
    await act(async () => finish());
    expect(await screen.findByText(/已安装 · v24/)).toBeVisible();
    expect(screen.queryByText(/v19 → v24/)).toBeNull();
    if (exit === "Escape") await user.keyboard("{Escape}");
    else await user.click(screen.getByRole("button", { name: exit }));
    expect(screen.queryByRole("region", { name: "素材包" })).toBeNull();
    if (exit === "基础设置") await user.click(screen.getByRole("button", { name: "关闭设置" }));
    expect(await screen.findByText("第二套")).toBeVisible();
    expect(screen.getByRole("button", { name: "日服" })).toBeVisible();
    expect(invoke).not.toHaveBeenCalledWith("download_asset_bundles", expect.anything());
  });

  it.each(["changed", "rejected", "manual"])("seeds new profile drafts with the confirmed window server (%s)", async (scenario) => {
    const user = userEvent.setup();
    installAppMock("project-1", { serverChangeError: scenario === "rejected" ? "设备占用" : undefined });
    const base = vi.mocked(invoke).getMockImplementation()!;
    let refreshList: (() => void) | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "profiles-changed") refreshList = () => handler({ event, id: 1, payload: null } as Parameters<typeof handler>[0]);
      return () => {};
    });
    mockInvoke(async (command, args) => {
      if (command === "get_server") return "CN";
      if (command === "current_profile") return { id: "cn", name: "主号", server: "CN" };
      if (command === "create_profile") return { id: "new", ...args };
      return base(command, args);
    });
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(await revealSettings(user));
    await user.click(await screen.findByRole("button", { name: "账号管理" }));
    await user.click(screen.getByRole("button", { name: "国服" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "日服" }));
    await user.click(await screen.findByRole("button", { name: "新建账号配置" }));
    const dialog = within(screen.getByRole("dialog", { name: "新建账号配置" }));
    const selector = dialog.getByRole("combobox", { name: "区服" });
    expect(selector).toHaveTextContent(scenario === "rejected" ? "国服" : "日服");
    if (scenario === "manual") {
      await user.click(selector);
      await user.click(screen.getByRole("option", { name: "国服" }));
      await act(async () => refreshList?.());
      expect(selector).toHaveTextContent("国服");
    }
    await user.type(dialog.getByRole("textbox", { name: "账号配置名称" }), "二号");
    await user.click(dialog.getByRole("button", { name: "创建并打开" }));
    expect(invoke).toHaveBeenCalledWith("create_profile", { name: "二号", server: scenario === "changed" ? "JP" : "CN" });
  });

  it("reloads catalogs when a shared runtime update follows an asset update", async () => {
    installAppMock("project-1");
    let updated: Parameters<typeof listen>[1] | undefined;
    let runtimeUpdated: Parameters<typeof listen>[1] | undefined;
    const unlisten = vi.fn();
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "catalogs-updated") {
        updated = handler;
        return unlisten;
      }
      if (event === "runtime-updated") runtimeUpdated = handler;
      return () => {};
    });
    const { unmount } = renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );
    await screen.findByText("第一套");
    const calls = () => vi.mocked(invoke).mock.calls.filter(([command]) =>
      command === "get_servants" || command === "get_craft_essences");
    expect(calls()).toHaveLength(2);
    await act(async () => {
      updated?.({ event: "catalogs-updated", id: 1, payload: null });
      runtimeUpdated?.({ event: "runtime-updated", id: 2, payload: null });
    });
    expect(calls()).toHaveLength(4);
    expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "get_mystic_codes")).toHaveLength(2);
    unmount();
    await act(async () => {});
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("clears a missing servants.json error only after an imported catalog loads successfully", async () => {
    const options = { catalogError: "读取汇总资源失败 (catalogs/servants.json): 文件不存在" };
    installAppMock("project-1", options);
    let updated: Parameters<typeof listen>[1] | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "catalogs-updated") updated = handler;
      return () => {};
    });
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    expect(await screen.findByText("加载从者数据失败")).toBeInTheDocument();
    expect(screen.getByText(new RegExp("servants.json"))).toBeInTheDocument();

    // A package that still lacks the catalog must retain the real error.
    await act(async () => {
      updated?.({ event: "catalogs-updated", id: 1, payload: null });
    });
    expect(screen.getByText("加载从者数据失败")).toBeInTheDocument();

    options.catalogError = "";
    await act(async () => {
      updated?.({ event: "catalogs-updated", id: 2, payload: null });
    });
    expect(screen.queryByText("加载从者数据失败")).not.toBeInTheDocument();
    expect(screen.queryByText(new RegExp("servants.json"))).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "指令设置" })).toBeInTheDocument();
  });

  it("keeps the repair panel mounted when rechecking after a runtime failure", async () => {
    installAppMock("project-1", { assetVersion: 19 });
    const base = vi.mocked(invoke).getMockImplementation()!;
    const emitResourceEvent = mockWindowEvents();
    let recoverRuntime!: () => void;
    const retry = new Promise<void>((resolve) => { recoverRuntime = resolve; });
    let runtimeChecks = 0;
    let repairRequired = false;
    mockInvoke(async (command, args) => {
      if (command === "get_runtime_status") {
        if (++runtimeChecks <= 2) throw "运行时检查中断";
        await retry;
      }
      if (command === "pick_asset_bundle") return ["/tmp/update.zip"];
      if (command === "import_asset_bundle") {
        repairRequired = true;
        emitResourceEvent("catalogs-updated", 2);
        throw "回滚失败，备份保留在 /tmp/assets-backup";
      }
      if (command === "get_asset_bundle_status" && repairRequired) {
        return { installed: false, updatePlan: "force-base" };
      }
      return base(command, args);
    });
    const user = userEvent.setup();
    renderWithTheme(<App theme="dark" themePreference="dark" onThemeChange={vi.fn()} />);
    await screen.findByText("检查失败：运行时检查中断");
    await act(async () => emitResourceEvent("resource-manager-requested", 1));
    const assets = within(screen.getByRole("region", { name: "素材包" }));
    await user.click(assets.getByRole("button", { name: "从本地导入" }));
    expect(await assets.findByText("需要重新安装")).toBeVisible();
    const backup = assets.getByText(/备份保留在 \/tmp\/assets-backup/);

    await user.click(screen.getByRole("button", { name: "重新检查" }));
    expect(screen.getByRole("button", { name: "关闭设置" })).toBeDisabled();
    expect(backup).toBeVisible();
    await act(async () => recoverRuntime());
    expect(screen.queryByText("检查失败：运行时检查中断")).toBeNull();
    expect(assets.getByRole("button", { name: "重新下载" })).toBeEnabled();
    expect(backup).toBeVisible();
  });

  it("loads catalogs when resources are installed through settings while setup is incomplete", async () => {
    const options: { resourcesInstalled: boolean; assetVersion?: number } = { resourcesInstalled: false };
    installAppMock("project-1", options);
    const emitResourceEvent = mockWindowEvents();
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("资源管理");
    await act(async () => {
      emitResourceEvent("resource-manager-requested", 1);
    });
    await screen.findByRole("main", { name: "设置" });

    options.resourcesInstalled = true;
    options.assetVersion = 19;
    await act(async () => {
      emitResourceEvent("catalogs-updated", 2);
    });
    const assets = within(screen.getByRole("region", { name: "素材包" }));
    expect(await assets.findByText("已安装 · v19")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("get_servants");
    expect(invoke).toHaveBeenCalledWith("get_craft_essences");
    await user.click(await screen.findByRole("button", { name: "关闭设置" }));
    expect(await screen.findByRole("button", { name: "指令设置" })).toBeInTheDocument();
  });

  it.each(["light", "dark"] as const)("keeps the status bar visible and navigation locked through partial imports in %s mode", async theme => {
    const options = { resourcesInstalled: true, runtimeInstalled: true, assetVersion: 19 };
    installAppMock("project-1", options);
    const baseInvoke = vi.mocked(invoke).getMockImplementation()!;
    const emitResourceEvent = mockWindowEvents();
    let nextVersion = 18;
    let finishImport!: () => void;
    mockInvoke(async (command, args) => {
      if (command === "pick_asset_bundle") return [`/tmp/assets-v${nextVersion}.zip`];
      if (command === "import_asset_bundle") {
        options.assetVersion = nextVersion;
        options.resourcesInstalled = nextVersion >= 19;
        // The backend notifies before its import command returns to the picker.
        emitResourceEvent("catalogs-updated", nextVersion);
        return new Promise((resolve) => {
          finishImport = () => resolve({ installedVersion: nextVersion });
        });
      }
      return baseInvoke(command, args);
    });
    const user = userEvent.setup();
    renderWithTheme(<App theme={theme} themePreference={theme} onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await act(async () => {
      emitResourceEvent("resource-manager-requested", 1);
    });
    const settings = await screen.findByRole("main", { name: "设置" });
    const assets = within(within(settings).getByRole("region", { name: "素材包" }));
    const localImport = () => assets.getByRole("button", { name: "从本地导入" });
    const expectNavigationLocked = async () => {
      expect(await revealSettings(user)).toBeDisabled();
      await user.keyboard("{Escape}");
      for (const name of ["CV 调试", "关闭设置", "基础设置"]) {
        expect(screen.getByRole("button", { name })).toBeDisabled();
      }
      expect(screen.getByRole("button", { name: "操作日志" })).toBeEnabled();
      expect(screen.getByRole("button", { name: "运行状态" })).toBeEnabled();
    };
    await user.click(localImport());
    expect(await assets.findByText("正在导入素材包…")).toBeInTheDocument();
    expect(screen.getByRole("main", { name: "设置" })).toBe(settings);
    expect(settings.closest(".app-container .main-content")).not.toBeNull();
    await expectNavigationLocked();
    await act(async () => {
      emitResourceEvent("resource-manager-requested", 3);
    });
    await user.keyboard("{Escape}");
    expect(screen.getByRole("main", { name: "设置" })).toBe(settings);
    expect(screen.queryByRole("main", { name: "抓包" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "操作日志" }));
    expect(screen.getByRole("button", { name: "操作日志" })).toHaveAttribute("aria-pressed", "true");
    await act(async () => { finishImport(); });
    expect(await screen.findByText("导入完成：素材包 v18")).toBeInTheDocument();
    expect(await assets.findByText(/v18 → v19/)).toBeInTheDocument();
    expect(localImport()).toBeEnabled();
    await expectNavigationLocked();

    nextVersion = 19;
    await user.click(localImport());
    expect(await assets.findByText("正在导入素材包…")).toBeInTheDocument();
    expect(screen.getByRole("main", { name: "设置" })).toBe(settings);
    await act(async () => { finishImport(); });
    expect(await screen.findByText("导入完成：素材包 v19")).toBeInTheDocument();
    const settingsItem = await revealSettings(user);
    await waitFor(() => expect(settingsItem).toBeEnabled());
    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "CV 调试" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "关闭设置" }));
    expect(await screen.findByRole("button", { name: "指令设置" })).toBeInTheDocument();
  });

  it.each(["startup", "settings"])("allows packet capture during a required resource upgrade from %s", async entry => {
    const options = { resourcesInstalled: entry === "settings", runtimeInstalled: true, assetVersion: entry === "settings" ? 19 : 18 };
    installAppMock("project-1", options);
    const baseInvoke = vi.mocked(invoke).getMockImplementation()!;
    let finishDownload!: () => void;
    const menu = new Map<string, () => void>();
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      menu.set(event, () => handler({ event, id: 0, payload: null } as Parameters<typeof handler>[0]));
      return () => {};
    });
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "download_asset_bundles") {
        return new Promise(resolve => {
          finishDownload = () => {
            options.resourcesInstalled = true;
            options.assetVersion = 19;
            resolve({ installed: true, installedVersion: 19 });
          };
        });
      }
      return baseInvoke(command, args);
    });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    if (entry === "settings") {
      await screen.findByText("第一套");
      options.resourcesInstalled = false;
      options.assetVersion = 18;
      await act(async () => menu.get("resource-manager-requested")?.());
      const assets = within(await screen.findByRole("region", { name: "素材包" }));
      await assets.findByText(/v18 → v19/);
    } else {
      await screen.findByText("需要更新素材包 v18 → v19");
    }
    expect(await revealSettings(user)).toBeDisabled();
    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "操作日志" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "在线更新" }));
    await act(async () => menu.get("packet-capture-requested")?.());
    expect(await screen.findByRole("main", { name: "抓包" })).toBeVisible();
    await waitFor(() => expect(screen.getByRole("button", { name: "返回" })).toBeEnabled());
    expect(await revealSettings(user)).toBeEnabled();
    await user.keyboard("{Escape}");
    expect(invoke).not.toHaveBeenCalledWith("cancel_resource_downloads");
    await act(async () => finishDownload());
    expect(await screen.findByRole("main", { name: "抓包" })).toBeVisible();
    await waitFor(() => expect(screen.getByRole("button", { name: "返回" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "返回" }));
    expect(screen.getByRole("navigation", { name: "主页菜单" })).toBeVisible();
  });

  it("opens the last selected project on startup", async () => {
    installAppMock("project-2");

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第二套")).toBeInTheDocument();
  });

  it("waits for startup migration before initializing projects", async () => {
    installAppMock(null);
    const { rerender } = renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} startupReady={false} />,
    );
    expect(invoke).not.toHaveBeenCalledWith("ensure_default_project");
    expect(invoke).not.toHaveBeenCalledWith("list_projects");
    rerender(<App theme="light" themePreference="light" onThemeChange={vi.fn()} startupReady />);
    expect(await screen.findByText("第一套")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("ensure_default_project");
  });

  it("keeps next disabled until backend default creation finishes, then selects the default", async () => {
    const defaultProject = { ...projects[0], id: "default-project", name: "默认队伍" };
    const options = { projectList: [] as Project[] };
    installAppMock(null, options);
    const appInvoke = vi.mocked(invoke).getMockImplementation()!;
    let finishInitialization!: () => void;
    const initialization = new Promise<void>(resolve => { finishInitialization = resolve; });
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "ensure_default_project") {
        await initialization;
        options.projectList = [defaultProject];
        return;
      }
      return appInvoke(command, args);
    });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    const next = await screen.findByRole("button", { name: "指令设置" });
    expect(next).toBeDisabled();
    expect(invoke).not.toHaveBeenCalledWith("list_projects");
    await user.click(next);
    expect(screen.queryByRole("heading", { name: "指令" })).not.toBeInTheDocument();
    await act(async () => finishInitialization());
    expect(await screen.findByText("默认队伍")).toBeInTheDocument();
    expect(next).toBeEnabled();
    await user.click(next);
    expect(await screen.findByRole("heading", { name: "指令" })).toBeInTheDocument();
  });

  it("blocks command navigation when no project is available", async () => {
    installAppMock(null, { projectList: [] });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    const next = await screen.findByRole("button", { name: "指令设置" });
    expect(next).toBeDisabled();
    await user.click(next);
    expect(screen.queryByRole("heading", { name: "指令" })).not.toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalledWith("load_command_editor", expect.anything());
    expect(screen.getByRole("button", { name: "主页" })).toBeEnabled();
  });

  it("falls back to the first project when the saved project no longer exists", async () => {
    installAppMock("missing-project");

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
  });

  it("switches operation-log and run-status panels exclusively", async () => {
    installAppMock("project-1");
    const user = userEvent.setup();
    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /操作日志/ }));
    expect(screen.getByRole("button", { name: "关闭操作日志" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "运行状态" }));
    expect(screen.queryByRole("button", { name: "关闭操作日志" })).not.toBeInTheDocument();
    expect(screen.getByText("尚无运行记录")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /操作日志/ }));
    expect(screen.queryByText("尚无运行记录")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "关闭操作日志" })).toBeInTheDocument();
  });

  it.each(["确认开始", "取消"])("keeps the quartz cap when saving fails during confirmation and the user chooses %s", async action => {
    const user = userEvent.setup();
    let project: Project = {
      ...projects[0], repeatMode: "infinite", repeatCount: null, repeatMission: true,
      apRecoveryItems: ["gold", "rainbow"], apRecoveryLimits: { rainbow: null },
    };
    installAppMock(project.id, { projectList: [project], battleStartPanel: "none" });
    const base = vi.mocked(invoke).getMockImplementation()!;
    let rejectSave!: (reason: Error) => void;
    let first = true;
    mockInvoke(async (command, args) => {
      if (command === "patch_project") {
        if (first) {
          first = false;
          return new Promise((_, reject) => { rejectSave = reject; });
        }
        const { apRecoveryLimits } = args.patch as Partial<Project>;
        project = { ...project, apRecoveryLimits: { ...project.apRecoveryLimits, ...apRecoveryLimits } };
        return project;
      }
      if (command === "create_formation_share") return { code: "MASH", characters: 4, copied: true };
      return base(command, args);
    });
    const click = async (name: string | RegExp) => user.click(await screen.findByRole("button", { name }));
    renderWithTheme(<App theme="dark" themePreference="dark" onThemeChange={vi.fn()} />);
    await screen.findByText(project.name);
    await click("指令设置");
    await click("运行设置");
    await click("圣晶石当前无限使用，点击设置数量");
    expect(screen.getByRole("spinbutton", { name: "圣晶石使用数量" })).toHaveValue(1);
    await click("开始任务");
    await screen.findByRole("alertdialog", { name: "确认开始任务" });
    await act(async () => rejectSave(new Error("替换项目失败")));
    expect(invoke).not.toHaveBeenCalledWith("start_automation", expect.anything());
    await click(action);
    if (action === "确认开始") {
      expect(invoke).toHaveBeenCalledWith("start_automation", {
        projectId: project.id,
        overrides: {
          repeatMode: "infinite", repeatCount: null,
          apRecoveryOrder: projects[0].apRecoveryOrder, apRecoveryItems: ["gold", "rainbow"], apRecoveryLimits: { rainbow: 1 },
        },
      });
      return;
    }

    expect(invoke).not.toHaveBeenCalledWith("start_automation", expect.anything());
    await click("黄金果实当前无限使用，点击设置数量");
    expect(project.apRecoveryLimits).toEqual({ gold: 1, rainbow: null });
    expect(screen.getByRole("spinbutton", { name: "圣晶石使用数量" })).toHaveValue(1);
    expect(await screen.findByText(/替换项目失败/)).toBeVisible();
    const share = async () => {
      await click("队伍操作");
      await user.click(await screen.findByRole("menuitem", { name: "分享编队" }));
    };
    await share();
    expect(await screen.findByText(/编队尚有保存失败/)).toBeVisible();
    expect(invoke).not.toHaveBeenCalledWith("create_formation_share", expect.anything());
    await click(/重试/);
    await waitFor(() => expect(screen.queryByText(/替换项目失败/)).toBeNull());
    expect(project.apRecoveryLimits).toEqual({ gold: 1, rainbow: 1 });
    await share();
    expect(await screen.findByLabelText("可手动复制的分享码")).toHaveValue("MASH");
  });

  it.each([false, true])("includes a queued fruit cap in the duplicate and its launch settings, retry=%s", async retry => {
    const user = userEvent.setup();
    let source: Project = {
      ...projects[0], repeatMode: "count", repeatCount: 2,
      apRecoveryItems: ["gold"], apRecoveryLimits: { gold: null },
    };
    installAppMock(source.id, { projectList: [source], battleStartPanel: "none" });
    const base = vi.mocked(invoke).getMockImplementation()!;
    let release!: () => void;
    const pending = new Promise<void>((resolve) => { release = resolve; });
    let failCap = retry;
    mockInvoke(async (command, args) => {
      if (command === "patch_project") {
        const patch = args.patch as Partial<Project>;
        if (failCap && patch.apRecoveryLimits) {
          failCap = false;
          throw new Error("写入失败");
        }
        source = { ...source, ...patch };
        await pending;
        return source;
      }
      if (command === "duplicate_project") return { ...source, id: "copy", name: args.name };
      if (command === "get_project_catalog") {
        return { schemaVersion: 1, groups: [], ungroupedProjectIds: [source.id, "copy"] };
      }
      return base(command, args);
    });
    const click = async (name: string) => user.click(await screen.findByRole("button", { name }));
    const theme = retry ? "dark" : "light";
    renderWithTheme(<App theme={theme} themePreference={theme} onThemeChange={vi.fn()} />);
    await screen.findByText(source.name);
    await click("指令设置");
    await click("运行设置");
    await click("增加重复次数");
    await click("黄金果实当前无限使用，点击设置数量");
    expect(screen.getByRole("spinbutton", { name: "黄金果实使用数量" })).toHaveValue(1);
    const duplicate = async () => {
      await click("队伍操作");
      await user.click(await screen.findByRole("menuitem", { name: "复制当前队伍" }));
      await click("复制");
    };
    await duplicate();
    expect(invoke).not.toHaveBeenCalledWith("duplicate_project", expect.anything());
    await act(async () => release());
    if (retry) {
      const dialog = within(screen.getByRole("dialog", { name: "复制队伍" }));
      expect(await dialog.findByRole("alert")).toHaveTextContent("运行设置保存失败");
      expect(invoke).not.toHaveBeenCalledWith("duplicate_project", expect.anything());
      await click("取消");
      await click("重试保存");
      await duplicate();
    }
    await screen.findByText("第一套 副本");
    await click("开始任务");
    expect(invoke).toHaveBeenCalledWith("start_automation", {
      projectId: "copy",
      overrides: expect.objectContaining({ repeatCount: 3, apRecoveryLimits: { gold: 1 } }),
    });
  });

  it("isolates pending recovery order between profile windows with the same project id", async () => {
    const user = userEvent.setup();
    installAppMock(projects[0].id, { projectList: [projects[0]], battleStartPanel: "none" });
    const base = vi.mocked(invoke).getMockImplementation()!;
    let release!: () => void;
    const pending = new Promise<void>(resolve => { release = resolve; });
    mockInvoke(async (command, args) => {
      if (command !== "patch_project") return base(command, args);
      await pending;
      return { ...projects[0], ...args.patch as Partial<Project> };
    });
    const open = async () => {
      const view = renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
      await user.click(await screen.findByRole("button", { name: "指令设置" }));
      await user.click(await screen.findByRole("button", { name: "运行设置" }));
      return view;
    };
    const first = await open();
    screen.getByRole("checkbox", { name: /黄金果实/ }).focus();
    await user.keyboard("{ArrowRight}");
    expect(screen.getAllByRole("checkbox")[0]).toHaveAccessibleName(/白银果实/);
    first.unmount();
    await open();
    await act(async () => release());
    expect(screen.getAllByRole("checkbox")[0]).toHaveAccessibleName(/黄金果实/);
  });

  it.each(["start", "switch", "rename"])("keeps pending run inputs scoped to their team across %s", async (action) => {
    const user = userEvent.setup();
    const list: Project[] = [
      { ...projects[0], repeatMode: "count", repeatCount: 2, apRecoveryItems: ["gold"] },
      { ...projects[1], repeatMode: "count", repeatCount: 7, apRecoveryItems: [] },
    ];
    installAppMock("project-1", { projectList: list, battleStartPanel: "none" });
    let refreshList: (() => void) | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "external-projects-updated") {
        refreshList = () => handler({ event, id: 1, payload: null } as Parameters<typeof handler>[0]);
      }
      return () => {};
    });
    let catalogPending = false;
    let finishRefresh!: () => void;
    const base = vi.mocked(invoke).getMockImplementation()!;
    let release!: () => void;
    const pending = new Promise<void>((resolve) => { release = resolve; });
    mockInvoke(async (command, args) => {
      if (catalogPending && command === "get_project_catalog") {
        return new Promise((resolve) => { finishRefresh = () => resolve(null); });
      }
      if (command === "list_projects") return [...list];
      if (command !== "patch_project") return base(command, args);
      expect(args.projectId).toBe("project-1");
      await pending;
      list[0] = { ...list[0], ...args.patch as Partial<Project> };
      return list[0];
    });
    const click = async (name: string | RegExp) => user.click(await screen.findByRole("button", { name }));
    const mount = async () => {
      const view = renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
      await screen.findByText(list[0].name);
      await click("指令设置");
      await click("运行设置");
      return view;
    };
    const view = await mount();
    await click("黄金果实当前无限使用，点击设置数量");
    const apRecoveryOrder = ["bronze", "gold", "silver", "copper", "rainbow"];
    screen.getByRole("checkbox", { name: /青铜果实/ }).focus();
    await user.keyboard("{ArrowLeft>2/}");
    await click("增加重复次数");
    expect(screen.getByRole("spinbutton", { name: "黄金果实使用数量" })).toHaveValue(1);
    expect(screen.getByRole("spinbutton", { name: "重复次数" })).toHaveValue(3);
    const start = async () => {
      await click("开始任务");
      expect(invoke).toHaveBeenCalledWith("start_automation", {
        projectId: "project-1",
        overrides: { repeatMode: "count", repeatCount: 3, apRecoveryOrder, apRecoveryItems: ["gold"], apRecoveryLimits: { gold: 1 } },
      });
    };
    if (action === "start") await start();
    if (action === "switch") {
      await click("增加重复次数");
      await click("第一套");
      await click(/第二套/);
    }
    if (action === "rename") {
      // An MCP import can read the original team just before the local saves
      // complete, while the other parts of its catalog refresh are still pending.
      list.push({ ...projects[1], id: "mcp", name: "新导入" });
      catalogPending = true;
      await act(async () => refreshList?.());
      await click("队伍操作");
      await user.click(await screen.findByRole("menuitem", { name: "重命名当前队伍" }));
      const name = screen.getByPlaceholderText("输入队伍名称");
      await user.clear(name);
      await user.type(name, "新队名");
      await click("保存");
    }
    await act(async () => release());
    expect(list[0]).toMatchObject({
      name: action === "rename" ? "新队名" : "第一套",
      apRecoveryOrder,
      repeatCount: action === "switch" ? 4 : 3, apRecoveryLimits: { gold: 1 },
    });
    if (action === "switch") {
      expect(screen.getByRole("spinbutton", { name: "重复次数" })).toHaveValue(7);
      await click("开始任务");
      expect(invoke).toHaveBeenCalledWith("start_automation", {
        projectId: "project-2", overrides: expect.objectContaining({
          repeatCount: 7, apRecoveryItems: [], apRecoveryOrder: projects[1].apRecoveryOrder,
        }),
      });
      return;
    }
    if (action === "rename") {
      catalogPending = false;
      await act(async () => finishRefresh());
      expect(screen.getByRole("spinbutton", { name: "重复次数" })).toHaveValue(3);
      expect(screen.getByRole("button", { name: "新队名" })).toBeVisible();
    }
    view.unmount();
    // Reopen the profile with its saved projects and a fresh runtime.
    installAppMock("project-1", { projectList: list, battleStartPanel: "none" });
    await mount();
    expect(screen.getByRole("spinbutton", { name: "黄金果实使用数量" })).toHaveValue(1);
    expect(screen.getByRole("spinbutton", { name: "重复次数" })).toHaveValue(3);
    vi.mocked(invoke).mockClear();
    await start();
  });

  it.each(["team", "command"])("confirms mystic code changes in the %s footer", async (stage) => {
    const user = userEvent.setup();
    const project = { ...projects[0], mysticCodeId: 1 };
    installAppMock(project.id, { projectList: [project] });
    const base = vi.mocked(invoke).getMockImplementation()!;
    mockInvoke(async (command, args) => {
      if (command === "get_mystic_codes") return [{ id: 1, name: "旧礼装", skills: [] }, { id: 2, name: "新礼装", skills: [] }];
      if (command === "patch_project") return { ...project, ...(args as { patch: Partial<Project> }).patch };
      return base(command, args);
    });
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    if (stage === "command") await user.click(screen.getByRole("button", { name: "指令设置" }));
    const select = async () => {
      await user.click(await screen.findByRole("button", { name: "御主礼装：旧礼装" }));
      await user.click(await screen.findByRole("button", { name: "新礼装" }));
    };
    await select();
    expect(screen.getByRole("alertdialog")).toHaveTextContent("已配置的御主礼装行动仍会保留");
    await user.click(screen.getByRole("button", { name: "取消" }));
    expect(invoke).not.toHaveBeenCalledWith("patch_project", expect.anything());
    await select();
    await user.click(screen.getByRole("button", { name: "确认更换" }));
    expect(invoke).toHaveBeenCalledWith("patch_project", { projectId: project.id, patch: { mysticCodeId: 2 } });
    expect(await screen.findByRole("button", { name: "御主礼装：新礼装" })).toBeVisible();
    for (const [trigger, choice, id] of [
      ["御主礼装：新礼装", "新礼装", 2],
      ["御主礼装：新礼装", "取消选择", null],
      ["选择御主礼装", "旧礼装", 1],
    ] as const) {
      vi.mocked(invoke).mockClear();
      await user.click(await screen.findByRole("button", { name: trigger }));
      await user.click(await screen.findByRole("button", { name: choice }));
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
      expect(invoke).toHaveBeenCalledWith("patch_project", { projectId: project.id, patch: { mysticCodeId: id } });
    }
  });

  it("offers grand card rules from the formation entry", async () => {
    const user = userEvent.setup();
    installAppMock("project-1", { projectList: [{ ...projects[0], advancedMode: true, grandClass: "saber" }] });
    const base = vi.mocked(invoke).getMockImplementation()!;
    mockInvoke(async (command, args) => {
      if (command === "get_grand_class_definitions") return [{
        id: "saber", label: "剑阶冠位", servantClass: "Saber", roles: [], cardPriorityEnabled: true,
        autoOrderChangeRoles: [], validationMessage: "",
      }];
      return base(command, args);
    });
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "指令设置" }));
    await user.click(await screen.findByRole("button", { name: /攻击阶段/ }));
    expect(await screen.findByRole("button", { name: "添加规则" })).toBeEnabled();
  });

  it("opens run settings from commands and returns to commands without starting a task", async () => {
    installAppMock("project-2");
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);

    await screen.findByText("第二套");
    await user.click(screen.getByRole("button", { name: "指令设置" }));
    const runSettingsButton = await screen.findByRole("button", { name: "运行设置" });
    expect(screen.queryByRole("button", { name: "开始任务" })).not.toBeInTheDocument();
    await user.click(runSettingsButton);

    expect(screen.getByRole("heading", { name: "运行设置" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "开始任务" })).toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalledWith("start_automation", expect.anything());
    await user.click(screen.getByRole("button", { name: "返回" }));

    expect(screen.getByRole("heading", { name: "指令" })).toBeInTheDocument();
    expect(screen.getByText("第二套")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "运行设置" })).toBeEnabled();
  });

  it("preserves running controls and stop-after-round when returning from settings", async () => {
    const { publish, control } = mockBattleWindow("none");
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "指令设置" }));
    await user.click(await screen.findByRole("button", { name: "运行设置" }));
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    const stopButton = await screen.findByRole("button", { name: "停止任务" });
    await user.click(screen.getByRole("button", { name: "运行完当前轮次后停止" }));
    await act(async () => control(battleSnapshot(), "running"));
    await user.click(screen.getByRole("button", { name: "暂停任务" }));
    await user.click(await revealSettings(user));
    expect(await screen.findByRole("main", { name: "设置" })).toBeVisible();
    expect(stopButton).not.toBeVisible();
    expect(screen.queryByRole("button", { name: "开始任务" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "停止任务" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "关闭设置" }));
    expect(screen.getByRole("button", { name: "停止任务" })).toBe(stopButton);
    await user.click(screen.getByRole("button", { name: "继续任务" }));
    expect(screen.getByRole("button", { name: "本轮结束后将停止" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "返回" })).toBeDisabled();
    await user.click(stopButton);
    expect(invoke).toHaveBeenCalledWith("stop_automation");
    expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "start_automation")).toHaveLength(1);
    expect(stopButton).toBeEnabled();
    await act(async () => publish("automation-status", battleSnapshot({
      battleRevision: 2, status: "idle", endedAtMs: Date.now(),
    }), "任务结束"));
    expect(screen.getByRole("button", { name: "开始任务" })).toBeEnabled();
  });

  it("clears a rejected desktop start when a later MCP battle registers", async () => {
    const { publish } = mockBattleWindow("none");
    const original = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "start_automation") throw "ADB 连接正在重置，请稍后重试";
      return original(command, args);
    });
    const click = await openRunSettings();
    await click("开始任务");
    expect(await screen.findByRole("alert")).toHaveTextContent("ADB 连接正在重置");

    await act(async () => publish("battle-run-started", battleSnapshot({ source: "mcp" })));
    expect(screen.getByRole("button", { name: "停止任务" })).toBeEnabled();
    expect(screen.queryByText(/ADB 连接正在重置/)).toBeNull();
  });

  it("initializes the accepted battle once when retry is the first successful read", async () => {
    const { publish, emit } = mockBattleWindow("operationLog");
    const original = vi.mocked(invoke).getMockImplementation()!;
    let readError = "首次查询失败";
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_automation_status" && readError) throw readError;
      return original(command, args);
    });
    const click = await openRunSettings();
    await screen.findByText(/首次查询失败/);
    await act(async () => emit("operation-log", 1, { message: "之前的操作", level: "info" }));
    readError = "启动补读失败";
    await click("开始任务");
    await screen.findByText(/启动补读失败/);

    readError = "";
    await click("重新读取");
    expect(screen.getByRole("button", { name: "停止任务" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "关闭操作日志" })).toBeVisible();
    expect(screen.queryByText("之前的操作")).toBeNull();
    await click("关闭操作日志");
    const active = battleSnapshot({ status: "running", battleRevision: 3 });
    await act(async () => publish("automation-status", active, "本场已启动"));
    expect(screen.queryByRole("button", { name: "关闭操作日志" })).toBeNull();
    await click("操作日志");
    expect(screen.getByText("本场已启动")).toBeVisible();
  });

  it.each(["event", "read"])("shows a rejected quartz confirmation while MCP is discovered by %s", async via => {
    const { publish, control } = mockBattleWindow("none");
    const mcp = battleSnapshot({ source: "mcp", maxRuns: 5 });
    let registered = false;
    const original = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "list_projects") return [{ ...projects[0], apRecoveryItems: ["rainbow"] }];
      if (command === "start_automation") throw "已有战斗正在运行";
      if (command === "get_automation_status" && registered) return mcp;
      return original(command, args);
    });
    const click = await openRunSettings();
    await click("开始任务");
    await screen.findByRole("alertdialog", { name: "确认开始任务" });
    registered = true;
    if (via === "event") await act(async () => publish("battle-run-started", mcp));
    await click("确认开始");
    expect(invoke).toHaveBeenCalledWith("start_automation", expect.anything());
    expect(screen.getByRole("button", { name: "停止任务" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
    await act(async () => control(mcp));
    expect(screen.getByRole("button", { name: "暂停任务" })).toBeEnabled();
    expect(invoke).not.toHaveBeenCalledWith("set_automation_run_paused", expect.anything());
    expect(screen.getByRole("alert")).toHaveTextContent("已有战斗正在运行");
    await act(async () => publish("battle-run-started", { ...mcp, runId: "later", battleRevision: 10 }));
    expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
    expect(screen.queryByText(/已有战斗正在运行/)).toBeNull();
  });

  it("uses the registered run limit when settings change before the request returns", async () => {
    const { publish } = mockBattleWindow("none");
    const original = vi.mocked(invoke).getMockImplementation()!;
    let acknowledge!: (id: string) => void;
    const response = new Promise<string>(resolve => { acknowledge = resolve; });
    const infinite = { ...projects[0], repeatMode: "infinite", repeatCount: null };
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "list_projects") return [infinite];
      if (command === "start_automation") return response;
      if (command === "patch_project") return { ...infinite, repeatMode: "count", repeatCount: 1 };
      return original(command, args);
    });
    const user = userEvent.setup();
    const click = async (name: string) => user.click(await screen.findByRole("button", { name }));
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await click("指令设置");
    await click("运行设置");
    await click("开始任务");
    expect(invoke).toHaveBeenCalledWith("start_automation", expect.objectContaining({
      overrides: expect.objectContaining({ repeatMode: "infinite" }),
    }));
    await user.click(screen.getByRole("radio", { name: /设置次数/ }));
    expect(screen.getByRole("radio", { name: /设置次数/ })).toBeChecked();
    const run = battleSnapshot({ status: "running", maxRuns: null, completedRuns: 2, lastCompletedAtMs: Date.now() });
    await act(async () => { publish("battle-run-progress", run); acknowledge(run.runId); });
    expect(screen.getByRole("button", { name: "停止任务" })).toBeEnabled();
    expect(screen.queryByText("2/1")).toBeNull();
    await click("运行状态（2 次）");
    expect(screen.getByText("2 次")).toBeVisible();
  });

  it("does not apply a late stop-after-round response to the next battle with the same start time", async () => {
    const { publish } = mockBattleWindow("none");
    const original = vi.mocked(invoke).getMockImplementation()!;
    let acknowledge!: () => void;
    const response = new Promise<void>(resolve => { acknowledge = resolve; });
    vi.mocked(invoke).mockImplementation(async (command, args) =>
      command === "stop_automation_after_current" ? response : original(command, args)
    );
    const user = userEvent.setup();
    const click = async (name: string) => user.click(await screen.findByRole("button", { name }));
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await click("指令设置");
    await click("运行设置");
    const first = battleSnapshot({ source: "mcp", maxRuns: 5 });
    await act(async () => publish("battle-run-started", first));
    await click("运行完当前轮次后停止");
    expect(invoke).toHaveBeenCalledWith("stop_automation_after_current");
    await act(async () => {
      publish("automation-status", { ...first, battleRevision: 2, status: "idle", endedAtMs: Date.now() }, "任务结束");
      publish("battle-run-started", { ...first, runId: "battle-2", battleRevision: 3 });
    });
    await act(async () => acknowledge());
    expect(screen.getByRole("button", { name: "运行完当前轮次后停止" })).toBeEnabled();
    await click("操作日志");
    expect(screen.queryByText("已设置：运行完当前轮次后停止")).toBeNull();
  });

  it.each(["finished", "error", "idle"] as const)("receives %s while settings are open and restores idle controls", async status => {
    const { publish } = mockBattleWindow("none");
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "指令设置" }));
    await user.click(await screen.findByRole("button", { name: "运行设置" }));
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    await user.click(screen.getByRole("button", { name: "运行完当前轮次后停止" }));
    await user.click(await revealSettings(user));
    await screen.findByRole("main", { name: "设置" });
    await act(async () => publish("automation-status", battleSnapshot({
      battleRevision: 2, status, errorMessage: status === "error" ? "连接失败" : null, endedAtMs: Date.now(),
    }), "任务结束"));
    await user.click(screen.getByRole("button", { name: "关闭设置" }));
    expect(screen.getByRole("button", { name: "开始任务" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "停止任务" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "本轮结束后将停止" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "返回" })).toBeEnabled();
    expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "start_automation")).toHaveLength(1);
  });

  it.each([
    ["友情点召唤", "Windows", "开始召唤", "friend_point_summon_automation", "friend-point-summon-automation-status"],
    ["强化", "Windows", "开始制作丸子", "craft_essence_enhancement_automation", "craft-essence-enhancement-automation-status"],
    ["友情点召唤", "native event", "开始召唤", "friend_point_summon_automation", "friend-point-summon-automation-status"],
    ["强化", "native event", "开始制作丸子", "craft_essence_enhancement_automation", "craft-essence-enhancement-automation-status"],
  ] as const)("resumes the same %s after settings and the %s packet capture menu", async (page, menu, start, command, event) => {
    const publish = mockWindowEvents();
    const emit = (name: string, payload: unknown) => act(async () => publish(name, 1, payload));
    const { updateControl } = installAppMock("project-1");
    const original = vi.mocked(invoke).getMockImplementation()!;
    const target = { kind: page === "强化" ? "craftEssenceEnhancement" : "friendPointSummon", runId: "task-1" } as const;
    let active = false;
    let mode: unknown;
    vi.mocked(invoke).mockImplementation(async (name, args) => {
      if (name === "get_window_chrome") return { customTitlebar: menu === "Windows", title: "Mash" };
      if (name === "get_server") return "CN";
      if (name === `get_${command}_status`) return active ? { status: "running", mode } : { status: "idle" };
      if (name === `start_${command}`) {
        active = true;
        updateControl({ ...target, phase: "running", manualPause: false, device: "available" });
        mode = args && "mode" in args ? args.mode : undefined;
      }
      return original(name, args);
    });
    const user = userEvent.setup();
    const click = async (name: string) => user.click(await screen.findByRole("button", { name }));
    const openTask = async () => {
      if (page === "友情点召唤") await click("工具");
      await click(page);
    };
    renderWithTheme(<><WindowTitlebar ready /><App theme="light" themePreference="light" onThemeChange={vi.fn()} /></>);
    await screen.findByText("第一套");
    await click("主页");
    await openTask();
    if (page === "友情点召唤") {
      await user.clear(screen.getByLabelText("召唤批次"));
      await user.type(screen.getByLabelText("召唤批次"), "5");
      await click("从者仓满时");
      await user.click(screen.getByLabelText("出售 4 星狗粮"));
      await click("确定");
    }
    if (page === "强化") await user.click(screen.getByRole("radio", { name: "快速策略" }));
    await click(start);
    if (page === "强化") {
      expect(invoke).toHaveBeenCalledWith(`start_${command}`, { mode: "fast" });
      await emit(event, { status: "running", message: "选择素材", currentScreen: "MaterialSelect", mode });
    } else {
      expect(invoke).toHaveBeenCalledWith(`start_${command}`, {
        options: { cleanupOnly: false, batchLimit: 5, sellServants: false, emberStars: [4], craftMode: null },
      });
      await emit(event, {
        status: "running", currentScreen: "FriendPointSummonResult", message: "完成第 2 批",
        completedBatches: 2, summonedCount: 200,
      });
    }
    await click("暂停任务");
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { ...target, paused: true });
    await user.click(await revealSettings(user));
    await screen.findByRole("main", { name: "设置" });
    expect(screen.getByRole("button", { name: /运行状态.*已暂停/ })).toBeVisible();
    await click("关闭设置");
    expect(screen.getByRole("button", { name: "继续任务" })).toBeEnabled();
    if (menu === "Windows") {
      vi.mocked(emitMenu).mockImplementationOnce(async (name, payload) => publish(name, 2, payload));
      await click("应用菜单");
      await user.click(await screen.findByRole("menuitem", { name: "抓包…" }));
    } else {
      await emit("packet-capture-requested", null);
    }
    await screen.findByRole("main", { name: "抓包" });
    expect(screen.getByRole("button", { name: /运行状态.*已暂停/ })).toBeVisible();
    await click("返回");
    await user.click(screen.getByRole("button", { name: /运行状态.*已暂停/ }));
    expect(screen.getByRole("button", { name: "继续任务" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "停止战斗" })).toBeNull();
    await click("关闭运行状态");
    await openTask();
    if (page === "友情点召唤") {
      expect(screen.getByText("当前页面：召唤结果")).toBeVisible();
      expect(screen.getAllByRole("definition").map(item => item.textContent)).toEqual(["2 / 5批", "200次"]);
      expect(screen.getByText("自动变还 · ★4 狗粮")).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "从者仓满时" })).not.toBeInTheDocument();
    } else {
      expect(screen.getByText("当前页面：选择素材")).toBeVisible();
      const fast = screen.getByRole("radio", { name: "快速策略" });
      expect(fast).toBeChecked();
      expect(fast).toBeDisabled();
    }
    expect(screen.getByRole("button", { name: "国服" })).toBeDisabled();
    await click("继续任务");
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { ...target, paused: false });
    expect(screen.getByRole("button", { name: "暂停任务" })).toBeEnabled();
    expect(screen.getByText(page === "强化" ? "当前页面：选择素材" : "当前页面：召唤结果")).toBeVisible();
    await click(page === "强化" ? "停止" : "停止召唤");
    expect(vi.mocked(invoke).mock.calls.filter(([name]) => name === `start_${command}`)).toHaveLength(1);
    expect(vi.mocked(invoke).mock.calls.filter(([name]) => name === `stop_${command}`)).toHaveLength(1);
    active = false;
    await emit("automation-control-changed", updateControl(null));
    expect(screen.getByRole("button", { name: "国服" })).toBeDisabled();
    await emit(event, { status: "idle", message: "任务已停止" });
    expect(screen.getByRole("button", { name: start })).toBeEnabled();
    expect(screen.getByRole("button", { name: "国服" })).toBeEnabled();
    await click("操作日志");
    expect(screen.getAllByText("任务已停止")).toHaveLength(1);
  });

  it("keeps a summon terminal event received in packet capture ahead of late running reads", async () => {
    const events = new Map<string, Parameters<typeof listen>[1]>();
    vi.mocked(listen).mockImplementation(async (name, handler) => {
      events.set(name, handler);
      return () => { events.delete(name); };
    });
    const emit = (event: string, payload: unknown) => act(async () => {
      events.get(event)?.({ event, id: 1, payload });
    });
    installAppMock("project-1");
    const original = vi.mocked(invoke).getMockImplementation()!;
    let finishRead!: () => void;
    const read = new Promise((resolve) => { finishRead = () => resolve({ status: "running" }); });
    const runningRead = vi.fn(() => read);
    let phase = "idle";
    vi.mocked(invoke).mockImplementation(async (name, args) => {
      if (name === "get_server") return "CN";
      if (name === "start_friend_point_summon_automation") phase = "running";
      if (name === "get_friend_point_summon_automation_status") {
        return phase === "running" ? runningRead() : { status: phase };
      }
      return original(name, args);
    });
    const user = userEvent.setup();
    const click = async (name: string) => user.click(await screen.findByRole("button", { name }));
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await click("主页");
    await click("工具");
    await click("友情点召唤");
    await click("开始召唤");
    expect(runningRead).toHaveBeenCalled();
    await emit("packet-capture-requested", null);
    await screen.findByRole("main", { name: "抓包" });
    phase = "finished";
    await emit("friend-point-summon-automation-status", { status: "finished", message: "召唤已完成" });
    await act(async () => finishRead());
    expect(screen.getByRole("button", { name: "国服" })).toBeEnabled();
    await click("返回");
    await click("工具");
    await click("友情点召唤");
    expect(screen.getByRole("button", { name: "国服" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "开始召唤" })).toBeEnabled();
    expect(vi.mocked(invoke).mock.calls.filter(([name]) => name === "start_friend_point_summon_automation")).toHaveLength(1);
    await click("操作日志");
    expect(screen.getAllByText("召唤已完成")).toHaveLength(1);
  });

  it("preserves a running summon task when returning from settings", async () => {
    installAppMock("project-1");
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "主页" }));
    await user.click(screen.getByRole("button", { name: "工具" }));
    await user.click(screen.getByRole("button", { name: "友情点召唤" }));
    await user.click(screen.getByRole("button", { name: "开始召唤" }));
    await user.click(await revealSettings(user));
    await screen.findByRole("main", { name: "设置" });
    await user.click(screen.getByRole("button", { name: "关闭设置" }));
    expect(screen.queryByRole("button", { name: "开始召唤" })).not.toBeInTheDocument();
    const stop = screen.getByRole("button", { name: "停止召唤" });
    expect(stop).toBeEnabled();
    await user.click(stop);
    expect(invoke).toHaveBeenCalledWith("stop_friend_point_summon_automation");
    expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "start_friend_point_summon_automation")).toHaveLength(1);
  });

  it("recovers a desktop start from the query if the notification was missed", async () => {
    installAppMock("project-1", { battleStartPanel: "runStatus" });
    const user = userEvent.setup();
    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "指令设置" }));
    await user.click(await screen.findByRole("button", { name: "运行设置" }));
    await user.click(await screen.findByRole("button", { name: "开始任务" }));

    expect(screen.getByRole("button", { name: "返回" })).toBeDisabled();

    expect(await screen.findByRole("button", { name: "关闭运行状态" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "停止战斗" })).toBeEnabled();
    expect(
      screen.queryByRole("button", { name: "关闭操作日志" })
    ).not.toBeInTheDocument();
  });

  it.each([[12, "0 次 / 12 次"], [null, "0 次"]] as const)("shows the MCP battle run count for %s", async (maxRuns, text) => {
    const { publish } = mockBattleWindow("runStatus");
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");

    await act(async () => publish("battle-run-started", battleSnapshot({ source: "mcp", maxRuns })));

    expect(screen.getByRole("button", { name: "关闭运行状态" })).toBeVisible();
    expect(screen.getByText(text)).toBeVisible();
  });

  it("keeps the selected panel and newer screenshot log when a refresh finds a missed MCP result", async () => {
    const { setBattle } = installAppMock("project-1");
    const emit = mockWindowEvents();
    const original = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, args) =>
      command === "save_device_screenshot" ? "/tmp/after-battle.png" : original(command, args)
    );
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    expect(invoke).toHaveBeenCalledWith("get_automation_status");
    setBattle(battleSnapshot({
      source: "mcp", status: "finished", battleRevision: 10, completedRuns: 1, maxRuns: 1,
      startedAtMs: Date.now() - 60_000, lastCompletedAtMs: Date.now(), endedAtMs: Date.now(),
    }));
    await act(async () => emit("save-adb-screenshot-requested", 1));
    await screen.findByText("截图已保存: /tmp/after-battle.png");

    await user.click(screen.getByRole("button", { name: /^运行状态/ }));
    expect(screen.getByText("1 次 / 1 次")).toBeVisible();
    expect(screen.queryByRole("button", { name: "停止战斗" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "操作日志" }));
    expect(screen.getByText("截图已保存: /tmp/after-battle.png")).toBeVisible();
  });

  it("updates round time only on completion and resets it per account window", async () => {
    const openWindow = async (server: "JP" | "CN") => {
      const { publish } = mockBattleWindow("runStatus", server);
      const view = renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
      const panel = within(view.container);
      await panel.findByText("第一套");
      await panel.findByRole("button", { name: server === "JP" ? "日服" : "国服" });
      let run: BattleRunSnapshot;
      let revision = 0;
      return {
        start() {
          revision += 1;
          run = battleSnapshot({ source: "mcp", maxRuns: 5, runId: `${server}-${revision}`, battleRevision: revision });
          publish("battle-run-started", run);
        },
        finish: () => publish("automation-status", {
          ...run, status: "finished", battleRevision: ++revision, endedAtMs: Date.now(),
        }, "任务结束"),
        progress(completedRuns: number, gold = 0) {
          run = {
            ...run, status: "running", battleRevision: ++revision, completedRuns,
            lastCompletedAtMs: completedRuns > run.completedRuns ? Date.now() : run.lastCompletedAtMs,
            apRecoveryUsage: { ...EMPTY_AP_RECOVERY_USAGE, gold },
          };
          publish("battle-run-progress", run);
        },
        value: (label: string) => panel.getByText(label).nextElementSibling?.textContent,
      };
    };
    const first = await openWindow("JP");
    const second = await openWindow("CN");
    vi.useFakeTimers();
    try {
      act(() => { first.start(); second.start(); });
      act(() => { vi.advanceTimersByTime(80_000); });
      act(() => { first.progress(1); second.progress(1); });
      act(() => { vi.advanceTimersByTime(101_000); });
      act(() => first.progress(2));
      expect(first.value("单轮时间：")).toBe("1 分钟 30 秒");
      expect(first.value("预计完成时间：")).toBe("4 分钟 32 秒");

      act(() => { vi.advanceTimersByTime(10_000); });
      act(() => first.progress(2, 1));
      expect(first.value("运行时间：")).toBe("3 分钟 11 秒");
      expect(first.value("预计完成时间：")).toBe("4 分钟 22 秒");
      expect(first.value("单轮时间：")).toBe("1 分钟 30 秒");
      act(() => first.finish());
      act(() => first.start());
      expect(first.value("单轮时间：")).toBe("—");
      expect(second.value("单轮时间：")).toBe("1 分钟 20 秒");
    } finally {
      vi.useRealTimers();
    }
  });

  it("recovers panel control and battle reads independently without dropping the active battle", async () => {
    const { publish, control } = mockBattleWindow("none");
    const original = vi.mocked(invoke).getMockImplementation()!;
    let unavailable = false;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (unavailable && command === "get_automation_status") throw "战斗进度暂时不可用";
      if (unavailable && command === "get_automation_control") throw "控制暂时不可用";
      return original(command, args);
    });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    const mcp = battleSnapshot({ source: "mcp", maxRuns: 5 });
    await act(async () => { publish("battle-run-started", mcp); control(mcp); });
    unavailable = true;
    await user.click(screen.getByRole("button", { name: /^运行状态/ }));
    expect(await screen.findByText(/控制暂时不可用/)).toBeVisible();
    expect(screen.getByText(/战斗进度暂时不可用/)).toBeVisible();
    expect(screen.getByRole("button", { name: "停止战斗" })).toBeEnabled();
    expect(screen.getByText("0 次 / 5 次")).toBeVisible();

    unavailable = false;
    await act(async () => control(mcp, "running"));
    expect(screen.queryByText(/控制暂时不可用/)).toBeNull();
    expect(screen.getByText(/战斗进度暂时不可用/)).toBeVisible();
    expect(screen.getByRole("button", { name: "暂停任务" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "重新读取" }));
    expect(screen.queryByText(/战斗进度暂时不可用/)).toBeNull();
    expect(invoke).not.toHaveBeenCalledWith("set_automation_run_paused", expect.anything());
  });

  it("recovers MCP control after a missed draw release and shows the team check during the reread", async () => {
    const { emit, publish, control, updateControl } = mockBattleWindow("none");
    const subscribe = vi.mocked(listen).getMockImplementation()!;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "automation-control-changed") throw new Error("控制订阅失败");
      return subscribe(event, handler);
    });
    const original = vi.mocked(invoke).getMockImplementation()!;
    const readControl = vi.fn(() => original("get_automation_control"));
    let draw: LotteryDrawStatus = { status: "idle" };
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_automation_control") return readControl();
      if (command === "get_lottery_draw_status") return draw;
      if (command === "start_lottery_draw") {
        draw = { status: "starting" };
        updateControl({ kind: "lotteryDraw", runId: "draw", phase: "starting", manualPause: false, device: "available" });
        emit("lottery-draw-status", 1, draw);
        return;
      }
      return original(command, args);
    });
    const user = userEvent.setup();
    const click = async (name: string) => user.click(await screen.findByRole("button", { name }));
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await click("主页");
    await click("工具");
    await click("奖池抽取");
    await click("开始抽取");
    await screen.findByRole("button", { name: "暂停任务" });
    readControl.mockClear().mockRejectedValueOnce("奖池结束时读取失败");
    await act(async () => {
      draw = { status: "error", message: "设备已断开" };
      updateControl(null);
      emit("lottery-draw-status", 2, draw);
    });
    expect(readControl).toHaveBeenCalled();
    expect(screen.getByRole("alert")).toHaveTextContent("设备已断开");
    expect(screen.queryByText(/奖池结束时读取失败/)).toBeNull();
    await click("返回");

    // MCP has no desktop start response. Keep its automatic control read pending while the report arrives.
    let release!: () => void;
    const waiting = new Promise<void>(resolve => { release = resolve; });
    const reread = vi.fn(async () => {
      await waiting;
      return original("get_automation_control");
    });
    readControl.mockImplementation(reread);
    const mcp = battleSnapshot({ source: "mcp", runId: "mcp" });
    await act(async () => { control(mcp); publish("battle-run-started", mcp); });
    await act(async () => {
      control(mcp, "awaitingDecision");
      publish("automation-status", { ...mcp, status: "paused", battleRevision: 2 }, "编队检查未通过，已暂停，等待处理");
      emit("team-verification-updated", 3, {
        runId: mcp.runId, checkId: 1,
        issues: [{ slotIndex: 0, kind: "servant", expectedName: "玛修", reason: "从者不匹配" }],
      });
    });
    expect(screen.getByRole("button", { name: "重新检查" })).toBeEnabled();
    expect(reread).toHaveBeenCalled();
    await act(async () => release());
    await click("重新检查");
    expect(invoke).toHaveBeenCalledWith("resolve_team_verification", { runId: mcp.runId, checkId: 1, decision: "retry" });
  });

  it("can pause from the panel before the MCP identity arrives without logging to the previous run", async () => {
    const { publish, control } = mockBattleWindow("none");
    const click = await openRunSettings();
    const previous = battleSnapshot({ status: "finished", battleRevision: 79, endedAtMs: Date.now() });
    await act(async () => publish("automation-status", previous, "上一场已完成"));
    const mcp = battleSnapshot({ source: "mcp", runId: "mcp-new", battleRevision: 80, maxRuns: 5 });
    await act(async () => control(mcp));
    expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
    await click(/^运行状态/);
    expect(screen.queryByRole("button", { name: "停止战斗" })).toBeNull();
    await click("暂停任务");
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { kind: "battle", runId: mcp.runId, paused: true });
    await click("操作日志");
    expect(screen.getByText("上一场已完成")).toBeVisible();
    expect(screen.queryByText(/已请求暂停/)).toBeNull();

    await act(async () => publish("battle-run-started", mcp));
    await click("继续任务");
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { kind: "battle", runId: mcp.runId, paused: false });
    await act(async () => publish("automation-status", {
      ...mcp, battleRevision: 81, status: "paused",
    }, "自动化已暂停"));
    expect(screen.getByRole("button", { name: "暂停任务" })).toBeEnabled();
    await click("操作日志");
    expect(screen.queryByText("上一场已完成")).toBeNull();
    expect(screen.getByText(/已请求暂停/)).toBeVisible();
    expect(screen.getByText("自动化已暂停")).toBeVisible();
  });

  it("pauses, resumes and stops an MCP battle from the shared status panel", async () => {
    const { publish, control } = mockBattleWindow("runStatus");
    const mcp = battleSnapshot({ source: "mcp" });
    const target = { kind: "battle", runId: mcp.runId };
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");

    await act(async () => publish("battle-run-started", mcp));
    await act(async () => control(mcp));
    await user.click(screen.getByRole("button", { name: "暂停任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { ...target, paused: true });
    expect(screen.getByRole("button", { name: "停止战斗" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "继续任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { ...target, paused: false });
    expect(screen.getByRole("button", { name: "暂停任务" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "停止战斗" }));

    expect(invoke).toHaveBeenCalledWith("stop_automation");
    expect(invoke).not.toHaveBeenCalledWith("start_automation", expect.anything());
  });

  it("keeps the project selected while an external project refresh is pending", async () => {
    let onExternalProjectsUpdated: Parameters<typeof listen>[1] | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "external-projects-updated") onExternalProjectsUpdated = handler;
      return () => {};
    });
    installAppMock("project-1");
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");

    const mock = vi.mocked(invoke).getMockImplementation()!;
    let finishRefresh: (list: Project[]) => void = () => {};
    const refreshedProjects = new Promise<Project[]>((resolve) => { finishRefresh = resolve; });
    vi.mocked(invoke).mockImplementation(((command, args) =>
      command === "list_projects" ? refreshedProjects : mock(command, args)
    ) as typeof invoke);
    await act(async () => onExternalProjectsUpdated?.({
      event: "external-projects-updated", id: 0, payload: null,
    }));
    await user.click(screen.getByRole("button", { name: "第一套" }));
    await user.type(screen.getByRole("textbox", { name: "搜索队伍" }), "第二");
    await user.click(screen.getByRole("button", { name: /第二套/ }));

    await act(async () => finishRefresh([
      ...projects,
      { apRecoveryOrder: projects[0].apRecoveryOrder, id: "project-3", name: "MCP 编队", slots: createInitialProjectSlots() },
    ]));

    expect(screen.getByRole("button", { name: "第二套" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "第二套" }));
    await user.clear(screen.getByRole("textbox", { name: "搜索队伍" }));
    expect(screen.getByRole("button", { name: /MCP 编队/ })).toBeVisible();
  });

  it("keeps both bottom panels collapsed when battle automation starts with no popup", async () => {
    installAppMock("project-1", { battleStartPanel: "none" });
    const user = userEvent.setup();
    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "指令设置" }));
    await user.click(await screen.findByRole("button", { name: "运行设置" }));
    await user.click(await screen.findByRole("button", { name: "开始任务" }));

    expect(
      screen.queryByRole("button", { name: "关闭运行状态" })
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "关闭操作日志" })
    ).not.toBeInTheDocument();
  });

  it("keeps the shared operation log collapsed when CE automation starts", async () => {
    installAppMock("project-1");
    const user = userEvent.setup();

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /操作日志/ }));
    expect(
      screen.getByRole("button", { name: "关闭操作日志" })
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "主页" }));
    await user.click(screen.getByRole("button", { name: "强化" }));
    await user.click(
      screen.getByRole("button", { name: "开始制作丸子" })
    );

    expect(
      screen.queryByRole("button", { name: "关闭操作日志" })
    ).not.toBeInTheDocument();
  });

  it("shows environment setup progress in the normal operation log and removes its listener", async () => {
    let logHandler: ((message: string, level: "info" | "warn") => void) | undefined;
    const unlisten = vi.fn();
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "operation-log") {
        logHandler = (message, level) => handler({ event, id: 0, payload: { message, level } } as Parameters<typeof handler>[0]);
        return unlisten;
      }
      return () => {};
    });
    installAppMock("project-1");
    const user = userEvent.setup();
    const view = renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    act(() => {
      logHandler?.("正在安装并验证系统证书…", "info");
      logHandler?.("抓包环境配置失败：无法取得 root 权限", "warn");
    });
    await user.click(screen.getByRole("button", { name: /操作日志/ }));
    expect(screen.getByText("正在安装并验证系统证书…")).toBeInTheDocument();
    expect(screen.getByText("抓包环境配置失败：无法取得 root 权限")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: /显示调试/ })).not.toBeChecked();
    view.unmount();
    await act(async () => {});
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("routes runtime diagnostics into the hidden debug operation log", async () => {
    let debugLogHandler: ((message: string) => void) | null = null;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "operation-debug-log") {
        debugLogHandler = (message) =>
          handler({
            event: "operation-debug-log",
            id: 0,
            payload: { message },
          } as Parameters<typeof handler>[0]);
      }
      return () => {};
    });
    installAppMock("project-1");
    const user = userEvent.setup();

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    act(() => {
      debugLogHandler?.(
        "[mash-cv stderr] [scrcpy] first frame decoded (1920x1080)"
      );
    });

    await user.click(screen.getByRole("button", { name: /操作日志/ }));
    expect(
      screen.queryByText("[mash-cv stderr] [scrcpy] first frame decoded (1920x1080)")
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("checkbox", { name: /显示调试/ }));
    expect(
      screen.getByText("[mash-cv stderr] [scrcpy] first frame decoded (1920x1080)")
    ).toBeInTheDocument();
  });

  it("opens the independent friend point summon page", async () => {
    installAppMock("project-1");
    const user = userEvent.setup();

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "主页" }));
    await user.click(screen.getByRole("button", { name: "工具" }));
    await user.click(screen.getByRole("button", { name: "友情点召唤" }));

    expect(
      screen.getByRole("button", { name: "开始召唤" })
    ).toBeInTheDocument();
    expect(
      screen.getByText("每批 100 次")
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "返回" }));
    expect(screen.getByRole("navigation", { name: "主页菜单" })).toBeInTheDocument();
  });

  it("keeps rank-up quests available on both servers without leaving the page", async () => {
    installAppMock("project-1");
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "主页" }));
    await user.click(screen.getByRole("button", { name: "战斗" }));
    await user.click(screen.getByRole("button", { name: "强化任务" }));
    expect(screen.getByRole("button", { name: "截取游戏画面" })).toBeEnabled();

    await user.click(screen.getByRole("button", { name: "日服" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "国服" }));
    await screen.findByRole("button", { name: "国服" });
    expect(screen.getByRole("button", { name: "截取游戏画面" })).toBeEnabled();
    await user.click(screen.getByRole("radio", { name: "按顺序完成所有强化任务" }));
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeEnabled();

    await user.click(screen.getByRole("button", { name: "国服" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "日服" }));
    await screen.findByRole("button", { name: "日服" });
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeEnabled();
    expect(screen.getByRole("radio", { name: "按顺序完成所有强化任务" })).toBeChecked();
  });

  it("shows a late interlude rejection only on returning to that workflow", async () => {
    const { click, openQuest, startInterlude } = await openQuestWindow("none");
    let rejectStart!: (reason: string) => void;
    startInterlude.mockImplementationOnce(() => new Promise((_, reject) => { rejectStart = reject; }));
    await openQuest("幕间物语");
    await click("开始幕间物语");
    await click("返回");
    await openQuest("强化任务");
    await act(async () => rejectStart("当前账号正在抓包，请先停止抓包"));
    expect(screen.queryByText(/当前账号正在抓包/)).toBeNull();

    await click("返回");
    await openQuest("幕间物语");
    expect(screen.getByRole("alert")).toHaveTextContent("当前账号正在抓包");
    expect(screen.getByRole("button", { name: "开始幕间物语" })).toBeEnabled();
    expect(startInterlude).toHaveBeenCalledOnce();
  });

  it.each(["control first", "business first", "reread"])("never gives the interlude page control of a competing MCP battle (%s)", async order => {
    const { click, openQuest, publish, startInterlude, control, setBattle } = await openQuestWindow("none");
    await openQuest("幕间物语");
    const mcp = battleSnapshot({ source: "mcp", maxRuns: 5 });
    if (order === "control first") await act(async () => control(mcp));
    if (order !== "reread") await act(async () => publish("battle-run-started", mcp));
    startInterlude.mockImplementationOnce(async () => {
      if (order === "reread") setBattle(mcp);
      else publish("automation-status", { ...mcp, battleRevision: 2 }, "正在连接 ADB…");
      throw "已有战斗正在运行";
    });
    await click("开始幕间物语");
    expect(await screen.findByRole("alert")).toHaveTextContent("已有战斗正在运行");
    if (order !== "control first") await act(async () => control(mcp));
    if (order === "reread") {
      await act(async () => publish("automation-status", { ...mcp, battleRevision: 2 }, "正在连接 ADB…"));
    }
    await act(async () => publish("automation-status", { ...mcp, status: "running", battleRevision: 3 }, "自动化已启动"));
    expect(screen.getByRole("alert")).toHaveTextContent("已有战斗正在运行");
    expect(screen.queryByRole("button", { name: /暂停任务|继续任务|停止/ })).toBeNull();
    expect(invoke).not.toHaveBeenCalledWith("set_automation_run_paused", expect.anything());
    expect(invoke).not.toHaveBeenCalledWith("stop_automation");
    expect(screen.getByRole("button", { name: "开始幕间物语" })).toBeEnabled();
    await click("操作日志");
    expect(screen.getByText("正在连接 ADB…")).toBeVisible();
    await click(/^运行状态/);
    expect(screen.getByText("0 次 / 5 次")).toBeVisible();
    await click("暂停任务");
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { kind: "battle", runId: mcp.runId, paused: true });
    await click("停止战斗");
    expect(invoke).toHaveBeenCalledWith("stop_automation");
  });

  it.each(["running", "paused"] as const)("keeps the %s rank-up run when an interlude start is rejected", async status => {
    const { click, publish, startInterlude, switchFromRankUp } = await openQuestWindow("none", status === "running");
    const rank = await switchFromRankUp(status);
    startInterlude.mockImplementationOnce(async () => {
      if (status === "running") publish("automation-status", { ...rank, battleRevision: 3 }, "正在选择助战");
      throw "已有战斗正在运行";
    });
    await click("开始幕间物语");
    expect(await screen.findByRole("alert")).toHaveTextContent("已有战斗正在运行");
    expect(screen.queryByRole("button", { name: /暂停任务|继续任务|停止/ })).toBeNull();
    await click("操作日志");
    expect(screen.getByText("强化任务已完成两轮")).toBeVisible();
    await click(/^运行状态/);
    expect(screen.getByText("2 次")).toBeVisible();
    expect(screen.queryByText("战斗记录")).toBeNull();
    const action = status === "paused" ? "继续任务" : "暂停任务";
    expect(screen.getByRole("button", { name: action })).toBeEnabled();
    await click("关闭运行状态");
    await click("返回");
    await click("战斗");
    await click("强化任务");
    expect(screen.getByRole("radio", { name: "按顺序完成所有强化任务" })).toBeChecked();
    await click(action);
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", {
      kind: "battle", runId: rank.runId, paused: status !== "paused",
    });
    await click("停止");
    expect(invoke).toHaveBeenCalledWith("stop_automation");
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "start_rank_up_quest_automation")).toHaveLength(1);
  });

  it("logs a worker creation failure once even when the start command also rejects", async () => {
    const { click, openQuest, publish, startInterlude, control } = await openQuestWindow("operationLog");
    await openQuest("幕间物语");
    const run = battleSnapshot({ source: "interlude" });
    const errorMessage = "无法启动战斗任务";
    startInterlude.mockImplementationOnce(async () => {
      publish("battle-run-started", run);
      control(run);
      publish("automation-status", {
        ...run, status: "error", battleRevision: 2, endedAtMs: Date.now(), errorMessage,
      }, `启动失败: ${errorMessage}`);
      throw errorMessage;
    });
    await click("开始幕间物语");
    expect(await screen.findByRole("alert")).toHaveTextContent(errorMessage);
    expect(screen.queryByRole("button", { name: /暂停任务|继续任务/ })).toBeNull();
    await click("关闭操作日志");
    await click("返回");
    await click("操作日志");
    expect(screen.getByText(`启动失败: ${errorMessage}`)).toBeVisible();
    await click(/^运行状态/);
    expect(screen.queryByRole("button", { name: /暂停任务|继续任务/ })).toBeNull();
    expect(screen.queryByRole("button", { name: "停止战斗" })).toBeNull();
  });

  it.each(["before", "after"])("keeps a failed interlude's logs and time when control goes idle %s the failure and launch returns last", async idle => {
    const { click, publish, switchFromRankUp, startInterlude, control } = await openQuestWindow("operationLog");
    const rank = await switchFromRankUp("running");
    const startedAtMs = Date.now() - 5_000;
    const next = battleSnapshot({ source: "interlude", runId: "interlude", battleRevision: 4, startedAtMs });
    let acknowledge!: () => void;
    startInterlude.mockImplementationOnce(async () => {
      publish("automation-status", { ...rank, battleRevision: 3, status: "finished", endedAtMs: startedAtMs }, "强化任务结束");
      publish("battle-run-started", next);
      control(next);
      publish("automation-status", { ...next, battleRevision: 5 }, "正在连接 ADB…");
      return new Promise(resolve => { acknowledge = () => resolve(next.runId); });
    });
    await click("开始幕间物语");
    expect(screen.getByRole("button", { name: "暂停任务" })).toBeEnabled();
    if (idle === "before") {
      await act(async () => control(null));
      expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
      expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
    }
    await act(async () => publish("automation-status", {
      ...next, battleRevision: 6, status: "error", endedAtMs: startedAtMs + 2_000, errorMessage: "设备已断开",
    }, "启动失败: 设备已断开"));
    expect(screen.queryByRole("button", { name: /暂停任务|继续任务|停止/ })).toBeNull();
    expect(screen.getByText("正在连接 ADB…")).toBeVisible();
    expect(screen.getByText("启动失败: 设备已断开")).toBeVisible();
    expect(screen.queryByText("强化任务结束")).toBeNull();
    if (idle === "after") await act(async () => control(next, "finishing"));
    await click(/^运行状态/);
    if (idle === "after") {
      expect(screen.getAllByRole("status").map(el => el.textContent)).toContain("战斗 · 正在收尾");
      await act(async () => control(null));
      expect(screen.queryByText("正在收尾")).toBeNull();
    }
    await act(async () => acknowledge());
    expect(screen.queryByRole("button", { name: "关闭操作日志" })).toBeNull();
    expect(screen.getByText("2 秒")).toBeVisible();
    expect(screen.getByText("设备已断开")).toBeVisible();
    expect(screen.queryByRole("button", { name: /暂停任务|继续任务|停止/ })).toBeNull();
    await click("操作日志");
    expect(screen.getByText("正在连接 ADB…")).toBeVisible();
    expect(screen.getByText("启动失败: 设备已断开")).toBeVisible();
    await click("关闭操作日志");
    expect(screen.getByRole("button", { name: "开始幕间物语" })).toBeEnabled();
    await click("返回");
    await click("战斗");
    await click("编队/开始");
    await click("指令设置");
    await click("运行设置");
    expect(screen.getByRole("button", { name: "开始任务" })).toBeEnabled();
  });

  it("keeps the first interlude progress and does not reopen a dismissed log on a late start notification or response", async () => {
    const { click, emit, publish, switchFromRankUp, startInterlude, control } = await openQuestWindow("operationLog");
    const rank = await switchFromRankUp("running");
    const next = battleSnapshot({ source: "interlude", runId: "interlude", battleRevision: 4 });
    const progress = {
      ...next, battleRevision: 6, status: "running" as const, completedRuns: 1, lastCompletedAtMs: Date.now(),
      apRecoveryUsage: { ...EMPTY_AP_RECOVERY_USAGE, gold: 1 },
    };
    let acknowledge!: () => void;
    startInterlude.mockImplementationOnce(async () => {
      publish("automation-status", { ...rank, battleRevision: 3, status: "finished", endedAtMs: Date.now() }, "强化任务结束");
      publish("battle-run-progress", progress);
      return new Promise(resolve => { acknowledge = () => resolve(next.runId); });
    });
    await click("开始幕间物语");
    await click("关闭操作日志");
    await act(async () => {
      emit("battle-run-started", 4, next);
      const log = { ...next, battleRevision: 5, message: "正在连接 ADB…", level: "info", state: "Starting" };
      emit("automation-status", 5, log);
      emit("battle-run-progress", 6, progress);
      emit("automation-status", 5, log);
      acknowledge();
    });
    expect(screen.queryByRole("button", { name: "关闭操作日志" })).toBeNull();
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
    // The rank-up control has not yet been replaced. The new business ID alone cannot pause it.
    expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
    await act(async () => control(next, "running"));
    await click("暂停任务");
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { kind: "battle", runId: next.runId, paused: true });
    await click("操作日志");
    expect(screen.getByText("正在连接 ADB…")).toBeVisible();
    await click(/^运行状态/);
    expect(screen.getByText("1 次")).toBeVisible();
    expect(screen.getByAltText("黄金果实")).toBeVisible();
    expect(screen.getByRole("button", { name: "停止战斗" })).toBeEnabled();
  });

  it.each(["日服", "国服"])("opens Interlude automation from the %s battle menu", async (server) => {
    installAppMock("project-1");
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    if (server === "国服") {
      await user.click(screen.getByRole("button", { name: "日服" }));
      await user.click(await screen.findByRole("menuitemradio", { name: "国服" }));
      await screen.findByRole("button", { name: "国服" });
    }
    await user.click(screen.getByRole("button", { name: "主页" }));
    await user.click(screen.getByRole("button", { name: "战斗" }));
    await user.click(screen.getByRole("button", { name: "幕间物语" }));
    expect(screen.getByRole("heading", { name: "幕间物语" })).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "按顺序完成所有幕间物语" }));
    await user.click(screen.getByRole("button", { name: "开始幕间物语" }));
    expect(invoke).toHaveBeenCalledWith("start_interlude_automation", expect.objectContaining({
      workflow: { mode: "all", captureId: null, candidateId: null },
    }));
  });

  it("keeps the current server and rank-up workflow when the server switch is rejected", async () => {
    installAppMock("project-1", { serverChangeError: "runner is busy" });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "主页" }));
    await user.click(screen.getByRole("button", { name: "战斗" }));
    await user.click(screen.getByRole("button", { name: "强化任务" }));
    await user.click(screen.getByRole("radio", { name: "按顺序完成所有强化任务" }));
    await user.click(screen.getByRole("button", { name: "日服" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "国服" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("runner is busy");
    expect(vi.mocked(invoke).mock.calls.filter(([name]) => name === "get_servants")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "日服" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "按顺序完成所有强化任务" })).toBeChecked();
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeEnabled();
  });

  it("shares formation party selection and settings on the rank-up quest page", async () => {
    installAppMock("project-1");
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "主页" }));
    await user.click(screen.getByRole("button", { name: "战斗" }));
    await user.click(screen.getByRole("button", { name: "强化任务" }));
    await user.click(screen.getByRole("button", { name: "第一套" }));
    await user.type(screen.getByRole("textbox", { name: "搜索队伍" }), "第二");
    await user.click(screen.getByRole("button", { name: /第二套/ }));
    expect(invoke).toHaveBeenCalledWith("set_active_project_id", { activeProjectId: "project-2" });
    expect(screen.getByRole("button", { name: "第二套" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "队伍操作" }));
    await user.click(screen.getByRole("menuitem", { name: "队伍设置" }));
    expect(screen.getByRole("dialog", { name: "队伍设置" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "关闭队伍设置" }));
    expect(screen.getByRole("heading", { name: "强化任务" })).toBeInTheDocument();
  });

  it("keeps the team page as the startup view and routes through the home battle menu", async () => {
    installAppMock("project-1");
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "主页" })).toBeInTheDocument();
    for (const label of ["友情点抽取", "强化概念礼装", "强化任务", "强化从者"]) {
      expect(screen.queryByRole("button", { name: label })).not.toBeInTheDocument();
    }

    await user.click(screen.getByRole("button", { name: "主页" }));
    expect(screen.getByRole("navigation", { name: "主页菜单" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "战斗" }));
    expect(screen.getByRole("button", { name: "编队/开始" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "强化任务" }));
    expect(screen.getByText("强化任务")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "返回" }));
    expect(screen.getByRole("navigation", { name: "主页菜单" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "战斗" }));
    await user.click(screen.getByRole("button", { name: "编队/开始" }));
    expect(await screen.findByText("第一套")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "指令设置" }));
    await user.click(screen.getByRole("button", { name: "队伍操作" }));
    expect(screen.queryByRole("menuitem", { name: "主页" })).not.toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "队伍设置" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "返回队伍" }));
    await user.click(screen.getByRole("button", { name: "主页" }));
    expect(screen.getByRole("navigation", { name: "主页菜单" })).toBeInTheDocument();
  });

  it("opens the self-check dialog from the menu event", async () => {
    let selfCheckHandler: (() => void) | null = null;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "self-check-requested") {
        selfCheckHandler = () =>
          handler({
            event: "self-check-requested",
            id: 0,
            payload: null,
          } as Parameters<typeof handler>[0]);
      }
      return () => {};
    });
    installAppMock("project-1");

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    await act(async () => {
      selfCheckHandler?.();
    });

    expect(invoke).toHaveBeenCalledWith("get_self_check_status");
    expect(await screen.findByText("自检结果")).toBeInTheDocument();
    expect(screen.getByText("0.5.4")).toBeInTheDocument();
    expect(screen.getByText("2026.05.08-runtime1")).toBeInTheDocument();
    expect(screen.getByText("v2 / 目标 v2")).toBeInTheDocument();
    expect(await screen.findByText("3 骑")).toBeInTheDocument();
    expect(await screen.findByText("5 张")).toBeInTheDocument();
  });

  it("shows self-check failures in the dialog", async () => {
    let selfCheckHandler: (() => void) | null = null;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "self-check-requested") {
        selfCheckHandler = () =>
          handler({
            event: "self-check-requested",
            id: 0,
            payload: null,
          } as Parameters<typeof handler>[0]);
      }
      return () => {};
    });
    installAppMock("project-1", { selfCheckError: "boom" });

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    await act(async () => {
      selfCheckHandler?.();
    });

    expect(await screen.findByText(/自检失败：Error: boom/)).toBeInTheDocument();
  });

  it("opens the independent resolution tool from its menu event without resetting", async () => {
    let openTool: (() => void) | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "device-resolution-requested") {
        openTool = () => handler({ event, id: 0, payload: null } as Parameters<typeof handler>[0]);
      }
      return () => {};
    });
    installAppMock("project-1");
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await act(async () => openTool?.());
    expect(await screen.findByRole("dialog", { name: "重置设备分辨率" })).toBeInTheDocument();
    expect(await screen.findByText("emulator-5554")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("get_device_resolution");
    expect(invoke).not.toHaveBeenCalledWith("reset_device_resolution", expect.anything());
  });

  it("opens resource management from the menu event and returns to the team page", async () => {
    let resourceHandler: (() => void) | null = null;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "resource-manager-requested") {
        resourceHandler = () =>
          handler({
            event: "resource-manager-requested",
            id: 0,
            payload: null,
          } as Parameters<typeof handler>[0]);
      }
      return () => {};
    });
    installAppMock("project-1");
    const user = userEvent.setup();

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    await act(async () => {
      resourceHandler?.();
    });

    expect(await screen.findByText("CV 运行时")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "关闭设置" }));

    expect(invoke).toHaveBeenCalledWith("cancel_resource_downloads");
    expect(await screen.findByText("第一套")).toBeInTheDocument();
  });

  it.each(["daily", "manual"] as const)("opens release notes only for an available update after a %s check", async (source) => {
    const checkManually = captureManualUpdateCheck();
    installAppMock("project-1", { shouldCheckUpdatesToday: source === "daily" });
    const notes = "v0.8.0\n\n### 修复\n\n- **启动问题**\n  - 改进 `mash` 启动流程。\n\nv0.7.27\n\n1. 提升识别稳定性。";
    vi.mocked(checkApplicationUpdate).mockResolvedValue({
      version: "0.8.0",
      currentVersion: "0.7.26",
      body: notes,
      close: vi.fn().mockResolvedValue(undefined),
    } as unknown as Update);
    const user = userEvent.setup();

    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    if (source === "manual") {
      expect(screen.queryByRole("button", { name: "更新日志" })).not.toBeInTheDocument();
      await act(async () => checkManually());
    }

    const panel = await screen.findByRole("region", { name: "更新日志" });
    const log = within(panel);
    expect(log.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent))
      .toEqual(["v0.8.0", "v0.7.27"]);
    expect(log.getByRole("heading", { name: "修复" })).toBeVisible();
    const parentItem = log.getByText("启动问题").closest("li");
    expect(parentItem).toBeInTheDocument();
    expect(log.getByText("启动问题").tagName).toBe("STRONG");
    expect(log.getByText("mash").tagName).toBe("CODE");
    expect(parentItem?.querySelector("ul li")).toHaveTextContent("改进 mash 启动流程。");
    expect(log.getByText("提升识别稳定性。").closest("ol")).toBeInTheDocument();
    const tab = screen.getByRole("button", { name: "更新日志" });
    expect(tab).toHaveAttribute("aria-pressed", "true");
    await user.click(screen.getByRole("button", { name: "操作日志" }));
    expect(panel).not.toBeInTheDocument();
    await user.click(tab);
    expect(screen.getByRole("region", { name: "更新日志" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "关闭操作日志" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "关闭更新日志" }));
    expect(tab).toHaveAttribute("aria-pressed", "false");
  });

  it.each(["daily", "manual"] as const)("keeps the release notes tab hidden when a %s check finds no update", async (source) => {
    const checkManually = captureManualUpdateCheck();
    installAppMock("project-1", { shouldCheckUpdatesToday: source === "daily" });

    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    if (source === "manual") {
      await act(async () => checkManually());
      expect(screen.getByText("当前已是最新版本")).toBeVisible();
    } else {
      await waitFor(() => expect(invoke).toHaveBeenCalledWith(
        "mark_update_checked_today", { date: expect.any(String) },
      ));
    }
    expect(screen.queryByRole("button", { name: "更新日志" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "更新日志" })).not.toBeInTheDocument();
  });

  it.each([
    ["download", "下载连接中断"],
    ["busy", "请先停止设备任务"],
    ["installer", "安装器启动失败"],
  ] as const)("reserves the updater only after download and retries a %s failure", async (failure, message) => {
    const checkManually = captureManualUpdateCheck();
    let finishDownload!: () => void;
    const pendingDownload = new Promise<void>((resolve) => { finishDownload = resolve; });
    const download = vi.fn(async (onEvent: (event: DownloadEvent) => void) => {
      await pendingDownload;
      onEvent({ event: "Finished" });
    });
    const install = vi.fn<() => Promise<void>>().mockResolvedValue(undefined);
    const beginApplicationUpdate = vi.fn<() => Promise<void>>().mockResolvedValue(undefined);
    if (failure === "download") {
      download.mockImplementationOnce(async () => {
        await pendingDownload;
        throw new Error(message);
      });
    } else if (failure === "busy") {
      beginApplicationUpdate.mockRejectedValueOnce(new Error(message));
    } else {
      install.mockRejectedValueOnce(new Error(message));
    }
    vi.mocked(checkApplicationUpdate).mockResolvedValue({
      version: "0.8.0",
      currentVersion: "0.7.26",
      download,
      install,
      close: vi.fn().mockResolvedValue(undefined),
    } as unknown as Update);
    installAppMock("project-1", { beginApplicationUpdate });
    const user = userEvent.setup();

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    await act(async () => {
      checkManually();
    });

    expect(await screen.findByRole("region", { name: "更新日志" })).toBeVisible();
    expect(screen.getByText("该版本暂无更新说明。")).toBeVisible();
    expect(screen.getByText("Mash 0.8.0 已可用，当前版本为 0.7.26。")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "更新" }));

    expect(download).toHaveBeenCalledTimes(1);
    expect(beginApplicationUpdate).not.toHaveBeenCalled();
    expect(install).not.toHaveBeenCalled();
    await act(async () => finishDownload());
    expect(await screen.findByText(new RegExp(`更新失败：.*${message}`))).toBeVisible();
    expect(beginApplicationUpdate).toHaveBeenCalledTimes(failure === "download" ? 0 : 1);
    expect(install).toHaveBeenCalledTimes(failure === "installer" ? 1 : 0);

    await user.click(screen.getByRole("button", { name: "更新" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "更新日志" })).not.toBeInTheDocument());
    expect(screen.queryByRole("region", { name: "更新日志" })).not.toBeInTheDocument();
    expect(download).toHaveBeenCalledTimes(failure === "download" ? 2 : 1);
    expect(install).toHaveBeenCalledTimes(failure === "installer" ? 2 : 1);
    const reservations = vi.mocked(invoke).mock.calls.map(([command]) => command).filter(
      (command) => command === "begin_application_update" || command === "finish_application_update",
    );
    const successfulAttempt = ["begin_application_update", "finish_application_update"];
    const firstAttempt = {
      download: [],
      busy: ["begin_application_update"],
      installer: successfulAttempt,
    }[failure];
    expect(reservations).toEqual([...firstAttempt, ...successfulAttempt]);
    if (failure === "installer") {
      expect(invoke).toHaveBeenCalledWith("finish_application_update", { installedVersion: null });
    }
    expect(screen.queryByText("立即重启")).not.toBeInTheDocument();
  });

  it.each(["light", "dark"] as const)("offers an optional restart after installation in %s mode", async (theme) => {
    const checkManually = captureManualUpdateCheck();
    const restart = vi.fn().mockResolvedValue(undefined);
    installAppMock("project-1", {
      finishApplicationUpdate: (version) => version === "0.8.0" ? version : null,
      restartAfterUpdate: restart,
    });
    const install = vi.fn().mockResolvedValue(undefined);
    vi.mocked(checkApplicationUpdate).mockResolvedValue({
      version: "0.8.0", currentVersion: "0.7.26",
      download: vi.fn().mockResolvedValue(undefined), install, close: vi.fn().mockResolvedValue(undefined),
    } as unknown as Update);
    const user = userEvent.setup();
    renderWithTheme(<Theme appearance={theme}>
      <App theme={theme} themePreference={theme} onThemeChange={vi.fn()} />
    </Theme>);
    await screen.findByText("第一套");
    await act(async () => checkManually());
    await user.click(await screen.findByRole("button", { name: "更新" }));
    const dialog = await screen.findByRole("alertdialog", { name: "更新安装完成" });
    expect(dialog).toHaveTextContent("0.8.0");
    expect(dialog).toHaveTextContent("所有账号窗口");
    expect(restart).not.toHaveBeenCalled();
    if (theme === "dark") {
      await user.click(within(dialog).getByRole("button", { name: "稍后重启" }));
      expect(restart).not.toHaveBeenCalled();
      expect(screen.queryByRole("button", { name: "更新" })).not.toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: "重启生效" }));
    }
    await user.click(screen.getByRole("button", { name: "立即重启" }));
    expect(restart).toHaveBeenCalledTimes(1);
    expect(install).toHaveBeenCalledTimes(1);
  });

  it("keeps restart available in another account window and lets the user retry a failed request", async () => {
    const restart = vi.fn().mockRejectedValueOnce(new Error("请求失败")).mockResolvedValue(undefined);
    installAppMock("project-1", { pendingRestartVersion: "0.8.0", restartAfterUpdate: restart });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await user.click(await screen.findByRole("button", { name: "重启生效" }));
    await user.click(screen.getByRole("button", { name: "立即重启" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("请求失败");
    await user.click(screen.getByRole("button", { name: "立即重启" }));
    expect(restart).toHaveBeenCalledTimes(2);
  });

  it("replaces a matching update in another window without prompting or reinstalling", async () => {
    installAppMock("project-1", { shouldCheckUpdatesToday: true });
    const close = vi.fn().mockResolvedValue(undefined);
    vi.mocked(checkApplicationUpdate).mockResolvedValue({
      currentVersion: "0.7.26", version: "0.8.0", close,
    } as unknown as Update);
    let notify: Parameters<typeof listen>[1] | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "application-restart-pending") notify = handler;
      return () => {};
    });
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByRole("button", { name: "更新" });
    await act(async () => notify?.({ event: "application-restart-pending", id: 1, payload: "0.8.0" }));
    expect(await screen.findByRole("button", { name: "重启生效" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "更新" })).not.toBeInTheDocument();
    expect(screen.queryByText("立即重启")).not.toBeInTheDocument();
    expect(close).toHaveBeenCalled();
  });

  it("opens settings as a page, switches sections and returns to the selected project", async () => {
    installAppMock("project-1");
    const user = userEvent.setup();

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();

    const settingsItem = await revealSettings(user);
    expect(screen.queryByRole("main", { name: "设置" })).not.toBeInTheDocument();
    expect(screen.getByText("第一套")).toBeVisible();
    await user.click(settingsItem);

    expect(await screen.findByRole("heading", { name: "外观" })).toBeInTheDocument();
    expect(screen.getByRole("main", { name: "设置" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByText("第一套")).not.toBeVisible();
    expect(screen.getByRole("button", { name: "基础设置" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "阈值设置" }));

    expect(
      await screen.findByText("此处为全局设置；若只想针对某个队伍进行设置，请前往队伍设置页面。")
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "队伍管理" }));

    expect(await screen.findByRole("button", { name: "导入队伍" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "导出队伍" })).toBeInTheDocument();
    expect(screen.getByText("第一套")).not.toBeVisible();

    await user.click(screen.getByRole("button", { name: "资源管理" }));

    expect(await screen.findByText("CV 运行时")).toBeInTheDocument();
    expect(screen.getByText("CV 运行时")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "关闭设置" }));
    expect(await screen.findByText("第一套")).toBeInTheDocument();
    expect(screen.queryByRole("main", { name: "设置" })).not.toBeInTheDocument();
  });

  it("allows command setup when custom card rules reference removed servants", async () => {
    const user = userEvent.setup();
    const slots = createInitialProjectSlots();
    slots[0] = { ...slots[0], servantId: 1 };
    const invalidProject: Project = {
      apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
      id: "project-invalid-rule",
      name: "失效规则",
      advancedMode: true,
      slots,
      grandCardStrategy: {
        customRules: [
          {
            id: "rule_1",
            name: "自定义规则",
            slots: [
              { servantId: 999, kind: "any", color: "buster" },
              { servantId: 1, kind: "any", color: "any" },
              { servantId: 1, kind: "np", color: "buster" },
            ],
          },
        ],
      },
    };
    mockInvoke(async (cmd: string) => {
      switch (cmd) {
        case "get_packet_capture_workspace":
        return { capture: { phase: "idle", serial: null, message: "", warnings: [], retryAfterMs: 1000 }, history: { revision: 0, records: [], defaultRecordId: null } };
      case "setup_packet_capture":
        return { serial: "device", packageName: "com.bilibili.fatego", reqableVersion: "3.3.5", message: "环境配置完成" };
      case "get_runtime_status":
        case "get_asset_bundle_status":
          return { installed: true };
        case "get_servants":
          return [
            {
              id: 1,
              variantKey: "1",
              name_cn: "甲",
              name_jp: "甲",
              name_en: "A",
              class: "Saber",
              rarity: 5,
              noblePhantasmCard: "buster",
            },
          ];
        case "get_craft_essences":
          return [];
        case "list_projects":
          return [invalidProject];
        case "get_grand_class_definitions":
          return [];
        case "get_active_project_id":
          return invalidProject.id;
        case "get_device_connection": return generalConnection;
        case "check_device":
          return { connected: false, deviceName: null };
        case "get_server":
          return "JP";
        case "should_check_updates_today":
          return false;
        default:
          return null;
      }
    });

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("失效规则")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "指令设置" }));

    expect(await screen.findByText("冠位配置")).toBeInTheDocument();
    expect(screen.queryByText("需要修复出牌规则")).not.toBeInTheDocument();
  });

  it("saves an adb screenshot from the menu event", async () => {
    let screenshotHandler: (() => void) | null = null;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "save-adb-screenshot-requested") {
        screenshotHandler = () =>
          handler({
            event: "save-adb-screenshot-requested",
            id: 0,
            payload: null,
          } as Parameters<typeof handler>[0]);
      }
      return () => {};
    });
    mockInvoke(async (cmd: string) => {
      if (cmd === "save_device_screenshot") return "/tmp/mash-screenshot.png";
      switch (cmd) {
        case "get_packet_capture_workspace":
        return { capture: { phase: "idle", serial: null, message: "", warnings: [], retryAfterMs: 1000 }, history: { revision: 0, records: [], defaultRecordId: null } };
      case "setup_packet_capture":
        return { serial: "device", packageName: "com.bilibili.fatego", reqableVersion: "3.3.5", message: "环境配置完成" };
      case "get_runtime_status":
        case "get_asset_bundle_status":
          return { installed: true };
        case "get_servants":
        case "get_craft_essences":
          return [];
        case "list_projects":
          return projects;
        case "get_grand_class_definitions":
          return [];
        case "get_active_project_id":
          return "project-1";
        case "get_device_connection": return generalConnection;
        case "check_device":
          return { connected: false, deviceName: null };
        case "get_server":
          return "JP";
        case "should_check_updates_today":
          return false;
        default:
          return null;
      }
    });

    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );

    expect(await screen.findByText("第一套")).toBeInTheDocument();
    await act(async () => {
      screenshotHandler?.();
    });

    expect(invoke).toHaveBeenCalledWith("save_device_screenshot");
    expect(await screen.findByText("截图已保存: /tmp/mash-screenshot.png")).toBeInTheDocument();
  });
});
