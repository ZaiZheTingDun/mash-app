import { generalConnection } from "../../../test/deviceConnection";
import { useState } from "react";
import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { listen, type Event } from "@tauri-apps/api/event";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { SettingsPage, type SettingsSection } from "../SettingsPage";
import type { AssetBundleImportResult, AssetBundleStatus, AssetDownloadProgress } from "../../../types/assets";
import type { SelfCheckStatus } from "../../../types/selfCheck";
import type { Project } from "../../../types/project";
import type { ExportableConfigs } from "../../../types/dataManagement";
import type { NoblePhantasmDetectionMode } from "../../../types/recognition";

const selfCheckStatus: SelfCheckStatus = {
  appVersion: "0.5.4",
  cvRuntimeVersion: "2026.05.08-runtime1",
  cvRuntimeInstalled: true,
  assetVersion: 2,
  appAssetsVersion: 2,
  servants: { entries: 3, hasImage: true, hasJson: true },
  ces: { entries: 5, hasImage: true, hasJson: false },
  templates: [
    { server: "JP", checked: 120, errors: [] },
    { server: "CN", checked: 90, errors: ["模板缺失: button_notification"] },
  ],
};

const importedProject: Project = {
  apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
  id: "imported-1",
  name: "导入配置",
  advancedMode: false,
  slots: [],
};

const exportableConfigs: ExportableConfigs = {
  sections: [
    {
      groupId: null,
      name: "未分组",
      configs: [
        { id: "project-1", name: "第一套", advancedMode: false, battleSceneCount: 1, advancedBattleSceneCount: 0 },
        { id: "project-2", name: "第二套", advancedMode: true, battleSceneCount: 0, advancedBattleSceneCount: 2 },
      ],
    },
  ],
  catalogWarning: null,
};

const groupedExportableConfigs: ExportableConfigs = {
  sections: [
    {
      groupId: null,
      name: "未分组",
      configs: [
        { id: "project-4", name: "第四套", advancedMode: false, battleSceneCount: 0, advancedBattleSceneCount: 0 },
      ],
    },
    {
      groupId: "weekly",
      name: "周回",
      configs: [
        { id: "project-2", name: "第二套", advancedMode: true, battleSceneCount: 0, advancedBattleSceneCount: 2 },
        { id: "project-1", name: "第一套", advancedMode: false, battleSceneCount: 1, advancedBattleSceneCount: 0 },
      ],
    },
    {
      groupId: "event",
      name: "活动",
      configs: [
        { id: "project-3", name: "第三套", advancedMode: false, battleSceneCount: 0, advancedBattleSceneCount: 0 },
      ],
    },
  ],
  catalogWarning: null,
};

function SettingsHarness({
  initialSection = "selfCheck",
  onProjectsImported = vi.fn(),
  Page = SettingsPage,
}: {
  initialSection?: SettingsSection;
  onProjectsImported?: (projects: Project[]) => void;
  Page?: typeof SettingsPage;
}) {
  const [section, setSection] = useState<SettingsSection>(initialSection);
  return (
    <Page
      open
      section={section}
      onOpenChange={vi.fn()}
      onSectionChange={setSection}
      onProjectsImported={onProjectsImported}
    />
  );
}

function argValue(args: unknown) {
  return typeof args === "object" && args != null && "value" in args
    ? (args as { value?: unknown }).value
    : undefined;
}

function resourceAssetStatus(version: number): AssetBundleStatus {
  const updateAvailable = version < 2;
  return {
    installed: !updateAvailable,
    importedServants: true,
    importedCraftEssences: true,
    servantFiles: 12,
    craftEssenceFiles: 8,
    installDir: "/tmp/mash-assets",
    currentVersion: version,
    appAssetsVersion: 2,
    remoteLatestVersion: null,
    remoteLatestBaseVersion: null,
    targetVersion: updateAvailable ? 2 : null,
    updateAvailable,
    updateDownloadSize: 0,
    updatePlan: updateAvailable ? "pending" : "none",
    latestUrl: "https://mash.xiaotongx.com/mash/assets/latest.json",
    remoteManifestUrl: null,
    updateCheckError: null,
  };
}

describe("SettingsPage", () => {
  afterEach(() => {
    vi.mocked(listen).mockImplementation(async () => () => {});
    vi.unstubAllEnvs();
    vi.doUnmock("../../../../src-tauri/tauri.conf.json");
  });

  beforeEach(() => {
    let noblePhantasmDetectionMode: NoblePhantasmDetectionMode = "gaugeBeforeAttack";
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "get_self_check_status") return selfCheckStatus;
      if (cmd === "get_runtime_status") return { installed: true };
      if (cmd === "get_asset_bundle_status") return { installed: true };
      if (cmd === "get_battle_start_panel") return "operationLog";
      if (cmd === "get_recognition_settings" || cmd === "set_noble_phantasm_detection_mode") {
        if (cmd === "set_noble_phantasm_detection_mode") {
          const value = argValue(args);
          if (value === "card" || value === "gaugeBeforeAttack") noblePhantasmDetectionMode = value;
        }
        return {
          noblePhantasmDetectionMode,
          supportCeThreshold: 0.7,
          supportCeFullGateThreshold: 0.6,
          supportMlbIconThreshold: 0.7,
          supportBondIconThreshold: 0.7,
          stopOnBondLevelUp: false,
          stopOnBondMaxLevel: false,
          autoCaptureBondLevelUp: false,
          verifySkillActivation: false,
          unknownScreenTimeoutCount: 100,
        };
      }
      if (cmd === "get_debug_settings") {
        return {
          imageRecognitionDebugMode: "disabled",
          sequenceRecognitionDebugMode: "disabled",
          autoCaptureBattleBeforeAttack: false,
          autoCaptureBattleResultLoot: false,
          autoCaptureSkillUseProbe: false,
          autoCaptureUnrecognizedCriticalChance: false,
          simulateStuckAttackSelection: false,
        };
      }
      if (cmd === "set_support_ce_threshold") {
        return {
          noblePhantasmDetectionMode,
          supportCeThreshold: 0.65,
          supportCeFullGateThreshold: 0.6,
          supportMlbIconThreshold: 0.7,
          supportBondIconThreshold: 0.7,
          stopOnBondLevelUp: false,
          stopOnBondMaxLevel: false,
          verifySkillActivation: false,
        };
      }
      if (cmd === "set_support_ce_full_gate_threshold") {
        return {
          noblePhantasmDetectionMode,
          supportCeThreshold: 0.7,
          supportCeFullGateThreshold: 0.55,
          supportMlbIconThreshold: 0.7,
          supportBondIconThreshold: 0.7,
          stopOnBondLevelUp: false,
          stopOnBondMaxLevel: false,
          verifySkillActivation: false,
        };
      }
      if (cmd === "set_support_mlb_icon_threshold") {
        return {
          noblePhantasmDetectionMode,
          supportCeThreshold: 0.7,
          supportCeFullGateThreshold: 0.6,
          supportMlbIconThreshold: 0.76,
          supportBondIconThreshold: 0.7,
          stopOnBondLevelUp: false,
          stopOnBondMaxLevel: false,
          verifySkillActivation: false,
        };
      }
      if (cmd === "set_support_bond_icon_threshold") {
        return {
          noblePhantasmDetectionMode,
          supportCeThreshold: 0.7,
          supportCeFullGateThreshold: 0.6,
          supportMlbIconThreshold: 0.7,
          supportBondIconThreshold: 0.78,
          stopOnBondLevelUp: false,
          stopOnBondMaxLevel: false,
          verifySkillActivation: false,
        };
      }
      if (cmd === "set_stop_on_bond_level_up") {
        return {
          noblePhantasmDetectionMode,
          supportCeThreshold: 0.7,
          supportCeFullGateThreshold: 0.6,
          supportMlbIconThreshold: 0.7,
          supportBondIconThreshold: 0.7,
          stopOnBondLevelUp: Boolean(argValue(args)),
          stopOnBondMaxLevel: false,
          verifySkillActivation: false,
        };
      }
      if (cmd === "set_stop_on_bond_max_level") {
        return {
          noblePhantasmDetectionMode,
          supportCeThreshold: 0.7,
          supportCeFullGateThreshold: 0.6,
          supportMlbIconThreshold: 0.7,
          supportBondIconThreshold: 0.7,
          stopOnBondLevelUp: false,
          stopOnBondMaxLevel: Boolean(argValue(args)),
          verifySkillActivation: false,
        };
      }
      if (cmd === "set_auto_capture_bond_level_up") {
        return {
          autoCaptureBondLevelUp: Boolean(argValue(args)),
        };
      }
      if (cmd === "set_verify_skill_activation") {
        return {
          noblePhantasmDetectionMode,
          supportCeThreshold: 0.7,
          supportCeFullGateThreshold: 0.6,
          supportMlbIconThreshold: 0.7,
          supportBondIconThreshold: 0.7,
          stopOnBondLevelUp: false,
          stopOnBondMaxLevel: false,
          verifySkillActivation: Boolean(argValue(args)),
        };
      }
      if (cmd === "set_enable_extra_class_filter") {
        return {
          enableExtraClassFilter: Boolean(argValue(args)),
        };
      }
      if (cmd === "set_unknown_screen_timeout_count") {
        return {
          unknownScreenTimeoutCount: Number(argValue(args)),
        };
      }
      if (cmd === "set_auto_capture_battle_result_loot") {
        return {
          imageRecognitionDebugMode: "disabled",
          autoCaptureBattleBeforeAttack: false,
          autoCaptureBattleResultLoot: Boolean(argValue(args)),
          autoCaptureSkillUseProbe: false,
          autoCaptureUnrecognizedCriticalChance: false,
          simulateStuckAttackSelection: false,
        };
      }
      if (cmd === "set_auto_capture_skill_use_probe") {
        return {
          imageRecognitionDebugMode: "disabled",
          autoCaptureBattleBeforeAttack: false,
          autoCaptureBattleResultLoot: false,
          autoCaptureSkillUseProbe: Boolean(argValue(args)),
          autoCaptureUnrecognizedCriticalChance: false,
          simulateStuckAttackSelection: false,
        };
      }
      if (cmd === "set_auto_capture_unrecognized_critical_chance") {
        return {
          imageRecognitionDebugMode: "disabled",
          autoCaptureBattleBeforeAttack: false,
          autoCaptureBattleResultLoot: false,
          autoCaptureSkillUseProbe: false,
          autoCaptureUnrecognizedCriticalChance: Boolean(argValue(args)),
          simulateStuckAttackSelection: false,
        };
      }
      if (cmd === "set_simulate_stuck_attack_selection") {
        return {
          imageRecognitionDebugMode: "disabled",
          autoCaptureBattleBeforeAttack: false,
          autoCaptureBattleResultLoot: false,
          autoCaptureSkillUseProbe: false,
          autoCaptureUnrecognizedCriticalChance: false,
          simulateStuckAttackSelection: Boolean(argValue(args)),
        };
      }
      if (cmd === "set_auto_capture_battle_before_attack") {
        return {
          imageRecognitionDebugMode: "disabled",
          autoCaptureBattleBeforeAttack: Boolean(argValue(args)),
          autoCaptureBattleResultLoot: false,
          autoCaptureSkillUseProbe: false,
          autoCaptureUnrecognizedCriticalChance: false,
          simulateStuckAttackSelection: false,
        };
      }
      if (cmd === "set_image_recognition_debug_mode") {
        return {
          imageRecognitionDebugMode: argValue(args),
          sequenceRecognitionDebugMode: "disabled",
          autoCaptureBattleBeforeAttack: false,
          autoCaptureBattleResultLoot: false,
          autoCaptureSkillUseProbe: false,
          autoCaptureUnrecognizedCriticalChance: false,
          simulateStuckAttackSelection: false,
        };
      }
      if (cmd === "set_sequence_recognition_debug_mode") {
        return {
          imageRecognitionDebugMode: "disabled",
          sequenceRecognitionDebugMode: argValue(args),
          autoCaptureBattleBeforeAttack: false,
          autoCaptureBattleResultLoot: false,
          autoCaptureSkillUseProbe: false,
          autoCaptureUnrecognizedCriticalChance: false,
          simulateStuckAttackSelection: false,
        };
      }
      return null;
    });
  });

  it("closes a dropdown with Escape before exiting the page", async () => {
    const onOpenChange = vi.fn();
    const user = userEvent.setup();
    renderWithTheme(<SettingsPage open section="basic" onOpenChange={onOpenChange} onSectionChange={vi.fn()} />);
    expect(screen.getByRole("button", { name: "关闭设置" })).toHaveFocus();
    await user.click(await screen.findByRole("combobox", { name: "御主性别" }));
    expect(screen.getByRole("listbox")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(onOpenChange).not.toHaveBeenCalled();
    await user.keyboard("{Escape}");
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("runs self-check on entry and can run it again", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness />);

    expect(await screen.findByText("0.5.4")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("get_self_check_status");

    await user.click(screen.getByRole("button", { name: "重新自检" }));

    await waitFor(() => {
      expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "get_self_check_status"))
        .toHaveLength(2);
    });
  });

  it("shows template health and the failing template names", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness />);
    expect(await screen.findByText("识别模板")).toBeInTheDocument();
    expect(screen.getByText("日服 · 已检查 120 张")).toBeInTheDocument();
    expect(screen.getByText("国服 · 已检查 90 张")).toBeInTheDocument();
    expect(screen.getByText("正常")).toBeInTheDocument();
    expect(screen.getByText("1 项异常")).toBeInTheDocument();
    await user.click(screen.getByText("查看模板异常"));
    expect(screen.getByText("模板缺失: button_notification")).toBeVisible();
  });

  it("switches to resource management from the left navigation", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_self_check_status") return selfCheckStatus;
      if (cmd === "get_runtime_status") return { installed: true, installedRuntimeVersion: "0.2.0" };
      if (cmd === "get_asset_bundle_status") return resourceAssetStatus(2);
      return null;
    });
    renderWithTheme(<SettingsHarness />);

    await user.click(screen.getByRole("button", { name: "资源管理" }));

    const runtime = within(await screen.findByRole("region", { name: "CV 运行时" }));
    expect(await runtime.findByText("已安装 · v0.2.0")).toBeVisible();
    expect(runtime.getByRole("button", { name: "重新下载" })).toBeVisible();
    expect(runtime.getByRole("button", { name: "从本地导入" })).toBeVisible();

    const assets = within(screen.getByRole("region", { name: "素材包" }));
    expect(assets.getByText("已安装 · v2")).toBeVisible();
    expect(assets.getByText("从者 12 个文件 · 礼装 8 个文件")).toBeVisible();
    expect(assets.getByRole("button", { name: "重新下载" })).toBeVisible();
    expect(assets.getByRole("button", { name: "从本地导入" })).toBeVisible();
  });

  it("replaces the asset update action with cancellation and shows progress in the resource row", async () => {
    let reportProgress!: (event: Event<AssetDownloadProgress>) => void;
    vi.mocked(listen).mockImplementation(async (name, handler) => {
      if (name === "asset-download-progress") {
        reportProgress = handler as typeof reportProgress;
      }
      return () => {};
    });
    let rejectDownload!: (reason: unknown) => void;
    const download = new Promise<never>((_resolve, reject) => {
      rejectDownload = reject;
    });
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_runtime_status") return { installed: true, installedRuntimeVersion: "0.2.0" };
      if (cmd === "get_asset_bundle_status") {
        return { ...resourceAssetStatus(1), updateDownloadSize: 20 * 1024 * 1024 };
      }
      if (cmd === "download_asset_bundles") return download;
      if (cmd === "cancel_asset_operation") rejectDownload("下载已取消");
      return null;
    });
    const user = userEvent.setup();

    renderWithTheme(<SettingsHarness initialSection="resources" />);
    const assets = within(screen.getByRole("region", { name: "素材包" }));
    expect(await assets.findByText(/v1 → v2 · 20.0 MB/)).toBeVisible();
    await user.click(assets.getByRole("button", { name: "在线更新" }));

    expect(assets.getByRole("button", { name: "取消下载" })).toBeEnabled();
    expect(assets.queryByRole("button", { name: /在线更新|下载中/ })).not.toBeInTheDocument();
    expect(assets.getByRole("progressbar", { name: "素材包下载进度" })).not.toHaveAttribute("value");
    act(() => reportProgress({
      event: "asset-download-progress",
      id: 1,
      payload: {
        kind: "素材包",
        phase: "downloading",
        downloadedBytes: 10 * 1024 * 1024,
        totalBytes: 20 * 1024 * 1024,
        bytesPerSecond: null,
        etaSeconds: null,
      },
    }));
    expect(assets.getByRole("progressbar", { name: "素材包下载进度" })).toHaveAttribute("value", "50");
    expect(assets.getByText("正在下载 · 素材包")).toBeVisible();
    expect(assets.getByText("10.0 MB / 20.0 MB")).toBeVisible();
    expect(assets.getByText("50%")).toBeVisible();
    await user.click(assets.getByRole("button", { name: "取消下载" }));

    expect(invoke).toHaveBeenCalledWith("cancel_asset_operation");
    expect(await assets.findByText("在线更新已取消。")).toBeVisible();
    act(() => reportProgress({
      event: "asset-download-progress", id: 2,
      payload: { kind: "base", phase: "installed", downloadedBytes: 0,
        totalBytes: null, bytesPerSecond: null, etaSeconds: null },
    }));
    expect(assets.getByText("在线更新已取消。")).toBeVisible();
    expect(assets.queryByRole("progressbar")).not.toBeInTheDocument();
    expect(assets.getByRole("button", { name: "在线更新" })).toBeEnabled();
  });

  it("shows CV runtime download progress without a download status button", async () => {
    let finishDownload!: () => void;
    const download = new Promise((resolve) => {
      finishDownload = () => resolve({ installed: [] });
    });
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_runtime_status") return { installed: true, installedRuntimeVersion: "0.2.0" };
      if (cmd === "get_asset_bundle_status") return resourceAssetStatus(2);
      if (cmd === "download_runtime_bundles") return download;
      return null;
    });
    const user = userEvent.setup();

    renderWithTheme(<SettingsHarness initialSection="resources" />);
    const runtime = within(screen.getByRole("region", { name: "CV 运行时" }));
    await runtime.findByText("已安装 · v0.2.0");
    await user.click(runtime.getByRole("button", { name: "重新下载" }));

    expect(invoke).toHaveBeenCalledWith("download_runtime_bundles", { force: true });
    expect(runtime.getByRole("progressbar", { name: "CV 运行时下载进度" })).toBeVisible();
    expect(runtime.queryByRole("button", { name: /下载中|重新下载/ })).not.toBeInTheDocument();

    finishDownload();
    expect(await runtime.findByText("CV 运行时已是最新。")).toBeVisible();
    expect(runtime.queryByRole("progressbar")).not.toBeInTheDocument();
    expect(runtime.getByRole("button", { name: "重新下载" })).toBeEnabled();
  });

  it("blocks leaving resource management until an imported old bundle is updated", async () => {
    const onOpenChange = vi.fn();
    const onSectionChange = vi.fn();
    let installedVersion = 2;
    let finishImport!: () => void;
    const importPromise = new Promise<AssetBundleImportResult>((resolve) => {
      finishImport = () => {
        installedVersion = 1;
        resolve({
          installedVersion: 1,
          importedServants: true,
          importedCraftEssences: true,
          servantFiles: 12,
          craftEssenceFiles: 8,
          installDir: "/tmp/mash-assets",
        });
      };
    });
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_runtime_status") return { installed: true };
      if (cmd === "get_asset_bundle_status") return resourceAssetStatus(installedVersion);
      if (cmd === "pick_asset_bundle") return ["/tmp/mash-assets-v1.zip"];
      if (cmd === "import_asset_bundle") return importPromise;
      if (cmd === "download_asset_bundles") {
        installedVersion = 2;
        return {
          installed: true,
          installedVersion: 2,
          plan: "patch",
          servantFiles: 12,
          craftEssenceFiles: 8,
          installDir: "/tmp/mash-assets",
        };
      }
      return null;
    });
    const user = userEvent.setup();

    renderWithTheme(
      <SettingsPage
        open
        section="resources"
        onOpenChange={onOpenChange}
        onSectionChange={onSectionChange}
      />
    );

    const close = await screen.findByRole("button", { name: "关闭设置" });
    await waitFor(() => expect(close).toBeEnabled());
    const assets = within(screen.getByRole("region", { name: "素材包" }));
    await user.click(assets.getByRole("button", { name: "从本地导入" }));

    expect(await assets.findByRole("button", { name: "取消导入" })).toBeInTheDocument();
    expect(close).toBeDisabled();
    await user.keyboard("{Escape}");
    expect(onOpenChange).not.toHaveBeenCalled();

    finishImport();
    expect(await assets.findByText(/v1 → v2/)).toBeInTheDocument();
    expect(close).toBeDisabled();
    expect(screen.getByRole("button", { name: "基础设置" })).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "在线更新" }));
    await waitFor(() => expect(close).toBeEnabled());
    await user.click(close);

    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(onSectionChange).not.toHaveBeenCalled();
  });

  it("groups settings navigation and switches to data management", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness />);

    expect(screen.getByText("游戏")).toBeInTheDocument();
    expect(screen.getByText("应用")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "基础设置" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "阈值设置" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "应用调试" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "队伍管理" }));

    expect(await screen.findByRole("button", { name: "导入队伍" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "导出队伍" })).toBeInTheDocument();
  });

  it("auto-saves the recent team limit without a button and retries on the next edit", async () => {
    const user = userEvent.setup();
    let limit = 5;
    let fail = true;
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "get_recent_battle_projects") return { limit, projectIds: [] };
      if (cmd === "set_recent_battle_project_limit") {
        if (fail) throw new Error("写入失败");
        limit = (args as { limit: number }).limit;
        return limit;
      }
      return null;
    });
    const first = renderWithTheme(<SettingsHarness initialSection="dataManagement" />);
    const input = await screen.findByDisplayValue("5");
    expect(input).toHaveAccessibleName("最近使用的队伍数量");
    expect(screen.queryByRole("button", { name: "保存" })).not.toBeInTheDocument();
    await user.clear(input);
    await user.type(input, "-1");
    await user.clear(input);
    expect(invoke).not.toHaveBeenCalledWith("set_recent_battle_project_limit", expect.anything());
    await user.type(input, "0");
    expect(await screen.findByRole("alert")).toHaveTextContent("写入失败");
    expect(input).toHaveValue(0);
    fail = false;
    await user.clear(input);
    await user.type(input, "0");
    expect(await screen.findByText("已自动保存")).toBeInTheDocument();
    expect(input).toHaveFocus();
    expect(screen.queryByRole("alert")).toBeNull();
    first.unmount();
    renderWithTheme(<SettingsHarness initialSection="dataManagement" />);
    expect(await screen.findByDisplayValue("0")).toBeInTheDocument();
  });

  it("keeps the latest recent team limit when typing and reopening during a slow save", async () => {
    const user = userEvent.setup();
    let limit = 5;
    let finish!: () => void;
    const pending = new Promise<void>((resolve) => { finish = resolve; });
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "get_recent_battle_projects") return { limit, projectIds: [] };
      if (cmd === "set_recent_battle_project_limit") {
        const next = (args as { limit: number }).limit;
        if (next === 1) await pending;
        limit = next;
        return limit;
      }
      return null;
    });
    const first = renderWithTheme(<SettingsHarness initialSection="dataManagement" />);
    const input = await screen.findByDisplayValue("5");
    await user.clear(input);
    await user.type(input, "12");
    expect(input).toHaveValue(12);
    expect(invoke).toHaveBeenCalledWith("set_recent_battle_project_limit", { limit: 1 });
    first.unmount();
    renderWithTheme(<SettingsHarness initialSection="dataManagement" />);
    await act(async () => finish());
    expect(await screen.findByDisplayValue("12")).toBeInTheDocument();
    expect(limit).toBe(12);
  });

  it("opens account management from settings navigation", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness />);

    await user.click(screen.getByRole("button", { name: "账号管理" }));

    expect(screen.getByRole("button", { name: "账号管理", current: "page" })).toBeVisible();
    const content = screen.getByRole("region", { name: "账号管理内容" });
    expect(within(content).getByRole("button", { name: "新建账号配置" })).toBeVisible();
  });

  it("groups basic settings and opens advanced settings in the requested order", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="basic" />);

    const appearance = screen.getByRole("region", { name: "外观" });
    expect(within(appearance).getAllByRole("combobox").map((control) => control.getAttribute("aria-label")))
      .toEqual(["主题", "字号", "技能设置", "御主性别"]);
    const runtime = screen.getByRole("region", { name: "运行" });
    expect(await within(runtime).findByRole("combobox", { name: "触控方式" })).toBeInTheDocument();
    expect(within(runtime).getByRole("combobox", { name: "自动展开" })).toBeInTheDocument();
    expect(within(runtime).getByRole("switch", { name: "额外职阶筛选" })).toBeInTheDocument();
    expect(within(runtime).getByText("此为国服特有功能").tagName).toBe("STRONG");
    const bond = screen.getByRole("region", { name: "牵绊" });
    expect(within(bond).getAllByRole("switch").map((control) => control.getAttribute("aria-label")))
      .toEqual(["自动截图", "升级自动停止", "满级自动停止"]);
    expect(screen.queryByRole("combobox", { name: "宝具识别" })).not.toBeInTheDocument();
    expect(screen.queryByRole("spinbutton", { name: "回复道具等待时长" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "高级设置" }));
    const advanced = screen.getByRole("region", { name: "高级设置内容" });
    expect(within(advanced).getAllByRole("spinbutton").map((control) => control.getAttribute("aria-label")))
      .toEqual(["回复道具等待时长", "识别超时次数"]);
    expect(within(advanced).getByRole("combobox", { name: "宝具识别" })).toBeInTheDocument();
    await within(advanced).findByRole("switch", { name: "MuMu 无稳定画面时使用窗口截图" });
    expect(within(advanced).getAllByRole("switch").map((control) => control.getAttribute("aria-label")))
      .toEqual(["画面识别超时", "技能使用确认", "使用全列表 OCR", "MuMu 无稳定画面时使用窗口截图"]);
    expect(screen.queryByRole("region", { name: "外观" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "基础设置" }));
    expect(screen.getByRole("region", { name: "外观" })).toBeInTheDocument();
  });

  it("hides application debug settings in a stable release", async () => {
    vi.stubEnv("DEV", false);
    vi.doMock("../../../../src-tauri/tauri.conf.json", () => ({ version: "0.33.0" }));
    vi.resetModules();
    const { SettingsPage: ProductionSettingsPage } = await import("../SettingsPage");

    renderWithTheme(
      <ProductionSettingsPage
        open
        section="debug"
        onOpenChange={vi.fn()}
        onSectionChange={vi.fn()}
      />
    );

    expect(screen.queryByRole("button", { name: "应用调试" })).not.toBeInTheDocument();
    expect(screen.queryByText("点击攻击前自动截图")).not.toBeInTheDocument();
    expect(screen.queryByText("自动截图战利品页面")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "基础设置" })).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "外观" })).toBeInTheDocument();
  });

  it("shows the application debug warning and reloads a saved setting in Beta", async () => {
    vi.stubEnv("DEV", false);
    vi.doMock("../../../../src-tauri/tauri.conf.json", () => ({ version: "0.33.0-beta.148" }));
    vi.resetModules();
    const { SettingsPage: BetaSettingsPage } = await import("../SettingsPage");
    const defaultInvoke = vi.mocked(invoke).getMockImplementation()!;
    let autoCaptureBattleBeforeAttack = false;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "set_auto_capture_battle_before_attack") {
        autoCaptureBattleBeforeAttack = Boolean(argValue(args));
      }
      if (command === "get_debug_settings" || command === "set_auto_capture_battle_before_attack") {
        return { autoCaptureBattleBeforeAttack };
      }
      return defaultInvoke(command, args);
    });
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness Page={BetaSettingsPage} />);

    const openDebug = screen.getByRole("button", { name: "应用调试" });
    await user.click(openDebug);
    const page = within(screen.getByRole("region", { name: "应用调试内容" }));
    const capture = page.getByRole("switch", { name: "点击攻击前自动截图" });
    expect(capture).not.toBeChecked();
    const warning = page.getByRole("note");
    expect(warning).toHaveTextContent("此处为开发者选项，请勿更改。");
    expect(capture.compareDocumentPosition(warning) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    await user.click(capture);
    expect(await page.findByText("已保存")).toBeInTheDocument();
    expect(capture).toBeChecked();

    await user.click(screen.getByRole("button", { name: "基础设置" }));
    await user.click(openDebug);
    await waitFor(() => expect(screen.getByRole("switch", { name: "点击攻击前自动截图" })).toBeChecked());
  });

  it("loads and saves debug settings from the debug page", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="debug" />);

    expect(await screen.findByText("自动截图战利品页面")).toBeInTheDocument();
    expect(screen.getByText("图像识别调试")).toBeInTheDocument();
    expect(screen.getByText("完整数字识别调试")).toBeInTheDocument();
    expect(screen.getByText("点击攻击前自动截图")).toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: "无法识别画面超时时截图" })).not.toBeInTheDocument();
    expect(screen.getByText("保存技能确认 probe 截图")).toBeInTheDocument();
    expect(screen.getByText("暴击率无法识别时截图")).toBeInTheDocument();
    expect(screen.getByText("测试选卡卡住恢复")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("get_debug_settings");

    await user.click(screen.getByRole("combobox", { name: "图像识别调试" }));
    await user.click(await screen.findByRole("option", { name: "影子模式" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_image_recognition_debug_mode", {
        value: "shadow",
      });
    });

    await user.click(screen.getByRole("combobox", { name: "完整数字识别调试" }));
    await user.click(await screen.findByRole("option", { name: "影子模式" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_sequence_recognition_debug_mode", {
        value: "shadow",
      });
    });

    await user.click(screen.getByRole("switch", { name: "点击攻击前自动截图" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_auto_capture_battle_before_attack", {
        value: true,
      });
    });

    await user.click(screen.getByRole("switch", { name: "自动截图战利品页面" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_auto_capture_battle_result_loot", {
        value: true,
      });
    });

    await user.click(screen.getByRole("switch", { name: "保存技能确认 probe 截图" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_auto_capture_skill_use_probe", {
        value: true,
      });
    });

    await user.click(screen.getByRole("switch", { name: "暴击率无法识别时截图" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_auto_capture_unrecognized_critical_chance", {
        value: true,
      });
    });

    await user.click(screen.getByRole("switch", { name: "测试选卡卡住恢复" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_simulate_stuck_attack_selection", {
        value: true,
      });
    });
    expect(await screen.findByText("已保存")).toBeInTheDocument();
  });

  it("loads and saves the support CE recognition threshold", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="recognition" />);

    expect(
      await screen.findByText("此处为全局设置；若只想针对某个队伍进行设置，请前往队伍设置页面。")
    ).toBeInTheDocument();

    const input = await screen.findByRole("spinbutton", {
      name: "助战礼装匹配阈值数值",
    });
    expect(input).toHaveValue(0.7);
    expect(screen.getAllByRole("spinbutton")).toHaveLength(4);
    expect(screen.queryByRole("slider")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "保存" })).not.toBeInTheDocument();

    await user.clear(input);
    await user.type(input, "0.65");

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_support_ce_threshold", {
        value: 0.65,
      });
    });
    expect(await screen.findByText("已保存")).toBeInTheDocument();
  });

  it("shows the recommended NP gauge by default with an inline warning only", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="advanced" />);

    const modeSelect = await screen.findByRole("combobox", { name: "宝具识别" });
    await waitFor(() => expect(modeSelect).toHaveTextContent("宝具条识别（推荐）"));
    expect(screen.getByText(/当前模式宝具条可能被从者台词遮挡/)).toBeInTheDocument();
    expect(screen.queryByRole("img", { name: "关闭战斗中宝具语音字幕的设置示例" })).not.toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalledWith("set_noble_phantasm_detection_mode", expect.anything());
    expect(screen.getByText("控制 Mash 使用的宝具状态识别方式"))
      .toBeInTheDocument();

    await user.click(modeSelect);
    const options = await screen.findAllByRole("option");
    expect(options.map((option) => option.textContent?.trim())).toEqual([
      "宝具条识别（推荐）",
      "指令卡识别",
    ]);
  });

  it("reloads a saved NP-card preference and shows the subtitle example only after switching back", async () => {
    const user = userEvent.setup();
    const first = renderWithTheme(<SettingsHarness initialSection="advanced" />);
    const modeSelect = () => screen.getByRole("combobox", { name: "宝具识别" });
    await waitFor(() => expect(modeSelect()).toHaveTextContent("宝具条识别（推荐）"));
    await user.click(modeSelect());
    await user.click(await screen.findByRole("option", { name: "指令卡识别" }));

    expect(invoke).toHaveBeenCalledWith("set_noble_phantasm_detection_mode", { value: "card" });
    await waitFor(() => expect(modeSelect()).toHaveTextContent("指令卡识别"));
    expect(screen.queryByText(/当前模式宝具条可能被从者台词遮挡/)).not.toBeInTheDocument();
    first.unmount();

    renderWithTheme(<SettingsHarness initialSection="advanced" />);
    await waitFor(() => expect(modeSelect()).toHaveTextContent("指令卡识别"));
    await user.click(modeSelect());
    vi.mocked(invoke).mockRejectedValueOnce(new Error("保存识别方式失败"));
    await user.click(await screen.findByRole("option", { name: "宝具条识别（推荐）" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("保存识别方式失败");
    expect(modeSelect()).toHaveTextContent("指令卡识别");
    expect(screen.queryByRole("img", { name: "关闭战斗中宝具语音字幕的设置示例" })).not.toBeInTheDocument();
    await user.click(modeSelect());
    await user.click(await screen.findByRole("option", { name: "宝具条识别（推荐）" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_noble_phantasm_detection_mode", {
        value: "gaugeBeforeAttack",
      });
    });
    expect(await screen.findByText("当前模式宝具条可能被从者台词遮挡，请在设置中关闭台词")).toBeInTheDocument();
    expect(
      await screen.findByRole("img", { name: "关闭战斗中宝具语音字幕的设置示例" })
    ).toBeInTheDocument();
  });

  it("loads bond auto-stop switches disabled by default", async () => {
    renderWithTheme(<SettingsHarness initialSection="basic" />);

    expect(await screen.findByRole("switch", { name: "升级自动停止" })).not.toBeChecked();
    expect(screen.getByRole("switch", { name: "满级自动停止" })).not.toBeChecked();
    expect(screen.getByRole("switch", { name: "自动截图" })).not.toBeChecked();
  });

  it("saves automatic bond level-up screenshots", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="basic" />);

    const captureSwitch = await screen.findByRole("switch", { name: "自动截图" });
    await user.click(captureSwitch);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_auto_capture_bond_level_up", { value: true });
    });
    expect(screen.getByRole("switch", { name: "自动截图" })).toBeChecked();
  });

  it("opens the bond level-up screenshot folder", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="basic" />);

    await user.click(await screen.findByRole("button", { name: "打开截图文件夹" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("open_bond_level_up_screenshot_folder");
    });
    expect(await screen.findByText("已打开截图文件夹")).toBeInTheDocument();
  });

  it("enabling bond max auto-stop disables bond level-up auto-stop with a tooltip", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="basic" />);

    await screen.findByRole("switch", { name: "升级自动停止" });
    const maxSwitch = screen.getByRole("switch", { name: "满级自动停止" });

    await user.click(maxSwitch);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_stop_on_bond_max_level", {
        value: true,
      });
    });
    const levelUpSwitch = screen.getByRole("switch", { name: "升级自动停止" });
    expect(levelUpSwitch).not.toBeChecked();
    expect(levelUpSwitch).toBeDisabled();
    expect(screen.getByRole("switch", { name: "满级自动停止" })).toBeChecked();

    await user.hover(levelUpSwitch.parentElement ?? levelUpSwitch);

    expect(
      await screen.findAllByText("牵绊满级自动停止已开启；关闭满级开关后可修改此项")
    ).not.toHaveLength(0);
  });

  it("saves bond level-up auto-stop without changing bond max auto-stop", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="basic" />);

    const levelUpSwitch = await screen.findByRole("switch", { name: "升级自动停止" });
    const maxSwitch = screen.getByRole("switch", { name: "满级自动停止" });
    expect(levelUpSwitch).not.toBeChecked();
    expect(maxSwitch).not.toBeChecked();

    await user.click(levelUpSwitch);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_stop_on_bond_level_up", {
        value: true,
      });
    });
    expect(screen.getByRole("switch", { name: "升级自动停止" })).toBeChecked();
    expect(screen.getByRole("switch", { name: "满级自动停止" })).not.toBeChecked();
  });

  it("saves support CE icon recognition thresholds", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="recognition" />);

    const mlbInput = await screen.findByRole("spinbutton", {
      name: "满破图标匹配阈值数值",
    });
    await user.clear(mlbInput);
    await user.type(mlbInput, "0.76");

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_support_mlb_icon_threshold", {
        value: 0.76,
      });
    });

    const bondInput = screen.getByRole("spinbutton", {
      name: "牵绊图标匹配阈值数值",
    });
    await user.clear(bondInput);
    await user.type(bondInput, "0.78");

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_support_bond_icon_threshold", {
        value: 0.78,
      });
    });
  });

  it("saves the support CE full-match gate threshold", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="recognition" />);

    const input = await screen.findByRole("spinbutton", {
      name: "完整匹配兜底阈值数值",
    });
    expect(input).toHaveValue(0.6);

    await user.clear(input);
    await user.type(input, "0.55");

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_support_ce_full_gate_threshold", {
        value: 0.55,
      });
    });
  });

  it("saves the global skill activation verification toggle", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="advanced" />);

    const toggle = await screen.findByRole("switch", { name: "技能使用确认" });
    expect(toggle).not.toBeChecked();
    expect(screen.getByText(/关闭后，御主技能漏点时仍可重试一次/)).toBeVisible();

    await user.click(toggle);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_verify_skill_activation", {
        value: true,
      });
    });
    expect(screen.getByRole("switch", { name: "技能使用确认" })).toBeChecked();
    expect(screen.getByText(/检查无目标技能是否开始施放.*从者技能未响应时可重试一次/)).toBeVisible();
  });

  it("saves the global Extra class filter toggle", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="basic" />);

    const toggle = await screen.findByRole("switch", {
      name: "额外职阶筛选",
    });
    expect(toggle).toBeChecked();

    await user.click(toggle);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_enable_extra_class_filter", {
        value: false,
      });
    });
    expect(
      screen.getByRole("switch", { name: "额外职阶筛选" })
    ).not.toBeChecked();
  });

  it("auto-saves the shared timeout count and disables the limit with a toggle", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="advanced" />);

    const timeoutInput = await screen.findByRole("spinbutton", {
      name: "识别超时次数",
    });
    expect(timeoutInput).toHaveValue(100);
    expect(timeoutInput).toHaveAttribute("min", "50");
    expect(timeoutInput).toHaveAttribute("max", "1000");
    expect(
      screen.queryByRole("button", { name: "保存识别超时" })
    ).not.toBeInTheDocument();

    await user.clear(timeoutInput);
    await user.type(timeoutInput, "120");

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_unknown_screen_timeout_count", {
        value: 120,
      });
    });

    const timeoutLimit = screen.getByRole("switch", {
      name: "画面识别超时",
    });
    expect(timeoutLimit).toBeChecked();

    await user.click(timeoutLimit);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_unknown_screen_timeout_count", {
        value: 9999,
      });
    });
    expect(timeoutInput).toBeDisabled();

    await user.click(timeoutLimit);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_unknown_screen_timeout_count", {
        value: 120,
      });
    });
    expect(timeoutInput).toBeEnabled();
  });

  it("shows export configs and disables export after deselecting all", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "list_exportable_configs") {
        return exportableConfigs;
      }
      return null;
    });
    renderWithTheme(<SettingsHarness initialSection="dataManagement" />);

    await user.click(screen.getByRole("button", { name: "导出队伍" }));

    const ungroupedToggle = await screen.findByRole("button", { name: "展开 未分组" });
    expect(ungroupedToggle).toHaveAttribute("aria-expanded", "false");
    await user.click(ungroupedToggle);
    expect(await screen.findByText("第一套")).toBeInTheDocument();
    expect(screen.getByText("第二套")).toBeInTheDocument();
    expect(screen.queryByText(/普通指令/)).not.toBeInTheDocument();
    expect(screen.queryByText(/高级指令/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "导出" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "折叠 未分组" })).toHaveAttribute("aria-expanded", "true");

    await user.click(screen.getByRole("checkbox", { name: "全选" }));

    expect(screen.getByRole("button", { name: "导出" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "关闭" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await user.click(screen.getByRole("button", { name: "导出队伍" }));
    expect(await screen.findByRole("button", { name: "展开 未分组" }))
      .toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("checkbox", { name: "第一套" })).not.toBeInTheDocument();
  });

  it("shows groups vertically in catalog order and lets each group collapse and expand", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_recent_battle_projects") return { limit: 5, projectIds: ["p1"] };
      if (cmd === "list_exportable_configs") return groupedExportableConfigs;
      return null;
    });
    renderWithTheme(<SettingsHarness initialSection="dataManagement" />);

    await user.click(screen.getByRole("button", { name: "导出队伍" }));
    const dialog = await screen.findByRole("dialog", { name: "导出队伍" });
    expect(within(dialog).queryByText("最近使用")).toBeNull();
    expect(
      Array.from(
        dialog.querySelectorAll(".settings-export-section[data-export-section]"),
        (section) => section.getAttribute("data-export-section"),
      ),
    ).toEqual(["ungrouped", "group:weekly", "group:event"]);
    for (const groupName of ["未分组", "周回", "活动"]) {
      expect(within(dialog).getByRole("button", { name: `展开 ${groupName}` }))
        .toHaveAttribute("aria-expanded", "false");
    }

    const weeklySection = dialog.querySelector<HTMLElement>('[data-export-section="group:weekly"]');
    expect(weeklySection).not.toBeNull();
    expect(
      within(weeklySection!).getAllByRole("checkbox").map((checkbox) => checkbox.getAttribute("aria-label")),
    ).toEqual(["周回 全选"]);
    const weeklySelection = within(dialog).getByRole("checkbox", { name: "周回 全选" });
    const weeklyToggle = within(dialog).getByRole("button", { name: "展开 周回" });
    expect(weeklySelection.compareDocumentPosition(weeklyToggle) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    const weeklyTeams = weeklySection!.querySelector(".settings-export-section-configs");
    expect(weeklyTeams).toHaveAttribute("hidden");
    await user.click(weeklyToggle);
    expect(within(dialog).getByRole("button", { name: "折叠 周回" })).toHaveAttribute("aria-expanded", "true");
    expect(within(weeklySection!).getAllByRole("checkbox").map((checkbox) => checkbox.getAttribute("aria-label")))
      .toEqual(["周回 全选", "第二套", "第一套"]);
    expect(within(weeklySection!).getByText("高级")).toBeInTheDocument();
    expect(within(dialog).getByRole("checkbox", { name: "第二套" })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: "第一套" })).toBeChecked();

    await user.click(within(dialog).getByRole("button", { name: "折叠 周回" }));
    expect(within(dialog).getByRole("button", { name: "展开 周回" })).toHaveAttribute("aria-expanded", "false");
    expect(weeklyTeams).toHaveAttribute("hidden");
    expect(within(dialog).queryByRole("checkbox", { name: "第二套" })).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "展开 周回" }));
    expect(within(dialog).getByRole("checkbox", { name: "第二套" })).toBeChecked();

    expect(within(dialog).queryByRole("checkbox", { name: "第三套" })).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "展开 活动" }));
    expect(within(dialog).getByRole("checkbox", { name: "第三套" })).toBeChecked();
    await user.click(within(dialog).getByRole("button", { name: "展开 未分组" }));
    expect(within(dialog).getByRole("checkbox", { name: "第四套" })).toBeChecked();
  });

  it("keeps teams selectable and reports when the group catalog cannot be read", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "list_exportable_configs") {
        return {
          sections: [{ groupId: null, name: "未分组", configs: exportableConfigs.sections[0].configs }],
          catalogWarning: "队伍分组读取失败，已暂按未分组显示。",
        } satisfies ExportableConfigs;
      }
      return null;
    });
    renderWithTheme(<SettingsHarness initialSection="dataManagement" />);

    await user.click(screen.getByRole("button", { name: "导出队伍" }));
    const dialog = await screen.findByRole("dialog", { name: "导出队伍" });

    expect(within(dialog).getByRole("status")).toHaveTextContent("队伍分组读取失败");
    await user.click(within(dialog).getByRole("button", { name: "展开 未分组" }));
    expect(within(dialog).getByRole("checkbox", { name: "第一套" })).toBeChecked();
    expect(within(dialog).getByRole("button", { name: "导出" })).toBeEnabled();
    await user.click(within(dialog).getByRole("checkbox", { name: "第一套" }));
    await user.click(within(dialog).getByRole("button", { name: "导出" }));
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("export_configs", { projectIds: ["project-2"] });
    });
  });

  it("selects groups, reports partial selection, preserves choices, and exports only selected teams", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "list_exportable_configs") return groupedExportableConfigs;
      if (cmd === "export_configs") return { filePath: "/tmp/config.zip", exportedCount: 2 };
      return null;
    });
    renderWithTheme(<SettingsHarness initialSection="dataManagement" />);

    await user.click(screen.getByRole("button", { name: "导出队伍" }));
    const dialog = await screen.findByRole("dialog", { name: "导出队伍" });
    const globalSelection = within(dialog).getByRole("checkbox", { name: "全选" });
    expect(globalSelection).toBeChecked();
    await user.click(globalSelection);
    expect(within(dialog).getByRole("button", { name: "导出" })).toBeDisabled();

    await user.click(within(dialog).getByRole("checkbox", { name: "周回 全选" }));
    expect(within(dialog).queryByRole("checkbox", { name: "第二套" })).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "展开 周回" }));
    expect(within(dialog).getByRole("checkbox", { name: "第二套" })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: "周回 全选" })).toBeChecked();
    await user.click(within(dialog).getByRole("button", { name: "折叠 周回" }));
    expect(within(dialog).queryByRole("checkbox", { name: "第二套" })).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "展开 周回" }));
    expect(within(dialog).getByRole("checkbox", { name: "第二套" })).toBeChecked();
    await user.click(within(dialog).getByRole("checkbox", { name: "第二套" }));
    expect(within(dialog).getByRole("checkbox", { name: "周回 全选" })).toHaveAttribute("aria-checked", "mixed");

    await user.click(within(dialog).getByRole("button", { name: "展开 活动" }));
    await user.click(within(dialog).getByRole("checkbox", { name: "第三套" }));
    expect(within(dialog).getByRole("checkbox", { name: "第二套" })).not.toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: "第一套" })).toBeChecked();

    await user.click(within(dialog).getByRole("button", { name: "导出" }));
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("export_configs", {
        projectIds: ["project-1", "project-3"],
      });
    });
  });

  it.each(["cancelled", "failed"] as const)("shows %s import feedback below the management actions", async (outcome) => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "pick_config_import_file") {
        if (outcome === "failed") throw new Error("文件读取失败");
        return null;
      }
      return null;
    });
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="dataManagement" />);
    await user.click(screen.getByRole("button", { name: "导入队伍" }));
    const feedback = await screen.findByRole(outcome === "failed" ? "alert" : "status");
    expect(feedback).toHaveTextContent(outcome === "failed" ? "导入失败：Error: 文件读取失败" : "已取消导入");
    const lastAction = screen.getByRole("button", { name: "导出队伍" });
    expect(lastAction.compareDocumentPosition(feedback) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it.each([null, { exportedCount: 1, filePath: "/tmp/config.mashconfig.json" }])("shows export results in the footer", async (result) => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "list_exportable_configs") return exportableConfigs;
      if (cmd === "export_configs") return result;
      return null;
    });
    const user = userEvent.setup();
    renderWithTheme(<SettingsHarness initialSection="dataManagement" />);
    await user.click(screen.getByRole("button", { name: "导出队伍" }));
    await user.click(await screen.findByRole("button", { name: "导出" }));
    const feedback = await screen.findByRole("status");
    expect(feedback).toHaveTextContent(result ? "已导出 1 个配置：/tmp/config.mashconfig.json" : "已取消导出");
    expect(screen.getByRole("button", { name: "导出队伍" }).compareDocumentPosition(feedback) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("previews import results and imports only selected configs", async () => {
    const user = userEvent.setup();
    const onProjectsImported = vi.fn();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "pick_config_import_file") return "/tmp/config.mashconfig.json";
      if (cmd === "preview_config_import") {
        return {
          fileName: "config.mashconfig.json",
          validConfigs: [
            {
              importKey: "0",
              sourceName: "第一套",
              targetName: "第一套（导入）",
              advancedMode: false,
              battleSceneCount: 1,
              advancedBattleSceneCount: 0,
            },
            {
              importKey: "1",
              sourceName: "第二套",
              targetName: "第二套（导入）",
              advancedMode: true,
              battleSceneCount: 0,
              advancedBattleSceneCount: 2,
            },
          ],
          invalidItems: [{ label: "第 2 项", reason: "配置结构无法识别" }],
        };
      }
      if (cmd === "import_configurations") {
        return { importedProjects: [importedProject] };
      }
      return null;
    });
    renderWithTheme(
      <SettingsHarness
        initialSection="dataManagement"
        onProjectsImported={onProjectsImported}
      />,
    );

    await user.click(screen.getByRole("button", { name: "导入队伍" }));

    expect(await screen.findByText("第一套 → 第一套（导入）")).toBeInTheDocument();
    expect(screen.getByText("第二套 → 第二套（导入）")).toBeInTheDocument();
    expect(screen.queryByText(/普通指令/)).not.toBeInTheDocument();
    expect(screen.queryByText(/高级指令/)).not.toBeInTheDocument();
    expect(screen.getByText("配置结构无法识别")).toBeInTheDocument();

    await user.click(screen.getByRole("checkbox", { name: /第二套/ }));
    await user.click(screen.getByRole("button", { name: "导入" }));

    await waitFor(() => {
      expect(onProjectsImported).toHaveBeenCalledWith([importedProject]);
    });
    expect(screen.queryByRole("button", { name: "导入" })).not.toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("已导入 1 个配置");
    expect(invoke).toHaveBeenCalledWith("import_configurations", {
      filePath: "/tmp/config.mashconfig.json",
      importKeys: ["0"],
    });
  });

  it("disables import when preview has no valid configs", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "pick_config_import_file") return "/tmp/config.mashconfig.json";
      if (cmd === "preview_config_import") {
        return {
          fileName: "config.mashconfig.json",
          validConfigs: [],
          invalidItems: [{ label: "第 1 项", reason: "配置结构无法识别" }],
        };
      }
      return null;
    });
    renderWithTheme(<SettingsHarness initialSection="dataManagement" />);

    await user.click(screen.getByRole("button", { name: "导入队伍" }));

    expect(await screen.findByText("没有可导入的配置。")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "导入" })).toBeDisabled();
  });
});
