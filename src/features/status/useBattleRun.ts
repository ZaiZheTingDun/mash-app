import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { MAX_OPERATION_LOG_ENTRIES } from "../../operationLog";
import { invoke, listen } from "../../tauri";
import { isAutomationRunning } from "../../types/automation";
import {
  isBattleRunActive,
  type BattleRunQuery,
  type BattleRunSnapshot,
  type BattleRunStatus,
  type BattleStatusEvent,
} from "../../types/battleRunStatus";

export interface BattleRunCallbacks {
  onStart?: (runId: string) => void;
  onLog?: (event: BattleStatusEvent) => void;
}

type StartSource = Exclude<BattleRunSnapshot["source"], "mcp">;

interface StartFailure {
  source: StartSource;
  message: string;
}

// The ID identifies the workflow. Only the account's business revision orders
// full snapshots, including the final result and the first event of a later run.
export function useBattleRun(callbacks: BattleRunCallbacks & { onReplaced?: (runId: string) => void } = {}) {
  const handlers = useRef(callbacks);
  useLayoutEffect(() => { handlers.current = callbacks; });

  const [snapshot, setSnapshot] = useState<BattleRunSnapshot | null>(null);
  const latest = useRef<BattleRunQuery>();
  const [pending, setPending] = useState<StartSource>();
  const [startFailure, setStartFailure] = useState<StartFailure>();
  const request = useRef<symbol>();
  const competingStart = useRef<StartFailure>();
  const awaitingId = useRef<string>();
  const initializedId = useRef<string>();
  const [readError, setReadError] = useState("");
  const [listenError, setListenError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const subscription = useRef<symbol>();
  const reading = useRef<symbol>();
  const logs = useRef(new Set<number>());

  const initialize = useCallback((runId: string) => {
    if (initializedId.current === runId) return;
    initializedId.current = runId;
    handlers.current.onStart?.(runId);
  }, []);

  const accept = useCallback((next: BattleRunQuery, origin: "event" | "read", log?: BattleStatusEvent) => {
    const current = latest.current;
    if (!current || next.battleRevision > current.battleRevision) {
      latest.current = next;
      if (!next.runId) return;
      setSnapshot(next);
      if (next.runId !== current?.runId) {
        // Notify on acceptance, even if React batches multiple runs into one render.
        if (current?.runId) handlers.current.onReplaced?.(current.runId);
        logs.current.clear();
        const active = isAutomationRunning(next);
        const confirmedStart = origin === "event" || awaitingId.current === next.runId;
        if (confirmedStart || active) {
          // A competing run can surface by event or by read. Keep the
          // initiating page's rejection only for that first competing run.
          const failure = competingStart.current;
          competingStart.current = undefined;
          if (!failure || failure.source === next.source) setStartFailure(undefined);
        }
        // First reads and missed terminal results restore history. A matching
        // desktop response can still identify this as the user's own start.
        if (confirmedStart || (current && active)) initialize(next.runId);
        if (awaitingId.current === next.runId) awaitingId.current = undefined;
      }
    }

    // A read or progress event can overtake a log belonging to the same run.
    if (!log?.message || log.runId !== latest.current?.runId) return;
    const seen = logs.current;
    if (seen.has(log.battleRevision)) return;
    seen.add(log.battleRevision);
    if (seen.size > MAX_OPERATION_LOG_ENTRIES) {
      const oldest = Math.min(...seen);
      seen.delete(oldest);
      if (oldest === log.battleRevision) return;
    }
    handlers.current.onLog?.(log);
  }, [initialize]);

  const read = useCallback(async () => {
    const owner = subscription.current;
    if (!owner) return;
    const query = Symbol();
    const expected = awaitingId.current;
    reading.current = query;
    let next: BattleRunQuery;
    try {
      next = await invoke<BattleRunQuery>("get_automation_status");
    } catch (error) {
      if (subscription.current === owner && reading.current === query) setReadError(String(error));
      return;
    }
    if (subscription.current !== owner || !next) return;
    accept(next, "read");
    // Only a read sent after the acknowledgement can rule out its ID.
    if (expected === awaitingId.current) awaitingId.current = undefined;
    if (reading.current === query) setReadError("");
  }, [accept]);

  useEffect(() => {
    const owner = Symbol();
    subscription.current = owner;
    const subscriptions = [
      ...["battle-run-started", "battle-run-progress"].map(event =>
        listen<BattleRunSnapshot>(event, ({ payload }) => {
          if (subscription.current === owner) accept(payload, "event");
        })
      ),
      listen<BattleStatusEvent>("automation-status", ({ payload }) => {
        if (subscription.current === owner) accept(payload, "event", payload);
      }),
    ];
    void Promise.allSettled(subscriptions).then(results => {
      if (subscription.current !== owner) return;
      const failed = results.find(result => result.status === "rejected");
      setListenError(failed?.status === "rejected" ? String(failed.reason) : "");
      void read();
    });
    return () => {
      subscription.current = undefined;
      for (const listener of subscriptions) void listener.then(dispose => dispose(), () => {});
    };
  }, [accept, attempt, read]);

  useEffect(() => () => { request.current = undefined; }, []);
  const clearStartFailure = useCallback((source: StartSource) => {
    setStartFailure(previous => previous?.source === source ? undefined : previous);
  }, []);
  const start = useCallback(async (
    source: StartSource,
    send: () => Promise<string>,
    { fromConfirmation = false } = {},
  ) => {
    const token = Symbol();
    request.current = token;
    competingStart.current = undefined;
    setPending(source);
    setStartFailure(undefined);
    try {
      const id = await send();
      if (request.current !== token) return;
      if (latest.current?.runId === id) {
        initialize(id);
      } else {
        awaitingId.current = id;
        void read();
      }
    } catch (error) {
      // Only a newer request can supersede this request. A business event
      // between the click and rejection could belong to an entirely different run.
      if (request.current !== token) return;
      const failure = { source, message: `启动失败: ${String(error)}` };
      setStartFailure(failure);
      const current = latest.current;
      // Another workflow can already own the device when submitting from
      // a quest page or from a confirmation opened before that run started.
      if ((source !== "battle" || fromConfirmation) && !(current && isAutomationRunning(current))) {
        competingStart.current = failure;
      }
      void read().finally(() => {
        if (competingStart.current === failure) competingStart.current = undefined;
      });
    } finally {
      if (request.current === token) {
        request.current = undefined;
        setPending(undefined);
      }
    }
  }, [initialize, read]);

  const refresh = useCallback(() => { void read(); }, [read]);
  // A control click can race a business event before React renders the new run.
  const currentSnapshot = useCallback(() => {
    const current = latest.current;
    return subscription.current && current?.runId ? current : null;
  }, []);
  // Command callbacks retain the ID the user saw, even across a new render.
  const runId = snapshot?.runId;
  const isCurrentRun = useCallback(() =>
    !!subscription.current && !!runId && latest.current?.runId === runId, [runId]);
  const retry = useCallback(() => {
    if (listenError) setAttempt(value => value + 1);
    else void read();
  }, [listenError, read]);

  const runStatus: BattleRunStatus | null = snapshot && {
    ...snapshot,
    phase: snapshot.status === "idle" ? "stopped" : snapshot.status,
  };
  return {
    snapshot, runStatus, busy: isBattleRunActive(runStatus), pending, start, startFailure, clearStartFailure,
    refresh, retry, isCurrentRun, currentSnapshot,
    readError: [listenError && `无法实时更新战斗状态：${listenError}`, readError && `读取战斗状态失败：${readError}`]
      .filter(Boolean).join("。"),
  };
}
