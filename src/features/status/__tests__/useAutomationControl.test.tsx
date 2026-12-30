import { act, renderHook, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback, type UnlistenFn } from "@tauri-apps/api/event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderTaskWindow } from "../../../test/renderTaskWindow";
import type { ActiveAutomationControl, AutomationControlSnapshot } from "../../../types/automationControl";
import { useAutomationControl } from "../useAutomationControl";
import { usePageTask, useTaskStatus, useWindowTasks } from "../useWindowTasks";

const running: ActiveAutomationControl = {
  kind: "battle", runId: "A", phase: "running", manualPause: false, device: "available",
};
const pausing: ActiveAutomationControl = { ...running, phase: "pausing", manualPause: true };
const paused: ActiveAutomationControl = { ...pausing, phase: "paused" };
const idle = { revision: 0, active: null };
const eventName = "automation-control-changed";
const read = vi.fn<() => Promise<AutomationControlSnapshot>>();
const write = vi.fn<(args: unknown) => Promise<AutomationControlSnapshot>>();
const subscribe = vi.fn<() => Promise<UnlistenFn>>();
const listeners = new Map<string, EventCallback<unknown>[]>();

function deferred<T = AutomationControlSnapshot>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((done, fail) => { resolve = done; reject = fail; });
  return { promise, resolve, reject };
}

function emit(payload: unknown, index = 0, event = eventName) {
  act(() => listeners.get(event)![index]({ event, payload, id: index }));
}

beforeEach(() => {
  listeners.clear();
  subscribe.mockReset().mockResolvedValue(() => {});
  read.mockReset().mockResolvedValue(idle);
  write.mockReset();
  vi.mocked(listen).mockImplementation(async (event, handler) => {
    const callbacks = listeners.get(event) ?? [];
    callbacks.push(handler as EventCallback<unknown>);
    listeners.set(event, callbacks);
    return event === eventName ? subscribe() : () => {};
  });
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === "get_automation_control") return read();
    if (command === "set_automation_run_paused") return write(args);
    return { status: "idle" };
  });
});

describe("window control subscriptions", () => {
  it("waits for subscription establishment, accepts revision zero and disposes a late subscription", async () => {
    const first = deferred<UnlistenFn>();
    const late = deferred<UnlistenFn>();
    const dispose = vi.fn();
    subscribe.mockReturnValueOnce(first.promise).mockReturnValueOnce(late.promise);
    const { result, unmount } = renderHook(() => useAutomationControl());
    expect(subscribe).toHaveBeenCalledOnce();
    expect(read).not.toHaveBeenCalled();
    expect(result.current.snapshot).toBeUndefined();
    await act(async () => first.resolve(dispose));
    expect(result.current.snapshot).toEqual(idle);
    unmount();
    const closed = renderHook(() => useAutomationControl());
    closed.unmount();
    await act(async () => late.resolve(dispose));
    expect(dispose).toHaveBeenCalledTimes(2);
    expect(read).toHaveBeenCalledOnce();
  });

  it("falls back to reading on listen failure and only resubscribes for a failed listener", async () => {
    subscribe.mockRejectedValueOnce("监听失败");
    read.mockResolvedValue({ revision: 1, active: running });
    const { result } = renderHook(() => useAutomationControl());
    await waitFor(() => expect(result.current.snapshot?.active).toEqual(running));
    expect(result.current.error).toContain("无法实时更新");
    read.mockRejectedValueOnce("暂时离线");
    await act(async () => result.current.retry());
    expect(result.current.error).toContain("暂时离线");
    expect(result.current.error).not.toContain("无法实时更新");
    expect(result.current.snapshot?.active).toEqual(running);
    await act(async () => result.current.retry());
    expect(result.current.error).toBe("");
    expect(subscribe).toHaveBeenCalledTimes(2);
    expect(read).toHaveBeenCalledTimes(3);
    expect(write).not.toHaveBeenCalled();
  });

  it("ignores an old query failure after a newer event or reread", async () => {
    const first = deferred();
    const second = deferred();
    read.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise)
      .mockResolvedValue({ revision: 3, active: paused });
    const { result } = renderHook(() => useAutomationControl());
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    emit({ revision: 1, active: running });
    await act(async () => first.reject("已过期"));
    expect(result.current.error).toBe("");
    act(() => result.current.refresh());
    await act(async () => result.current.refresh());
    await act(async () => second.reject("已过期"));
    expect(result.current.snapshot?.active).toEqual(paused);
    expect(result.current.error).toBe("");
  });

  it("only lets the current query clear read errors for an unchanged revision", async () => {
    const old = deferred();
    read.mockResolvedValueOnce(idle).mockReturnValueOnce(old.promise).mockRejectedValueOnce("重读失败");
    const { result } = renderHook(() => useAutomationControl());
    await waitFor(() => expect(result.current.snapshot).toEqual(idle));
    act(() => result.current.refresh());
    await act(async () => result.current.refresh());
    await act(async () => old.resolve(idle));
    expect(result.current.error).toContain("重读失败");
    await act(async () => result.current.retry());
    expect(result.current.error).toBe("");
  });

  it("isolates windows, refreshes on page reentry and starts over after a window closes", async () => {
    function Overview() {
      const { control } = useTaskStatus();
      const current = control.snapshot;
      return <output>{current && `${current.revision}:${current.active?.runId ?? "空闲"}`}{control.error}</output>;
    }
    function TaskPage() {
      usePageTask("summon");
      return <Overview />;
    }

    const dispose = vi.fn();
    subscribe.mockResolvedValueOnce(dispose);
    const one = renderTaskWindow(<TaskPage />);
    const two = renderTaskWindow(<Overview />);
    await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    one.rerender(<Overview />);
    emit({ revision: 12, active: { ...running, kind: "friendPointSummon" } });
    emit({ revision: 1, active: { ...running, runId: "B" } }, 1);
    const old = deferred();
    read.mockReturnValueOnce(old.promise);
    one.rerender(<TaskPage />);
    expect(one.container).toHaveTextContent("12:A");
    expect(read).toHaveBeenCalledTimes(3);
    expect(subscribe).toHaveBeenCalledTimes(2);
    one.unmount();
    const reopened = renderTaskWindow(<Overview />);
    await waitFor(() => expect(reopened.container).toHaveTextContent("0:空闲"));
    expect(dispose).toHaveBeenCalledOnce();
    emit({ revision: 13, active: null });
    await act(async () => old.reject("旧窗口已关闭"));
    expect(reopened.container).toHaveTextContent(/^0:空闲$/);
    expect(two.container).toHaveTextContent(/^1:B$/);
    expect(write).not.toHaveBeenCalled();
  });

  it("leaves business progress, logging and device ownership to the business channel", async () => {
    const log = vi.fn();
    const { result } = renderHook(() => useWindowTasks(log));
    await waitFor(() => expect(result.current.control.snapshot).toEqual(idle));
    const active: ActiveAutomationControl = { ...running, kind: "friendPointSummon" };
    read.mockResolvedValueOnce({ revision: 1, active });
    await act(async () => result.current.summon.start(async () => {}));
    expect(result.current.control.snapshot?.active).toEqual(active);
    expect(result.current.busy).toBe(false);
    const progress = { status: "running", completedBatches: 3, summonedCount: 300, currentScreen: "礼装强化", message: "清理中" };
    emit(progress, 0, "friend-point-summon-automation-status");
    read.mockResolvedValueOnce({ revision: 2, active: { ...active, phase: "paused", manualPause: true } });
    await act(async () => result.current.control.refresh());
    emit({ revision: 3, active: null });
    expect(result.current.summon.snapshot).toEqual(progress);
    expect(result.current.busy).toBe(true);
    expect(log).toHaveBeenCalledOnce();
    expect(read).toHaveBeenCalledTimes(3);
  });

  it("hides a previous target during another start of the same kind until a new ID arrives", async () => {
    const previous: ActiveAutomationControl = { ...running, kind: "lotteryDraw" };
    const next: ActiveAutomationControl = { ...previous, runId: "B", phase: "starting" };
    const start = deferred<void>();
    read.mockResolvedValueOnce({ revision: 1, active: previous })
      .mockResolvedValueOnce({ revision: 2, active: { ...previous, phase: "finishing" } });
    const { result } = renderHook(() => useWindowTasks());
    await waitFor(() => expect(result.current.control.active).toEqual(previous));
    act(() => { void result.current.lottery.start(() => start.promise); });
    expect(result.current.control.active).toBeUndefined();
    await act(async () => start.resolve());
    expect(result.current.control.active).toBeUndefined();
    emit({ revision: 3, active: next });
    expect(result.current.control.active).toEqual(next);
    expect(write).not.toHaveBeenCalled();
  });

  it("rereads after a failed start and keeps the original task available", async () => {
    read.mockResolvedValue({ revision: 1, active: running });
    const { result } = renderHook(() => useWindowTasks());
    await waitFor(() => expect(result.current.control.active).toEqual(running));
    await act(async () => {
      await expect(result.current.battle.start(async () => { throw new Error("已有任务"); })).rejects.toThrow("已有任务");
    });
    expect(result.current.control.active).toEqual(running);
    expect(read).toHaveBeenCalledTimes(2);
  });
});

describe("run-bound control requests", () => {
  it("merges events, reads and writes by revision and records the pause once even when the event wins", async () => {
    const initial = deferred();
    const response = deferred();
    const log = vi.fn();
    read.mockReturnValueOnce(initial.promise);
    write.mockReturnValueOnce(response.promise);
    const { result } = renderHook(() => useAutomationControl(log));
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    emit({ revision: 10, active: running });
    act(() => {
      void result.current.setPaused(running, true);
      void result.current.setPaused(running, true);
    });
    expect(write).toHaveBeenCalledExactlyOnceWith({ kind: "battle", runId: "A", paused: true });
    expect(result.current.pending).toBe(true);
    expect(result.current.snapshot?.active).toEqual(running);
    emit({ revision: 12, active: paused });
    expect(result.current.pending).toBe(false);
    const confirmed = result.current.snapshot;
    await act(async () => initial.resolve({ revision: 10, active: running }));
    await act(async () => response.resolve({ revision: 11, active: pausing }));
    emit({ revision: 12, active: { ...paused } });
    expect(result.current.snapshot).toBe(confirmed);
    expect(log).toHaveBeenCalledOnce();
    write.mockResolvedValueOnce({ revision: 13, active: running });
    await act(async () => result.current.setPaused(paused, false));
    expect(write).toHaveBeenLastCalledWith({ kind: "battle", runId: "A", paused: false });
    emit({ revision: 12, active: paused });
    expect(result.current.snapshot).toEqual({ revision: 13, active: running });
    expect(log).toHaveBeenCalledOnce();
  });

  it("allows resume only after the safe point, even when events arrive before the pause response", async () => {
    const pause = deferred();
    const resume = deferred();
    const log = vi.fn();
    read.mockResolvedValueOnce({ revision: 1, active: running });
    write.mockReturnValueOnce(pause.promise).mockReturnValueOnce(resume.promise);
    const { result } = renderHook(() => useAutomationControl(log));
    await waitFor(() => expect(result.current.snapshot?.active).toEqual(running));
    act(() => { void result.current.setPaused(running, true); });
    emit({ revision: 2, active: pausing });
    expect(result.current.pending).toBe(false);
    act(() => { void result.current.setPaused(pausing, false); });
    expect(write).toHaveBeenCalledExactlyOnceWith({ kind: "battle", runId: "A", paused: true });
    emit({ revision: 3, active: paused });
    act(() => { void result.current.setPaused(paused, false); });
    expect(write).toHaveBeenLastCalledWith({ kind: "battle", runId: "A", paused: false });
    await act(async () => pause.resolve({ revision: 2, active: pausing }));
    expect(result.current.pending).toBe(true);
    await act(async () => resume.resolve({ revision: 4, active: running }));
    expect(result.current.pending).toBe(false);
    expect(result.current.snapshot?.active).toEqual(running);
    expect(log).toHaveBeenCalledExactlyOnceWith("已请求暂停，当前操作完成后生效");
  });

  it("does not submit a resume for a device that recovered before the safe point", async () => {
    const recovered: ActiveAutomationControl = { ...pausing, manualPause: false, device: "awaitingResume" };
    read.mockResolvedValueOnce({ revision: 1, active: recovered });
    const { result } = renderHook(() => useAutomationControl());
    await waitFor(() => expect(result.current.active).toEqual(recovered));
    await act(async () => result.current.setPaused(recovered, false));
    expect(write).not.toHaveBeenCalled();
    expect(result.current.pending).toBe(false);
  });

  it("does not revive a confirmed request when the device pauses again before the response", async () => {
    const resume = deferred();
    const restored: ActiveAutomationControl = { ...paused, manualPause: false, device: "awaitingResume" };
    read.mockResolvedValueOnce({ revision: 1, active: paused });
    write.mockReturnValueOnce(resume.promise).mockResolvedValueOnce({ revision: 5, active: running });
    const { result } = renderHook(() => useAutomationControl());
    await waitFor(() => expect(result.current.active).toEqual(paused));
    act(() => { void result.current.setPaused(paused, false); });
    emit({ revision: 2, active: running });
    emit({ revision: 3, active: { ...restored, device: "unavailable" } });
    emit({ revision: 4, active: restored });
    expect(result.current.pending).toBe(false);
    await act(async () => result.current.setPaused(restored, false));
    expect(write).toHaveBeenCalledTimes(2);
    await act(async () => resume.reject("迟到的失败"));
    expect(result.current.active).toEqual(running);
    expect(result.current.error).toBe("");
  });

  it("does not log a late command response after closing the original window", async () => {
    const log = vi.fn();
    const request = deferred();
    read.mockResolvedValueOnce({ revision: 1, active: running });
    write.mockReturnValueOnce(request.promise);
    const original = renderHook(() => useAutomationControl(log));
    await waitFor(() => expect(original.result.current.active).toEqual(running));
    act(() => { void original.result.current.setPaused(running, true); });
    original.unmount();
    const reopened = renderHook(() => useAutomationControl(log));
    await act(async () => request.resolve({ revision: 2, active: paused }));
    expect(reopened.result.current.snapshot).toEqual(idle);
    expect(log).not.toHaveBeenCalled();
  });

  it.each(["success", "failure"])("never retargets an old click or clears a new request on late %s", async outcome => {
    const first = deferred();
    const next = deferred();
    const replacement = { ...running, runId: "B" };
    read.mockResolvedValueOnce({ revision: 1, active: running });
    write.mockReturnValueOnce(first.promise).mockReturnValueOnce(next.promise);
    const { result } = renderHook(() => useAutomationControl());
    await waitFor(() => expect(result.current.snapshot?.active).toEqual(running));
    act(() => { void result.current.setPaused(running, true); });
    emit({ revision: 3, active: null });
    emit({ revision: 2, active: paused });
    expect(result.current.snapshot?.active).toBeNull();
    expect(result.current.pending).toBe(false);
    emit({ revision: 4, active: replacement });
    act(() => {
      void result.current.setPaused(running, true);
      void result.current.setPaused(replacement, true);
    });
    expect(write).toHaveBeenCalledTimes(2);
    expect(write).toHaveBeenLastCalledWith({ kind: "battle", runId: "B", paused: true });
    await act(async () => outcome === "success"
      ? first.resolve({ revision: 2, active: paused })
      : first.reject("旧任务失败"));
    expect(result.current.snapshot?.active).toEqual(replacement);
    expect(result.current.pending).toBe(true);
    expect(result.current.error).toBe("");
    expect(read).toHaveBeenCalledOnce();
    await act(async () => next.resolve({ revision: 5, active: { ...paused, runId: "B" } }));
    expect(result.current.pending).toBe(false);
  });

  it.each([
    ["noActiveRun", "当前没有正在执行的自动化任务", true],
    ["runMismatch", "当前任务已更换", true],
    ["decisionRequired", "请先处理编队检查", false],
    ["deviceUnavailable", "设备不可用，暂时无法继续", false],
    ["stopping", "任务正在停止", false],
    ["finishing", "任务正在收尾", false],
  ] as const)("reports %s and reconciles by reading without replaying the write", async (code, message, stale) => {
    const target = code === "deviceUnavailable" ? paused : running;
    read.mockResolvedValueOnce({ revision: 1, active: target }).mockRejectedValueOnce("读取超时")
      .mockResolvedValueOnce({ revision: 3, active: null });
    write.mockRejectedValueOnce({ code, message });
    const { result } = renderHook(() => useAutomationControl());
    await waitFor(() => expect(result.current.snapshot?.active).toEqual(target));
    await act(async () => result.current.setPaused(target, target === running));
    expect(result.current.stale).toBe(stale);
    expect(result.current.error).toContain(message);
    expect(result.current.error).toContain("读取超时");
    expect(result.current.pending).toBe(false);
    await act(async () => result.current.retry());
    expect(result.current.error).toBe("");
    expect(result.current.stale).toBe(false);
    expect(result.current.snapshot?.active).toBeNull();
    expect(read).toHaveBeenCalledTimes(3);
    expect(write).toHaveBeenCalledOnce();
  });

  it.each([
    { ...running, runId: "B" },
    { ...running, kind: "lotteryDraw" as const },
  ])("ignores late events for a mismatched run until $kind / $runId takes over", async next => {
    const recovery = deferred();
    const starting = { ...running, phase: "starting" } as const;
    read.mockResolvedValueOnce({ revision: 1, active: starting }).mockReturnValueOnce(recovery.promise);
    write.mockRejectedValueOnce({ code: "runMismatch", message: "当前任务已更换" })
      .mockResolvedValueOnce({ revision: 5, active: { ...next, phase: "pausing", manualPause: true } });
    const { result } = renderHook(() => useAutomationControl());
    await waitFor(() => expect(result.current.active).toEqual(starting));
    const submit = result.current.setPaused;
    await act(async () => submit(starting, true));
    emit({ revision: 2, active: running });
    expect(result.current.stale).toBe(true);
    await act(async () => recovery.reject("重新读取超时"));
    expect(result.current.error).toContain("当前任务已更换");
    expect(result.current.error).toContain("重新读取超时");
    await act(async () => submit(starting, true));
    expect(write).toHaveBeenCalledOnce();
    emit({ revision: 4, active: next });
    expect(result.current.stale).toBe(false);
    expect(result.current.error).toBe("");
    await act(async () => result.current.setPaused(next, true));
    expect(write).toHaveBeenCalledTimes(2);
    expect(write).toHaveBeenLastCalledWith({ kind: next.kind, runId: next.runId, paused: true });
  });

  it("recovers a lost response from the confirmed state without sending another pause", async () => {
    read.mockResolvedValueOnce({ revision: 1, active: running }).mockResolvedValueOnce({ revision: 2, active: paused });
    write.mockRejectedValueOnce(new Error("连接中断"));
    const { result } = renderHook(() => useAutomationControl());
    await waitFor(() => expect(result.current.snapshot?.active).toEqual(running));
    await act(async () => result.current.setPaused(running, true));
    expect(result.current.snapshot?.active).toEqual(paused);
    expect(result.current.error).toBe("");
    expect(write).toHaveBeenCalledOnce();
  });
});
