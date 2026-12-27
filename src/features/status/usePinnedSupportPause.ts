import { useEffect, useRef, useState } from "react";
import { invoke, listen } from "../../tauri";
import type { PinnedSupportPause } from "../../types/pinnedSupport";

// Keep the report available when the status panel is closed. Opening the
// panel, closing it, and navigating between pages never resolve a pause.
export function usePinnedSupportPause(enabled: boolean) {
  const [report, setReport] = useState<PinnedSupportPause | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const pending = useRef<PinnedSupportPause | null>(null);

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    let updated = false;
    let latest: Pick<PinnedSupportPause, "runId" | "checkId"> | undefined;
    function apply(value: PinnedSupportPause | null) {
      if (!active) return;
      if (value) {
        if (value.runId === latest?.runId && value.checkId <= latest.checkId) return;
        latest = { runId: value.runId, checkId: value.checkId };
      }
      pending.current = null;
      setBusy(false);
      setError("");
      setReport(value);
    }

    const unlisten = listen<PinnedSupportPause | null>("pinned-support-pause-updated", ({ payload }) => {
      updated = true;
      apply(payload);
    });
    void unlisten.then(async () => {
      if (active && !updated) {
        const initial = await invoke<PinnedSupportPause | null>("get_pinned_support_pause");
        if (!updated) apply(initial);
      }
    }).catch(reason => {
      if (active && !updated) setError(`读取助战暂停状态失败，${String(reason)}`);
    });
    return () => {
      active = false;
      pending.current = null;
      void unlisten.then(stop => stop()).catch(console.warn);
    };
  }, [enabled, attempt]);

  async function resolve(decision: "retry" | "stop") {
    if (!report || pending.current) return;
    pending.current = report;
    setBusy(true);
    setError("");
    try {
      await invoke("resolve_pinned_support_pause", { runId: report.runId, checkId: report.checkId, decision });
    } catch (reason) {
      if (pending.current !== report) return;
      pending.current = null;
      setBusy(false);
      setError(String(reason));
    }
  }

  return enabled ? { report, error, busy, resolve, reload: () => setAttempt(n => n + 1) } : null;
}
