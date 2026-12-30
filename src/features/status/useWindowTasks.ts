import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Dispatch, SetStateAction } from "react";
import { invoke, listen } from "../../tauri";
import type { ActionLogMeta, AttackLogMeta, LogLevel, OperationLogEvent } from "../../operationLog";
import {
  isAutomationRunning, type AutomationStatus, type CraftEssenceEnhancementMode,
  type CraftEssenceEnhancementStatus,
} from "../../types/automation";
import type { BattleRunProgressEvent, BattleRunStatus } from "../../types/battleRunStatus";
import type { AutomationKind } from "../../types/automationControl";
import type { FriendPointSummonOptions } from "../../types/friendPointSummon";
import type { LotteryDrawStatus } from "../../types/lotteryDraw";
import type { RankUpQuestMode } from "../../types/rankUpQuest";
import { useAutomationControl } from "./useAutomationControl";
import { automationControlView } from "./automationControlView";

interface AutomationSnapshot {
  status: AutomationStatus;
  // Only events carry screen and progress.
  currentScreen?: string;
  message?: string;
  level?: LogLevel;
  attack?: AttackLogMeta | null;
  action?: ActionLogMeta | null;
}

interface SummonSnapshot extends AutomationSnapshot {
  completedBatches?: number;
  summonedCount?: number;
}

// Battle status reports the phase, but not which quest workflow is running.
interface QuestInitiator {
  command: "start_interlude_automation" | "start_rank_up_quest_automation";
  mode: RankUpQuestMode;
}

type TaskSnapshot = AutomationSnapshot | LotteryDrawStatus;

function useTaskChannel<T extends TaskSnapshot, Source = string>(
  event: string,
  query: string,
  kind: AutomationKind,
  { refresh: refreshControl, refreshIfUnsubscribed, start: startControl }: ReturnType<typeof useAutomationControl>,
  onEvent?: (payload: T) => void,
) {
  const [snapshot, setSnapshot] = useState<T | null>(null);
  const [readError, setReadError] = useState("");
  const [starting, setStarting] = useState(false);
  const busy = !!snapshot && isAutomationRunning(snapshot);
  const inProgress = starting || busy;
  // Keep the initiating workflow across page changes until startup fails or the task ends.
  const [initiator, setInitiator] = useState<Source>();
  const [attempt, setAttempt] = useState(0);
  const revision = useRef<symbol | null>(null);
  const subscription = useRef<"pending" | "ready" | "failed">("pending");

  const readStatus = useCallback(() => {
    if (subscription.current === "failed") {
      setAttempt(n => n + 1);
      return;
    }
    if (subscription.current !== "ready") return;
    const request = Symbol();
    revision.current = request;
    void invoke<T>(query).then((next) => {
      if (request !== revision.current || !next) return;
      setReadError("");
      setStarting(false);
      if (!isAutomationRunning(next)) setInitiator(undefined);
      // A phase-only refresh must not discard the latest progress event.
      setSnapshot(previous =>
        previous && (previous.status === next.status || (isAutomationRunning(previous) && isAutomationRunning(next)))
          ? { ...previous, ...next }
          : next
      );
    }).catch((error: unknown) => {
      if (request === revision.current) setReadError(String(error));
    });
  }, [query]);

  useEffect(() => {
    let active = true;
    subscription.current = "pending";
    const beforeListen = revision.current;
    const unlisten = listen<T>(event, ({ payload }) => {
      if (!active) return;
      revision.current = Symbol();
      setSnapshot(payload);
      setStarting(false);
      if (!isAutomationRunning(payload)) {
        setInitiator(undefined);
        // Non-battle workers release the control before publishing their result.
        if (kind !== "battle") refreshIfUnsubscribed();
      }
      setReadError("");
      onEvent?.(payload);
    });
    void unlisten.then(() => {
      if (!active) return;
      subscription.current = "ready";
      if (beforeListen === revision.current) readStatus();
    }, (error: unknown) => {
      if (!active) return;
      subscription.current = "failed";
      setReadError(String(error));
    });
    return () => {
      active = false;
      revision.current = null;
      void unlisten.then(dispose => dispose(), () => {});
    };
  }, [attempt, event, kind, onEvent, readStatus, refreshIfUnsubscribed]);

  const refresh = useCallback(() => {
    readStatus();
    refreshControl();
  }, [readStatus, refreshControl]);

  const start = useCallback(async (send: () => Promise<unknown>, source?: Source) => {
    // Several quest pages share the battle channel. Progress belongs to the
    // current run and cannot confirm a competing page's launch.
    if (kind === "battle" && inProgress) {
      await startControl(kind, send);
      setInitiator(source);
      readStatus();
      return;
    }
    const request = Symbol();
    revision.current = request;
    setStarting(true);
    setInitiator(source);
    setReadError("");
    try {
      await startControl(kind, send);
      if (request === revision.current) readStatus();
    } catch (error) {
      if (request === revision.current) {
        setStarting(false);
        setInitiator(undefined);
      }
      throw error;
    }
  }, [inProgress, kind, readStatus, startControl]);

  return { snapshot, readError, refresh, start, starting, initiator, busy, inProgress };
}

type AppendLog = (
  message: string, level?: LogLevel, attack?: AttackLogMeta | null, action?: ActionLogMeta | null
) => void;

// One owner per account window. listen() already targets the current Tauri webview.
export function useWindowTasks(
  appendLog?: AppendLog,
  setBattle?: Dispatch<SetStateAction<BattleRunStatus | null>>,
) {
  const control = useAutomationControl(appendLog);
  const [teamRun, setTeamRun] = useState<string>();
  const [supportRun, setSupportRun] = useState<string>();
  const log = useCallback(({ message, level, attack, action }: AutomationSnapshot) => {
    if (message) appendLog?.(message, level ?? "info", attack, action);
  }, [appendLog]);
  const handleBattle = useCallback((payload: AutomationSnapshot) => {
    log(payload);
    const { status } = payload;
    const received = Date.now();
    setBattle?.(current => {
      if (!current) return current;
      if (status === "starting" || status === "running" || status === "paused") {
        return { ...current, phase: status, endedAtMs: null };
      }
      if (current.endedAtMs != null) return current;
      return {
        ...current,
        phase: status === "finished" || status === "error" ? status : "stopped",
        endedAtMs: received,
      };
    });
  }, [log, setBattle]);
  const battle = useTaskChannel<AutomationSnapshot, QuestInitiator>(
    "automation-status", "get_automation_status", "battle", control, handleBattle,
  );
  const enhancement = useTaskChannel<AutomationSnapshot>(
    "enhancement-automation-status", "get_enhancement_automation_status", "servantEnhancement", control, log,
  );
  const craftEssence = useTaskChannel<AutomationSnapshot & CraftEssenceEnhancementStatus, CraftEssenceEnhancementMode>(
    "craft-essence-enhancement-automation-status", "get_craft_essence_enhancement_automation_status", "craftEssenceEnhancement", control, log,
  );
  const summon = useTaskChannel<SummonSnapshot, FriendPointSummonOptions>(
    "friend-point-summon-automation-status", "get_friend_point_summon_automation_status", "friendPointSummon", control, log,
  );
  const lottery = useTaskChannel<LotteryDrawStatus>("lottery-draw-status", "get_lottery_draw_status", "lotteryDraw", control);

  useEffect(() => {
    let active = true;
    const progress = listen<BattleRunProgressEvent>("battle-run-progress", ({ payload }) => {
      if (!active) return;
      const received = Date.now();
      setBattle?.(current => current && {
        ...current,
        ...payload,
        lastCompletedAtMs: payload.completedRuns > current.completedRuns
          ? received : current.lastCompletedAtMs,
      });
    });
    const operation = listen<OperationLogEvent>("operation-log", ({ payload }) => {
      if (active) appendLog?.(payload.message, payload.level);
    });
    const diagnostic = listen<{ message: string }>("operation-debug-log", ({ payload }) => {
      if (active) appendLog?.(payload.message, "debug");
    });
    return () => {
      active = false;
      for (const unlisten of [progress, operation, diagnostic]) void unlisten.then(dispose => dispose());
    };
  }, [appendLog, setBattle]);

  const busy = battle.busy || enhancement.busy || craftEssence.busy || summon.busy || lottery.busy;
  const active = control.active;
  const decision = active?.kind === "battle" && (teamRun === active.runId || supportRun === active.runId);
  const view = active && automationControlView(active, decision);
  return { battle, enhancement, craftEssence, summon, lottery, busy, control: { ...control, view }, setTeamRun, setSupportRun };
}

export const WindowTasks = createContext<ReturnType<typeof useWindowTasks> | null>(null);

export function useTaskStatus() {
  const tasks = useContext(WindowTasks);
  if (!tasks) throw new Error("Missing window task context");
  return tasks;
}

// Reconcile when returning from another page, without replacing the window listener.
export function usePageTask<K extends "craftEssence" | "summon" | "lottery" | "enhancement">(name: K) {
  const task = useTaskStatus()[name];
  const { refresh } = task;
  useEffect(refresh, [refresh]);
  return task;
}

// Reports have their own subscriptions. Share just the identity while their
// controls are visible, even if the corresponding control event arrives later.
export function useBattleDecision(source: "team" | "support", runId?: string) {
  const tasks = useContext(WindowTasks);
  const setRun = source === "team" ? tasks?.setTeamRun : tasks?.setSupportRun;
  const refresh = tasks?.control.refresh;
  useLayoutEffect(() => {
    if (!setRun || !runId) return;
    setRun(runId);
    return () => {
      setRun(undefined);
      refresh?.();
    };
  }, [runId, setRun, refresh]);
  const active = tasks?.control.active;
  // A failed report read has no ID yet. Keep its original retry entry.
  return !runId || !active || (active.kind === "battle" && active.runId === runId);
}
