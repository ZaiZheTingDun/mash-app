import { commandEditorDevBridge } from "../commandEditorDevMock";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Theme } from "@radix-ui/themes";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { DownloadEvent, Update } from "@tauri-apps/plugin-updater";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { renderWithTheme } from "../test/renderWithTheme";
import { createInitialProjectSlots } from "../features/team/projectSlots";
import type { Project } from "../types/project";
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

const projects: Project[] = [
  {
    id: "project-1",
    name: "第一套",
    slots: createInitialProjectSlots(),
  },
  {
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
    projectList?: Project[];
    serverChangeError?: string;
    beginApplicationUpdate?: () => Promise<void>;
    pendingRestartVersion?: string;
    finishApplicationUpdate?: (version: unknown) => string | null;
    restartAfterUpdate?: () => Promise<void>;
    shouldCheckUpdatesToday?: boolean;
  } = {},
) {
  mockInvoke(async (cmd: string, args) => {
    switch (cmd) {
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
      case "get_home_master_figure_id":
        return 470;
      case "check_adb":
        return { connected: false, deviceName: null };
      case "get_device_resolution":
        return {
          serial: "emulator-5554", displayId: 0,
          physicalSize: { width: 1440, height: 2560 },
          overrideSize: { width: 720, height: 1280 },
          effectiveSize: { width: 720, height: 1280 },
        };
      case "get_server":
        return "JP";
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

  it("waits for resource installation before requesting catalogs", async () => {
    installAppMock(null, { resourcesInstalled: false });
    renderWithTheme(
      <App theme="light" themePreference="light" onThemeChange={vi.fn()} />
    );
    await screen.findByText("资源管理");
    expect(vi.mocked(invoke).mock.calls.some(([command]) =>
      command === "get_servants" || command === "get_craft_essences")).toBe(false);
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

  it("starts and stops lottery draw from tools and restores its Rust status on return", async () => {
    let status: LotteryDrawStatus = { status: "idle" };
    let emitStatus: (() => void) | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "lottery-draw-status") {
        emitStatus = () => handler({ event, id: 0, payload: status } as Parameters<typeof handler>[0]);
        return () => { emitStatus = undefined; };
      }
      return () => {};
    });
    installAppMock("project-1");
    const appInvoke = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_lottery_draw_status") return status;
      if (command === "start_lottery_draw" || command === "stop_lottery_draw") {
        status = { status: command === "start_lottery_draw" ? "starting" : "stopping" };
        emitStatus?.();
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
    expect(screen.getByRole("status")).toHaveTextContent("正在连接设备");
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();

    await act(async () => {
      status = { status: "running" };
      emitStatus?.();
    });
    expect(screen.getByRole("status")).toHaveTextContent("正在抽取");
    await user.click(screen.getByRole("button", { name: "返回" }));
    await openLottery();
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("正在抽取"));
    await user.click(screen.getByRole("button", { name: "停止" }));
    expect(invoke).toHaveBeenCalledWith("stop_lottery_draw");
    expect(screen.getByRole("button", { name: "正在停止…" })).toBeDisabled();

    await act(async () => {
      status = { status: "stopped" };
      emitStatus?.();
    });
    expect(screen.getByRole("status")).toHaveTextContent("已停止");
    await user.click(screen.getByRole("button", { name: "开始抽取" }));
    await act(async () => {
      status = { status: "error", message: "设备已断开，请重新连接后开始" };
      emitStatus?.();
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

  it("loads catalogs when resources are installed through settings while setup is incomplete", async () => {
    const options = { resourcesInstalled: false };
    installAppMock("project-1", options);
    let updated: Parameters<typeof listen>[1] | undefined;
    let openResources: Parameters<typeof listen>[1] | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "catalogs-updated") updated = handler;
      if (event === "resource-manager-requested") openResources = handler;
      return () => {};
    });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("资源管理");
    await act(async () => {
      openResources?.({ event: "resource-manager-requested", id: 1, payload: null });
    });
    await screen.findByRole("main", { name: "设置" });

    options.resourcesInstalled = true;
    await act(async () => {
      updated?.({ event: "catalogs-updated", id: 2, payload: null });
    });
    expect(invoke).toHaveBeenCalledWith("get_servants");
    expect(invoke).toHaveBeenCalledWith("get_craft_essences");
    await user.click(await screen.findByRole("button", { name: "关闭设置" }));
    expect(await screen.findByRole("button", { name: "指令设置" })).toBeInTheDocument();
  });

  it.each(["light", "dark"] as const)("keeps the status bar visible and navigation locked through partial imports in %s mode", async theme => {
    const options = { resourcesInstalled: true, runtimeInstalled: true, assetVersion: 19 };
    installAppMock("project-1", options);
    const baseInvoke = vi.mocked(invoke).getMockImplementation()!;
    let updated: Parameters<typeof listen>[1] | undefined;
    let openResources: Parameters<typeof listen>[1] | undefined;
    let nextVersion = 18;
    let finishImport!: () => void;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "catalogs-updated") updated = handler;
      if (event === "resource-manager-requested") openResources = handler;
      return () => {};
    });
    mockInvoke(async (command, args) => {
      if (command === "pick_asset_bundle") return [`/tmp/assets-v${nextVersion}.zip`];
      if (command === "import_asset_bundle") {
        options.assetVersion = nextVersion;
        options.resourcesInstalled = nextVersion >= 19;
        // The backend notifies before its import command returns to the picker.
        updated?.({ event: "catalogs-updated", id: nextVersion, payload: null });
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
      openResources?.({ event: "resource-manager-requested", id: 1, payload: null });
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
      openResources?.({ event: "resource-manager-requested", id: 3, payload: null });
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
    const handlers = new Set<Parameters<typeof listen>[1]>();
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "automation-status") handlers.add(handler);
      return () => { handlers.delete(handler); };
    });
    installAppMock("project-1", { battleStartPanel: "none" });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "指令设置" }));
    await user.click(await screen.findByRole("button", { name: "运行设置" }));
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    const stopButton = screen.getByRole("button", { name: "停止任务" });
    await user.click(screen.getByRole("button", { name: "运行完当前轮次后停止" }));
    await user.click(await revealSettings(user));
    expect(await screen.findByRole("main", { name: "设置" })).toBeVisible();
    expect(stopButton).not.toBeVisible();
    expect(screen.queryByRole("button", { name: "开始任务" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "停止任务" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "关闭设置" }));
    expect(screen.getByRole("button", { name: "停止任务" })).toBe(stopButton);
    expect(screen.getByRole("button", { name: "本轮结束后将停止" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "返回" })).toBeDisabled();
    await user.click(stopButton);
    expect(invoke).toHaveBeenCalledWith("stop_automation");
    expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "start_automation")).toHaveLength(1);
    expect(stopButton).toBeEnabled();
    await act(async () => {
      for (const handler of handlers) handler({
        event: "automation-status", id: 0,
        payload: { status: "idle", state: "Idle", currentScreen: "Unknown", message: "任务结束" },
      });
    });
    expect(screen.getByRole("button", { name: "开始任务" })).toBeEnabled();
  });

  it.each(["finished", "error", "idle"] as const)("receives %s while settings are open and restores idle controls", async status => {
    const handlers = new Set<Parameters<typeof listen>[1]>();
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "automation-status") handlers.add(handler);
      return () => { handlers.delete(handler); };
    });
    installAppMock("project-1", { battleStartPanel: "none" });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "指令设置" }));
    await user.click(await screen.findByRole("button", { name: "运行设置" }));
    await user.click(screen.getByRole("button", { name: "开始任务" }));
    await user.click(screen.getByRole("button", { name: "运行完当前轮次后停止" }));
    await user.click(await revealSettings(user));
    await screen.findByRole("main", { name: "设置" });
    await act(async () => {
      for (const handler of handlers) handler({
        event: "automation-status", id: 1,
        payload: { status, state: "Idle", currentScreen: "Unknown", message: "任务结束" },
      });
    });
    await user.click(screen.getByRole("button", { name: "关闭设置" }));
    expect(screen.getByRole("button", { name: "开始任务" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "停止任务" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "本轮结束后将停止" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "返回" })).toBeEnabled();
    expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "start_automation")).toHaveLength(1);
  });

  it("preserves a running summon task when returning from settings", async () => {
    installAppMock("project-1");
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "主页" }));
    await user.click(screen.getByRole("button", { name: "工具" }));
    await user.click(screen.getByRole("button", { name: "友情点召唤" }));
    await user.click(screen.getByRole("button", { name: "开始" }));
    await user.click(await revealSettings(user));
    await screen.findByRole("main", { name: "设置" });
    await user.click(screen.getByRole("button", { name: "关闭设置" }));
    expect(screen.queryByRole("button", { name: "开始" })).not.toBeInTheDocument();
    const stop = screen.getByRole("button", { name: "停止" });
    expect(stop).toBeEnabled();
    await user.click(stop);
    expect(invoke).toHaveBeenCalledWith("stop_friend_point_summon_automation");
    expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "start_friend_point_summon_automation")).toHaveLength(1);
  });

  it("opens the configured run-status panel when battle automation starts", async () => {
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

    expect(screen.getByRole("button", { name: "关闭运行状态" })).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "关闭操作日志" })
    ).not.toBeInTheDocument();
  });

  it.each([[12, "0 次 / 12 次"], [null, "0 次"]] as const)("shows the MCP battle run count for %s", async (maxRuns, text) => {
    let onMcpBattleStart: Parameters<typeof listen>[1] | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "mcp-battle-started") onMcpBattleStart = handler;
      return () => {};
    });
    installAppMock("project-1", { battleStartPanel: "runStatus" });
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");

    expect(onMcpBattleStart).toBeDefined();
    await act(async () => onMcpBattleStart?.({ event: "mcp-battle-started", id: 0, payload: maxRuns }));

    expect(screen.getByRole("button", { name: "关闭运行状态" })).toBeVisible();
    expect(screen.getByText(text)).toBeVisible();
  });

  it("stops an MCP battle from the shared status panel", async () => {
    let onMcpBattleStart: Parameters<typeof listen>[1] | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "mcp-battle-started") onMcpBattleStart = handler;
      return () => {};
    });
    installAppMock("project-1", { battleStartPanel: "runStatus" });
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");

    await act(async () => onMcpBattleStart?.({ event: "mcp-battle-started", id: 0, payload: null }));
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
      { id: "project-3", name: "MCP 编队", slots: createInitialProjectSlots() },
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
      screen.getByRole("button", { name: "开始" })
    ).toBeInTheDocument();
    expect(
      screen.getByText("100 次召唤")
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
    const errorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    const user = userEvent.setup();
    renderWithTheme(<App theme="light" themePreference="light" onThemeChange={vi.fn()} />);
    await screen.findByText("第一套");
    await user.click(screen.getByRole("button", { name: "主页" }));
    await user.click(screen.getByRole("button", { name: "战斗" }));
    await user.click(screen.getByRole("button", { name: "强化任务" }));
    await user.click(screen.getByRole("radio", { name: "按顺序完成所有强化任务" }));
    await user.click(screen.getByRole("button", { name: "日服" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "国服" }));
    await waitFor(() => expect(errorSpy).toHaveBeenCalled());
    expect(screen.getByRole("button", { name: "日服" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "按顺序完成所有强化任务" })).toBeChecked();
    expect(screen.getByRole("button", { name: "开始强化任务" })).toBeEnabled();
    errorSpy.mockRestore();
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
        case "check_adb":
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
      if (cmd === "save_adb_screenshot") return "/tmp/mash-screenshot.png";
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
        case "check_adb":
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

    expect(invoke).toHaveBeenCalledWith("save_adb_screenshot");
    expect(await screen.findByText("截图已保存: /tmp/mash-screenshot.png")).toBeInTheDocument();
  });
});
