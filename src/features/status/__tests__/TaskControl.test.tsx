import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderTaskWindow } from "../../../test/renderTaskWindow";
import { battleSnapshot } from "../../../test/battleRun";
import type { ActiveAutomationControl, AutomationControlSnapshot } from "../../../types/automationControl";
import { EMPTY_AP_RECOVERY_USAGE, type BattleRunStatus } from "../../../types/battleRunStatus";
import { TeamVerificationDialog } from "../../battle/TeamVerificationDialog";
import { automationControlView } from "../automationControlView";
import { StatusBar } from "../StatusBar";
import { TaskControl } from "../TaskControl";
import { useTaskStatus } from "../useWindowTasks";

const battle: ActiveAutomationControl = {
  kind: "battle", runId: "run", phase: "running", manualPause: false, device: "available",
};
const paused: ActiveAutomationControl = { ...battle, phase: "paused", manualPause: true };
const run: BattleRunStatus = {
  phase: "running", startedAtMs: 0, lastCompletedAtMs: 180_000, endedAtMs: null,
  maxRuns: 5, completedRuns: 2, apRecoveryUsage: { ...EMPTY_AP_RECOVERY_USAGE, gold: 1 },
};

describe("control states", () => {
  it.each([
    ["starting", "available", false, false, "启动中", "暂停任务", true],
    ["running", "available", false, false, "运行中", "暂停任务", true],
    ["pausing", "available", true, false, "正在暂停", undefined, undefined],
    ["paused", "available", true, false, "已暂停", "继续任务", false],
    ["pausing", "unavailable", false, false, "正在暂停 · 设备不可用，等待恢复", undefined, undefined],
    ["paused", "unavailable", true, false, "已暂停 · 手动暂停 · 设备不可用，等待恢复", undefined, undefined],
    ["pausing", "awaitingResume", false, false, "正在暂停 · 设备已恢复，等待暂停完成", undefined, undefined],
    ["pausing", "awaitingResume", true, false, "正在暂停 · 手动暂停 · 设备已恢复，等待暂停完成", undefined, undefined],
    ["paused", "awaitingResume", true, false, "已暂停 · 手动暂停 · 设备已恢复，等待继续", "继续任务", false],
    ["paused", "available", true, true, "等待处理", undefined, undefined],
    ["awaitingDecision", "awaitingResume", false, false, "等待处理", undefined, undefined],
    ["stopping", "unavailable", true, true, "正在停止", undefined, undefined],
    ["finishing", "available", false, false, "正在收尾", undefined, undefined],
  ] as const)("%s / %s / manual=%s / report=%s", (phase, device, manualPause, decision, detail, label, target) => {
    const view = automationControlView({ ...battle, phase, device, manualPause }, decision);
    expect([view.detail, view.deviceHint].filter(Boolean).join(" · ")).toBe(detail);
    expect(view.action).toEqual(label ? { label, paused: target } : undefined);
  });
});

const subscriptions = new Map<string, EventCallback<unknown>>();
const read = vi.fn<() => Promise<AutomationControlSnapshot>>();
const write = vi.fn();
const stop = vi.fn();
const button = (name: string) => screen.getByRole("button", { name });

async function emit(event: string, payload: unknown) {
  await act(async () => subscriptions.get(event)!({ event, payload, id: 1 }));
}

function confirm(revision: number, active: ActiveAutomationControl | null) {
  return emit("automation-control-changed", { revision, active });
}

function LiveStatusBar() {
  const { battle } = useTaskStatus();
  return <StatusBar battleRunStatusOpen battleRunStatus={battle.runStatus} onStopBattle={stop} />;
}

function renderBeforeBattle() {
  const original = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (command, args) => command === "get_automation_status"
    ? { runId: null, status: "idle", battleRevision: 0 }
    : original(command, args));
  renderTaskWindow(<LiveStatusBar />);
}

describe("task page and window panel", () => {
  beforeEach(() => {
    subscriptions.clear();
    read.mockReset().mockResolvedValue({ revision: 1, active: battle });
    write.mockReset();
    stop.mockReset();
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      subscriptions.set(event, handler as EventCallback<unknown>);
      return () => { subscriptions.delete(event); };
    });
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_server") return "CN";
      if (command === "get_automation_status") return battleSnapshot({ runId: "run", status: "running" });
      if (command === "get_automation_control") return read();
      if (command === "set_automation_run_paused") return write(args);
      return null;
    });
  });

  it.each([1, 0])("ignores the second click on resume but accepts the next stop (detail=%i)", async detail => {
    read.mockResolvedValue({ revision: 1, active: paused });
    write.mockResolvedValueOnce({ revision: 2, active: battle });
    renderTaskWindow(
      <TaskControl kind="battle" source="battle" running><button onClick={stop}>停止任务</button></TaskControl>,
    );
    fireEvent.click(await screen.findByRole("button", { name: "继续任务" }), { detail: 1 });
    await screen.findByRole("button", { name: "暂停任务" });
    expect(write).toHaveBeenCalledExactlyOnceWith({ kind: "battle", runId: "run", paused: false });
    fireEvent.click(button("停止任务"), { detail: 2 });
    expect(stop).not.toHaveBeenCalled();
    fireEvent.click(button("停止任务"), { detail });
    expect(stop).toHaveBeenCalledOnce();
  });

  it("shares one in-flight request, preserves immediate stop and accepts a newer event before the response", async () => {
    let finish!: (value: AutomationControlSnapshot) => void;
    write.mockReturnValueOnce(new Promise(resolve => { finish = resolve; }));
    const window = renderTaskWindow(<><TaskControl kind="battle" source="battle" running />
      <StatusBar battleRunStatusOpen battleRunStatus={run} onStopBattle={stop} /></>);
    const buttons = await screen.findAllByRole("button", { name: "暂停任务" });
    expect(buttons).toHaveLength(2);
    fireEvent.click(buttons[0]);
    fireEvent.click(buttons[1]);
    expect(write).toHaveBeenCalledExactlyOnceWith({ kind: "battle", runId: "run", paused: true });
    for (const action of buttons) {
      expect(action).toBeDisabled();
      expect(action).toHaveAttribute("aria-busy", "true");
    }
    expect(screen.queryByText(/已暂停/)).toBeNull();
    expect(screen.getByText("运行轮次：")).toBeVisible();
    expect(screen.queryByText("尚无运行记录")).toBeNull();
    fireEvent.click(button("停止战斗"));
    expect(stop).toHaveBeenCalledOnce();
    await confirm(3, paused);
    await act(async () => finish({ revision: 2, active: { ...paused, phase: "pausing" } }));
    expect(button("运行状态 · 已暂停")).toBeVisible();
    expect(screen.getAllByRole("button", { name: "继续任务" })).toHaveLength(2);
    await confirm(4, { ...battle, phase: "finishing" });
    expect(screen.queryByRole("button", { name: "继续任务" })).toBeNull();
    expect(screen.queryByRole("button", { name: "停止战斗" })).toBeNull();
    await emit("automation-status", battleSnapshot({ runId: "run", status: "finished", battleRevision: 2 }));
    window.rerender(<StatusBar battleRunStatusOpen battleRunStatus={{ ...run, phase: "finished", endedAtMs: 180_000 }} onStopBattle={stop} />);
    await confirm(5, null);
    expect(screen.getByText("2 次 / 5 次")).toBeVisible();
    expect(screen.queryByRole("button", { name: "停止战斗" })).toBeNull();
  });

  it.each([true, false])("waits for the safe point in both views when the device recovers early (manual=%s)", async manualPause => {
    const waiting = { ...battle, phase: "pausing", manualPause, device: "unavailable" } as const;
    read.mockResolvedValue({ revision: 1, active: waiting });
    renderTaskWindow(<><TaskControl kind="battle" source="battle" running />
      <StatusBar battleRunStatusOpen battleRunStatus={run} onStopBattle={stop} /></>);
    expect(await screen.findByText(/设备不可用/)).toBeVisible();
    const recovered = { ...waiting, device: "awaitingResume" } as const;
    await confirm(2, recovered);
    expect(screen.getByText("设备已恢复，等待暂停完成")).toBeVisible();
    expect(screen.queryByRole("button", { name: /暂停任务|撤回暂停|继续任务/ })).toBeNull();
    expect(button("停止战斗")).toBeEnabled();
    await confirm(3, { ...recovered, phase: "paused" });
    expect(screen.getByText("设备已恢复，等待继续")).toBeVisible();
    const resume = screen.getAllByRole("button", { name: "继续任务" });
    expect(resume).toHaveLength(2);
    expect(write).not.toHaveBeenCalled();
    write.mockResolvedValueOnce({ revision: 4, active: battle });
    await userEvent.click(resume[1]);
    expect(write).toHaveBeenCalledExactlyOnceWith({ kind: "battle", runId: "run", paused: false });
    expect(screen.getAllByRole("button", { name: "暂停任务" })).toHaveLength(2);
  });

  it("rereads when the panel reopens and keeps non-battle tasks separate from previous battle records", async () => {
    const history = { ...run, phase: "finished", endedAtMs: 180_000 } as const;
    const daily = { ...run, durationMs: 180_000, calculatedAtMs: 180_000, dayStartMs: 0 };
    const bar = (open: boolean) => <StatusBar battleRunStatusOpen={open} battleRunStatus={history}
      battleDailyStatistics={daily} onStopBattle={stop} />;
    read.mockResolvedValueOnce({ revision: 0, active: null });
    const window = renderTaskWindow(bar(false));
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    const draw = { ...paused, kind: "lotteryDraw", runId: "draw", device: "unavailable" } as const;
    read.mockResolvedValueOnce({ revision: 2, active: draw });
    window.rerender(bar(true));
    await screen.findByText(/设备不可用/);
    expect(screen.getByText(/手动暂停/)).toBeVisible();
    expect(screen.getByText(/奖池抽取/)).toBeVisible();
    expect(button("运行状态 · 已暂停")).toBeVisible();
    expect(screen.queryByRole("button", { name: /停止战斗|撤回暂停|继续任务/ })).toBeNull();
    expect(screen.getByText("战斗记录")).toBeVisible();
    expect(screen.getByText("单轮时间：").nextElementSibling).toHaveTextContent("1 分钟 30 秒");
    expect(screen.getByText("今日时间：").nextElementSibling).toHaveTextContent("3 分钟 0 秒");
    await confirm(3, { ...draw, device: "awaitingResume" });
    expect(write).not.toHaveBeenCalled();
    write.mockResolvedValueOnce({ revision: 4, active: { ...battle, kind: draw.kind, runId: draw.runId } });
    await userEvent.click(button("继续任务"));
    expect(write).toHaveBeenCalledExactlyOnceWith({ kind: "lotteryDraw", runId: "draw", paused: false });
    expect(button("运行状态 · 奖池抽取")).toBeVisible();
    expect(button("暂停任务")).toBeEnabled();
  });

  it("keeps the next battle's stop when the first control for a finished battle arrives late", async () => {
    let finish!: (value: AutomationControlSnapshot) => void;
    read.mockResolvedValueOnce({ revision: 0, active: null })
      .mockReturnValue(new Promise(resolve => { finish = resolve; }));
    renderBeforeBattle();
    await screen.findByText("尚无运行记录");
    const first = battleSnapshot({ source: "mcp", runId: "first" });
    await emit("battle-run-started", first);
    await emit("automation-status", { ...first, battleRevision: 2, status: "error", endedAtMs: Date.now() });
    await emit("battle-run-started", battleSnapshot({ source: "mcp", runId: "next", battleRevision: 3, maxRuns: 5 }));
    expect(button("停止战斗")).toBeEnabled();

    await confirm(1, { ...battle, runId: "first", phase: "starting" });
    expect(button("停止战斗")).toBeEnabled();
    expect(screen.getByText("0 次 / 5 次")).toBeVisible();
    expect(screen.queryByText("战斗记录")).toBeNull();
    expect(screen.queryByRole("button", { name: /暂停任务|继续任务/ })).toBeNull();

    const next = { ...battle, runId: "next" };
    await act(async () => finish({ revision: 4, active: next }));
    await confirm(4, next);
    write.mockResolvedValueOnce({ revision: 5, active: { ...paused, runId: "next" } });
    await userEvent.click(button("暂停任务"));
    expect(write).toHaveBeenCalledExactlyOnceWith({ kind: "battle", runId: "next", paused: true });
    expect(button("继续任务")).toBeEnabled();
  });

  it.each(["before", "after"])("keeps the pinned support report when the draw control arrives %s its terminal event", async order => {
    const draw = { ...battle, kind: "lotteryDraw", runId: "draw" } as const;
    read.mockResolvedValueOnce(order === "before" ? { revision: 2, active: draw } : { revision: 0, active: null })
      .mockRejectedValue("控制读取超时");
    renderBeforeBattle();
    await screen.findByRole("button", { name: order === "before" ? "运行状态 · 奖池抽取" : "运行状态" });
    const event = "pinned-support-pause-updated";
    await waitFor(() => expect(subscriptions.has(event)).toBe(true));
    await emit("lottery-draw-status", { status: "running" });
    await emit("lottery-draw-status", { status: "stopped" });
    if (order === "after") await confirm(2, draw);
    await emit("battle-run-started", battleSnapshot({ source: "mcp", runId: "run" }));
    await emit("automation-status", battleSnapshot({ source: "mcp", runId: "run", status: "paused", battleRevision: 2 }));
    await emit(event, { runId: "run", checkId: 7, reason: "固定助战未找到", refreshCount: 99 });
    expect(button("运行状态 · 已暂停")).toBeVisible();
    expect(screen.getByText("固定助战未找到")).toBeVisible();
    expect(screen.queryByRole("button", { name: /暂停任务|继续任务/ })).toBeNull();
    expect(button("停止战斗")).toBeEnabled();
    await userEvent.click(button("重新查找"));
    expect(invoke).toHaveBeenCalledWith("resolve_pinned_support_pause", { runId: "run", checkId: 7, decision: "retry" });
    expect(write).not.toHaveBeenCalled();
  });

  it("keeps the average and resumes the estimate ahead of a late business pause", async () => {
    const window = renderTaskWindow(<StatusBar battleRunStatusOpen battleRunStatus={run} />);
    await screen.findByRole("button", { name: "暂停任务" });
    const estimate = screen.getByText("预计完成时间：").nextElementSibling;
    await confirm(2, paused);
    expect(estimate).toHaveTextContent("已暂停");
    await confirm(3, battle);
    window.rerender(<StatusBar battleRunStatusOpen battleRunStatus={{ ...run, phase: "paused" }} />);
    expect(estimate).not.toHaveTextContent("已暂停");
    expect(estimate).not.toHaveTextContent("计算中");
    expect(screen.getByText("单轮时间：").nextElementSibling).toHaveTextContent("1 分钟 30 秒");
    expect(button("暂停任务")).toBeEnabled();
  });

  it("keeps the business stop usable while control is loading or unavailable, and retries only the read", async () => {
    read.mockRejectedValueOnce(new Error("连接超时"));
    renderTaskWindow(<>
      <TaskControl kind="battle" source="battle" running><button onClick={stop}>停止任务</button></TaskControl>
      <StatusBar battleRunStatusOpen battleRunStatus={run} onStopBattle={stop} />
    </>);
    expect(screen.getByText(/正在读取控制状态/)).toBeVisible();
    expect(await screen.findByText(/读取控制状态失败，连接超时/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
    expect(button("停止战斗")).toBeEnabled();
    expect(button("停止任务")).toBeEnabled();
    expect(screen.getByRole("alert").closest(".task-control-panel")).not.toBeNull();
    await userEvent.click(button("重新读取"));
    await waitFor(() => expect(screen.getAllByRole("button", { name: "暂停任务" })).toHaveLength(2));
    expect(write).not.toHaveBeenCalled();
  });

  it("keeps an expired task disabled when an earlier panel read arrives during recovery", async () => {
    vi.mocked(listen).mockImplementation(async event => {
      if (event === "automation-control-changed") throw new Error("监听失败");
      return () => {};
    });
    const draw = { ...battle, kind: "lotteryDraw" } as const;
    let finishPanelRead!: (value: AutomationControlSnapshot) => void;
    let failRecovery!: (reason: string) => void;
    read.mockResolvedValueOnce({ revision: 1, active: { ...draw, phase: "starting" } })
      .mockReturnValueOnce(new Promise(resolve => { finishPanelRead = resolve; }))
      .mockReturnValueOnce(new Promise((_, reject) => { failRecovery = reject; }))
      .mockResolvedValueOnce({ revision: 3, active: null });
    write.mockRejectedValueOnce({ code: "noActiveRun", message: "当前没有正在执行的自动化任务" });
    const window = renderTaskWindow(<StatusBar />);
    await screen.findByRole("button", { name: "运行状态 · 奖池抽取" });
    window.rerender(<StatusBar battleRunStatusOpen />);
    await userEvent.click(button("暂停任务"));
    expect(read).toHaveBeenCalledTimes(3);
    expect(button("暂停任务")).toBeDisabled();
    await act(async () => finishPanelRead({ revision: 2, active: draw }));
    expect(button("暂停任务")).toBeDisabled();
    await act(async () => failRecovery("重读失败"));
    expect(screen.getByRole("alert")).toHaveTextContent("当前没有正在执行的自动化任务");
    expect(screen.getByRole("alert")).toHaveTextContent("重读失败");
    await userEvent.click(button("暂停任务"));
    await userEvent.click(button("重新读取"));
    expect(screen.queryByRole("button", { name: "暂停任务" })).toBeNull();
    expect(screen.queryByText(/重读失败/)).toBeNull();
    expect(write).toHaveBeenCalledOnce();
  });

  it.each(["team", "support"] as const)("prioritizes the matching %s report before and after the control event", async source => {
    const team = source === "team";
    const event = team ? "team-verification-updated" : "pinned-support-pause-updated";
    const report = { runId: "run", checkId: 7, issues: [], reason: "固定助战未找到", refreshCount: 99 };
    const action = team ? "重新检查" : "重新查找";
    const command = team ? "resolve_team_verification" : "resolve_pinned_support_pause";
    read.mockResolvedValueOnce({ revision: 1, active: paused });
    renderTaskWindow(<><TaskControl kind="battle" source="battle" running /><StatusBar battleRunStatusOpen /><TeamVerificationDialog /></>);
    await waitFor(() => expect(subscriptions.has(event)).toBe(true));
    await screen.findAllByRole("button", { name: "继续任务" });
    await emit(event, { ...report, runId: "old" });
    expect(screen.queryByText(action)).toBeNull();
    expect(screen.getAllByText("继续任务")).toHaveLength(2);
    await emit(event, report);
    expect(button(action)).toBeEnabled();
    expect(screen.queryByText("继续任务")).toBeNull();
    await confirm(2, { ...battle, phase: "awaitingDecision" });
    await userEvent.click(button(action));
    expect(invoke).toHaveBeenCalledWith(command, { runId: "run", checkId: 7, decision: "retry" });
    read.mockResolvedValueOnce({ revision: 3, active: { ...paused, device: "unavailable", manualPause: false } });
    await emit(event, null);
    expect(await screen.findByText(/设备不可用/)).toBeVisible();
    await confirm(4, { ...battle, phase: "awaitingDecision", device: "awaitingResume" });
    expect(screen.queryByText("继续任务")).toBeNull();
    await emit(event, { ...report, checkId: 8 });
    expect(button(action)).toBeEnabled();
    await confirm(5, { ...battle, runId: "new" });
    await waitFor(() => expect(screen.queryByText(action)).toBeNull());
    expect(screen.getAllByText("暂停任务")).toHaveLength(1);
    await emit("battle-run-started", battleSnapshot({ runId: "new", battleRevision: 2 }));
    expect(screen.getAllByText("暂停任务")).toHaveLength(2);
    expect(write).not.toHaveBeenCalled();
  });
});
