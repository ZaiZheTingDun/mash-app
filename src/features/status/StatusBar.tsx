import type { Update } from "@tauri-apps/plugin-updater";
import { UpdateLogPanel } from "./UpdateLogPanel";
import { useState, useEffect, useCallback, useRef } from "react";
import { Flex, Text, Button, Spinner, IconButton, DropdownMenu } from "@radix-ui/themes";
import {
  HamburgerMenuIcon,
  DesktopIcon,
  MagnifyingGlassIcon,
  MoonIcon,
  SunIcon,
  Cross1Icon,
  ClockIcon,
  PauseIcon,
  ReaderIcon,
} from "@radix-ui/react-icons";
import { invoke } from "../../tauri";
import type { LogLevel, OperationLogEntry } from "../../operationLog";
import { DeviceSelector } from "./DeviceSelector";
import { OperationLogPanel } from "./OperationLogPanel";
import { useBattleDecision, useTaskStatus } from "./useWindowTasks";
import { taskNames } from "./automationControlView";
import { SERVERS, SERVER_LABELS, isServer, type Server } from "../../types/server";
import type { Servant } from "../../types/servant";
import type { AppTheme, AppThemePreference } from "../../types/theme";
import type {
  BattleDailyStatistics,
  BattleRunStatus,
} from "../../types/battleRunStatus";
import { BattleRunStatusPanel } from "./BattleRunStatusPanel";
import { usePinnedSupportPause } from "./usePinnedSupportPause";
import { SupportAuthorDialog } from "./SupportAuthorDialog";
import { ProfileMenu } from "../profiles/ProfileMenu";

interface StatusBarProps {
  navigationDisabled?: boolean;
  onOpenSettings?: () => void;
  /** Wired by `App.tsx` to switch the main view to the CV debug page.
   * Optional so existing tests (and any callers that don't need the
   * shortcut) can still mount `<StatusBar />` with no props. */
  onOpenDebug?: () => void;
  theme?: AppTheme;
  themePreference?: AppThemePreference;
  onThemeChange?: (theme: AppThemePreference) => void;
  onServerChange?: (server: Server) => void;
  operationLogs?: OperationLogEntry[];
  servants?: Servant[];
  operationLogOpen?: boolean;
  onOperationLogOpenChange?: (open: boolean) => void;
  battleRunStatus?: BattleRunStatus | null;
  battleDailyStatistics?: BattleDailyStatistics | null;
  battleRunStatusOpen?: boolean;
  onBattleRunStatusOpenChange?: (open: boolean) => void;
  onStopBattle?: () => void;
  availableUpdate?: Pick<Update, "version" | "currentVersion" | "body"> | null;
  updateLogOpen?: boolean;
  onUpdateLogOpenChange?: (open: boolean) => void;
  updateInstallError?: string | null;
  updateChecking?: boolean;
  updateInstalling?: boolean;
  updateProgressText?: string | null;
  onInstallUpdate?: () => void;
  onShowUpdateRestart?: () => void;
  onLogEntry?: (message: string, level?: LogLevel) => void;
}

export function StatusBar({
  navigationDisabled = false,
  onOpenSettings,
  onOpenDebug,
  theme,
  themePreference,
  onThemeChange,
  onServerChange,
  operationLogs = [],
  servants = [],
  operationLogOpen = false,
  onOperationLogOpenChange,
  battleRunStatus = null,
  battleDailyStatistics = null,
  battleRunStatusOpen = false,
  onBattleRunStatusOpenChange,
  onStopBattle,
  availableUpdate,
  updateLogOpen = false,
  onUpdateLogOpenChange,
  updateInstallError,
  updateChecking = false,
  updateInstalling = false,
  updateProgressText,
  onInstallUpdate,
  onShowUpdateRestart,
  onLogEntry,
}: StatusBarProps = {}) {
  const [server, setServer] = useState<Server>("JP");
  const [serverError, setServerError] = useState("");
  const serverRevision = useRef(0);
  const { busy: runnerRunning, control: { active, view } } = useTaskStatus();
  const support = usePinnedSupportPause(server === "CN");
  const matching = useBattleDecision("support", support?.report?.runId);
  const supportPause = matching ? support : null;

  useEffect(() => {
    const revision = serverRevision.current;
    let active = true;
    invoke<Server>("get_server").then(value => {
      if (!active || serverRevision.current !== revision) return;
      setServer(value);
      onServerChange?.(value);
    }).catch(() => {});
    return () => { active = false; };
  }, [onServerChange]);

  const handleServerChange = useCallback((value: string) => {
    if (!isServer(value) || value === server) return;
    invoke("set_server", { value }).then(() => {
      ++serverRevision.current;
      setServerError("");
      setServer(value);
      onServerChange?.(value);
    }).catch((err) => setServerError(String(err)));
  }, [onServerChange, server]);

  const handleThemeToggle = useCallback(() => {
    if (!theme || !onThemeChange) return;
    const currentPreference = themePreference ?? theme;
    const nextPreference =
      currentPreference === "light"
        ? "dark"
        : currentPreference === "dark"
          ? "system"
          : "light";
    onThemeChange(nextPreference);
  }, [theme, themePreference, onThemeChange]);

  const attention = view?.ending ? view.state : supportPause?.report ? "已暂停"
    : view && (view.holding || view.waiting) ? view.state : null;
  const otherTask = active && active.kind !== "battle" && taskNames[active.kind];
  const runs = !attention && !otherTask && battleRunStatus && (battleRunStatus.maxRuns == null
    ? String(battleRunStatus.completedRuns)
    : `${battleRunStatus.completedRuns}/${battleRunStatus.maxRuns}`);
  const runLabel = attention || otherTask ? `运行状态 · ${attention || otherTask}`
    : runs ? `运行状态（${runs} 次）` : "运行状态";
  const themeLabel = themePreference === "system" ? "跟随系统" : theme === "dark" ? "深色" : "浅色";
  const themeAction = `切换主题模式，当前${themeLabel}`;

  return (
    <>
      <OperationLogPanel
        operationLogOpen={operationLogOpen}
        onOperationLogOpenChange={onOperationLogOpenChange}
        operationLogs={operationLogs}
        servants={servants}
      />
      {serverError && (
        <Flex align="center" gap="3" className="status-server-error" role="alert">
          <Text size="2" color="red">切换服务器失败，{serverError}</Text>
          <IconButton size="1" variant="ghost" color="gray" aria-label="关闭切服错误" onClick={() => setServerError("")}>
            <Cross1Icon />
          </IconButton>
        </Flex>
      )}
      {battleRunStatusOpen && (
        <BattleRunStatusPanel
          supportPause={supportPause}
          status={battleRunStatus}
          dailyStatistics={battleDailyStatistics}
          onStop={onStopBattle}
          onClose={() => onBattleRunStatusOpenChange?.(false)}
        />
      )}
      {availableUpdate && updateLogOpen && (
        <UpdateLogPanel
          version={availableUpdate.version}
          currentVersion={availableUpdate.currentVersion}
          notes={availableUpdate.body}
          error={updateInstallError}
          onClose={() => onUpdateLogOpenChange?.(false)}
        />
      )}
      <Flex className="status-bar" align="center" justify="between">
        <Flex align="center" className="status-activity">
          <ProfileMenu onOpenSettings={onOpenSettings} settingsDisabled={navigationDisabled} />
          <Button
            type="button"
            size="1"
            variant="solid"
            color="gray"
            className="status-log-btn"
            title="操作日志"
            aria-label="操作日志"
            aria-pressed={operationLogOpen}
            onClick={() => onOperationLogOpenChange?.(!operationLogOpen)}
          >
            <HamburgerMenuIcon width={14} height={14} />
            <Text size="1">操作日志</Text>
          </Button>
          <Button
            type="button"
            size="1"
            variant="solid"
            color="gray"
            className="status-run-btn"
            title={runLabel}
            aria-label={runLabel}
            aria-pressed={battleRunStatusOpen}
            onClick={() => onBattleRunStatusOpenChange?.(!battleRunStatusOpen)}
          >
            {attention && !view?.ending ? <PauseIcon width={14} height={14} /> : <ClockIcon width={14} height={14} />}
            <Text size="1" className={attention || otherTask ? "status-run-label status-run-state" : "status-run-label"}>{runLabel}</Text>
            {runs && <Text size="1" className="status-run-count">{runs}</Text>}
          </Button>
          {availableUpdate && (
            <Button
              type="button"
              size="1"
              variant="solid"
              color="gray"
              className="status-log-btn"
              title="更新日志"
              aria-label="更新日志"
              aria-pressed={updateLogOpen}
              onClick={() => onUpdateLogOpenChange?.(!updateLogOpen)}
            >
              <ReaderIcon width={14} height={14} />
              <Text size="1">更新日志</Text>
            </Button>
          )}
        </Flex>

        <Flex align="center" justify="end" gap="1" flexShrink="0">
          {availableUpdate && (
            <Button
              type="button"
              size="1"
              variant="solid"
              className="status-update-btn"
              disabled={updateInstalling || updateChecking}
              onClick={onInstallUpdate}
            >
              {updateInstalling || updateChecking ? <Spinner size="1" /> : null}
              <Text size="1">
                {updateInstalling
                  ? updateProgressText ?? "更新中…"
                  : updateChecking
                    ? "检测中…"
                  : "更新"}
              </Text>
            </Button>
          )}
          {onShowUpdateRestart && (
            <Button type="button" size="1" className="status-update-btn" onClick={onShowUpdateRestart}>
              <Text size="1">重启生效</Text>
            </Button>
          )}
          <SupportAuthorDialog />
          {onOpenDebug && (
            <Button
              type="button"
              size="1"
              variant="solid"
              color="gray"
              className="status-debug-btn"
              title="CV 调试"
              aria-label="CV 调试"
              disabled={navigationDisabled}
              onClick={onOpenDebug}
            >
              <MagnifyingGlassIcon width={12} height={12} />
              <Text size="1">CV 调试</Text>
            </Button>
          )}
          {theme && onThemeChange && (
            <Button
              type="button"
              size="1"
              variant="solid"
              color="gray"
              className="status-theme-btn"
              title={themeAction}
              aria-label={themeAction}
              onClick={handleThemeToggle}
            >
              {themePreference === "system" ? (
                <DesktopIcon width={12} height={12} />
              ) : theme === "dark" ? (
                <MoonIcon width={12} height={12} />
              ) : (
                <SunIcon width={12} height={12} />
              )}
              <Text size="1">{themePreference === "system" ? "系统" : themeLabel}</Text>
            </Button>
          )}
          <DropdownMenu.Root>
            <DropdownMenu.Trigger>
              <Button
                type="button"
                size="1"
                variant="solid"
                color="gray"
                className="status-server-btn"
                disabled={runnerRunning}
              >
                <Text size="1">{SERVER_LABELS[server]}</Text>
              </Button>
            </DropdownMenu.Trigger>
            <DropdownMenu.Content>
              <DropdownMenu.RadioGroup value={server} onValueChange={handleServerChange}>
                {SERVERS.map((option) => (
                  <DropdownMenu.RadioItem key={option} value={option}>
                    {SERVER_LABELS[option]}
                  </DropdownMenu.RadioItem>
                ))}
              </DropdownMenu.RadioGroup>
            </DropdownMenu.Content>
          </DropdownMenu.Root>
          <DeviceSelector
            runnerRunning={runnerRunning}
            onLogEntry={onLogEntry}
            onOperationLogOpenChange={onOperationLogOpenChange}
          />
        </Flex>
      </Flex>
    </>
  );
}
