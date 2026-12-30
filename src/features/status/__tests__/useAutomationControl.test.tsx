import { act, renderHook, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback, type UnlistenFn } from "@tauri-apps/api/event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderTaskWindow } from "../../../test/renderTaskWindow";
import { battleSnapshot } from "../../../test/battleRun";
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
    if (command === "get_automation_status") return { status: "idle", runId: null, battleRevision: 0 };
    if (command === "set_automation_run_paused") return write(args);
    return { status: "idle" };
  });
});

describe("window control subscriptions", () => {
  it("can still pause during a subscription retry, but ignores the same click after disposal", async () => {
    const retry = deferred<UnlistenFn>();
    subscribe.mockRejectedValueOnce("订阅失败").mockReturnValueOnce(retry.promise);
    read.mockResolvedValue({ revision: 1, active: running });
    write.mockResolvedValue({ revision: 2, active: paused });
    const { result, unmount } = renderHook(() => useAutomationControl());
    await waitFor(() => expect(result.current.active).toBe(running));
    act(() => result.current.retry());
    expect(subscribe).toHaveBeenCalledTimes(2);
    expect(read).toHaveBeenCalledOnce();
    await act(async () => result.current.setPaused(running, true));
    expect(result.current.active).toBe(paused);
    const submit = result.current.setPaused;
    unmount();
    await submit(paused, false);
    const dispose = vi.fn();
    await act(async () => retry.resolve(dispose));
    expect(dispose).toHaveBeenCalledOnce();
    expect(write).toHaveBeenCalledOnce();
  });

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

  it("uses a higher revision from an earlier query without consuming the later query's error", async () => {
    const early = deferred();
    read.mockResolvedValueOnce(idle).mockReturnValueOnce(early.promise).mockRejectedValueOnce("重读失败");
    const { result } = renderHook(() => useAutomationControl());
    await waitFor(() => expect(result.current.snapshot).toBe(idle));
    act(() => result.current.refresh());
    await act(async () => result.current.refresh());
    await act(async () => early.resolve({ revision: 3, active: paused }));
    expect(result.current.active).toBe(paused);
    expect(result.current.error).toContain("重读失败");
    read.mockResolvedValueOnce({ revision: 3, active: paused });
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

  it.each(["stopping", "stopped"] as const)("ignores the first late draw control after %s and accepts the next launch", async status => {
    const first = deferred();
    const draw = { ...running, kind: "lotteryDraw", phase: "starting" } as const;
    const next = { ...draw, runId: "B" };
    const event = "lottery-draw-status";
    read.mockResolvedValueOnce(idle).mockReturnValueOnce(first.promise).mockResolvedValue({ revision: 4, active: next });
    const { result } = renderHook(() => useWindowTasks());
    await waitFor(() => expect(result.current.control.snapshot).toBe(idle));
    await act(async () => result.current.lottery.start(async () => emit({ status: "starting" }, 0, event)));
    emit({ status }, 0, event);
    await act(async () => first.resolve({ revision: 1, active: draw }));
    expect(result.current.control.view?.action).toBeUndefined();
    await act(async () => result.current.control.setPaused(draw, true));
    expect(write).not.toHaveBeenCalled();
    if (status === "stopping") emit({ status: "stopped" }, 0, event);
    expect(result.current.control.active).toBeNull();
    await act(async () => result.current.lottery.start(async () => emit({ status: "starting" }, 0, event)));
    expect(result.current.control.active).toBe(next);
    expect(result.current.control.view?.action?.label).toBe("暂停任务");
  });

  it("keeps a second completed draw closed if its first control arrives after a same-kind restart", async () => {
    const first = { ...running, kind: "lotteryDraw" } as const;
    const late = deferred();
    read.mockResolvedValueOnce({ revision: 1, active: first }).mockReturnValue(late.promise);
    const { result } = renderHook(() => useWindowTasks());
    await waitFor(() => expect(result.current.control.active).toBe(first));
    const event = "lottery-draw-status";
    emit({ status: "stopped" }, 0, event);
    await act(async () => result.current.lottery.start(async () => emit({ status: "starting" }, 0, event)));
    emit({ status: "error", message: "连接失败" }, 0, event);
    await act(async () => late.resolve({ revision: 3, active: { ...first, runId: "B", phase: "starting" } }));
    expect(result.current.control.active).toBeNull();
    expect(result.current.control.view?.action).toBeUndefined();
  });

  it.each(["A", "B"])("waits for the new launch to confirm a pre-launch read of draw %s", async runId => {
    const event = "lottery-draw-status";
    const first = deferred();
    const second = deferred();
    const draw = { ...running, kind: "lotteryDraw", runId } as const;
    read.mockResolvedValueOnce(idle).mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    const { result } = renderHook(() => useWindowTasks());
    await waitFor(() => expect(result.current.control.snapshot).toBe(idle));
    const start = () => result.current.lottery.start(async () => emit({ status: "starting" }, 0, event));
    await act(start);
    emit({ status: "stopped" }, 0, event);
    await act(start);
    await act(async () => first.resolve({ revision: runId === "A" ? 1 : 3, active: draw }));
    expect(result.current.control.view?.action).toBeUndefined();
    await act(async () => result.current.control.setPaused(draw, true));
    expect(write).not.toHaveBeenCalled();
    const next = { ...draw, runId: "B" };
    await act(async () => second.resolve({ revision: 3, active: next }));
    expect(result.current.control.active).toEqual(next);
    expect(result.current.control.view?.action?.label).toBe("暂停任务");
  });

  it("does not restore the old terminal marker if the next start reply fails after registration", async () => {
    const event = "lottery-draw-status";
    const next = { ...running, kind: "lotteryDraw", runId: "B" } as const;
    const { result } = renderHook(() => useWindowTasks());
    await waitFor(() => expect(result.current.control.snapshot).toBe(idle));
    emit({ status: "running" }, 0, event);
    emit({ revision: 2, active: null });
    emit({ status: "stopped" }, 0, event);
    read.mockResolvedValue({ revision: 3, active: next });
    await act(async () => {
      await expect(result.current.lottery.start(async () => {
        emit({ status: "starting" }, 0, event);
        emit({ revision: 3, active: next });
        throw new Error("响应丢失");
      })).rejects.toThrow("响应丢失");
    });
    expect(result.current.lottery.busy).toBe(true);
    expect(result.current.control.active).toBe(next);
  });

  it("drops a draw click even if its stopping event has not rendered yet", async () => {
    const draw = { ...paused, kind: "lotteryDraw" } as const;
    read.mockResolvedValueOnce({ revision: 1, active: draw });
    const { result } = renderHook(() => useWindowTasks());
    await waitFor(() => expect(result.current.control.active).toBe(draw));
    const submit = result.current.control.setPaused;
    act(() => {
      emit({ status: "stopping" }, 0, "lottery-draw-status");
      void submit(draw, false);
    });
    expect(write).not.toHaveBeenCalled();
  });

  it("recovers a missing control on the first MCP business snapshot without polling on progress", async () => {
    subscribe.mockRejectedValueOnce("订阅失败");
    read.mockRejectedValueOnce("读取失败").mockResolvedValue({ revision: 1, active: running });
    const { result } = renderHook(() => useWindowTasks());
    await waitFor(() => expect(result.current.control.error).toContain("读取失败"));
    const mcp = battleSnapshot({ source: "mcp", runId: "A" });
    emit(mcp, 0, "battle-run-started");
    await waitFor(() => expect(result.current.control.active).toBe(running));
    emit({ ...mcp, status: "running", battleRevision: 2 }, 0, "battle-run-progress");
    expect(read).toHaveBeenCalledTimes(2);
  });

  it("keeps a registered battle available throughout a competing launch and rereads on rejection", async () => {
    read.mockResolvedValue({ revision: 1, active: running });
    const { result } = renderHook(() => useWindowTasks());
    await waitFor(() => expect(result.current.control.active).toEqual(running));
    const launch = deferred<string>();
    act(() => { void result.current.battle.start("interlude", () => launch.promise); });
    expect(result.current.control.active).toEqual(running);
    emit(battleSnapshot({ source: "mcp", runId: "A" }), 0, "battle-run-started");
    await act(async () => launch.reject(new Error("已有任务")));
    expect(result.current.battle.startFailure?.message).toContain("已有任务");
    expect(result.current.control.active).toEqual(running);
    expect(read).toHaveBeenCalledTimes(2);
  });

  it.each([["battle", "battle"], ["mcp", "battle"], ["rankUpQuest", "rankUpQuest"], ["interlude", "interlude"]] as const)(
    "revalidates the %s page and its run even before the next render", async (source, page) => {
      read.mockResolvedValue({ revision: 9, active: running });
      write.mockResolvedValue({ revision: 10, active: pausing });
      const { result } = renderHook(() => useWindowTasks());
      await waitFor(() => expect(result.current.control.active).toBe(running));
      const submit = result.current.control.setPaused;
      await act(async () => submit(running, true, page));
      expect(write).not.toHaveBeenCalled();
      emit(battleSnapshot({ source, runId: "A", battleRevision: 80 }), 0, "battle-run-started");
      await act(async () => submit(running, true, page === "battle" ? "interlude" : "battle"));
      expect(write).not.toHaveBeenCalled();
      await act(async () => submit(running, true, page));
      expect(write).toHaveBeenCalledExactlyOnceWith({ kind: "battle", runId: "A", paused: true });
      expect(result.current.battle.snapshot?.battleRevision).toBe(80);
      emit({ revision: 11, active: paused });
      act(() => {
        emit(battleSnapshot({ source, runId: "B", battleRevision: 81 }), 0, "battle-run-started");
        void submit(paused, false, page);
      });
      expect(write).toHaveBeenCalledOnce();
    },
  );

  it("does not revive a failed battle when a delayed control or a saved click arrives", async () => {
    const log = vi.fn();
    read.mockResolvedValue({ revision: 70, active: running });
    const { result } = renderHook(() => useWindowTasks(log));
    await waitFor(() => expect(result.current.control.active).toBe(running));
    const submit = result.current.control.setPaused;
    emit(battleSnapshot({ runId: "A", battleRevision: 2, status: "error", endedAtMs: 1200 }), 0, "automation-status");
    emit({ revision: 71, active: paused });
    await act(async () => submit(paused, false));
    expect(result.current.control.view).toBeFalsy();
    expect(result.current.battle.runStatus).toMatchObject({ phase: "error", endedAtMs: 1200 });
    expect(write).not.toHaveBeenCalled();
    expect(log).not.toHaveBeenCalled();
    emit({ revision: 72, active: { ...running, phase: "finishing" } });
    expect(result.current.control.view?.state).toBe("正在收尾");
    expect(result.current.control.view?.action).toBeUndefined();
  });

  it("retires the matched control across a new business registration while its final read is pending", async () => {
    const late = deferred();
    read.mockResolvedValueOnce({ revision: 3, active: running }).mockReturnValue(late.promise);
    const { result } = renderHook(() => useWindowTasks());
    await waitFor(() => expect(result.current.control.active).toBe(running));
    emit(battleSnapshot({ runId: "A", status: "running" }), 0, "battle-run-started");
    const submit = result.current.control.setPaused;
    emit(battleSnapshot({ runId: "A", status: "finished", battleRevision: 2 }), 0, "automation-status");
    expect(result.current.control.active).toBeNull();
    emit(battleSnapshot({ runId: "B", source: "mcp", battleRevision: 3 }), 0, "battle-run-started");
    expect(result.current.control.active).toBeNull();
    await act(async () => late.resolve({ revision: 4, active: paused }));
    await act(async () => submit(paused, false));
    expect(result.current.control.active).toBeNull();
    expect(write).not.toHaveBeenCalled();
    emit({ revision: 5, active: { ...running, runId: "B" } });
    expect(result.current.control.view?.action?.label).toBe("暂停任务");
  });

  it("keeps a late pause failure out of the replacement battle while retaining read errors", async () => {
    const pending = deferred();
    read.mockResolvedValueOnce({ revision: 1, active: running }).mockRejectedValue("读取超时");
    write.mockReturnValue(pending.promise);
    const { result } = renderHook(() => useWindowTasks());
    await waitFor(() => expect(result.current.control.active).toBe(running));
    emit(battleSnapshot({ runId: "A" }), 0, "battle-run-started");
    act(() => { void result.current.control.setPaused(running, true); });
    emit(battleSnapshot({ runId: "B", battleRevision: 2 }), 0, "battle-run-started");
    await act(async () => pending.reject({ code: "runMismatch", message: "已更换" }));
    expect(result.current.control.error).not.toContain("暂停失败");
    expect(result.current.control.error).toContain("读取超时");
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
    expect(log).toHaveBeenCalledExactlyOnceWith(running.runId);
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
