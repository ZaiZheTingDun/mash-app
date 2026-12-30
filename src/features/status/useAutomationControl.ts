import { useCallback, useEffect, useRef, useState } from "react";
import { invoke, listen } from "../../tauri";
import type {
  ActiveAutomationControl, AutomationControlSnapshot, SetAutomationRunPausedRequest,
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
export function useAutomationControl(onBattlePause?: (runId: string) => void) {
  const [snapshot, setSnapshot] = useState<AutomationControlSnapshot>();
  const latest = useRef<AutomationControlSnapshot>();
  const [readError, setReadError] = useState("");
  const [listenError, setListenError] = useState("");
  const [failure, setFailure] = useState<{ message: string; stale: boolean }>();
  const [attempt, setAttempt] = useState(0);
  const [pending, setPending] = useState(false);
  const write = useRef<{ request: SetAutomationRunPausedRequest; pending: boolean }>();
  const rejectedRun = useRef<SetAutomationRunPausedRequest>();
  const subscription = useRef<{ state: "pending" | "ready" | "failed" }>();
  const read = useRef<number>();
  const issued = useRef(0);
  const lastRead = useCallback(() => issued.current, []);
  const [targetRead, setTargetRead] = useState<number>();

  const accept = useCallback((next: AutomationControlSnapshot, query?: number) => {
    if (!next || (latest.current && next.revision < latest.current.revision)) return;
    // A snapshot captured before Rust rejected this run can arrive later with
    // a higher revision. Only idle or a different run can settle the reread.
    if (rejectedRun.current && sameRun(rejectedRun.current, next.active)) return;
    // A read issued before a restart can be the first sighting of an ID.
    // A newer query can confirm that ID even at the same Rust revision.
    // IDs first seen by event do not depend on a query for confirmation.
    if (!next.active || !sameRun(next.active, latest.current?.active)) setTargetRead(query);
    else if (query) setTargetRead(previous => previous && Math.max(previous, query));
    if (next.revision === latest.current?.revision) {
      if (query && read.current === query) setReadError("");
      return;
    }
    rejectedRun.current = undefined;
    if (!query || read.current === query) {
      read.current = undefined;
      setReadError("");
    }
    latest.current = next;
    setSnapshot(next);
    setFailure(undefined);
    // An event may confirm the pause and allow a later resume before the
    // command returns. Acknowledge the original click only once.
    const operation = write.current;
    if (operation?.pending && !waiting(operation.request, next.active)) {
      operation.pending = false;
      setPending(false);
      const { request } = operation;
      if (request.kind === "battle" && request.paused && next.active?.manualPause && sameRun(request, next.active)) {
        onBattlePause?.(request.runId);
      }
    }
  }, [onBattlePause]);

  const refresh = useCallback(() => {
    const owner = subscription.current;
    if (!owner || owner.state === "pending") return; // The initial read will follow subscription.
    const request = ++issued.current;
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
    // A listener retry must leave the last confirmed target usable. A missing
    // owner means the window is gone, not that listen() is still pending.
    const owner: NonNullable<typeof subscription.current> = { state: "pending" };
    subscription.current = owner;
    let active = true;
    const unlisten = listen<AutomationControlSnapshot>("automation-control-changed", ({ payload }) => {
      if (active) accept(payload);
    });
    void unlisten.then(() => {
      if (!active) return;
      setListenError("");
      owner.state = "ready";
      refresh();
    }, reason => {
      if (!active) return;
      setListenError(`无法实时更新，${messageOf(reason)}`);
      owner.state = "failed";
      refresh();
    });
    return () => {
      active = false;
      subscription.current = undefined;
      void unlisten.then(dispose => dispose(), () => {});
    };
  }, [accept, attempt, refresh]);

  const refreshIfUnsubscribed = useCallback(() => {
    if (subscription.current?.state === "failed") refresh();
  }, [refresh]);

  const currentTarget = useCallback(() => latest.current?.active, []);

  const retry = useCallback(() => {
    if (listenError) setAttempt(n => n + 1);
    else refresh();
  }, [listenError, refresh]);

  useEffect(() => () => { write.current = undefined; }, []);

  const setPaused = useCallback(async (target: ActiveAutomationControl, paused: boolean) => {
    if (!subscription.current || latest.current?.active !== target || write.current?.pending) return;
    if (rejectedRun.current && sameRun(rejectedRun.current, target)) return;
    if (automationControlAction(target)?.paused !== paused) return;
    const request = { kind: target.kind, runId: target.runId, paused };
    const operation = { request, pending: true };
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
  }, [accept, refresh]);

  const syncError = [readError, listenError].filter(Boolean).join("。");
  return {
    snapshot, active: snapshot?.active, refresh, retry, setPaused, pending,
    refreshIfUnsubscribed, currentTarget, targetRead, lastRead,
    stale: failure?.stale ?? false,
    syncError,
    error: [failure?.message, syncError].filter(Boolean).join("。"),
  };
}
