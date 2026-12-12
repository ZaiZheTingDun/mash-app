import { CommandCodeCatalogRevision } from "./features/battle/commandCodeCatalogRevision";
import { TeamVerificationDialog } from "./features/battle/TeamVerificationDialog";
import { PageHeader } from "./components/common/PageHeader";
import { ObservatoryBackground } from "./components/common/ObservatoryBackground";
import { TaskActionButton } from "./components/common/TaskActionButton";
import { useState, useEffect, useMemo, useCallback, useRef } from "react";
import { Box, Flex, Text, Spinner } from "@radix-ui/themes";
import type { DownloadEvent, Update } from "@tauri-apps/plugin-updater";
import { invoke, listen } from "./tauri";
import { ContentGrid } from "./features/team/ContentGrid";
import { MysticCodeSelector } from "./features/team/MysticCodeSelector";
import {
  derivePartyMembers,
  derivePartyLineup,
  derivePartyServants,
  relocateAdvancedBattleSceneMembers,
  relocateBattleSceneMembers,
} from "./features/team/partyServants";
import { CommandEditor } from "./features/battle/CommandEditor";
import { BattlePage } from "./features/battle/BattlePage";
import { EnhancementPage } from "./features/enhancement/EnhancementPage";
import { CraftEssenceEnhancementPage } from "./features/craft-essence-enhancement/CraftEssenceEnhancementPage";
import { FriendPointSummonPage } from "./features/friend-point-summon/FriendPointSummonPage";
import { LotteryDrawPage } from "./features/lottery-draw/LotteryDrawPage";
import { RankUpQuestPage } from "./features/rank-up-quest/RankUpQuestPage";
import { HomePage } from "./features/home/HomePage";
import { DebugPage } from "./features/debug/DebugPage";
import { StatusBar } from "./features/status/StatusBar";
import { projectThresholdScope, waitForThresholdWrites } from "./features/settings/recognitionThresholdQueue";
import type { ThresholdKey } from "./features/settings/recognitionSettingsModel";
import { PendingProjectWrites } from "./features/projects/pendingProjectWrites";
import { ProjectBar } from "./features/projects/ProjectBar";
import { ProjectSettingsDialog } from "./features/projects/ProjectSettingsDialog";
import { SetupPage } from "./features/setup/SetupPage";
import { SettingsPage, type SettingsSection } from "./features/settings/SettingsPage";
import { SelfCheckDialog } from "./features/settings/SelfCheckDialog";
import { DeviceResolutionDialog } from "./features/device-resolution/DeviceResolutionDialog";
import { PacketCapturePage } from "./features/packet-capture/PacketCapturePage";
import { checkApplicationUpdate } from "./features/settings/applicationUpdate";
import { UpdateRestartDialog } from "./features/settings/UpdateRestartDialog";
import { createInitialProjectSlots } from "./features/team/projectSlots";
import { relocateGrandCardStrategySlots, relocateGrandServants } from "./features/advanced/grandRuleSlots";
import { featureToggles } from "./featureToggles";
import type { SlotItem } from "./features/team/ContentGrid";
import type { Servant } from "./types/servant";
import type { CraftEssence } from "./types/craftEssence";
import type { MysticCode } from "./types/mysticCode";
import type {
  GrandClass,
  GrandClassDefinition,
  OwnedGrandSlotChange,
  Project,
  ProjectCatalog,
} from "./types/project";
import type { AssetBundleStatus } from "./types/assets";
import type { RuntimeStatus } from "./types/runtime";
import type { SelfCheckStatus } from "./types/selfCheck";
import type { AppColorTheme, AppTheme, AppThemePreference } from "./types/theme";
import type { Server } from "./types/server";
import {
  DEFAULT_BATTLE_START_PANEL,
  normalizeBattleStartPanel,
  type BattleStartPanel,
  type SkillEditorLayout,
  type MysticCodeGender,
} from "./types/appUiSettings";
import type { AdvancedBattleScene, BattleScene } from "./types/command";
import type { AutomationStatus } from "./types/automation";
import {
  EMPTY_AP_RECOVERY_USAGE,
  localBattleDayBounds,
  type BattleDailyStatistics,
  type BattleRunProgressEvent,
  type BattleRunStatus,
} from "./types/battleRunStatus";
import {
  appendCoalescedOperationLog,
  type ActionLogMeta,
  type AttackLogMeta,
  type LogLevel,
  type OperationLogEntry,
  type OperationLogEvent,
} from "./operationLog";
// The battle flow remains 队伍设置 → 指令设置 → 运行设置.
// Home is an optional entry point for battle and the standalone tools;
// `debug` remains an out-of-band view.
type View =
  | "home"
  | "team"
  | "command"
  | "battle"
  | "enhancement"
  | "craftEssenceEnhancement"
  | "friendPointSummon"
  | "lotteryDraw"
  | "rankUpQuest"
  | "interlude"
  | "packetCapture"
  | "debug";

interface AutomationEvent {
  state: string;
  status: AutomationStatus;
  currentScreen: string;
  message: string;
  level: LogLevel;
  attack?: AttackLogMeta | null;
  action?: ActionLogMeta | null;
}

interface OperationDebugEvent {
  message: string;
}

interface AppProps {
  theme: AppTheme;
  themePreference: AppThemePreference;
  onThemeChange: (theme: AppThemePreference) => void;
  colorTheme?: AppColorTheme;
  colorThemeError?: string;
  onColorThemeReload?: () => Promise<void>;
  onColorThemeChange?: (value: AppColorTheme) => Promise<void>;
  mysticCodeGender?: MysticCodeGender;
  onMysticCodeGenderChange?: (gender: MysticCodeGender) => void;
  startupReady?: boolean;
}

function localDateKey(date: Date): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function App({
  theme,
  themePreference,
  onThemeChange,
  colorTheme,
  colorThemeError,
  onColorThemeReload,
  onColorThemeChange,
  mysticCodeGender = "female",
  onMysticCodeGenderChange = () => {},
  startupReady = true,
}: AppProps) {
  const projectWrites = useRef(new PendingProjectWrites());
  const beforeFormationShare = useCallback(async (projectId: string) => {
    await waitForThresholdWrites(projectThresholdScope(projectId));
    await projectWrites.current.wait(projectId);
  }, []);
  const [commandBusy, setCommandBusy] = useState(false);
  const [navigationLocked, setNavigationLocked] = useState(false);
  const navigationLocksRef = useRef({ packetCapture: false, resources: false });
  const handlePacketCaptureNavigationLockChange = useCallback((locked: boolean) => {
    navigationLocksRef.current.packetCapture = locked;
    setNavigationLocked(locked || navigationLocksRef.current.resources);
  }, []);
  const handleResourcesNavigationLockChange = useCallback((locked: boolean) => {
    navigationLocksRef.current.resources = locked;
    setNavigationLocked(locked || navigationLocksRef.current.packetCapture);
  }, []);
  const isNavigationLocked = useCallback(() => (
    navigationLocksRef.current.packetCapture || navigationLocksRef.current.resources
  ), []);
  const [view, setView] = useState<View>("team");
  const [server, setServer] = useState<Server | null>(null);
  const [homeMasterFigureId, setHomeMasterFigureId] = useState(470);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const handleOpenPacketCapture = useCallback(() => {
    if (navigationLocksRef.current.packetCapture) return;
    setSettingsOpen(false);
    setView("packetCapture");
  }, []);
  const [projectSettingsOpen, setProjectSettingsOpen] = useState(false);
  const [settingsSection, setSettingsSection] = useState<SettingsSection>("basic");
  const [activeProjectId, setActiveProjectId] = useState<string | null>(null);
  const activeProjectIdRef = useRef<string | null>(null);
  const projectRefreshIdRef = useRef(0);
  const [projects, setProjects] = useState<Project[]>([]);
  const [projectCatalog, setProjectCatalog] = useState<ProjectCatalog>({
    schemaVersion: 1,
    groups: [],
    ungroupedProjectIds: [],
  });
  const [grandClassDefinitions, setGrandClassDefinitions] = useState<GrandClassDefinition[]>([]);
  const [servants, setServants] = useState<Servant[]>([]);
  const [craftEssences, setCraftEssences] = useState<CraftEssence[]>([]);
  const [mysticCodes, setMysticCodes] = useState<MysticCode[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [setupChecking, setSetupChecking] = useState(true);
  const [setupReady, setSetupReady] = useState(false);
  const handleSetupReady = useCallback(() => setSetupReady(true), []);
  const [assetsRefreshKey, setAssetsRefreshKey] = useState(0);
  const [operationLogs, setOperationLogs] = useState<OperationLogEntry[]>([]);
  const [bottomPanel, setBottomPanel] = useState<BattleStartPanel | "updateLog">("none");
  const [battleRunStatus, setBattleRunStatus] = useState<BattleRunStatus | null>(null);
  const [battleDailyStatistics, setBattleDailyStatistics] =
    useState<BattleDailyStatistics | null>(null);
  const [skillEditorLayout, setSkillEditorLayout] = useState<SkillEditorLayout>("guided");
  const [battleStartPanel, setBattleStartPanel] = useState<BattleStartPanel>(
    DEFAULT_BATTLE_START_PANEL
  );
  const [availableUpdate, setAvailableUpdate] = useState<Update | null>(null);
  const [updateChecking, setUpdateChecking] = useState(false);
  const [updateInstalling, setUpdateInstalling] = useState(false);
  const [updateProgressText, setUpdateProgressText] = useState<string | null>(null);
  const [updateInstallError, setUpdateInstallError] = useState<string | null>(null);
  const [restartVersion, setRestartVersion] = useState<string | null>(null);
  const [restartDialogOpen, setRestartDialogOpen] = useState(false);
  const updateInProgress = useRef(false);
  const downloadedUpdate = useRef<Update | null>(null);
  const [selfCheckOpen, setSelfCheckOpen] = useState(false);
  const [deviceResolutionOpen, setDeviceResolutionOpen] = useState(false);
  const [selfCheckLoading, setSelfCheckLoading] = useState(false);
  const [selfCheckStatus, setSelfCheckStatus] = useState<SelfCheckStatus | null>(null);
  const [selfCheckError, setSelfCheckError] = useState<string | null>(null);
  const automationListenerGenerationRef = useRef(0);

  const appendOperationLog = useCallback(
    (
      message: string,
      level: LogLevel = "info",
      attack?: AttackLogMeta | null,
      action?: ActionLogMeta | null,
    ) => {
      const d = new Date();
      const time = [d.getHours(), d.getMinutes(), d.getSeconds()]
        .map((n) => String(n).padStart(2, "0"))
        .join(":");
      setOperationLogs((prev) =>
        appendCoalescedOperationLog(prev, { time, message, level, attack, action })
      );
    },
    [],
  );

  const refreshBattleDailyStatistics = useCallback(async () => {
    if (!startupReady) return;
    const { dayStartMs, dayEndMs } = localBattleDayBounds();
    try {
      const statistics = await invoke<BattleDailyStatistics>(
        "get_battle_daily_statistics",
        { dayStartMs, dayEndMs },
      );
      setBattleDailyStatistics(statistics);
    } catch (err) {
      console.error("failed to load daily battle statistics", err);
    }
  }, [startupReady]);

  const handleAutomationStart = useCallback(() => {
    setOperationLogs([]);
    setBottomPanel("operationLog");
  }, []);

  const handleBattleAutomationStart = useCallback(
    (maxRuns: number | null) => {
      const startedAtMs = Date.now();
      setBattleRunStatus({
        phase: "starting",
        startedAtMs,
        endedAtMs: null,
        lastCompletedAtMs: null,
        completedRuns: 0,
        maxRuns,
        apRecoveryUsage: { ...EMPTY_AP_RECOVERY_USAGE },
      });
      setOperationLogs([]);
      setBottomPanel(battleStartPanel);
    },
    [battleStartPanel]
  );

  const handleStopBattle = useCallback(() => {
    void invoke("stop_automation")
      .then(() => appendOperationLog("已请求停止自动化"))
      .catch((error) => appendOperationLog(`停止失败: ${String(error)}`, "warn"));
  }, [appendOperationLog]);

  const handleBattleAutomationStartFailed = useCallback(() => {
    setBattleRunStatus((current) =>
      current == null || current.endedAtMs != null
        ? current
        : { ...current, phase: "error", endedAtMs: Date.now() }
    );
  }, []);

  useEffect(() => {
    const unlisten = listen<number | null>("mcp-battle-started", ({ payload }) =>
      handleBattleAutomationStart(payload)
    );
    return () => { void unlisten.then((fn) => fn()); };
  }, [handleBattleAutomationStart]);

  const handleOperationLogOpenChange = useCallback((open: boolean) => {
    setBottomPanel((current) => open ? "operationLog" : current === "operationLog" ? "none" : current);
  }, []);

  const handleBattleRunStatusOpenChange = useCallback((open: boolean) => {
    setBottomPanel((current) => open ? "runStatus" : current === "runStatus" ? "none" : current);
  }, []);

  const handleUpdateLogOpenChange = useCallback((open: boolean) => {
    setBottomPanel((current) => open ? "updateLog" : current === "updateLog" ? "none" : current);
  }, []);

  const handleStandaloneAutomationStart = useCallback(() => {
    setOperationLogs([]);
    setBottomPanel("none");
  }, []);

  useEffect(() => {
    return () => {
      if (availableUpdate) void availableUpdate.close().catch(console.error);
    };
  }, [availableUpdate]);

  useEffect(() => {
    let cancelled = false;
    const unlisten = listen<string>("application-restart-pending", ({ payload }) => {
      if (!cancelled) setRestartVersion(payload);
    });
    void unlisten.then(() => invoke<string | null>("pending_restart_version"))
      .then((version) => {
        if (!cancelled && version) setRestartVersion((current) => current ?? version);
      })
      .catch(console.error);
    return () => {
      cancelled = true;
      void unlisten.then((fn) => fn());
    };
  }, []);

  // Another account may have installed the version shown in this window.
  useEffect(() => {
    if (availableUpdate?.version === restartVersion && !updateInstalling) {
      downloadedUpdate.current = null;
      setAvailableUpdate(null);
      handleUpdateLogOpenChange(false);
    }
  }, [availableUpdate, restartVersion, updateInstalling, handleUpdateLogOpenChange]);

  const checkForUpdates = useCallback(async (manual: boolean) => {
    if (updateInProgress.current) return;
    updateInProgress.current = true;
    setUpdateChecking(true);
    setUpdateProgressText(null);
    try {
      const update = await checkApplicationUpdate();
      downloadedUpdate.current = null;
      setAvailableUpdate(update);
      setUpdateInstallError(null);
      if (update?.version === restartVersion) {
        if (manual) setRestartDialogOpen(true);
      } else if (update) {
        handleUpdateLogOpenChange(true);
      } else {
        handleUpdateLogOpenChange(false);
        if (manual) {
          handleOperationLogOpenChange(true);
          appendOperationLog("当前已是最新版本");
        }
      }
    } catch (err) {
      if (manual) handleOperationLogOpenChange(true);
      appendOperationLog(`检查更新失败: ${String(err)}`, "warn");
    } finally {
      updateInProgress.current = false;
      setUpdateChecking(false);
    }
  }, [appendOperationLog, handleOperationLogOpenChange, handleUpdateLogOpenChange, restartVersion]);

  const runSelfCheck = useCallback(async () => {
    setSelfCheckOpen(true);
    setSelfCheckLoading(true);
    setSelfCheckError(null);
    setSelfCheckStatus(null);
    try {
      const next = await invoke<SelfCheckStatus>("get_self_check_status");
      setSelfCheckStatus(next);
    } catch (err) {
      setSelfCheckError(String(err));
    } finally {
      setSelfCheckLoading(false);
    }
  }, []);

  const saveAdbScreenshot = useCallback(async () => {
    handleOperationLogOpenChange(true);
    appendOperationLog("正在通过 ADB 截取原始截图...");
    try {
      const savedPath = await invoke<string | null>("save_adb_screenshot");
      if (savedPath) {
        appendOperationLog(`截图已保存: ${savedPath}`);
      } else {
        appendOperationLog("已取消保存截图");
      }
    } catch (err) {
      appendOperationLog(`截图失败: ${String(err)}`);
    }
  }, [appendOperationLog, handleOperationLogOpenChange]);

  const handleInstallUpdate = useCallback(async () => {
    if (!availableUpdate || updateInProgress.current) return;
    updateInProgress.current = true;
    setUpdateInstalling(true);
    setUpdateInstallError(null);
    handleUpdateLogOpenChange(true);

    let downloaded = 0;
    const formatProgress = (event: DownloadEvent) => {
      if (event.event === "Started") {
        downloaded = 0;
        const total = event.data.contentLength;
        setUpdateProgressText(total ? `0 / ${(total / 1024 / 1024).toFixed(1)} MB` : "开始下载");
        return;
      }
      if (event.event === "Progress") {
        downloaded += event.data.chunkLength;
        setUpdateProgressText(`${(downloaded / 1024 / 1024).toFixed(1)} MB`);
        return;
      }
      setUpdateProgressText("下载完成，准备安装");
    };

    let updating = false;
    let installedVersion: string | null = null;
    try {
      if (downloadedUpdate.current !== availableUpdate) {
        setUpdateProgressText("准备下载");
        appendOperationLog(`开始下载更新 ${availableUpdate.version}…`);
        await availableUpdate.download(formatProgress);
        downloadedUpdate.current = availableUpdate;
      }
      setUpdateProgressText("准备安装");
      await invoke("begin_application_update");
      updating = true;
      setUpdateProgressText("正在安装");
      await availableUpdate.install();
      installedVersion = availableUpdate.version;
      appendOperationLog("更新已安装，重启软件后生效");
      downloadedUpdate.current = null;
      setAvailableUpdate(null);
      setUpdateProgressText(null);
      handleOperationLogOpenChange(true);
    } catch (err) {
      appendOperationLog(`安装更新失败: ${String(err)}`);
      setUpdateInstallError(String(err));
    } finally {
      if (updating) {
        const version = await invoke<string | null>("finish_application_update", { installedVersion })
          .catch(console.error);
        if (version) {
          setRestartVersion(version);
          setRestartDialogOpen(true);
        }
      }
      updateInProgress.current = false;
      setUpdateInstalling(false);
    }
  }, [appendOperationLog, availableUpdate, handleOperationLogOpenChange, handleUpdateLogOpenChange]);

  useEffect(() => {
    const listenerGeneration = ++automationListenerGenerationRef.current;
    const isCurrentListenerGeneration = () =>
      automationListenerGenerationRef.current === listenerGeneration;
    const unlistenBattle = listen<AutomationEvent>("automation-status", (event) => {
      if (!isCurrentListenerGeneration()) return;
      appendOperationLog(
        event.payload.message,
        event.payload.level ?? "info",
        event.payload.attack ?? null,
        event.payload.action ?? null,
      );
      setBattleRunStatus((current) => {
        if (current == null) return current;
        const { status } = event.payload;
        if (status === "starting" || status === "running" || status === "paused") {
          return { ...current, phase: status, endedAtMs: null };
        }
        if (current.endedAtMs != null) return current;
        return {
          ...current,
          phase:
            status === "finished"
              ? "finished"
              : status === "error"
                ? "error"
                : "stopped",
          endedAtMs: Date.now(),
        };
      });
    });
    const unlistenBattleProgress = listen<BattleRunProgressEvent>(
      "battle-run-progress",
      (event) => {
        if (!isCurrentListenerGeneration()) return;
        const receivedAtMs = Date.now();
        setBattleRunStatus((current) => {
          if (current == null) return current;
          const completedAdvanced = event.payload.completedRuns > current.completedRuns;
          return {
            ...current,
            completedRuns: event.payload.completedRuns,
            maxRuns: event.payload.maxRuns,
            apRecoveryUsage: event.payload.apRecoveryUsage,
            lastCompletedAtMs: completedAdvanced
              ? receivedAtMs
              : current.lastCompletedAtMs,
          };
        });
      }
    );
    const unlistenEnhancement = listen<AutomationEvent>(
      "enhancement-automation-status",
      (event) => {
        if (!isCurrentListenerGeneration()) return;
        appendOperationLog(event.payload.message, event.payload.level ?? "info");
      }
    );
    const unlistenCraftEssenceEnhancement = listen<AutomationEvent>(
      "craft-essence-enhancement-automation-status",
      (event) => {
        if (!isCurrentListenerGeneration()) return;
        appendOperationLog(event.payload.message, event.payload.level ?? "info");
      }
    );
    const unlistenFriendPointSummon = listen<AutomationEvent>(
      "friend-point-summon-automation-status",
      (event) => {
        if (!isCurrentListenerGeneration()) return;
        appendOperationLog(event.payload.message, event.payload.level ?? "info");
      }
    );
    const unlistenOperation = listen<OperationLogEvent>("operation-log", (event) => {
      if (!isCurrentListenerGeneration()) return;
      appendOperationLog(event.payload.message, event.payload.level);
    });
    const unlistenOperationDebug = listen<OperationDebugEvent>(
      "operation-debug-log",
      (event) => {
        if (!isCurrentListenerGeneration()) return;
        appendOperationLog(event.payload.message, "debug");
      }
    );
    return () => {
      if (automationListenerGenerationRef.current === listenerGeneration) {
        automationListenerGenerationRef.current += 1;
      }
      unlistenBattle.then((fn) => fn());
      unlistenBattleProgress.then((fn) => fn());
      unlistenEnhancement.then((fn) => fn());
      unlistenCraftEssenceEnhancement.then((fn) => fn());
      unlistenFriendPointSummon.then((fn) => fn());
      unlistenOperationDebug.then((fn) => fn());
      unlistenOperation.then((fn) => fn());
    };
  }, [appendOperationLog]);

  useEffect(() => {
    if (!startupReady) return;
    let cancelled = false;
    void refreshBattleDailyStatistics();
    const interval = window.setInterval(() => {
      if (!cancelled) void refreshBattleDailyStatistics();
    }, 60_000);
    const unlistenHistory = listen("battle-run-history-updated", () => {
      if (!cancelled) void refreshBattleDailyStatistics();
    });
    return () => {
      cancelled = true;
      window.clearInterval(interval);
      unlistenHistory.then((fn) => fn());
    };
  }, [refreshBattleDailyStatistics, startupReady]);

  useEffect(() => {
    let cancelled = false;
    const today = localDateKey(new Date());
    invoke<boolean>("should_check_updates_today", { today })
      .then((shouldCheck) => {
        if (!shouldCheck || cancelled) return;
        return checkForUpdates(false).finally(() => {
          if (!cancelled) {
            void invoke("mark_update_checked_today", { date: today });
          }
        });
      })
      .catch((err) => {
        console.error("daily update check failed", err);
      });

    const unlistenMenu = listen("updater-check-requested", () => {
      void checkForUpdates(true);
    });
    const unlistenSelfCheck = listen("self-check-requested", () => {
      void runSelfCheck();
    });
    const unlistenResourceManager = listen("resource-manager-requested", () => {
      if (isNavigationLocked()) return;
      setSettingsSection("resources");
      setSettingsOpen(true);
    });
    const unlistenSaveAdbScreenshot = listen("save-adb-screenshot-requested", () => {
      void saveAdbScreenshot();
    });
    const unlistenDeviceResolution = listen("device-resolution-requested", () => {
      setDeviceResolutionOpen(true);
    });
    const unlistenPacketCapture = listen("packet-capture-requested", handleOpenPacketCapture);

    return () => {
      cancelled = true;
      unlistenMenu.then((fn) => fn());
      unlistenSelfCheck.then((fn) => fn());
      unlistenResourceManager.then((fn) => fn());
      unlistenSaveAdbScreenshot.then((fn) => fn());
      unlistenDeviceResolution.then((fn) => fn());
      unlistenPacketCapture.then((fn) => fn());
    };
  }, [checkForUpdates, runSelfCheck, saveAdbScreenshot, isNavigationLocked, handleOpenPacketCapture]);

  useEffect(() => {
    let cancelled = false;
    let request = 0;
    let refreshCatalogs = false;
    const refreshResources = (assetsChanged = false) => {
      refreshCatalogs ||= assetsChanged;
      const currentRequest = ++request;
      void Promise.all([
        invoke<RuntimeStatus>("get_runtime_status"),
        invoke<AssetBundleStatus>("get_asset_bundle_status"),
      ])
        .then(([runtime, assets]) => {
          if (cancelled || currentRequest !== request) return;
          setSetupReady(runtime.installed && assets.installed);
          if (refreshCatalogs) {
            refreshCatalogs = false;
            setAssetsRefreshKey((key) => key + 1);
          }
        })
        .catch((err) => {
          if (cancelled || currentRequest !== request) return;
          setError(String(err));
          setSetupReady(false);
        })
        .finally(() => {
          if (!cancelled && currentRequest === request) setSetupChecking(false);
        });
    };
    const unlisten = listen("catalogs-updated", () => refreshResources(true));
    const unlistenRuntime = listen("runtime-updated", () => refreshResources());
    refreshResources();
    return () => {
      cancelled = true;
      void unlisten.then((stop) => stop());
      void unlistenRuntime.then((stop) => stop());
    };
  }, []);

  useEffect(() => {
    if (!setupReady || !server) return;
    let active = true;
    void invoke<MysticCode[]>("get_mystic_codes")
      .then((value) => {
        if (active) setMysticCodes(value ?? []);
      })
      .catch((err) => {
        if (!active) return;
        console.warn("御主礼装资源不可用", err);
        setMysticCodes([]);
      });
    return () => {
      active = false;
    };
  }, [setupReady, assetsRefreshKey, server]);

  useEffect(() => {
    if (!startupReady) return;
    void invoke<number>("get_home_master_figure_id")
      .then((id) => setHomeMasterFigureId(id))
      .catch((error) => console.warn("无法读取主页立绘设置", error));
  }, [startupReady]);

  // Catalogs are supplied by the installed resource pack.
  useEffect(() => {
    if (!startupReady || !setupReady || !server) return;
    let active = true;
    void Promise.all([
      invoke<Servant[]>("get_servants"),
      invoke<CraftEssence[]>("get_craft_essences"),
    ])
      .then(([s, ce]) => {
        if (!active) return;
        setServants(s);
        setCraftEssences(ce);
        setError(null);
      })
      .catch((err) => {
        if (active) setError(String(err));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [startupReady, setupReady, assetsRefreshKey, server]);

  const persistActiveProjectId = useCallback((id: string | null) => {
    void invoke("set_active_project_id", { activeProjectId: id }).catch(console.error);
  }, []);

  const handleProjectSelect = useCallback(
    (id: string | null) => {
      activeProjectIdRef.current = id;
      setActiveProjectId(id);
      persistActiveProjectId(id);
    },
    [persistActiveProjectId]
  );

  const refreshProjects = useCallback(async () => {
    const refreshId = ++projectRefreshIdRef.current;
    const [list, catalog, savedActiveProjectId, definitions] = await Promise.all([
      invoke<Project[]>("list_projects"),
      invoke<ProjectCatalog>("get_project_catalog"),
      invoke<string | null>("get_active_project_id"),
      invoke<GrandClassDefinition[]>("get_grand_class_definitions"),
    ]);
    if (refreshId !== projectRefreshIdRef.current) return;
    setProjects(list);
    setProjectCatalog(
      catalog ?? {
        schemaVersion: 1,
        groups: [],
        ungroupedProjectIds: list.map((project) => project.id),
      },
    );
    setGrandClassDefinitions(definitions ?? []);
    const currentId = activeProjectIdRef.current;
    if (currentId != null && list.some((project) => project.id === currentId)) return;
    const savedProject = list.find((project) => project.id === savedActiveProjectId);
    const nextId = savedProject?.id ?? list[0]?.id ?? null;
    activeProjectIdRef.current = nextId;
    setActiveProjectId(nextId);
    if (nextId !== savedActiveProjectId) {
      persistActiveProjectId(nextId);
    }
  }, [persistActiveProjectId]);

  // Load the project list at startup so the team-builder can read/write
  // `supportServantId` directly off the active project. The active project id
  // is also backend-owned, so app restarts reopen the last chosen lineup.
  useEffect(() => {
    if (!startupReady) return;
    void invoke("ensure_default_project").then(refreshProjects).catch(console.error);
  }, [refreshProjects, startupReady]);

  useEffect(() => {
    if (!startupReady) return;
    const unlisten = listen("external-projects-updated", () => {
      void refreshProjects().catch(console.error);
    });
    return () => { void unlisten.then((fn) => fn()); };
  }, [refreshProjects, startupReady]);

  useEffect(() => {
    void invoke<SkillEditorLayout>("get_skill_editor_layout")
      .then(value => { if (value === "guided" || value === "simple") setSkillEditorLayout(value); })
      .catch(console.error);
    void invoke<BattleStartPanel>("get_battle_start_panel")
      .then((value) => setBattleStartPanel(normalizeBattleStartPanel(value)))
      .catch(console.error);
  }, []);

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  // Persist a project mutation through the backend and refresh local state.
  // The team-builder support slot and party slots both flow through this.
  const handleUpdateProject = useCallback((next: Project) =>
    projectWrites.current.track(next.id, "project", async () => {
      const saved = await invoke<Project>("update_project", { project: next });
      setProjects((prev) => prev.map((p) => (p.id === saved.id ? saved : p)));
    }), []);

  const handleSaveProjectThreshold = useCallback((projectId: string, key: ThresholdKey, value: number | null) =>
    projectWrites.current.track(projectId, `threshold:${key}`, async () => {
      const saved = await invoke<Project>("set_project_recognition_threshold", { projectId, key, value });
      setProjects((prev) => prev.map((project) => project.id === saved.id ? saved : project));
    }), []);

  const handleUpdateOwnedGrandSlot = useCallback((
    projectId: string, slotId: string, servantId: number, change: OwnedGrandSlotChange,
  ) => projectWrites.current.track(projectId, `owned-grand:${slotId}:${change.type}`, async () => {
    const saved = await invoke<Project>("update_owned_grand_slot", {
      projectId, slotId, servantId, change,
    });
    setProjects((prev) => prev.map((project) => project.id === saved.id ? saved : project));
  }), []);

  // Derive the SlotItem array shown by ContentGrid from the active project.
  // The backend owns slot order + servant ids; here we just rehydrate the
  // referenced Servant objects so the UI can render names/classes/rarity.
  // When no project is active we fall back to the empty default layout so
  // the grid still renders (selections are no-ops in that case).
  const slots = useMemo<SlotItem[]>(() => {
    const raw = activeProject?.slots ?? createInitialProjectSlots();
    return raw.map((s) => {
      const craftEssenceIds = Array.from(
        new Set(
          (s.craftEssenceIds?.length
            ? s.craftEssenceIds
            : s.craftEssenceId != null
              ? [s.craftEssenceId]
              : []
          ).slice(0, 10)
        )
      );
      const slotCraftEssences = craftEssenceIds
        .map((id) => craftEssences.find((ce) => ce.id === id) ?? null)
        .filter((ce): ce is CraftEssence => ce != null);
      return {
        id: s.id,
        type: s.type,
        servant:
          s.servantId != null
            ? (servants.find((sv) => sv.variantKey === s.servantVariantKey) ??
              servants.find((sv) => sv.id === s.servantId) ??
              null)
            : null,
        craftEssence: slotCraftEssences[0] ?? null,
        craftEssences: slotCraftEssences,
        craftEssenceMultiSelect: s.craftEssenceMultiSelect ?? false,
        craftEssenceMlbRequired: s.craftEssenceMlbRequired ?? true,
      };
    });
  }, [activeProject, servants, craftEssences]);

  // Persist any slot mutation (drag-reorder or selection from the dialog)
  // back onto the project. ContentGrid still receives a synchronous-looking
  // setter so its DnD/select code stays unchanged.
  const handleSlotsChange = useCallback(
    (next: SlotItem[]) => {
      if (!activeProject) return;
      const projectSlots = next.map((s) => {
        const craftEssenceIds = Array.from(
          new Set(
            (s.craftEssences?.length
              ? s.craftEssences.map((ce) => ce.id)
              : s.craftEssence
                ? [s.craftEssence.id]
                : []
            ).slice(0, 10)
          )
        );
        return {
          id: s.id,
          type: s.type,
          servantId: s.servant?.id ?? null,
          servantVariantKey: s.servant?.variantKey ?? null,
          craftEssenceId: craftEssenceIds[0] ?? null,
          craftEssenceIds,
          craftEssenceMultiSelect:
            s.type === "support" && (s.craftEssenceMultiSelect ?? false),
          craftEssenceMlbRequired: s.craftEssenceMlbRequired ?? true,
        };
      });
      const grandCardStrategy = activeProject.grandCardStrategy
        ? relocateGrandCardStrategySlots(
            activeProject.grandCardStrategy,
            next,
            activeProject.supportServantId
          )
        : activeProject.grandCardStrategy;
      const grandServants = relocateGrandServants(
        activeProject.grandServants,
        next,
        activeProject.supportServantId
      );
      const previousPartyMembers = derivePartyMembers(slots, activeProject, servants);
      const nextPartyMembers = derivePartyMembers(
        next, { ...activeProject, slots: projectSlots }, servants
      );
      void projectWrites.current.track(activeProject.id, "formation", async () => {
        const results = await Promise.allSettled([
          handleUpdateProject({ ...activeProject, slots: projectSlots, grandCardStrategy, grandServants }),
          invoke<AdvancedBattleScene[]>("load_advanced_battle_scenes", { projectId: activeProject.id })
            .then((scenes) => {
              if (scenes.length === 0) return;
              return invoke("save_advanced_battle_scenes", {
                projectId: activeProject.id,
                scenes: scenes.map((scene) => {
                  const relocated = relocateAdvancedBattleSceneMembers(scene, previousPartyMembers, nextPartyMembers);
                  return {
                    ...relocated,
                    turns: relocated.turns?.map(turn => ({
                      ...turn,
                      grandCardStrategy: relocateGrandCardStrategySlots(
                        turn.grandCardStrategy, next, activeProject.supportServantId
                      ),
                    })),
                  };
                }),
              });
            }),
          invoke<BattleScene[]>("load_battle_scenes", { projectId: activeProject.id })
            .then((scenes) => {
              if (scenes.length === 0) return;
              return invoke("save_battle_scenes", {
                projectId: activeProject.id,
                scenes: scenes.map((scene) => relocateBattleSceneMembers(scene, previousPartyMembers, nextPartyMembers)),
              });
            }),
        ]);
        const failed = results.find((result) => result.status === "rejected");
        if (failed?.status === "rejected") throw failed.reason;
      }).catch(console.error);
    },
    [activeProject, handleUpdateProject, servants, slots]
  );

  const partyServants = useMemo(
    () => derivePartyServants(slots, activeProject, servants),
    [slots, activeProject, servants]
  );
  const partyLineup = useMemo(
    () => derivePartyLineup(slots, activeProject, servants),
    [slots, activeProject, servants]
  );
  const partyMembers = useMemo(
    () => derivePartyMembers(slots, activeProject, servants),
    [slots, activeProject, servants]
  );

  // Stable list of front-line servant ids (deduped, drops nulls). Fed to
  // the Debug page so its "候选从者 id" input pre-fills with the same
  // candidate set the runner would use during `handle_attack`, instead of
  // making the user manually paste ids before the face-matcher will do
  // anything.
  const partyServantIds = useMemo(() => {
    const seen = new Set<number>();
    const ids: number[] = [];
    for (const s of partyServants) {
      if (s && !seen.has(s.id)) {
        seen.add(s.id);
        ids.push(s.id);
      }
    }
    return ids;
  }, [partyServants]);

  // Project create/delete used to live inside `Sidebar`; with the
  // sidebar now reduced to action buttons, the picker moves to the
  // `<ProjectBar/>` ribbon above the team grid and the mutations live
  // here so both `App` and `ProjectBar` mutate the same lifted state.
  const refreshProjectCatalog = useCallback(async () => {
    const catalog = await invoke<ProjectCatalog>("get_project_catalog");
    setProjectCatalog(catalog);
  }, []);

  const handleCreateProject = useCallback((
    name: string,
    advancedMode = false,
    grandClass: GrandClass = "saber",
    groupId: string | null = null,
  ) => {
    invoke<Project>("create_project", { name, advancedMode, grandClass, groupId })
      .then((p) => {
        setProjects((prev) => [...prev, p]);
        handleProjectSelect(p.id);
        void refreshProjectCatalog();
      })
      .catch(console.error);
  }, [handleProjectSelect, refreshProjectCatalog]);

  const handleRenameProject = useCallback(
    (id: string, name: string) => {
      const project = projects.find((p) => p.id === id);
      if (!project) return;
      void handleUpdateProject({ ...project, name });
    },
    [handleUpdateProject, projects]
  );

  const handleDuplicateProject = useCallback((id: string, name: string) => {
    invoke<Project>("duplicate_project", { sourceId: id, name })
      .then((p) => {
        setProjects((prev) => [...prev, p]);
        handleProjectSelect(p.id);
        void refreshProjectCatalog();
      })
      .catch(console.error);
  }, [handleProjectSelect, refreshProjectCatalog]);

  const handleDeleteProject = useCallback(
    (id: string) => {
      invoke("delete_project", { id })
        .then(() => {
          setProjects((prev) => {
            const next = prev.filter((p) => p.id !== id);
            if (activeProjectId === id) {
              const nextActiveProjectId = next.length > 0 ? next[0].id : null;
              handleProjectSelect(nextActiveProjectId);
            }
            return next;
          });
          void refreshProjectCatalog();
        })
        .catch(console.error);
    },
    [activeProjectId, handleProjectSelect, refreshProjectCatalog]
  );

  const handleCreateProjectGroup = useCallback(async (name: string) => {
    const catalog = await invoke<ProjectCatalog>("create_project_group", { name });
    setProjectCatalog(catalog);
  }, []);

  const handleRenameProjectGroup = useCallback(async (groupId: string, name: string) => {
    const catalog = await invoke<ProjectCatalog>("rename_project_group", { groupId, name });
    setProjectCatalog(catalog);
  }, []);

  const handleDeleteProjectGroup = useCallback(async (groupId: string) => {
    const catalog = await invoke<ProjectCatalog>("delete_project_group", { groupId });
    setProjectCatalog(catalog);
  }, []);

  const handleMoveProjectToGroup = useCallback(
    async (projectId: string, groupId: string | null) => {
      const catalog = await invoke<ProjectCatalog>("move_project_to_group", {
        projectId,
        groupId,
      });
      setProjectCatalog(catalog);
    },
    [],
  );

  const handleReorderProjectGroups = useCallback(async (groupIds: string[]) => {
    const catalog = await invoke<ProjectCatalog>("reorder_project_groups", { groupIds });
    setProjectCatalog(catalog);
  }, []);

  const handleReorderProjectsInGroup = useCallback(
    async (groupId: string | null, projectIds: string[]) => {
      const catalog = await invoke<ProjectCatalog>("reorder_projects_in_group", {
        groupId,
        projectIds,
      });
      setProjectCatalog(catalog);
    },
    [],
  );

  const handleGotoRunSettings = useCallback(() => {
    if (!activeProject || commandBusy) return;
    setView("battle");
  }, [activeProject, commandBusy]);

  const handleProjectsImported = useCallback((importedProjects: Project[]) => {
    void refreshProjects()
      .then(() => {
        const firstImported = importedProjects[0];
        if (firstImported) {
          handleProjectSelect(firstImported.id);
        }
      })
      .catch(console.error);
  }, [handleProjectSelect, refreshProjects]);

  const handleFormationImported = useCallback((project: Project) => {
    setProjects((previous) => [...previous.filter((item) => item.id !== project.id), project]);
    handleProjectSelect(project.id);
    setSettingsOpen(false);
    setView("team");
    void refreshProjectCatalog().catch(console.error);
  }, [handleProjectSelect, refreshProjectCatalog]);

  const handleOpenDebug = useCallback(() => {
    if (!featureToggles.cvDebug || isNavigationLocked()) return;
    setView("debug");
  }, [isNavigationLocked]);

  const handleOpenCraftEssenceEnhancement = useCallback(() => {
    if (!featureToggles.craftEssenceEnhancement) return;
    setView("craftEssenceEnhancement");
  }, []);

  const handleOpenFriendPointSummon = useCallback(() => {
    if (!featureToggles.friendPointSummon) return;
    setView("friendPointSummon");
  }, []);

  const handleOpenRankUpQuest = useCallback(() => {
    if (!featureToggles.rankUpQuest) return;
    setView("rankUpQuest");
  }, []);

  const handleOpenSettings = useCallback(() => {
    if (isNavigationLocked()) return;
    setSettingsSection("basic");
    setSettingsOpen(true);
  }, [isNavigationLocked]);

  const handleOpenProjectSettings = useCallback(() => {
    if (!activeProject) return;
    setProjectSettingsOpen(true);
  }, [activeProject]);

  // After the runner exits we return to the team page (the start of
  // the linear flow) rather than to "config", which no longer exists.
  const handleBackToConfig = useCallback(() => {
    setView("team");
  }, []);

  const handleOpenHome = useCallback(() => {
    if (isNavigationLocked()) return;
    setView("home");
  }, [isNavigationLocked]);

  const handleSelectHomeFigure = useCallback(async (id: number) => {
    const savedId = await invoke<number>("set_home_master_figure_id", { id });
    setHomeMasterFigureId(savedId);
  }, []);

  const handleGotoCommand = useCallback(() => {
    if (!activeProject) return;
    setView("command");
  }, [activeProject]);

  const handleBackToTeam = useCallback(() => {
    setView("team");
  }, []);

  const deviceResolutionDialog = (
    <DeviceResolutionDialog open={deviceResolutionOpen} onOpenChange={setDeviceResolutionOpen} onLogEntry={appendOperationLog} />
  );

  if (setupChecking) {
    return (
      <Flex direction="column" className="app-root" data-theme={theme}>
        <Flex align="center" justify="center" style={{ flex: 1 }}>
          <Spinner size="3" />
        </Flex>
        <SelfCheckDialog
          open={selfCheckOpen}
          loading={selfCheckLoading}
          status={selfCheckStatus}
          error={selfCheckError}
          onOpenChange={setSelfCheckOpen}
        />
        {deviceResolutionDialog}
      </Flex>
    );
  }

  return (
    <Flex direction="column" className="app-root" data-theme={theme}>
      <ObservatoryBackground
        composition={setupReady && !settingsOpen && view === "home" ? "home" : "observatory"}
        density={!setupReady || settingsOpen || view === "command" ? "minimal" : "observatory"}
      />
      <Flex className="app-container">
        <Box className="main-content">
          {settingsOpen && (
            <SettingsPage
              open={settingsOpen}
              section={settingsSection}
              onOpenChange={setSettingsOpen}
              onSectionChange={setSettingsSection}
              onNavigationLockChange={handleResourcesNavigationLockChange}
              onProjectsImported={handleProjectsImported}
              onBattleStartPanelChange={setBattleStartPanel}
              onSkillEditorLayoutChange={setSkillEditorLayout}
              colorTheme={colorTheme}
              colorThemeError={colorThemeError}
              onColorThemeReload={onColorThemeReload}
              onColorThemeChange={onColorThemeChange}
              mysticCodeGender={mysticCodeGender}
              onMysticCodeGenderChange={onMysticCodeGenderChange}
            />
          )}
          {/* Keep task pages subscribed to runtime events while settings cover them. */}
          <Box style={{ display: settingsOpen ? "none" : "contents" }}>
          {view === "packetCapture" ? (
            <PacketCapturePage server={server} onBack={handleOpenHome} onNavigationLockChange={handlePacketCaptureNavigationLockChange} />
          ) : !setupReady ? (
            !settingsOpen && <SetupPage onReady={handleSetupReady} onExitBlockedChange={handleResourcesNavigationLockChange} />
          ) : view === "home" ? (
            <HomePage
              mysticCodes={mysticCodes}
              figureId={homeMasterFigureId}
              gender={mysticCodeGender}
              showSummon={featureToggles.friendPointSummon}
              showEnhancement={featureToggles.craftEssenceEnhancement}
              showRankUpQuest={featureToggles.rankUpQuest}
              onSelectFigure={handleSelectHomeFigure}
              onOpenTeam={handleBackToConfig}
              onOpenSummon={handleOpenFriendPointSummon}
              onOpenPacketCapture={handleOpenPacketCapture}
              onOpenLotteryDraw={() => setView("lotteryDraw")}
              onOpenCraftEssenceEnhancement={handleOpenCraftEssenceEnhancement}
              onOpenRankUpQuest={handleOpenRankUpQuest}
              onOpenInterlude={() => setView("interlude")}
            />
          ) : view === "battle" ? (
            <BattlePage
              projects={projects}
              projectCatalog={projectCatalog}
              grandClassDefinitions={grandClassDefinitions}
              servants={servants}
              activeProjectId={activeProjectId}
              onProjectSelect={handleProjectSelect}
              onCreateProject={handleCreateProject}
              onRenameProject={handleRenameProject}
              onDuplicateProject={handleDuplicateProject}
              onDeleteProject={handleDeleteProject}
              onCreateProjectGroup={handleCreateProjectGroup}
              onRenameProjectGroup={handleRenameProjectGroup}
              onDeleteProjectGroup={handleDeleteProjectGroup}
              onMoveProjectToGroup={handleMoveProjectToGroup}
              onReorderProjectGroups={handleReorderProjectGroups}
              onReorderProjectsInGroup={handleReorderProjectsInGroup}
              onOpenProjectSettings={handleOpenProjectSettings}
              beforeShare={beforeFormationShare}
              onFormationImported={handleFormationImported}
              onUpdateProject={handleUpdateProject}
              onBack={handleGotoCommand}
              onOpenHome={handleOpenHome}
              onAutomationStart={handleBattleAutomationStart}
              onAutomationStartFailed={handleBattleAutomationStartFailed}
              onLogEntry={appendOperationLog}
              battleRunStatus={battleRunStatus}
            />
          ) : (view === "rankUpQuest" && featureToggles.rankUpQuest) || view === "interlude" ? (
            <RankUpQuestPage
              key={view}
              interlude={view === "interlude"}
              server={server}
              projects={projects}
              projectCatalog={projectCatalog}
              grandClassDefinitions={grandClassDefinitions}
              activeProjectId={activeProjectId}
              onProjectSelect={handleProjectSelect}
              onCreateProject={handleCreateProject}
              onRenameProject={handleRenameProject}
              onDuplicateProject={handleDuplicateProject}
              onDeleteProject={handleDeleteProject}
              onCreateProjectGroup={handleCreateProjectGroup}
              onRenameProjectGroup={handleRenameProjectGroup}
              onDeleteProjectGroup={handleDeleteProjectGroup}
              onMoveProjectToGroup={handleMoveProjectToGroup}
              onReorderProjectGroups={handleReorderProjectGroups}
              onReorderProjectsInGroup={handleReorderProjectsInGroup}
              onOpenProjectSettings={handleOpenProjectSettings}
              beforeShare={beforeFormationShare}
              onFormationImported={handleFormationImported}
              onBack={handleOpenHome}
              onAutomationStart={() => handleBattleAutomationStart(null)}
              onAutomationStartFailed={handleBattleAutomationStartFailed}
              onLogEntry={appendOperationLog}
            />
          ) : view === "enhancement" && featureToggles.servantEnhancement ? (
            <EnhancementPage
              servants={servants}
              onBack={handleBackToConfig}
              onAutomationStart={handleAutomationStart}
              onLogEntry={appendOperationLog}
            />
          ) : view === "craftEssenceEnhancement" &&
            featureToggles.craftEssenceEnhancement ? (
            <CraftEssenceEnhancementPage
              onBack={handleOpenHome}
              onAutomationStart={handleStandaloneAutomationStart}
              onLogEntry={appendOperationLog}
            />
          ) : view === "friendPointSummon" &&
            featureToggles.friendPointSummon ? (
            <FriendPointSummonPage
              onBack={handleOpenHome}
              onAutomationStart={handleStandaloneAutomationStart}
              onLogEntry={appendOperationLog}
            />
          ) : view === "lotteryDraw" ? (
            <LotteryDrawPage onBack={handleOpenHome} />
          ) : view === "debug" && featureToggles.cvDebug ? (
            <DebugPage
              onBack={handleBackToConfig}
              server={server}
              assetRevision={assetsRefreshKey}
              servants={servants}
              craftEssences={craftEssences}
              defaultCardServantIds={partyServantIds}
            />
          ) : (
            <Box className={`main-content-inner workspace-page ${view === "command" ? "command-stage" : "formation-stage"}`}>
              <PageHeader title={view === "command" ? "指令" : "编队"} english={view === "command" ? "COMMAND" : "FORMATION"} onBack={view === "command" ? handleBackToTeam : handleOpenHome} backLabel={view === "command" ? "返回队伍" : "主页"} backDisabled={view === "command" && commandBusy}>
              <ProjectBar
                autofill={view === "team" && server ? { server, assetRevision: assetsRefreshKey, servants, craftEssences, openCapture: handleOpenPacketCapture,
                  applied: (saved) => setProjects((current) => current.map((p) => p.id === saved.id ? saved : p)),
                } : undefined}
                beforeShare={beforeFormationShare}
                onFormationImported={handleFormationImported}
                headerStyle
                disabled={view === "command" && commandBusy}
                projects={projects}
                projectCatalog={projectCatalog}
                grandClassDefinitions={grandClassDefinitions}
                activeProjectId={activeProjectId}
                onProjectSelect={handleProjectSelect}
                onCreateProject={handleCreateProject}
                onRenameProject={handleRenameProject}
                onDuplicateProject={handleDuplicateProject}
                onDeleteProject={handleDeleteProject}
                onCreateProjectGroup={handleCreateProjectGroup}
                onRenameProjectGroup={handleRenameProjectGroup}
                onDeleteProjectGroup={handleDeleteProjectGroup}
                onMoveProjectToGroup={handleMoveProjectToGroup}
                onReorderProjectGroups={handleReorderProjectGroups}
                onReorderProjectsInGroup={handleReorderProjectsInGroup}
                onOpenProjectSettings={handleOpenProjectSettings}
                onOpenHome={handleOpenHome}
              />
              </PageHeader>
              {loading ? (
                <Flex align="center" justify="center" style={{ flex: 1 }}>
                  <Spinner size="3" />
                </Flex>
              ) : error ? (
                <Flex
                  align="center"
                  justify="center"
                  direction="column"
                  gap="2"
                  style={{ flex: 1 }}
                >
                  <Text size="3" color="red" weight="medium">
                    加载从者数据失败
                  </Text>
                  <Text size="2" color="gray">
                    {error}
                  </Text>
                </Flex>
              ) : view === "command" ? (
                <>
                  <CommandCodeCatalogRevision.Provider value={`${server}/${assetsRefreshKey}`}>
                  <CommandEditor
                    skillEditorLayout={skillEditorLayout}
                    homeMasterCode={mysticCodes.find(code => code.id === homeMasterFigureId) ?? null}
                    mysticCodeGender={mysticCodeGender}
                    onBusyChange={setCommandBusy}
                    key={activeProjectId ?? "no-project"}
                    projectId={activeProjectId}
                    partyLineup={partyLineup}
                    partyMembers={partyMembers}
                    advancedMode={activeProject?.advancedMode === true}
                    disableAutoSkillTargetRecognition={
                      activeProject?.disableAutoSkillTargetRecognition === true
                    }
                    mysticCode={mysticCodes.find((code) => code.id === activeProject?.mysticCodeId) ?? null}
                    grandServants={activeProject?.grandServants ?? []}
                    grandClass={activeProject?.grandClass ?? "saber"}
                    grandClassDefinition={grandClassDefinitions.find(
                      (definition) => definition.id === (activeProject?.grandClass ?? "saber"),
                    )}
                    grandCardStrategy={activeProject?.grandCardStrategy}
                    grandCardPriorityEnabled
                    turnAttackModesEnabled={featureToggles.turnAttackModes}
                    onGrandServantsChange={(grandServants) => {
                      if (!activeProject) return;
                      return handleUpdateProject({ ...activeProject, grandServants });
                    }}
                  />
                  </CommandCodeCatalogRevision.Provider>
                  <Flex justify="between" align="center" className="page-footer">
                    <MysticCodeSelector expanded disabled={commandBusy} codes={mysticCodes} selectedId={activeProject?.mysticCodeId ?? null} gender={mysticCodeGender} onSelect={id => {
                      if (!activeProject) return;
                      if (id != null && activeProject.mysticCodeId != null && id !== activeProject.mysticCodeId && !window.confirm("更换御主礼装后，已配置的御主礼装行动仍会保留，但技能名称和图标会按新礼装显示。是否继续？")) return;
                      void handleUpdateProject({...activeProject,mysticCodeId:id});
                    }} />
                    <TaskActionButton label="运行设置" eyebrow="NEXT" onClick={handleGotoRunSettings} disabled={!activeProject || commandBusy} />
                  </Flex>
                </>
              ) : (
                <>
                  <Box className="team-stage">
                    <Box className="team-stage-body">
                      <ContentGrid
                        servants={servants}
                        craftEssences={craftEssences}
                        slots={slots}
                        onSlotsChange={handleSlotsChange}
                        activeProject={activeProject}
                        grandClassDefinitions={grandClassDefinitions}
                        onUpdateActiveProject={handleUpdateProject}
                        onUpdateOwnedGrandSlot={handleUpdateOwnedGrandSlot}
                      />
                    </Box>
                  </Box>
                  <Flex justify="between" align="center" className="page-footer" gap="3">
                    <Flex align="center" gap="3">
                      <MysticCodeSelector
                        expanded
                        codes={mysticCodes}
                        selectedId={activeProject?.mysticCodeId ?? null}
                        gender={mysticCodeGender}
                        onSelect={(id) => {
                          if (!activeProject) return;
                          if (
                            id != null &&
                            activeProject.mysticCodeId != null &&
                            id !== activeProject.mysticCodeId &&
                            !window.confirm(
                              "更换御主礼装后，已配置的御主礼装行动仍会保留，但技能名称和图标会按新礼装显示。是否继续？",
                            )
                          ) {
                            return;
                          }
                          void handleUpdateProject({ ...activeProject, mysticCodeId: id });
                        }}
                      />
                    </Flex>
                    <Flex align="center" gap="3">
                      <TaskActionButton label="指令设置" eyebrow="NEXT" onClick={handleGotoCommand} disabled={!activeProject} />
                    </Flex>
                  </Flex>
                </>
              )}
            </Box>
          )}
          </Box>
        </Box>
      </Flex>
      <StatusBar
        onServerChange={setServer}
        navigationDisabled={navigationLocked}
        onOpenSettings={handleOpenSettings}
        onOpenDebug={featureToggles.cvDebug ? handleOpenDebug : undefined}
        theme={theme}
        themePreference={themePreference}
        onThemeChange={onThemeChange}
        operationLogs={operationLogs}
        servants={servants}
        operationLogOpen={bottomPanel === "operationLog"}
        onOperationLogOpenChange={handleOperationLogOpenChange}
        battleRunStatus={battleRunStatus}
        battleDailyStatistics={battleDailyStatistics}
        battleRunStatusOpen={bottomPanel === "runStatus"}
        onBattleRunStatusOpenChange={handleBattleRunStatusOpenChange}
        onStopBattle={handleStopBattle}
        availableUpdate={availableUpdate}
        updateLogOpen={bottomPanel === "updateLog"}
        onUpdateLogOpenChange={handleUpdateLogOpenChange}
        updateInstallError={updateInstallError}
        updateChecking={updateChecking}
        updateInstalling={updateInstalling}
        updateProgressText={updateProgressText}
        onInstallUpdate={handleInstallUpdate}
        onShowUpdateRestart={restartVersion ? () => setRestartDialogOpen(true) : undefined}
        onLogEntry={appendOperationLog}
      />
      {restartVersion && (
        <UpdateRestartDialog
          version={restartVersion}
          open={restartDialogOpen}
          onOpenChange={setRestartDialogOpen}
        />
      )}
      <TeamVerificationDialog />
      <ProjectSettingsDialog
        onSaveThreshold={handleSaveProjectThreshold}
        open={projectSettingsOpen}
        project={activeProject}
        onOpenChange={setProjectSettingsOpen}
        onUpdateProject={handleUpdateProject}
      />
      <SelfCheckDialog
        open={selfCheckOpen}
        loading={selfCheckLoading}
        status={selfCheckStatus}
        error={selfCheckError}
        onOpenChange={setSelfCheckOpen}
      />
      {deviceResolutionDialog}
    </Flex>
  );
}

export default App;
