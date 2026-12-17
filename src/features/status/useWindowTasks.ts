import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import type { Dispatch, SetStateAction } from "react";
import { invoke, listen } from "../../tauri";
import type { ActionLogMeta, AttackLogMeta, LogLevel, OperationLogEvent } from "../../operationLog";
import {
  isAutomationRunning, type AutomationStatus, type CraftEssenceEnhancementMode,
  type CraftEssenceEnhancementStatus,
} from "../../types/automation";
import type { BattleRunProgressEvent, BattleRunStatus } from "../../types/battleRunStatus";
import type { FriendPointSummonOptions } from "../../types/friendPointSummon";
import type { LotteryDrawStatus } from "../../types/lotteryDraw";
import type { RankUpQuestMode } from "../../types/rankUpQuest";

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
  onEvent?: (payload: T) => void,
) {
  const [snapshot, setSnapshot] = useState<T | null>(null);
  const [readError, setReadError] = useState("");
  const [starting, setStarting] = useState(false);
  // Keep the initiating workflow across page changes until startup fails or the task ends.
  const [initiator, setInitiator] = useState<Source>();
  const [attempt, setAttempt] = useState(0);
  const revision = useRef<symbol | null>(null);
  const subscription = useRef<"pending" | "ready" | "failed">("pending");

  const refresh = useCallback(() => {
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
      if (!isAutomationRunning(payload)) setInitiator(undefined);
      setReadError("");
      onEvent?.(payload);
    });
    void unlisten.then(() => {
      if (!active) return;
      subscription.current = "ready";
      if (beforeListen === revision.current) refresh();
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
  }, [attempt, event, onEvent, refresh]);

  const start = useCallback(async (send: () => Promise<unknown>, source?: Source) => {
    const request = Symbol();
    revision.current = request;
    setStarting(true);
    setInitiator(source);
    setReadError("");
    try {
      await send();
      if (request === revision.current) refresh();
    } catch (error) {
      if (request === revision.current) {
        setStarting(false);
        setInitiator(undefined);
      }
      throw error;
    }
  }, [refresh]);

  return { snapshot, readError, refresh, start, starting, initiator, busy: !!snapshot && isAutomationRunning(snapshot) };
}

type AppendLog = (
  message: string, level?: LogLevel, attack?: AttackLogMeta | null, action?: ActionLogMeta | null
) => void;

// One owner per account window. listen() already targets the current Tauri webview.
export function useWindowTasks(
  appendLog?: AppendLog,
  setBattle?: Dispatch<SetStateAction<BattleRunStatus | null>>,
) {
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
    "automation-status", "get_automation_status", handleBattle,
  );
  const enhancement = useTaskChannel("enhancement-automation-status", "get_enhancement_automation_status", log);
  const craftEssence = useTaskChannel<AutomationSnapshot & CraftEssenceEnhancementStatus, CraftEssenceEnhancementMode>(
    "craft-essence-enhancement-automation-status", "get_craft_essence_enhancement_automation_status", log,
  );
  const summon = useTaskChannel<SummonSnapshot, FriendPointSummonOptions>(
    "friend-point-summon-automation-status", "get_friend_point_summon_automation_status", log,
  );
  const lottery = useTaskChannel<LotteryDrawStatus>("lottery-draw-status", "get_lottery_draw_status");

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
    const servantEnhancement = listen<{ message?: string; level?: LogLevel }>(
      "servant-enhancement-automation-status",
      ({ payload }) => {
        if (active && payload.message) appendLog?.(payload.message, payload.level ?? "info");
      },
    );
    return () => {
      active = false;
      for (const unlisten of [progress, operation, diagnostic, servantEnhancement]) void unlisten.then(dispose => dispose());
    };
  }, [appendLog, setBattle]);

  const busy = battle.busy || enhancement.busy || craftEssence.busy || summon.busy || lottery.busy;
  return { battle, craftEssence, summon, lottery, busy };
}

export const WindowTasks = createContext<ReturnType<typeof useWindowTasks> | null>(null);

export function useTaskStatus() {
  const tasks = useContext(WindowTasks);
  if (!tasks) throw new Error("Missing window task context");
  return tasks;
}

// Reconcile when returning from another page, without replacing the window listener.
export function usePageTask<K extends "craftEssence" | "summon" | "lottery">(name: K) {
  const task = useTaskStatus()[name];
  const { refresh } = task;
  useEffect(refresh, [refresh]);
  return task;
}
