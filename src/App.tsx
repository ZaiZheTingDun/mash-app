import { useDeviceConnection } from "./features/status/useDeviceConnection";
import { Dialog, ConfirmationDialog } from "./components/common/MashDialog";
import { CommandCodeCatalogRevision } from "./features/battle/commandCodeCatalogRevision";
import { TeamVerificationDialog } from "./features/battle/TeamVerificationDialog";
import { PageHeader } from "./components/common/PageHeader";
import { ObservatoryBackground } from "./components/common/ObservatoryBackground";
import { TaskActionButton } from "./components/common/TaskActionButton";
import { lazy, Suspense, useState, useEffect, useMemo, useCallback, useRef } from "react";
import { Box, Button, Flex, Text, Spinner } from "@radix-ui/themes";
import { useWindowMenu } from "./features/window/useWindowMenu";
import { invoke, listen } from "./tauri";
import { ContentGrid } from "./features/team/ContentGrid";
import { MysticCodeSelector } from "./features/team/MysticCodeSelector";
import {
  derivePartyMembers,
  partyMembersToServants,
} from "./features/team/partyServants";
import { CommandEditor } from "./features/battle/CommandEditor";
import { BattlePage } from "./features/battle/BattlePage";
import { CraftEssenceEnhancementPage } from "./features/craft-essence-enhancement/CraftEssenceEnhancementPage";
import { FriendPointSummonPage } from "./features/friend-point-summon/FriendPointSummonPage";
import { LotteryDrawPage } from "./features/lottery-draw/LotteryDrawPage";
import { RankUpQuestPage } from "./features/rank-up-quest/RankUpQuestPage";
import { InterludePage } from "./features/interlude/InterludePage";
import { AutoBattlePage } from "./features/auto-battle/AutoBattlePage";
import { HomePage } from "./features/home/HomePage";
import { EnhancementPage } from "./features/enhancement/EnhancementPage";
import { StatusBar } from "./features/status/StatusBar";
import { useProjects } from "./features/projects/useProjects";
import { ProjectBar } from "./features/projects/ProjectBar";
import { ProjectSettingsDialog } from "./features/projects/ProjectSettingsDialog";
import { SetupPage } from "./features/setup/SetupPage";
import { SettingsPage, type SettingsSection } from "./features/settings/SettingsPage";
import { SelfCheckDialog } from "./features/settings/SelfCheckDialog";
import { DeviceResolutionDialog } from "./features/device-resolution/DeviceResolutionDialog";
import { PacketCapturePage } from "./features/packet-capture/PacketCapturePage";
import { UpdateRestartDialog } from "./features/settings/UpdateRestartDialog";
import { useApplicationUpdate } from "./features/settings/useApplicationUpdate";
import { createInitialProjectSlots } from "./features/team/projectSlots";
import { featureToggles } from "./featureToggles";
import type { SlotItem } from "./features/team/ContentGrid";
import type { Servant } from "./types/servant";
import type { CraftEssence } from "./types/craftEssence";
import type { MysticCode } from "./types/mysticCode";
import type { Project } from "./types/project";
import { ResourceStatusContext, useResourceStatus } from "./features/setup/useResourceStatus";
import { usePendingRunSettings } from "./features/battle/usePendingRunSettings";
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
import { useWindowTasks, WindowTasks } from "./features/status/useWindowTasks";
import {
  EMPTY_AP_RECOVERY_USAGE,
  localBattleDayBounds,
  type BattleDailyStatistics,
  type BattleRunStatus,
} from "./types/battleRunStatus";
import {
  appendCoalescedOperationLog,
  type ActionLogMeta,
  type AttackLogMeta,
  type LogLevel,
  type OperationLogEntry,
} from "./operationLog";
const DebugPage = lazy(async () => ({
  default: (await import("./features/debug/DebugPage")).DebugPage,
}));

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
  | "autoBattle"
  | "packetCapture"
  | "debug";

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
  const { connection, error: connectionError } = useDeviceConnection();
  const [deviceNotice, setDeviceNotice] = useState<string | null>(null);
  const handleOpenPacketCapture = useCallback(() => {
    if (navigationLocksRef.current.packetCapture) return;
    if (!connection?.capabilities.packetCapture) {
      setDeviceNotice(connection?.capabilities.captureNotice ?? connectionError ?? "设备连接设置尚未加载，请稍后重试");
      return;
    }
    setSettingsOpen(false);
    setView("packetCapture");
  }, [connection, connectionError]);
  const [projectSettingsOpen, setProjectSettingsOpen] = useState(false);
  const [settingsSection, setSettingsSection] = useState<SettingsSection>("basic");
  const {
    activeProject, projectProps, handleUpdateProject, handleSaveProjectThreshold, needsProjectFieldRetry,
    handleUpdateOwnedGrandSlot, handleFormationChange, acceptProject,
    handleProjectsImported, importFormation,
  } = useProjects(startupReady);
  const { activeProjectId, projects, grandClassDefinitions } = projectProps;
  const { runProjects, updateRunSettings, runSettingsSaveError } =
    usePendingRunSettings(projects, handleUpdateProject, activeProjectId);
  const [servants, setServants] = useState<Servant[]>([]);
  const [craftEssences, setCraftEssences] = useState<CraftEssence[]>([]);
  const [pendingMystic, setPendingMystic] = useState<{ projectId: string; id: number } | null>(null);
  const [mysticCodes, setMysticCodes] = useState<MysticCode[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const resources = useResourceStatus();
  const { ready: setupReady, assetsRefreshKey } = resources;
  const setupChecking = resources.checking && !resources.runtimeStatus && !resources.error;
  const [operationLogs, setOperationLogs] = useState<OperationLogEntry[]>([]);
  const [bottomPanel, setBottomPanel] = useState<BattleStartPanel | "updateLog">("none");
  const [battleRunStatus, setBattleRunStatus] = useState<BattleRunStatus | null>(null);
  const [battleDailyStatistics, setBattleDailyStatistics] =
    useState<BattleDailyStatistics | null>(null);
  const [skillEditorLayout, setSkillEditorLayout] = useState<SkillEditorLayout>("guided");
  const [battleStartPanel, setBattleStartPanel] = useState<BattleStartPanel>(
    DEFAULT_BATTLE_START_PANEL
  );
  const [selfCheckOpen, setSelfCheckOpen] = useState(false);
  const [deviceResolutionOpen, setDeviceResolutionOpen] = useState(false);
  const requestResolutionDialog = useCallback((open: boolean) => {
    if (open && !connection?.capabilities.resolution) {
      setDeviceNotice(connectionError ?? "当前连接方式不支持重置设备分辨率");
      return;
    }
    setDeviceResolutionOpen(open);
  }, [connection, connectionError]);
  useEffect(() => {
    if (!connection) return;
    if (!connection.capabilities.resolution) setDeviceResolutionOpen(false);
    if (view === "packetCapture" && !connection.capabilities.packetCapture) {
      setView("home");
      setDeviceNotice(connection.capabilities.captureNotice);
    }
  }, [connection, view]);
  const [selfCheckLoading, setSelfCheckLoading] = useState(false);
  const [selfCheckStatus, setSelfCheckStatus] = useState<SelfCheckStatus | null>(null);
  const [selfCheckError, setSelfCheckError] = useState<string | null>(null);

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

  const saveDeviceScreenshot = useCallback(async () => {
    handleOperationLogOpenChange(true);
    appendOperationLog("正在保存设备原始截图…");
    try {
      const savedPath = await invoke<string | null>("save_device_screenshot");
      if (savedPath) {
        appendOperationLog(`截图已保存: ${savedPath}`);
      } else {
        appendOperationLog("已取消保存截图");
      }
    } catch (err) {
      appendOperationLog(`截图失败: ${String(err)}`);
    }
  }, [appendOperationLog, handleOperationLogOpenChange]);

  const tasks = useWindowTasks(appendOperationLog, setBattleRunStatus);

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

  const { checkForUpdates, updateProps, restartDialogProps } = useApplicationUpdate(
    appendOperationLog, handleOperationLogOpenChange, handleUpdateLogOpenChange,
  );
  const openResourceManager = useCallback(() => {
    if (isNavigationLocked()) return;
    setSettingsSection("resources");
    setSettingsOpen(true);
  }, [isNavigationLocked]);
  useWindowMenu({
    checkForUpdates, runSelfCheck, openResourceManager, saveDeviceScreenshot,
    setDeviceResolutionOpen: requestResolutionDialog, handleOpenPacketCapture,
  });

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

  useEffect(() => {
    void invoke<SkillEditorLayout>("get_skill_editor_layout")
      .then(value => { if (value === "guided" || value === "simple") setSkillEditorLayout(value); })
      .catch(console.error);
    void invoke<BattleStartPanel>("get_battle_start_panel")
      .then((value) => setBattleStartPanel(normalizeBattleStartPanel(value)))
      .catch(console.error);
  }, []);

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

  const partyMembers = useMemo(
    () => derivePartyMembers(slots, activeProject, servants),
    [slots, activeProject, servants]
  );

  const partyLineup = useMemo(() => partyMembersToServants(partyMembers), [partyMembers]);
  const partyServants = useMemo(() => partyLineup.slice(0, 3), [partyLineup]);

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

  const handleGotoRunSettings = useCallback(() => {
    if (!activeProject || commandBusy) return;
    setView("battle");
  }, [activeProject, commandBusy]);

  const handleFormationImported = useCallback((project: Project) => {
    importFormation(project);
    setSettingsOpen(false);
    setView("team");
  }, [importFormation]);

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

  const handleOpenInterlude = useCallback(() => {
    if (!featureToggles.interlude || isNavigationLocked()) return;
    setView("interlude");
  }, [isNavigationLocked]);

  const handleOpenServantEnhancement = useCallback(() => {
    setView("enhancement");
  }, []);

  const handleOpenAutoBattle = useCallback(() => {
    if (!featureToggles.autoBattle) return;
    setView("autoBattle");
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

  const sharedProjectProps = {
    ...projectProps,
    onOpenProjectSettings: handleOpenProjectSettings,
    onFormationImported: handleFormationImported,
  };
  const mysticCodeProps = {
    expanded: true, codes: mysticCodes, selectedId: activeProject?.mysticCodeId ?? null, gender: mysticCodeGender,
    onSelect(id: number | null) {
      if (!activeProject) return;
      const previous = activeProject.mysticCodeId;
      if (id != null && previous != null && id !== previous) {
        setPendingMystic({ projectId: activeProject.id, id });
        return;
      }
      void handleUpdateProject(activeProject.id, { mysticCodeId: id }).catch(console.error);
    },
  };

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
    <WindowTasks.Provider value={tasks}>
    <ResourceStatusContext.Provider value={resources}>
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
              server={server}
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
            !settingsOpen && <SetupPage onExitBlockedChange={handleResourcesNavigationLockChange} />
          ) : view === "home" ? (
            <HomePage
              mysticCodes={mysticCodes}
              figureId={homeMasterFigureId}
              gender={mysticCodeGender}
              showSummon={featureToggles.friendPointSummon}
              showEnhancement={featureToggles.craftEssenceEnhancement}
              showRankUpQuest={featureToggles.rankUpQuest}
              showInterlude={featureToggles.interlude}
              showAutoBattle={featureToggles.autoBattle}
              onSelectFigure={handleSelectHomeFigure}
              onOpenTeam={handleBackToConfig}
              onOpenSummon={handleOpenFriendPointSummon}
              onOpenPacketCapture={handleOpenPacketCapture}
              onOpenLotteryDraw={() => setView("lotteryDraw")}
              onOpenCraftEssenceEnhancement={handleOpenCraftEssenceEnhancement}
              onOpenRankUpQuest={handleOpenRankUpQuest}
              onOpenInterlude={handleOpenInterlude}
              onOpenServantEnhancement={handleOpenServantEnhancement}
              onOpenAutoBattle={handleOpenAutoBattle}
            />
          ) : view === "autoBattle" && featureToggles.autoBattle ? (
            <AutoBattlePage onBack={handleOpenHome} mysticCodes={mysticCodes} />
          ) : view === "battle" ? (
            <BattlePage
              {...sharedProjectProps}
              projects={runProjects}
              servants={servants}
              onUpdateProject={updateRunSettings}
              runSettingsSaveError={runSettingsSaveError}
              onBack={handleGotoCommand}
              onOpenHome={handleOpenHome}
              onAutomationStart={handleBattleAutomationStart}
              onAutomationStartFailed={handleBattleAutomationStartFailed}
              onLogEntry={appendOperationLog}
              battleRunStatus={battleRunStatus}
            />
          ) : view === "rankUpQuest" && featureToggles.rankUpQuest ? (
            <RankUpQuestPage
              key={view}
              server={server}
              {...sharedProjectProps}
              projects={runProjects}
              onBack={handleOpenHome}
              onAutomationStart={() => handleBattleAutomationStart(null)}
              onAutomationStartFailed={handleBattleAutomationStartFailed}
              onLogEntry={appendOperationLog}
              onUpdateProject={updateRunSettings}
              battleRunStatus={battleRunStatus}
            />
          ) : view === "interlude" && featureToggles.interlude ? (
            <InterludePage
              servants={servants}
              craftEssences={craftEssences}
              onBack={handleOpenHome}
              onAutomationStart={() => handleBattleAutomationStart(null)}
              onAutomationStartFailed={handleBattleAutomationStartFailed}
              onLogEntry={appendOperationLog}
            />
          ) : view === "enhancement" ? (
            <EnhancementPage
              servants={servants}
              onBack={handleOpenHome}
              onAutomationStart={handleStandaloneAutomationStart}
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
            <Suspense fallback={<Spinner size="3" />}>
              <DebugPage
                onBack={handleBackToConfig}
                server={server}
                assetRevision={assetsRefreshKey}
                servants={servants}
                craftEssences={craftEssences}
                defaultCardServantIds={partyServantIds}
              />
            </Suspense>
          ) : (
            <Box className={`main-content-inner workspace-page ${view === "command" ? "command-stage" : "formation-stage"}`}>
              <PageHeader title={view === "command" ? "指令" : "编队"} english={view === "command" ? "COMMAND" : "FORMATION"} onBack={view === "command" ? handleBackToTeam : handleOpenHome} backLabel={view === "command" ? "返回队伍" : "主页"} backDisabled={view === "command" && commandBusy}>
              <ProjectBar
                autofill={view === "team" && server ? { server, assetRevision: assetsRefreshKey, servants, craftEssences, openCapture: handleOpenPacketCapture,
                  applied: acceptProject,
                } : undefined}
                {...sharedProjectProps}
                headerStyle
                disabled={view === "command" && commandBusy}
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
                    turnAttackModesEnabled={featureToggles.turnAttackModes}
                    autoBattleTakeover={activeProject?.autoBattleTakeover === true}
                    autoBattleProfileId={activeProject?.autoBattleProfileId ?? null}
                    onAutoBattleChange={async (takeover, profileId) => {
                      if (!activeProject) return;
                      await handleUpdateProject(activeProject.id, {
                        autoBattleTakeover: takeover,
                        autoBattleProfileId: profileId,
                      });
                    }}
                    onGrandServantsChange={(grandServants) => {
                      if (!activeProject) return;
                      return handleUpdateProject(activeProject.id, { grandServants });
                    }}
                  />
                  </CommandCodeCatalogRevision.Provider>
                  <Flex justify="between" align="center" className="page-footer">
                    <MysticCodeSelector {...mysticCodeProps} disabled={commandBusy} />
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
                        key={activeProjectId}
                        onFormationChange={handleFormationChange}
                        activeProject={activeProject}
                        needsProjectFieldRetry={needsProjectFieldRetry}
                        grandClassDefinitions={grandClassDefinitions}
                        onUpdateActiveProject={(patch) => activeProject ? handleUpdateProject(activeProject.id, patch) : Promise.resolve()}
                        onUpdateOwnedGrandSlot={handleUpdateOwnedGrandSlot}
                      />
                    </Box>
                  </Box>
                  <Flex justify="between" align="center" className="page-footer" gap="3">
                    <Flex align="center" gap="3">
                      <MysticCodeSelector {...mysticCodeProps} />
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
        {...updateProps}
        updateLogOpen={bottomPanel === "updateLog"}
        onUpdateLogOpenChange={handleUpdateLogOpenChange}
        onLogEntry={appendOperationLog}
      />
      {restartDialogProps && <UpdateRestartDialog {...restartDialogProps} />}
      <ConfirmationDialog open={pendingMystic !== null} title="更换御主礼装" action="确认更换"
        onCancel={() => setPendingMystic(null)}
        onConfirm={() => {
          if (!pendingMystic) return;
          setPendingMystic(null);
          void handleUpdateProject(pendingMystic.projectId, { mysticCodeId: pendingMystic.id }).catch(console.error);
        }}>
        更换御主礼装后，已配置的御主礼装行动仍会保留，但技能名称和图标会按新礼装显示。是否继续？
      </ConfirmationDialog>
      <Dialog.Root open={deviceNotice !== null} onOpenChange={open => { if (!open) setDeviceNotice(null); }}>
        <Dialog.Content maxWidth="380px">
          <Dialog.Title>设备连接</Dialog.Title>
          <Dialog.Description size="2">{deviceNotice}</Dialog.Description>
          <Dialog.Actions mt="4"><Dialog.Close><Button>知道了</Button></Dialog.Close></Dialog.Actions>
        </Dialog.Content>
      </Dialog.Root>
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
    </ResourceStatusContext.Provider>
    </WindowTasks.Provider>
  );
}

export default App;
