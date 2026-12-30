import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { listen, type Event } from "@tauri-apps/api/event";
import { renderTaskWindow } from "../../../test/renderTaskWindow";
import { BattleRunStatusPanel } from "../../status/BattleRunStatusPanel";
import { CraftEssenceEnhancementPage } from "../CraftEssenceEnhancementPage";

describe("CraftEssenceEnhancementPage", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    vi.mocked(listen).mockReset();
  });

  it("shows the shared page layout and selects a strategy before starting", async () => {
    const user = userEvent.setup();
    const onBack = vi.fn();
    renderTaskWindow(<CraftEssenceEnhancementPage onBack={onBack} />);

    expect(screen.getByRole("heading", { name: "强化概念礼装", level: 1 })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "素材规则" })).toHaveTextContent("程序不会解锁任何礼装");
    expect(screen.getByRole("radio", { name: "节省 QP 策略" })).toBeChecked();
    expect(screen.getByRole("status")).toHaveTextContent("当前页面：等待启动");

    expect(screen.getByText("连续制作至素材耗尽")).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "快速策略" }));
    expect(screen.getByRole("radio", { name: "快速策略" })).toBeChecked();
    expect(invoke).not.toHaveBeenCalledWith("start_craft_essence_enhancement_automation", expect.anything());
    await user.click(screen.getByRole("button", { name: "返回" }));
    expect(onBack).toHaveBeenCalledOnce();
  });

  it("starts and stops the independent automation commands", async () => {
    const user = userEvent.setup();
    const onAutomationStart = vi.fn();
    renderTaskWindow(<CraftEssenceEnhancementPage onBack={() => {}} onAutomationStart={onAutomationStart} />);

    await user.click(
      screen.getByRole("button", { name: "开始制作丸子" })
    );
    expect(invoke).toHaveBeenCalledWith(
      "start_craft_essence_enhancement_automation",
      { mode: "qpEfficient" }
    );
    expect(onAutomationStart).toHaveBeenCalledOnce();
    expect(screen.getByRole("radio", { name: "快速策略" })).toBeDisabled();
    expect(screen.getByRole("radio", { name: "节省 QP 策略" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "返回" })).toBeDisabled();
    expect(screen.getByRole("status")).toHaveTextContent("当前页面：正在识别…");

    await user.click(screen.getByRole("button", { name: "停止" }));
    expect(invoke).toHaveBeenCalledWith(
      "stop_craft_essence_enhancement_automation"
    );
  });

  it("starts the fast bomb strategy separately", async () => {
    const user = userEvent.setup();
    renderTaskWindow(<CraftEssenceEnhancementPage onBack={() => {}} />);

    await user.click(screen.getByRole("radio", { name: "快速策略" }));
    await user.click(screen.getByRole("button", { name: "开始制作丸子" }));

    expect(invoke).toHaveBeenCalledWith(
      "start_craft_essence_enhancement_automation",
      { mode: "fast" }
    );
  });

  it("keeps the submitted strategy when the page reopens before the first status response", async () => {
    const user = userEvent.setup();
    let finish!: () => void;
    const pending = new Promise<void>(resolve => { finish = resolve; });
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === "start_craft_essence_enhancement_automation") return pending;
      if (command === "get_craft_essence_enhancement_automation_status") {
        await pending;
        return { status: "running", mode: "fast" };
      }
      return null;
    });
    const page = <CraftEssenceEnhancementPage onBack={vi.fn()} />;
    const view = renderTaskWindow(page);
    await user.click(screen.getByRole("radio", { name: "快速策略" }));
    await user.click(screen.getByRole("button", { name: "开始制作丸子" }));
    view.rerender(<div />);
    view.rerender(page);
    expect(screen.getByRole("radio", { name: "快速策略" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "快速策略" })).toBeDisabled();
    await act(async () => finish());
    expect(screen.getByRole("radio", { name: "快速策略" })).toBeChecked();
  });

  it.each(["starting", "running"] as const)("restores the fast strategy from a %s task without a new progress event", async status => {
    const user = userEvent.setup();
    const read = "get_craft_essence_enhancement_automation_status";
    const stop = "stop_craft_essence_enhancement_automation";
    let active = true;
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === stop) active = false;
      return command === read ? { status: active ? status : "idle", mode: "fast" } : null;
    });
    renderTaskWindow(<CraftEssenceEnhancementPage onBack={vi.fn()} />);
    const stopButton = await screen.findByRole("button", { name: "停止" });
    const fast = screen.getByRole("radio", { name: "快速策略" });
    expect(fast).toBeChecked();
    expect(fast).toBeDisabled();
    await user.click(stopButton);
    expect(invoke).toHaveBeenCalledWith(stop);
    await waitFor(() => expect(fast).toBeEnabled());
    await user.click(screen.getByRole("radio", { name: "节省 QP 策略" }));
    await user.click(screen.getByRole("button", { name: "开始制作丸子" }));
    expect(invoke).toHaveBeenCalledWith("start_craft_essence_enhancement_automation", { mode: "qpEfficient" });
  });

  it("uses the current task's strategy when a progress event arrives before the status query", async () => {
    let emit!: () => void;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "craft-essence-enhancement-automation-status") {
        emit = () => handler({ event, id: 1, payload: { status: "running", mode: "fast" } });
      }
      return () => {};
    });
    renderTaskWindow(<CraftEssenceEnhancementPage onBack={vi.fn()} />);
    act(emit);
    expect(screen.getByRole("radio", { name: "快速策略" })).toBeChecked();
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
  });

  it.each([
    ["qpEfficient", "节省 QP 策略"],
    ["fast", "快速策略"],
  ])("returns to the paused %s task without losing its screen or strategy", async (mode, strategy) => {
    const user = userEvent.setup();
    const target = { kind: "craftEssenceEnhancement", runId: "craft-1" };
    const active = { ...target, phase: "paused", manualPause: true, device: "available" };
    let progress!: () => void;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "craft-essence-enhancement-automation-status") {
        progress = () => handler({ event, id: 1, payload: { status: "running", mode, currentScreen: "CraftEssenceSelect" } });
      }
      return () => {};
    });
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === "get_craft_essence_enhancement_automation_status") return { status: "running", mode };
      if (command === "get_automation_control") return { revision: 1, active };
      if (command === "set_automation_run_paused") {
        return { revision: 2, active: { ...active, phase: "running", manualPause: false } };
      }
      return null;
    });
    const page = <CraftEssenceEnhancementPage onBack={vi.fn()} />;
    const view = renderTaskWindow(page);
    act(progress);
    await screen.findByRole("button", { name: "继续任务" });
    view.rerender(<div />);
    view.rerender(page);
    expect(await screen.findByText("当前页面：选择礼装")).toBeVisible();
    const selected = screen.getByRole("radio", { name: strategy });
    expect(selected).toBeChecked();
    expect(selected).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "继续任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { ...target, paused: false });
    expect(await screen.findByRole("button", { name: "暂停任务" })).toBeEnabled();
    expect(screen.getByText("当前页面：选择礼装")).toBeVisible();
    expect(selected).toBeChecked();
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
  });

  it("keeps the original stop action and permits retrying a failed status read while paused", async () => {
    const user = userEvent.setup();
    const status = vi.fn().mockResolvedValue({ status: "running", mode: "fast" });
    const active = { kind: "craftEssenceEnhancement", runId: "craft-2", phase: "paused", manualPause: true, device: "available" };
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === "get_craft_essence_enhancement_automation_status") return status();
      if (command === "get_automation_control") return { revision: 1, active };
      return null;
    });
    const page = <CraftEssenceEnhancementPage onBack={vi.fn()} />;
    const view = renderTaskWindow(page);
    await screen.findByRole("button", { name: "停止" });
    status.mockRejectedValueOnce("窗口暂时无响应");
    view.rerender(<div />);
    view.rerender(page);
    expect(await screen.findByRole("alert")).toHaveTextContent("窗口暂时无响应");
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "重新读取" }));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("button", { name: "继续任务" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "停止" }));
    expect(invoke).toHaveBeenCalledWith("stop_craft_essence_enhancement_automation");
    expect(invoke).not.toHaveBeenCalledWith("set_automation_run_paused", expect.anything());
  });

  it.each(["finished", "error"] as const)("returns to idle controls after a %s event", async (status) => {
    let handler:
      | ((event: Event<{ status: "finished" | "error"; currentScreen: string; message: string }>) => void)
      | null = null;
    vi.mocked(listen).mockImplementation(async (event, callback) => {
      if (event === "craft-essence-enhancement-automation-status") {
        handler = callback as typeof handler;
      }
      return () => {};
    });
    const user = userEvent.setup();
    renderTaskWindow(<CraftEssenceEnhancementPage onBack={() => {}} />);
    await user.click(screen.getByRole("radio", { name: "快速策略" }));
    await user.click(
      screen.getByRole("button", { name: "开始制作丸子" })
    );

    act(() => {
      handler?.({
        event: "craft-essence-enhancement-automation-status",
        id: 0,
        payload: {
          status,
          currentScreen: "CraftEssenceEnhancement",
          message: status === "error" ? "识别失败" : "本阶段完成",
        },
      });
    });

    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: "开始制作丸子" })
      ).toBeEnabled();
    });
    expect(screen.getByRole("radio", { name: "快速策略" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "快速策略" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "返回" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "停止" })).not.toBeInTheDocument();
    if (status === "error") {
      expect(screen.getByRole("alert")).toHaveTextContent("识别失败");
    } else {
      expect(screen.getByRole("status")).toHaveTextContent("当前页面：礼装强化");
    }
    expect(screen.queryByText("本阶段完成")).not.toBeInTheDocument();
  });

  it("retires the independent enhancement in both views even if its running control arrives after completion", async () => {
    const active = { kind: "craftEssenceEnhancement", runId: "craft-1", manualPause: false, device: "available" };
    let finish!: () => void;
    let lateRunning!: () => void;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "craft-essence-enhancement-automation-status") {
        finish = () => handler({ event, id: 1, payload: {
          status: "finished", mode: "fast", currentScreen: "CraftEssenceEnhancement", message: "本阶段完成",
        } });
      }
      if (event === "automation-control-changed") {
        lateRunning = () => handler({ event, id: 2, payload: { revision: 2, active: { ...active, phase: "running" } } });
      }
      return () => {};
    });
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === "get_craft_essence_enhancement_automation_status") return { status: "running", mode: "fast" };
      if (command === "get_automation_control") return { revision: 1, active: { ...active, phase: "starting" } };
      return null;
    });
    renderTaskWindow(<>
      <CraftEssenceEnhancementPage onBack={vi.fn()} />
      <BattleRunStatusPanel status={null} dailyStatistics={null} onClose={vi.fn()} />
    </>);
    expect(await screen.findAllByRole("button", { name: "暂停任务" })).toHaveLength(2);
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
    act(finish);
    expect(screen.getByRole("button", { name: "开始制作丸子" })).toBeEnabled();
    expect(screen.queryAllByRole("button", { name: /暂停任务|继续任务/ })).toHaveLength(0);
    act(lateRunning);
    expect(screen.getByText("当前页面：礼装强化")).toBeVisible();
    expect(screen.queryAllByRole("button", { name: /暂停任务|继续任务/ })).toHaveLength(0);
  });

  it("recovers when startup fails", async () => {
    const start = vi.fn().mockRejectedValueOnce(new Error("unsupported server")).mockResolvedValue(null);
    vi.mocked(invoke).mockImplementation(async command =>
      command === "start_craft_essence_enhancement_automation" ? start() : null);
    const onLogEntry = vi.fn();
    const user = userEvent.setup();
    renderTaskWindow(
      <CraftEssenceEnhancementPage
        onBack={() => {}}
        onLogEntry={onLogEntry}
      />
    );

    await user.click(
      screen.getByRole("button", { name: "开始制作丸子" })
    );

    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: "开始制作丸子" })
      ).toBeEnabled();
    });
    expect(onLogEntry).toHaveBeenCalledWith(
      "启动失败: Error: unsupported server"
    );
    expect(screen.getByRole("alert")).toHaveTextContent("启动失败: Error: unsupported server");
    expect(screen.getByRole("button", { name: "返回" })).toBeEnabled();

    await user.click(screen.getByRole("button", { name: "开始制作丸子" }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
  });

  it("uses only the shared bottom status log", () => {
    renderTaskWindow(<CraftEssenceEnhancementPage onBack={() => {}} />);

    expect(screen.queryByText("运行日志")).not.toBeInTheDocument();
    expect(screen.queryByText("等待启动…")).not.toBeInTheDocument();
  });
});
