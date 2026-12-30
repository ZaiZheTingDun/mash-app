import { useCallback, useEffect, useRef, useState } from "react";
import { invoke, listen } from "../../tauri";
import type {
  ActiveAutomationControl, AutomationControlSnapshot, AutomationKind, SetAutomationRunPausedRequest,
} from "../../types/automationControl";
import { automationControlAction } from "./automationControlView";

function messageOf(error: unknown) {
  if (typeof error === "object" && error && "message" in error && typeof error.message === "string") {
    return error.message;
  }
  return typeof error === "string" ? error : "请重新读取任务状态";
}

function sameRun(target: Pick<ActiveAutomationControl, "kind" | "runId">, active?: ActiveAutomationControl | null) {
  return active?.kind === target.kind && active.runId === target.runId;
}

function waiting(request: SetAutomationRunPausedRequest, active: ActiveAutomationControl | null) {
  if (!active || !sameRun(request, active)) return false;
  if (active.phase === "stopping" || active.phase === "finishing" || active.phase === "awaitingDecision") return false;
  return request.paused ? !active.manualPause : active.manualPause || active.device !== "available";
}

// One instance per profile window. Revisions belong to the entire runtime,
// including idle periods. Request identities only govern transient feedback.
export function useAutomationControl(appendLog?: (message: string) => void) {
  const [snapshot, setSnapshot] = useState<AutomationControlSnapshot>();
  const [previousRun, setPreviousRun] = useState<ActiveAutomationControl>();
  const latest = useRef<AutomationControlSnapshot>();
  const [readError, setReadError] = useState("");
  const [listenError, setListenError] = useState("");
  const [failure, setFailure] = useState<{ message: string; stale: boolean }>();
  const [attempt, setAttempt] = useState(0);
  const [pending, setPending] = useState(false);
  const write = useRef<{ request: SetAutomationRunPausedRequest; pending: boolean; appendLog?: typeof appendLog }>();
  const rejectedRun = useRef<SetAutomationRunPausedRequest>();
  const subscription = useRef<{ failed: boolean }>();
  const read = useRef<symbol>();

  const accept = useCallback((next: AutomationControlSnapshot, query?: symbol) => {
    if (!next || (latest.current && next.revision < latest.current.revision)) return;
    // A snapshot captured before Rust rejected this run can arrive later with
    // a higher revision. Only idle or a different run can settle the reread.
    if (rejectedRun.current && sameRun(rejectedRun.current, next.active)) return;
    if (next.revision === latest.current?.revision) {
      if (query && read.current === query) setReadError("");
      return;
    }
    rejectedRun.current = undefined;
    read.current = undefined;
    setReadError("");
    latest.current = next;
    setSnapshot(next);
    setPreviousRun(previous => previous && sameRun(previous, next.active) ? previous : undefined);
    setFailure(undefined);
    // An event may confirm the pause and allow a later resume before the
    // command returns. Acknowledge the original click only once.
    const operation = write.current;
    if (operation?.pending && !waiting(operation.request, next.active)) {
      operation.pending = false;
      setPending(false);
      if (next.active?.manualPause && sameRun(operation.request, next.active)) {
        operation.appendLog?.("已请求暂停，当前操作完成后生效");
      }
    }
  }, []);

  const refresh = useCallback(() => {
    const owner = subscription.current;
    if (!owner) return; // A pending subscription always performs its own initial read.
    const request = Symbol();
    read.current = request;
    void invoke<AutomationControlSnapshot>("get_automation_control").then(next => {
      if (subscription.current === owner) accept(next, request);
    }, reason => {
      if (subscription.current === owner && read.current === request) {
        setReadError(`读取控制状态失败，${messageOf(reason)}`);
      }
    });
  }, [accept]);

  useEffect(() => {
    const owner = { failed: false };
    let active = true;
    const unlisten = listen<AutomationControlSnapshot>("automation-control-changed", ({ payload }) => {
      if (active) accept(payload);
    });
    void unlisten.then(() => {
      if (!active) return;
      setListenError("");
      subscription.current = owner;
      refresh();
    }, reason => {
      if (!active) return;
      setListenError(`无法实时更新，${messageOf(reason)}`);
      owner.failed = true;
      subscription.current = owner;
      refresh();
    });
    return () => {
      active = false;
      subscription.current = undefined;
      void unlisten.then(dispose => dispose(), () => {});
    };
  }, [accept, attempt, refresh]);

  const refreshIfUnsubscribed = useCallback(() => {
    if (subscription.current?.failed) refresh();
  }, [refresh]);

  const retry = useCallback(() => {
    if (listenError) setAttempt(n => n + 1);
    else refresh();
  }, [listenError, refresh]);

  useEffect(() => () => { write.current = undefined; }, []);

  // A local start can precede both the old idle event and the new run ID.
  // Keep the revision for ordering, but never offer the previous target.
  const start = useCallback(async (kind: AutomationKind, send: () => Promise<unknown>) => {
    const previous = latest.current?.active;
    if (previous?.kind === kind) setPreviousRun(previous);
    try {
      await send();
    } catch (error) {
      setPreviousRun(current => current === previous ? undefined : current);
      throw error;
    } finally {
      refresh();
    }
  }, [refresh]);

  const setPaused = useCallback(async (target: ActiveAutomationControl, paused: boolean) => {
    if (latest.current?.active !== target || write.current?.pending) return;
    if (rejectedRun.current && sameRun(rejectedRun.current, target)) return;
    if (automationControlAction(target)?.paused !== paused) return;
    const request = { kind: target.kind, runId: target.runId, paused };
    const operation = { request, pending: true, appendLog: paused && target.kind === "battle" ? appendLog : undefined };
    write.current = operation;
    setPending(true);
    setFailure(undefined);
    try {
      const result = await invoke<AutomationControlSnapshot>("set_automation_run_paused", request);
      if (!write.current) return;
      accept(result);
    } catch (reason) {
      if (write.current !== operation || !operation.pending) return;
      const code = typeof reason === "object" && reason && "code" in reason ? reason.code : undefined;
      const action = paused ? "暂停" : "继续";
      const stale = code === "noActiveRun" || code === "runMismatch";
      if (stale) rejectedRun.current = request;
      setFailure({ message: `${action}失败，${messageOf(reason)}`, stale });
      refresh();
    } finally {
      if (write.current === operation) {
        write.current = undefined;
        setPending(false);
      }
    }
  }, [accept, appendLog, refresh]);

  return {
    snapshot, active: previousRun ? undefined : snapshot?.active, refresh, retry, start, setPaused, pending,
    refreshIfUnsubscribed,
    stale: failure?.stale ?? false,
    error: [failure?.message, readError, listenError].filter(Boolean).join("。"),
  };
}
