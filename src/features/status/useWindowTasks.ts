import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke, listen } from "../../tauri";
import type { ActionLogMeta, AttackLogMeta, LogLevel, OperationLogEvent } from "../../operationLog";
import {
  isAutomationRunning, type AutomationStatus, type CraftEssenceEnhancementMode,
  type CraftEssenceEnhancementStatus,
} from "../../types/automation";
import { useBattleRun, type BattleRunCallbacks } from "./useBattleRun";
import { useAutomationControl } from "./useAutomationControl";
import {
  automationControlView, battleControlMatches, ownsBattlePage, type BattlePageSource,
} from "./automationControlView";
import type { ActiveAutomationControl, AutomationKind } from "../../types/automationControl";
import type { FriendPointSummonOptions } from "../../types/friendPointSummon";
import type { LotteryDrawStatus } from "../../types/lotteryDraw";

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

type TaskSnapshot = AutomationSnapshot | LotteryDrawStatus;
type TaskKind = Exclude<AutomationKind, "battle">;
type TaskEnd =
  | { runId?: string; phase: "stopping" | "ended" }
  | { runId?: string; phase: "restarting"; previousReads: number };
type TaskEnds = Partial<Record<TaskKind, TaskEnd>>;

function taskEnd(ends: TaskEnds, target: ActiveAutomationControl | null | undefined, targetRead?: number) {
  if (!target || target.kind === "battle") return;
  const end = ends[target.kind];
  if (!end) return;
  if (end.phase === "restarting" && !end.runId) {
    return targetRead && targetRead <= end.previousReads ? end.phase : undefined;
  }
  if (!end.runId || end.runId === target.runId) return end.phase;
}

// Non-battle events lack run IDs and may precede the very first control.
// These four modes launch only through the local task channel. Until the
// next launch, an unidentified terminal event also covers a late first ID.
function useTaskEnds({ active, currentTarget, targetRead, lastRead }: ReturnType<typeof useAutomationControl>) {
  const [ends, setEnds] = useState<TaskEnds>({});
  const latest = useRef<TaskEnds>({});
  const update = useCallback((kind: TaskKind, end?: TaskEnd) => {
    latest.current = { ...latest.current, [kind]: end };
    setEnds(latest.current);
  }, []);
  const closeTask = useCallback((kind: TaskKind, phase: "stopping" | "ended") => {
    const target = currentTarget();
    const previous = latest.current[kind];
    // The control may still be from the previous launch, even at this one's end.
    let runId = target?.kind === kind ? target.runId : undefined;
    if (previous?.phase === "stopping") runId = previous.runId;
    if (previous?.phase === "restarting" && (!previous.runId || previous.runId === runId)) runId = undefined;
    update(kind, { phase, runId });
  }, [currentTarget, update]);
  const beginTask = useCallback((kind: TaskKind) => {
    const previous = latest.current[kind];
    const target = currentTarget();
    if (!previous && target?.kind !== kind) return;
    const restart: TaskEnd = {
      phase: "restarting", runId: target?.kind === kind ? target.runId : undefined, previousReads: lastRead(),
    };
    update(kind, restart);
    return () => {
      if (latest.current[kind] === restart) update(kind, previous);
    };
  }, [currentTarget, lastRead, update]);
  const isClosed = useCallback((target: ActiveAutomationControl) => !!taskEnd(latest.current, target, targetRead), [targetRead]);
  return { closeTask, beginTask, isClosed, end: taskEnd(ends, active, targetRead) };
}

function useTaskChannel<T extends TaskSnapshot, Source = string>(
  event: string,
  query: string,
  kind: TaskKind,
  { refresh: refreshControl, refreshIfUnsubscribed, beginTask, closeTask }: ReturnType<typeof useWindowControl>,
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
  const wasRunning = useRef(false);

  const observeStatus = useCallback((next: T, fromEvent: boolean) => {
    const running = isAutomationRunning(next);
    // An initial idle read is not proof that a control arriving first has ended.
    if (next.status === "stopping" || (!running && (fromEvent || wasRunning.current))) {
      closeTask(kind, next.status === "stopping" ? "stopping" : "ended");
    }
    wasRunning.current = running;
    if (!running) setInitiator(undefined);
  }, [kind, closeTask]);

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
      observeStatus(next, false);
      // A phase-only refresh must not discard the latest progress event.
      setSnapshot(previous =>
        previous && (previous.status === next.status || (isAutomationRunning(previous) && isAutomationRunning(next)))
          ? { ...previous, ...next }
          : next
      );
    }).catch((error: unknown) => {
      if (request === revision.current) setReadError(String(error));
    });
  }, [observeStatus, query]);

  useEffect(() => {
    let active = true;
    subscription.current = "pending";
    const beforeListen = revision.current;
    const unlisten = listen<T>(event, ({ payload }) => {
      if (!active) return;
      revision.current = Symbol();
      setSnapshot(payload);
      setStarting(false);
      observeStatus(payload, true);
      // These workers release control before sending their terminal event.
      if (!isAutomationRunning(payload)) refreshIfUnsubscribed();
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
  }, [attempt, event, observeStatus, onEvent, readStatus, refreshIfUnsubscribed]);

  const refresh = useCallback(() => {
    readStatus();
    refreshControl();
  }, [readStatus, refreshControl]);

  const start = useCallback(async (send: () => Promise<unknown>, source?: Source) => {
    const request = Symbol();
    revision.current = request;
    setStarting(true);
    setInitiator(source);
    setReadError("");
    const rollback = beginTask(kind);
    try {
      await send();
      if (request === revision.current) readStatus();
    } catch (error) {
      if (request === revision.current) {
        rollback?.();
        setStarting(false);
        setInitiator(undefined);
      }
      throw error;
    } finally {
      refreshControl();
    }
  }, [beginTask, kind, readStatus, refreshControl]);

  return { snapshot, readError, refresh, start, starting, initiator, busy: !!snapshot && isAutomationRunning(snapshot) };
}

type AppendLog = (
  message: string, level?: LogLevel, attack?: AttackLogMeta | null, action?: ActionLogMeta | null,
  battle?: { runId: string },
) => void;

function useWindowControl(battle: ReturnType<typeof useBattleRun>, replaced: ReadonlySet<string>, appendLog?: AppendLog) {
  const [teamRun, setTeamRun] = useState<string>();
  const [supportRun, setSupportRun] = useState<string>();
  const pauseNotice = useRef<string>();
  const onBattlePause = useCallback((runId: string) => { pauseNotice.current = runId; }, []);
  const control = useAutomationControl(onBattlePause);
  const { active: target, refresh, setPaused: send } = control;
  const { closeTask, beginTask, isClosed, end } = useTaskEnds(control);
  const { snapshot, busy, currentSnapshot } = battle;
  const matches = battleControlMatches(target, snapshot);
  const controlId = target?.kind === "battle" ? target.runId : undefined;
  const superseded = !!controlId && replaced.has(controlId);
  const ended = matches && !busy;
  // A business terminal event may precede the final control notification.
  // Only an explicit stopping/finishing phase is meaningful for that record.
  const ending = target?.phase === "stopping" || target?.phase === "finishing";
  const retired = superseded || (ended && !ending) || end === "ended";
  const active = retired ? null : end === "restarting" ? undefined : target;
  const decision = active?.kind === "battle" && (teamRun === active.runId || supportRun === active.runId);
  const view = active && automationControlView(active, decision, end === "stopping");

  useEffect(() => {
    const runId = pauseNotice.current;
    if (!runId) return;
    if (active?.runId !== runId || active.kind !== "battle" || control.stale) {
      pauseNotice.current = undefined;
    } else if (snapshot?.runId === runId) {
      pauseNotice.current = undefined;
      if (busy) appendLog?.("已请求暂停，当前操作完成后生效", "info", undefined, undefined, { runId });
    }
  }, [active, appendLog, busy, control.stale, snapshot?.runId]);

  const businessId = snapshot?.runId;
  const idle = target === null;
  const missingMcp = busy && snapshot?.source === "mcp" && !controlId;
  const { refreshIfUnsubscribed } = control;
  useEffect(() => {
    if (!businessId) return;
    // MCP starts have no desktop response. Reconcile a previous mode as well
    // as a previous battle, without rereading on each progress event.
    if (ended || (controlId && businessId !== controlId) || (missingMcp && !idle)) refresh();
    else if (busy && idle) refreshIfUnsubscribed();
  }, [businessId, busy, controlId, ended, idle, missingMcp, refresh, refreshIfUnsubscribed]);

  const latest = useRef({ active, view, matches });
  useLayoutEffect(() => { latest.current = { active, view, matches }; }, [active, view, matches]);
  const setPaused = useCallback(async (target: ActiveAutomationControl, paused: boolean, source?: BattlePageSource) => {
    if (latest.current.active !== target || latest.current.view?.action?.paused !== paused) return;
    if (isClosed(target)) return;
    const current = currentSnapshot();
    if (latest.current.matches && !battleControlMatches(target, current)) return;
    if (source && (!ownsBattlePage(current, source) || !battleControlMatches(target, current))) return;
    if (current && battleControlMatches(target, current) && !isAutomationRunning(current)) return;
    await send(target, paused);
  }, [currentSnapshot, isClosed, send]);

  // An old write can still fail before the idle/replacement control arrives.
  // Keep window-level read failures visible without attributing that write to a new run.
  const error = ended || superseded || end ? control.syncError : control.error;
  return { ...control, active, view, matches, error, setPaused, closeTask, beginTask, setTeamRun, setSupportRun };
}

// One owner per account window. listen() already targets the current Tauri webview.
export function useWindowTasks(
  appendLog?: AppendLog,
  battleCallbacks?: BattleRunCallbacks,
) {
  const log = useCallback(({ message, level, attack, action }: AutomationSnapshot) => {
    if (message) appendLog?.(message, level ?? "info", attack, action);
  }, [appendLog]);
  const [replaced, setReplaced] = useState<ReadonlySet<string>>(() => new Set());
  const business = useBattleRun({
    ...battleCallbacks,
    onReplaced: id => setReplaced(previous => new Set(previous).add(id)),
  });
  const control = useWindowControl(business, replaced, appendLog);
  // Once both channels match, control revisions reject all earlier runs.
  if (control.matches && replaced.size) setReplaced(new Set());
  const { refresh: refreshControl } = control;
  const { start: startBattle, refresh: refreshBattle } = business;
  // Battle startup keeps its own acknowledgement and never hides another
  // workflow's control while waiting for the command to be accepted.
  const start = useCallback((...args: Parameters<typeof startBattle>) =>
    startBattle(...args).finally(refreshControl), [startBattle, refreshControl]);
  const refresh = useCallback(() => {
    refreshBattle();
    refreshControl();
  }, [refreshBattle, refreshControl]);
  const battle = { ...business, start, refresh };
  const enhancement = useTaskChannel(
    "enhancement-automation-status", "get_enhancement_automation_status", "servantEnhancement", control, log,
  );
  const craftEssence = useTaskChannel<AutomationSnapshot & CraftEssenceEnhancementStatus, CraftEssenceEnhancementMode>(
    "craft-essence-enhancement-automation-status", "get_craft_essence_enhancement_automation_status",
    "craftEssenceEnhancement", control, log,
  );
  const summon = useTaskChannel<SummonSnapshot, FriendPointSummonOptions>(
    "friend-point-summon-automation-status", "get_friend_point_summon_automation_status", "friendPointSummon", control, log,
  );
  const lottery = useTaskChannel<LotteryDrawStatus>(
    "lottery-draw-status", "get_lottery_draw_status", "lotteryDraw", control,
  );

  useEffect(() => {
    let active = true;
    const operation = listen<OperationLogEvent>("operation-log", ({ payload }) => {
      if (active) appendLog?.(payload.message, payload.level);
    });
    const diagnostic = listen<{ message: string }>("operation-debug-log", ({ payload }) => {
      if (active) appendLog?.(payload.message, "debug");
    });
    return () => {
      active = false;
      for (const unlisten of [operation, diagnostic]) void unlisten.then(dispose => dispose());
    };
  }, [appendLog]);

  const busy = battle.busy || enhancement.busy || craftEssence.busy || summon.busy || lottery.busy;
  return { battle, craftEssence, summon, lottery, busy, enhancement, control };
}

export const WindowTasks = createContext<ReturnType<typeof useWindowTasks> | null>(null);

export function useTaskStatus() {
  const tasks = useContext(WindowTasks);
  if (!tasks) throw new Error("Missing window task context");
  return tasks;
}

// Reconcile when returning from another page, without replacing the window listener.
export function usePageTask<K extends "battle" | "craftEssence" | "summon" | "lottery" | "enhancement">(name: K) {
  const task = useTaskStatus()[name];
  const { refresh } = task;
  useEffect(refresh, [refresh]);
  return task;
}

// Keep the report's own subscription and decisions. Share only its identity.
export function useBattleDecision(source: "team" | "support", runId?: string) {
  const tasks = useContext(WindowTasks);
  const setRun = source === "team" ? tasks?.control.setTeamRun : tasks?.control.setSupportRun;
  const refresh = tasks?.control.refresh;
  useLayoutEffect(() => {
    if (!setRun || !runId) return;
    setRun(runId);
    return () => {
      setRun(undefined);
      refresh?.();
    };
  }, [runId, setRun, refresh]);
  if (!runId || !tasks) return true;
  const { battle, control } = tasks;
  if (battle.snapshot?.runId === runId && !battle.busy) return false;
  if (control.active) return control.active.kind === "battle" && control.active.runId === runId;
  return !battle.busy || battle.snapshot?.runId === runId;
}
