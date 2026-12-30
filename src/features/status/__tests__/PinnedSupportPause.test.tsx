import { useState } from "react";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderTaskWindow } from "../../../test/renderTaskWindow";
import type { PinnedSupportPause } from "../../../types/pinnedSupport";
import { StatusBar } from "../StatusBar";

const pause: PinnedSupportPause = {
  runId: "task", checkId: 2, projectId: "p1",
  masterName: "星星", servantName: "梅林",
  reason: "刷新 99 次后仍未找到可确认的固定助战", refreshCount: 99,
};
const subscriptions = new Map<string, EventCallback<unknown>>();
const pauseEvent = "pinned-support-pause-updated";
const read = vi.fn<() => Promise<PinnedSupportPause | null>>();
const submit = vi.fn();
function emit(payload: PinnedSupportPause | null) {
  act(() => subscriptions.get(pauseEvent)!({ event: pauseEvent, payload, id: 1 }));
}

function WindowStatus({ initiallyOpen = false }) {
  const [open, setOpen] = useState(initiallyOpen);
  return <StatusBar battleRunStatusOpen={open} onBattleRunStatusOpenChange={setOpen} />;
}

describe("运行状态中的固定助战", () => {
  beforeEach(() => {
    subscriptions.clear();
    read.mockReset().mockResolvedValue(pause);
    submit.mockReset().mockResolvedValue(null);
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      subscriptions.set(String(event), handler as EventCallback<unknown>);
      return () => {
        if (subscriptions.get(String(event)) === handler) subscriptions.delete(String(event));
      };
    });
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "get_server") return "CN";
      if (cmd === "get_pinned_support_pause") return read();
      if (cmd === "resolve_pinned_support_pause") return submit(args);
      return null;
    });
  });

  it("only shows pause details on demand, without opening a dialog or resolving on close", async () => {
    const user = userEvent.setup();
    read.mockResolvedValueOnce(null);
    renderTaskWindow(<WindowStatus />);
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    expect(subscriptions.has("pinned-support-missing")).toBe(false);
    const reason = "无法确认助战列表画面";
    emit({ ...pause, reason, refreshCount: 0 });
    const run = screen.getByRole("button", { name: "运行状态 · 已暂停" });
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByText(reason)).toBeNull();
    await user.click(run);
    expect(screen.getByText(reason)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "关闭运行状态" }));
    expect(screen.queryByText(reason)).toBeNull();
    expect(submit).not.toHaveBeenCalled();
    await user.click(run);
    expect(screen.getByText(reason)).toBeVisible();
  });

  it.each([["重新查找", "retry"], ["停止战斗", "stop"]])("restores a pending pause and submits %s once", async (label, decision) => {
    const user = userEvent.setup();
    renderTaskWindow(<WindowStatus initiallyOpen />);
    expect(await screen.findByText(pause.reason)).toBeVisible();
    expect(screen.getByText(/御主 星星 · 从者 梅林/)).toBeVisible();
    await user.dblClick(screen.getByRole("button", { name: label }));
    expect(submit).toHaveBeenCalledWith({ runId: "task", checkId: 2, decision });
    expect(submit).toHaveBeenCalledOnce();
    expect(screen.getByRole("button", { name: label })).toBeDisabled();
    emit(null);
    expect(screen.queryByText(pause.reason)).toBeNull();
    expect(screen.getByRole("button", { name: "关闭运行状态" })).toBeVisible();
  });

  it("allows retry after read and submit errors, and keeps newer reports independent", async () => {
    const invokeOther = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, args) => command === "get_automation_control"
      ? { revision: 1, active: { runId: "task", kind: "battle", phase: "awaitingDecision", device: "available", manualPause: false } }
      : invokeOther(command, args));
    read.mockRejectedValueOnce("连接失败");
    renderTaskWindow(<WindowStatus initiallyOpen />);
    await screen.findByText(/等待处理$/, { selector: ".task-control-panel [role=status]" });
    await userEvent.click(await screen.findByRole("button", { name: "重试" }));
    const retry = await screen.findByRole("button", { name: "重新查找" });
    submit.mockRejectedValueOnce("请求失败");
    await userEvent.click(retry);
    expect(await screen.findByText("请求失败")).toBeVisible();
    expect(retry).toBeEnabled();
    await userEvent.click(retry);
    emit({ ...pause, checkId: 3, masterName: "星海" });
    expect(screen.getByText(/星海/)).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "停止战斗" }));
    expect(submit).toHaveBeenLastCalledWith({ runId: "task", checkId: 3, decision: "stop" });
  });

  it("does not restore a dismissed pause when a slow initial query completes", async () => {
    let finish!: (value: PinnedSupportPause) => void;
    read.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
    renderTaskWindow(<WindowStatus initiallyOpen />);
    await waitFor(() => expect(read).toHaveBeenCalledOnce());
    emit(null);
    await act(async () => finish(pause));
    expect(screen.queryByText(pause.reason)).toBeNull();
  });

  it("ignores older checks even after dismissal and accepts a new run starting at check 1", async () => {
    renderTaskWindow(<WindowStatus initiallyOpen />);
    await screen.findByText(pause.reason);
    const old = { ...pause, checkId: 1, masterName: "旧目标" };
    emit(old);
    expect(screen.getByText(/星星/)).toBeVisible();
    emit(null);
    emit(pause);
    expect(screen.queryByText(pause.reason)).toBeNull();
    emit({ ...old, runId: "new", masterName: "新目标" });
    expect(screen.getByText(/新目标/)).toBeVisible();
  });

  it("does not subscribe to fixed support reports on other servers", async () => {
    vi.mocked(invoke).mockImplementation(async cmd => cmd === "get_server" ? "JP" : null);
    renderTaskWindow(<WindowStatus initiallyOpen />);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("get_server"));
    expect(subscriptions.has(pauseEvent)).toBe(false);
    expect(read).not.toHaveBeenCalled();
  });
});
