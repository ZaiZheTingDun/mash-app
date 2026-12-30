import { act, renderHook, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { battleSnapshot } from "../../../test/battleRun";
import type { BattleRunQuery, BattleRunSnapshot, BattleStatusEvent } from "../../../types/battleRunStatus";
import { useBattleRun } from "../useBattleRun";

const empty: BattleRunQuery = { status: "idle", runId: null, battleRevision: 0 };
const listeners = new Map<string, EventCallback<unknown>>();
const read = vi.fn<() => Promise<BattleRunQuery>>();

function publish(event: string, payload: BattleRunSnapshot | BattleStatusEvent) {
  act(() => listeners.get(event)!({ event, payload, id: 1 }));
}

function log(run: BattleRunSnapshot, message: string): BattleStatusEvent {
  return { ...run, state: run.status, level: "info", message };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

describe("window battle lifecycle", () => {
  beforeEach(() => {
    listeners.clear();
    read.mockReset().mockResolvedValue(empty);
    vi.mocked(invoke).mockImplementation(async command => {
      expect(command).toBe("get_automation_status");
      return read();
    });
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      listeners.set(event, handler as EventCallback<unknown>);
      return () => { if (listeners.get(event) === handler) listeners.delete(event); };
    });
  });

  it("uses the first complete result without replaying a start or losing overtaken log messages", async () => {
    const onStart = vi.fn();
    const onLog = vi.fn();
    const first = deferred<BattleRunQuery>();
    read.mockReturnValueOnce(first.promise);
    const { result } = renderHook(() => useBattleRun({ onStart, onLog }));
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    const a = battleSnapshot({ source: "mcp", maxRuns: 5 });
    const b = battleSnapshot({ source: "interlude", mode: "single", runId: "b", battleRevision: 4 });
    const failure = log({ ...b, battleRevision: 6, status: "error", endedAtMs: 2000, errorMessage: "连接失败" }, "连接失败");
    publish("automation-status", failure);
    publish("battle-run-started", b);
    publish("automation-status", log({ ...b, battleRevision: 5 }, "正在连接"));
    publish("automation-status", failure);
    publish("battle-run-started", a);
    publish("automation-status", log({ ...a, battleRevision: 2, status: "finished" }, "旧消息"));
    await act(async () => first.resolve({ ...a, battleRevision: 3 }));
    expect(onStart).toHaveBeenCalledOnce();
    expect(onLog.mock.calls.map(([entry]) => entry.message)).toEqual(["连接失败", "正在连接"]);
    expect(result.current.runStatus).toMatchObject({ phase: "error", endedAtMs: 2000 });
    expect(result.current.snapshot).toMatchObject({ runId: "b", source: "interlude", mode: "single" });
    expect(result.current.busy).toBe(false);
  });

  it("recovers a stopped run after a read error and ignores a late failed read", async () => {
    const onStart = vi.fn();
    const running = battleSnapshot({ source: "rankUpQuest", mode: "all", status: "running" });
    read.mockResolvedValue(running);
    const { result } = renderHook(() => useBattleRun({ onStart }));
    await waitFor(() => expect(result.current.busy).toBe(true));
    read.mockRejectedValueOnce("连接中断");
    await act(async () => result.current.refresh());
    expect(result.current.busy).toBe(true);
    expect(result.current.readError).toContain("连接中断");
    const late = deferred<BattleRunQuery>();
    read.mockReturnValueOnce(late.promise);
    act(() => result.current.retry());
    read.mockResolvedValue({ ...running, battleRevision: 8, status: "idle", endedAtMs: 150_000, completedRuns: 2 });
    await act(async () => result.current.retry());
    await act(async () => late.reject("过期的读取"));
    expect(result.current.readError).toBe("");
    expect(result.current.runStatus).toMatchObject({ phase: "stopped", completedRuns: 2, endedAtMs: 150_000 });
    expect(result.current.busy).toBe(false);
    expect(onStart).not.toHaveBeenCalled();
  });

  it("initializes a newly registered run once when opening the panel reads it before the event and response", async () => {
    const logs: string[] = [];
    const onStart = vi.fn(() => { logs.length = 0; });
    const { result } = renderHook(() => useBattleRun({
      onStart, onLog: entry => logs.push(entry.message),
    }));
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    publish("automation-status", log(battleSnapshot({ status: "finished", endedAtMs: Date.now() }), "上一场结束"));
    const response = deferred<string>();
    act(() => { void result.current.start("interlude", () => response.promise); });
    const next = battleSnapshot({ source: "interlude", runId: "next", battleRevision: 2 });
    read.mockResolvedValue(next);
    await act(async () => result.current.refresh());
    publish("automation-status", log({ ...next, battleRevision: 3 }, "正在连接"));
    publish("battle-run-started", next);
    await act(async () => response.resolve(next.runId));
    expect(onStart).toHaveBeenCalledTimes(2);
    expect(logs).toEqual(["正在连接"]);
  });

  it.each([
    { failureFirst: true, advanced: false },
    { failureFirst: false, advanced: false },
    { failureFirst: true, advanced: true },
    { failureFirst: false, advanced: true },
  ])("keeps the newest read error when the old read finishes (failure first: $failureFirst, advanced: $advanced)", async ({ failureFirst, advanced }) => {
    const running = battleSnapshot({ status: "running" });
    read.mockResolvedValue(running);
    const { result } = renderHook(() => useBattleRun());
    await waitFor(() => expect(result.current.busy).toBe(true));
    const first = deferred<BattleRunQuery>();
    const last = deferred<BattleRunQuery>();
    read.mockReturnValueOnce(first.promise).mockReturnValueOnce(last.promise);
    act(() => { result.current.refresh(); result.current.refresh(); });
    if (failureFirst) await act(async () => last.reject("最新读取失败"));
    const progress = advanced
      ? { ...running, battleRevision: 5, completedRuns: 1, lastCompletedAtMs: Date.now() }
      : running;
    await act(async () => first.resolve(progress));
    if (!failureFirst) await act(async () => last.reject("最新读取失败"));
    expect(result.current.snapshot).toEqual(progress);
    expect(result.current.readError).toContain("最新读取失败");
    read.mockResolvedValue(progress);
    await act(async () => result.current.retry());
    expect(result.current.readError).toBe("");
  });

  it("keeps a rejection when an older page read discovers a missed terminal result", async () => {
    const { result } = renderHook(() => useBattleRun());
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    const page = deferred<BattleRunQuery>();
    const recovery = deferred<BattleRunQuery>();
    read.mockReturnValueOnce(page.promise).mockReturnValueOnce(recovery.promise);
    act(() => result.current.refresh());
    await act(async () => result.current.start("battle", async () => { throw "设备正在重置"; }));
    const old = battleSnapshot({ source: "mcp", status: "finished", battleRevision: 10, endedAtMs: Date.now() });
    await act(async () => page.resolve(old));
    await act(async () => recovery.resolve(old));
    expect(result.current.startFailure?.message).toContain("设备正在重置");
  });

  it.each([true, false])("reconciles an MCP notification during a rejected start (event first: %s)", async eventFirst => {
    const { result } = renderHook(() => useBattleRun());
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    const recovery = deferred<BattleRunQuery>();
    read.mockReturnValueOnce(recovery.promise);
    const mcp = battleSnapshot({ source: "mcp" });
    await act(async () => result.current.start("interlude", async () => { throw "战斗自动化正在运行中"; }));
    if (eventFirst) publish("battle-run-started", mcp);
    await act(async () => recovery.resolve(mcp));
    if (!eventFirst) publish("battle-run-started", mcp);
    expect(result.current.startFailure?.source).toBe("interlude");
    expect(result.current.snapshot?.source).toBe("mcp");
    publish("battle-run-started", { ...mcp, runId: "later", battleRevision: 10 });
    expect(result.current.startFailure).toBeUndefined();
  });

  it("clears the previous battle-page error when its refresh discovers a new MCP start", async () => {
    const { result } = renderHook(() => useBattleRun());
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    const recovery = deferred<BattleRunQuery>();
    read.mockReturnValueOnce(recovery.promise);
    await act(async () => result.current.start("battle", async () => { throw "设备正在重置"; }));
    expect(result.current.startFailure?.source).toBe("battle");
    const mcp = battleSnapshot({ source: "mcp" });
    await act(async () => recovery.resolve(mcp));
    publish("battle-run-started", mcp);
    expect(result.current.startFailure).toBeUndefined();
  });

  it("can confirm a previously read terminal result when the matching start succeeds", async () => {
    const onStart = vi.fn();
    const response = deferred<string>();
    const { result } = renderHook(() => useBattleRun({ onStart }));
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    act(() => { void result.current.start("battle", () => response.promise); });
    const ended = battleSnapshot({ status: "error", battleRevision: 5, errorMessage: "连接失败", endedAtMs: Date.now() });
    read.mockResolvedValue(ended);
    await act(async () => result.current.refresh());
    expect(result.current.snapshot).toEqual(ended);
    expect(onStart).not.toHaveBeenCalled();
    await act(async () => response.resolve(ended.runId));
    publish("battle-run-started", battleSnapshot());
    await act(async () => result.current.refresh());
    expect(onStart).toHaveBeenCalledExactlyOnceWith(ended.runId);
    expect(result.current.busy).toBe(false);
  });

  it("retains a successful ID through failed reads and resubscription, even for an ended run", async () => {
    const onStart = vi.fn();
    vi.mocked(listen).mockRejectedValueOnce("事件不可用");
    read.mockRejectedValue("查询失败");
    const { result } = renderHook(() => useBattleRun({ onStart }));
    await waitFor(() => expect(result.current.readError).toContain("事件不可用"));
    await act(async () => result.current.start("battle", async () => "accepted"));
    expect(onStart).not.toHaveBeenCalled();
    const stopped = battleSnapshot({ status: "idle", runId: "accepted", battleRevision: 9, endedAtMs: Date.now() });
    read.mockResolvedValue(stopped);
    await act(async () => result.current.retry());
    await waitFor(() => expect(result.current.readError).toBe(""));
    expect(result.current.runStatus?.phase).toBe("stopped");
    expect(onStart).toHaveBeenCalledExactlyOnceWith(stopped.runId);
  });

  it("reads despite a subscription failure and retries without replaying the initial record", async () => {
    vi.mocked(listen).mockRejectedValueOnce("事件不可用");
    const onStart = vi.fn();
    const old = battleSnapshot({ source: "mcp", status: "running" });
    read.mockResolvedValue(old);
    const { result } = renderHook(() => useBattleRun({ onStart }));
    await waitFor(() => expect(result.current.busy).toBe(true));
    expect(result.current.readError).toContain("事件不可用");
    expect(onStart).not.toHaveBeenCalled();
    await act(async () => result.current.retry());
    expect(result.current.readError).toBe("");
    expect(read).toHaveBeenCalledTimes(2);
    publish("battle-run-started", battleSnapshot({ runId: "next", battleRevision: 4 }));
    expect(onStart).toHaveBeenCalledOnce();
    expect(result.current.snapshot?.runId).toBe("next");
  });

  it("keeps the active request across an older rejection and a stale success", async () => {
    const { result } = renderHook(() => useBattleRun());
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    const old = deferred<string>();
    const current = deferred<string>();
    act(() => {
      void result.current.start("battle", () => old.promise);
      void result.current.start("interlude", () => current.promise);
    });
    await act(async () => old.reject("旧请求失败"));
    expect(result.current.pending).toBe("interlude");
    const next = battleSnapshot({ source: "mcp", runId: "later", battleRevision: 20 });
    publish("battle-run-started", next);
    read.mockResolvedValue(battleSnapshot({ runId: "earlier", battleRevision: 15 }));
    await act(async () => current.resolve("earlier"));
    expect(result.current.snapshot).toEqual(next);
    expect(result.current.pending).toBeUndefined();
  });

  it("disposes late subscriptions and drops events, queries and command callbacks on unmount", async () => {
    const unlisten = vi.fn();
    const binding = deferred<() => void>();
    vi.mocked(listen).mockReturnValueOnce(binding.promise);
    const onStart = vi.fn();
    const onLog = vi.fn();
    const { result, unmount } = renderHook(() => useBattleRun({ onStart, onLog }));
    const response = deferred<string>();
    const late = listeners.get("automation-status")!;
    const slowRead = deferred<BattleRunQuery>();
    read.mockReturnValueOnce(slowRead.promise);
    act(() => {
      result.current.refresh();
      void result.current.start("battle", () => response.promise);
    });
    unmount();
    await act(async () => {
      binding.resolve(unlisten);
      response.resolve("battle-1");
      slowRead.resolve(battleSnapshot());
      late({ event: "automation-status", id: 1, payload: log(battleSnapshot(), "已销毁") });
    });
    expect(unlisten).toHaveBeenCalledOnce();
    expect(onStart).not.toHaveBeenCalled();
    expect(onLog).not.toHaveBeenCalled();
    expect(read).toHaveBeenCalledOnce();
  });
});
