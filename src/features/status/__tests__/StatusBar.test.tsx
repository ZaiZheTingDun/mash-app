import { battleSnapshot } from "../../../test/battleRun";
import { generalConnection, nativeConnection } from "../../../test/deviceConnection";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { Theme } from "@radix-ui/themes";
import { screen, waitFor, act } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { listen, type Event } from "@tauri-apps/api/event";
import { renderTaskWindow } from "../../../test/renderTaskWindow";
import { StatusBar } from "../StatusBar";
import { EMPTY_AP_RECOVERY_USAGE, type BattleRunStatus } from "../../../types/battleRunStatus";
import type { Servant } from "../../../types/servant";
import type { AutomationStatus } from "../../../types/automation";

// The default `invoke` mock in `setup.ts` returns "JP" for `get_server`
// and `false` for `get_use_bluestack`; individual tests below override
// `set_server` (and friends) per-call to assert specific behaviour
// without leaking into other tests.

// Capture the handler so tests can drive automation events through the
// component the same way the runners do.
type AutomationPayload = { status: AutomationStatus };
type AutomationListener = (event: Event<AutomationPayload>) => void;
type AdbResetListener = (event: Event<string>) => void;

const LOG_SERVANTS: Servant[] = [
  {
    id: 284,
    variantKey: "284",
    faceId: 800284,
    name_cn: "从者二八四",
    name_jp: "",
    name_en: "",
    class: "caster",
    rarity: 5,
  },
  {
    id: 16,
    variantKey: "16",
    faceId: 800016,
    name_cn: "从者十六",
    name_jp: "",
    name_en: "",
    class: "saber",
    rarity: 4,
  },
  {
    id: 309,
    variantKey: "309",
    faceId: 800309,
    name_cn: "从者三零九",
    name_jp: "",
    name_en: "",
    class: "pretender",
    rarity: 5,
  },
];

function captureAutomationListener(
  targetEvent = "automation-status"
): { trigger: (status: AutomationStatus) => void } {
  let revision = 0;
  const ref: { current: AutomationListener | null } = { current: null };
  vi.mocked(listen).mockImplementation(async (event, cb) => {
    if (event === targetEvent) {
      ref.current = cb as AutomationListener;
    }
    return () => {};
  });
  return {
    trigger: (status: AutomationStatus) => {
      // The mock unsubscribe returns a no-op so we just invoke the
      // captured callback with the same shape Tauri's `emit` produces.
      // act() is required so React flushes the resulting state update
      // before the test reads from the DOM.
      act(() => {
        ref.current?.({
          event: targetEvent,
          id: 0,
          payload: targetEvent === "automation-status" ? battleSnapshot({ status, battleRevision: ++revision }) : { status },
        } as Event<AutomationPayload>);
      });
    },
  };
}

describe("StatusBar", () => {
  beforeEach(() => {
    // Reset the listen mock back to the default no-op subscription each
    // test rebuilds — otherwise a captured handler from one test would
    // bleed into the next.
    vi.mocked(listen).mockImplementation(async () => () => {});
  });

  it.each(["failure", "timeout"])("keeps one ADB poll in flight and resumes after %s", async (outcome) => {
    vi.useFakeTimers();
    let rejectQuery: (reason: Error) => void = () => {};
    let resolveQuery: (value: unknown) => void = () => {};
    let polls = 0;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") {
        polls += 1;
        return new Promise((resolve, reject) => {
          resolveQuery = resolve;
          rejectQuery = reject;
        });
      }
      return null;
    });
    const view = renderTaskWindow(<StatusBar />);
    try {
      await act(async () => { await vi.advanceTimersByTimeAsync(9000); });
      expect(polls).toBe(1);
      await act(async () => {
        if (outcome === "timeout") {
          // The backend kills a timed-out ADB process and reports disconnected.
          resolveQuery({ connected: false, deviceName: null });
        } else {
          rejectQuery(new Error("ADB query failed"));
        }
      });
      await act(async () => { await vi.advanceTimersByTimeAsync(3000); });
      expect(polls).toBe(2);
      await act(async () => {
        resolveQuery({ connected: true, deviceName: "emulator-5554" });
      });
      expect(screen.getByRole("button", { name: "游戏已连接" })).toBeInTheDocument();
      await act(async () => { await vi.advanceTimersByTimeAsync(3000); });
      expect(polls).toBe(3);
      await act(async () => { resolveQuery({ connected: false, deviceName: null }); });
    } finally {
      view.unmount();
      vi.useRealTimers();
    }
  });

  it("preserves the last device status while an update pauses ADB polling", async () => {
    vi.useFakeTimers();
    const poll = vi.fn()
      .mockResolvedValueOnce({ connected: true, deviceName: "emulator-5554" })
      .mockResolvedValueOnce(null)
      .mockResolvedValue({ connected: false, deviceName: null });
    vi.mocked(invoke).mockImplementation(async (command: string) => {
      if (command === "get_server") return "JP";
      if (command === "get_device_connection") return generalConnection;
      if (command === "check_device") return poll();
      return null;
    });
    const view = renderTaskWindow(<StatusBar />);

    try {
      await act(async () => { await vi.advanceTimersByTimeAsync(0); });
      expect(screen.getByRole("button", { name: "游戏已连接" })).toBeVisible();
      await act(async () => { await vi.advanceTimersByTimeAsync(3000); });
      expect(poll).toHaveBeenCalledTimes(2);
      expect(screen.getByRole("button", { name: "游戏已连接" })).toBeVisible();
      await act(async () => { await vi.advanceTimersByTimeAsync(3000); });
      expect(screen.getByRole("button", { name: "游戏未连接" })).toBeVisible();
    } finally {
      view.unmount();
      vi.useRealTimers();
    }
  });

  it("hydrates the server button from get_server on mount", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "CN";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device")
        return { connected: false, deviceName: null };
      return null;
    });
    renderTaskWindow(<StatusBar />);

    expect(await screen.findByRole("button", { name: "国服" })).toBeInTheDocument();
  });

  it("shows the server as a separate button to the left of the connection status", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "CN";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device")
        return { connected: true, deviceName: "127.0.0.1:5555" };
      return null;
    });

    const { container } = renderTaskWindow(<StatusBar />);

    const connectionButton = await screen.findByRole("button", { name: "游戏已连接" });
    const serverButton = await screen.findByRole("button", { name: "国服" });
    expect(
      serverButton.compareDocumentPosition(connectionButton) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();
    expect(container.querySelector(".status-server-btn svg")).toBeNull();
  });

  it("shows an empty run-status panel and closes it", async () => {
    vi.mocked(invoke).mockImplementation(async cmd => cmd === "get_automation_control" ? { revision: 0, active: null } : null);
    const onOpenChange = vi.fn();
    const user = userEvent.setup();
    renderTaskWindow(
      <StatusBar
        battleRunStatusOpen
        onBattleRunStatusOpenChange={onOpenChange}
      />
    );

    expect(await screen.findByText("尚无运行记录")).toBeInTheDocument();
    expect(screen.queryByText("单轮时间：")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "关闭运行状态" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("shows a stable average for unlimited runs and when reopening a paused or ended run", () => {
    const run: BattleRunStatus = {
      phase: "running",
      startedAtMs: 1_000,
      endedAtMs: null,
      lastCompletedAtMs: null,
      completedRuns: 0,
      maxRuns: null,
      apRecoveryUsage: EMPTY_AP_RECOVERY_USAGE,
    };
    const view = renderTaskWindow(<StatusBar battleRunStatusOpen battleRunStatus={run} />);
    const average = () => screen.getByText("单轮时间：").nextElementSibling;
    expect(average()).toHaveTextContent("—");

    const progress = { ...run, completedRuns: 2, lastCompletedAtMs: 182_000 };
    view.rerender(<StatusBar battleRunStatusOpen battleRunStatus={progress} />);
    expect(average()).toHaveTextContent("1 分钟 30 秒");
    expect(screen.queryByText("预计完成时间：")).not.toBeInTheDocument();

    for (const phase of ["paused", "stopped", "error"] as const) {
      const status = { ...progress, phase, endedAtMs: phase === "paused" ? null : 220_000 };
      view.rerender(<StatusBar battleRunStatus={status} />);
      view.rerender(<StatusBar battleRunStatusOpen battleRunStatus={status} />);
      expect(average()).toHaveTextContent("1 分钟 30 秒");
    }
  });

  it("renders completed runs, frozen duration, estimate and non-zero recovery items", () => {
    renderTaskWindow(
      <StatusBar
        battleRunStatusOpen
        battleRunStatus={{
          phase: "finished",
          startedAtMs: 0,
          endedAtMs: 6_800_000,
          lastCompletedAtMs: 6_800_000,
          completedRuns: 30,
          maxRuns: 30,
          apRecoveryUsage: {
            gold: 1,
            silver: 2,
            bronze: 0,
            copper: 0,
            rainbow: 0,
          },
        }}
      />
    );

    expect(screen.getByText("30 次 / 30 次")).toBeInTheDocument();
    expect(screen.getByText("3 分钟 46 秒")).toBeInTheDocument();
    expect(screen.getByText("1 小时 53 分钟 20 秒")).toBeInTheDocument();
    expect(screen.getByText("已完成")).toBeInTheDocument();
    expect(screen.getByAltText("黄金果实")).toBeInTheDocument();
    expect(screen.getByAltText("白银果实")).toBeInTheDocument();
    expect(screen.queryByAltText("青铜果实")).not.toBeInTheDocument();
    expect(screen.getByText("× 1")).toBeInTheDocument();
    expect(screen.getByText("× 2")).toBeInTheDocument();
    expect(screen.getByText("运行状态（30/30 次）")).toBeInTheDocument();
  });

  it("keeps the run-status trigger styling aligned with the operation-log trigger", () => {
    renderTaskWindow(<StatusBar />);

    expect(screen.getByRole("button", { name: "操作日志" })).toHaveClass("status-log-btn");
    expect(screen.getByRole("button", { name: "运行状态" })).toHaveClass("status-run-btn");
  });

  it("shows persisted daily battle totals as compact rows", () => {
    renderTaskWindow(
      <StatusBar
        battleRunStatusOpen
        battleDailyStatistics={{
          dayStartMs: 0,
          calculatedAtMs: 20_000,
          completedRuns: 15,
          durationMs: 6_800_000,
          apRecoveryUsage: {
            gold: 1,
            silver: 0,
            bronze: 0,
            copper: 2,
            rainbow: 0,
          },
        }}
      />,
    );

    expect(screen.getByText("今日运行：")).toBeInTheDocument();
    expect(screen.queryByText("单轮时间：")).not.toBeInTheDocument();
    expect(screen.getByText("15 次")).toBeInTheDocument();
    expect(screen.getByText("今日时间：")).toBeInTheDocument();
    expect(screen.getByText("1 小时 53 分钟 20 秒")).toBeInTheDocument();
    expect(screen.getByText("今日道具：")).toBeInTheDocument();
    expect(screen.getByAltText("黄金果实")).toBeInTheDocument();
    expect(screen.getByAltText("赤铜果实")).toBeInTheDocument();
  });

  it.each(["light", "dark"] as const)("displays the confirmed server and keeps it on backend rejection in %s mode", async theme => {
    // The first switch succeeds; the second rejection must not notify pages.
    let setServerCallCount = 0;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device")
        return { connected: false, deviceName: null };
      if (cmd === "set_server") {
        setServerCallCount += 1;
        if (setServerCallCount === 2) {
          throw new Error("runner is busy");
        }
        return null;
      }
      return null;
    });

    const user = userEvent.setup();
    const onServerChange = vi.fn();
    renderTaskWindow(<Theme appearance={theme}><StatusBar onServerChange={onServerChange} /></Theme>);
    const serverButton = await screen.findByRole("button", { name: "日服" });
    await waitFor(() => expect(onServerChange).toHaveBeenCalledWith("JP"));
    await user.click(serverButton);
    await user.click(await screen.findByRole("menuitemradio", { name: "繁体字服" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_server", { value: "TW" });
    });
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "繁体字服" })).toBeInTheDocument();
    });
    expect(onServerChange.mock.calls).toEqual([["JP"], ["TW"]]);

    // The backend rejects the second change, so pages keep the confirmed server.
    await user.click(screen.getByRole("button", { name: "繁体字服" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "日服" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_server", { value: "JP" });
    });
    await waitFor(() => {
      expect(screen.getByRole("button", { name: "繁体字服" })).toBeInTheDocument();
    });
    expect(await screen.findByRole("alert")).toHaveTextContent("runner is busy");
    expect(screen.getByRole("alert")).toBeVisible();
    expect(onServerChange.mock.calls).toEqual([["JP"], ["TW"]]);
    await user.click(screen.getByRole("button", { name: "繁体字服" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "日服" }));
    expect(await screen.findByRole("button", { name: "日服" })).toBeEnabled();
    expect(screen.queryByRole("alert")).toBeNull();
    expect(onServerChange.mock.calls).toEqual([["JP"], ["TW"], ["JP"]]);
  });

  it.each(["stopped", "error"])("keeps the lottery device busy until %s, including in-flight clicks", async terminal => {
    let update!: (status: string) => void;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "lottery-draw-status") {
        update = status => handler({ event, id: 0, payload: { status } } as Parameters<typeof handler>[0]);
      }
      return () => {};
    });
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === "get_server") return "CN";
      if (command === "get_lottery_draw_status") return { status: "starting" };
      return null;
    });
    renderTaskWindow(<StatusBar />);
    const selector = await screen.findByRole("button", { name: "国服" });
    await waitFor(() => expect(selector).toBeDisabled());
    act(() => update("running"));
    expect(selector).toBeDisabled();
    act(() => update("stopping"));
    expect(selector).toBeDisabled();
    act(() => update(terminal));
    expect(selector).toBeEnabled();
  });

  it("disables the server button while the runner is Running", async () => {
    const automation = captureAutomationListener();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device")
        return { connected: false, deviceName: null };
      return null;
    });

    renderTaskWindow(<StatusBar />);

    const trigger = await screen.findByRole("button", { name: "日服" });
    expect(trigger).not.toBeDisabled();

    // Simulate the runner transitioning into running — the lock kicks
    // in immediately because the listener fires in the same tick.
    automation.trigger("running");
    await waitFor(() => {
      expect(trigger).toBeDisabled();
    });

    // And the lock releases the moment a terminal state arrives.
    automation.trigger("idle");
    await waitFor(() => {
      expect(trigger).not.toBeDisabled();
    });
  });

  it("isolates task events and late status results in two account windows", async () => {
    const subscribers: AutomationListener[] = [];
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "friend-point-summon-automation-status") subscribers.push(handler as AutomationListener);
      return () => {};
    });
    const event = "friend-point-summon-automation-status";
    let finishRead!: () => void;
    const read = new Promise((resolve) => { finishRead = () => resolve({ status: "running" }); });
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === "get_server") return "CN";
      if (command === "get_friend_point_summon_automation_status") return read;
      return null;
    });
    renderTaskWindow(<StatusBar />);
    renderTaskWindow(<StatusBar />);
    await waitFor(() => expect(screen.getAllByRole("button", { name: "国服" })).toHaveLength(2));
    const [first, second] = screen.getAllByRole("button", { name: "国服" });
    act(() => subscribers[0]({ event, id: 1, payload: { status: "running" } }));
    expect(first).toBeDisabled();
    expect(second).toBeEnabled();
    act(() => subscribers[0]({ event, id: 2, payload: { status: "finished" } }));
    await act(async () => finishRead());
    expect(first).toBeEnabled();
    expect(second).toBeDisabled();
    act(() => subscribers[1]({ event, id: 3, payload: { status: "idle" } }));
    expect(second).toBeEnabled();
  });

  it("also disables the server button while enhancement automation is running", async () => {
    const enhancement = captureAutomationListener("enhancement-automation-status");
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      return null;
    });

    renderTaskWindow(<StatusBar />);

    const trigger = await screen.findByRole("button", { name: "日服" });
    expect(trigger).not.toBeDisabled();

    enhancement.trigger("running");
    await waitFor(() => {
      expect(trigger).toBeDisabled();
    });

    enhancement.trigger("finished");
    await waitFor(() => {
      expect(trigger).not.toBeDisabled();
    });
  });

  it("locks the server button for CE enhancement and friend point summon", async () => {
    const listeners = new Map<string, AutomationListener>();
    vi.mocked(listen).mockImplementation(async (event, callback) => {
      if (
        event === "craft-essence-enhancement-automation-status" ||
        event === "friend-point-summon-automation-status"
      ) {
        listeners.set(event, callback as AutomationListener);
      }
      return () => {};
    });
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "CN";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      return null;
    });

    renderTaskWindow(<StatusBar />);
    const trigger = await screen.findByRole("button", { name: "国服" });

    for (const event of [
      "craft-essence-enhancement-automation-status",
      "friend-point-summon-automation-status",
    ]) {
      act(() => {
        listeners.get(event)?.({
          event,
          id: 0,
          payload: { status: "running" },
        } as Event<AutomationPayload>);
      });
      await waitFor(() => expect(trigger).toBeDisabled());

      act(() => {
        listeners.get(event)?.({
          event,
          id: 1,
          payload: { status: "finished" },
        } as Event<AutomationPayload>);
      });
      await waitFor(() => expect(trigger).not.toBeDisabled());
    }
  });

  it("cycles theme preference through light, dark, and system", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      return null;
    });
    const onThemeChange = vi.fn();
    const user = userEvent.setup();
    const { rerender } = renderTaskWindow(
      <StatusBar theme="light" themePreference="light" onThemeChange={onThemeChange} />
    );

    await user.click(
      screen.getByRole("button", { name: "切换主题模式，当前浅色" })
    );

    expect(onThemeChange).toHaveBeenLastCalledWith("dark");

    rerender(
      <StatusBar theme="dark" themePreference="dark" onThemeChange={onThemeChange} />
    );
    await user.click(
      screen.getByRole("button", { name: "切换主题模式，当前深色" })
    );

    expect(onThemeChange).toHaveBeenLastCalledWith("system");

    rerender(
      <StatusBar theme="dark" themePreference="system" onThemeChange={onThemeChange} />
    );
    await user.click(
      screen.getByRole("button", { name: "切换主题模式，当前跟随系统" })
    );

    expect(onThemeChange).toHaveBeenLastCalledWith("light");
  });

  it("opens the author support dialog with WeChat and Alipay images", async () => {
    const user = userEvent.setup();
    renderTaskWindow(<StatusBar onOpenDebug={() => {}} />);

    const supportButton = screen.getByRole("button", { name: "支持作者" });
    const debugButton = screen.getByRole("button", { name: "CV 调试" });
    expect(
      supportButton.compareDocumentPosition(debugButton) & Node.DOCUMENT_POSITION_FOLLOWING
    ).toBeTruthy();

    await user.click(supportButton);

    expect(screen.getByRole("dialog", { name: "支持作者" })).toBeInTheDocument();
    expect(screen.getByText(/Mash 仍在持续开发中/)).toBeInTheDocument();
    expect(screen.getByAltText("微信支持作者二维码")).toBeInTheDocument();
    expect(screen.getByAltText("支付宝支持作者二维码")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "关闭支持作者" }));
    expect(screen.queryByRole("dialog", { name: "支持作者" })).not.toBeInTheDocument();
  });

  it("opens and renders the shared operation log panel from the status bar", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      return null;
    });
    const onOpenChange = vi.fn();
    const user = userEvent.setup();
    renderTaskWindow(
      <StatusBar
        operationLogs={[
          { time: "12:34:56", message: "队伍就绪，点击开始任务", level: "info" },
        ]}
        operationLogOpen
        onOperationLogOpenChange={onOpenChange}
      />
    );

    expect(screen.getByText("队伍就绪，点击开始任务")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "关闭操作日志" }));

    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("renders attack operation logs with compact servant faces and card colors", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      if (cmd === "get_servant_face_path") {
        const { servantId } = args as { servantId: number };
        return `/tmp/face-${servantId}.png`;
      }
      return null;
    });

    renderTaskWindow(
      <StatusBar
        servants={LOG_SERVANTS}
        operationLogOpen
        operationLogs={[
          {
            time: "19:53:25",
            message: "指令卡候选从者: [284, 16, 309]",
            level: "info",
            attack: {
              frontServantIds: [284, 16, 309],
              candidateServantIds: [284, 16, 309],
            },
          },
          {
            time: "19:53:25",
            message: "指令卡: C1=q/S3:309 C2=b/S3:309 C3=a/S2:16 C4=?/unknown",
            level: "info",
            attack: {
              frontServantIds: [284, 16, 309],
              commandCards: [
                { slot: 0, suit: "q", servantId: 309, isSupport: false, isStunned: false },
                { slot: 1, suit: "b", servantId: 309, isSupport: false, isStunned: true },
                { slot: 2, suit: "a", servantId: 16, isSupport: false, isStunned: false },
                { slot: 3, suit: null, servantId: null, isSupport: false, isStunned: false },
              ],
            },
          },
        ]}
      />
    );

    expect(screen.getByText("指令卡候选从者:")).toBeInTheDocument();
    expect(screen.getByLabelText("从者二八四")).toBeInTheDocument();
    expect(screen.getAllByLabelText("从者三零九")).toHaveLength(2);
    expect(screen.getByLabelText("无法行动：从者三零九")).toHaveClass(
      "operation-log-face--stunned"
    );
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("get_servant_face_path", {
        servantId: 309,
        faceId: 800309,
      });
    });
    for (const [label, suit] of [
      ["Quick", "q"],
      ["Buster", "b"],
      ["Arts", "a"],
      ["未知色卡", "unknown"],
    ]) {
      const dot = screen.getByLabelText(label);
      expect(dot).toHaveClass(`operation-log-suit-dot--${suit}`);
      expect(dot).toHaveAttribute("title", label);
    }
  });

  it("renders servant skills, targets, and order changes with icons", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      if (cmd === "get_servant_face_path") {
        const { servantId } = args as { servantId: number };
        return `/tmp/face-${servantId}.png`;
      }
      if (cmd === "get_skill_icon_paths") {
        return [
          { path: "/tmp/skill-1.png", name: "一技能" },
          { path: "/tmp/skill-2.png", name: "二技能" },
          { path: "/tmp/skill-3.png", name: "三技能" },
        ];
      }
      return null;
    });

    renderTaskWindow(
      <StatusBar
        servants={LOG_SERVANTS}
        operationLogOpen
        operationLogs={[
          {
            time: "19:53:25",
            message: "从者技能: servant_3 使用 skill_2",
            level: "info",
            action: {
              kind: "servantSkill",
              servantId: 309,
              skillIndex: 1,
              targetServantId: 16,
            },
          },
          {
            time: "19:53:26",
            message: "Order Change 选择从者: servant_1 ↔ servant_4",
            level: "info",
            action: {
              kind: "orderChange",
              frontServantId: 284,
              backServantId: 309,
            },
          },
        ]}
      />
    );

    expect(screen.queryByText(/servant_3|skill_2/)).not.toBeInTheDocument();
    expect(screen.getByText("从者技能:")).toBeInTheDocument();
    expect(await screen.findByLabelText("二技能")).toBeInTheDocument();
    expect(screen.getByText("Order Change:")).toBeInTheDocument();
    expect(screen.getAllByLabelText("从者三零九")).toHaveLength(2);
    expect(screen.getByLabelText("从者十六")).toBeInTheDocument();
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("get_skill_icon_paths", {
        servantId: 309,
        variantKey: "309",
      });
    });
  });

  it("renders ready NPs with muted faces and highlights ready slots", () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      if (cmd === "get_servant_face_path") return null;
      return null;
    });

    const { container } = renderTaskWindow(
      <StatusBar
        servants={LOG_SERVANTS}
        operationLogOpen
        operationLogs={[
          {
            time: "19:57:35",
            message: "宝具就绪: NP3",
            level: "info",
            attack: {
              frontServantIds: [284, 16, 309],
              readyNpSlots: [2],
            },
          },
        ]}
      />
    );

    expect(screen.getByText("宝具就绪:")).toBeInTheDocument();
    expect(container.querySelectorAll(".operation-log-face--muted")).toHaveLength(2);
    expect(container.querySelectorAll(".operation-log-face--highlighted")).toHaveLength(1);
    expect(screen.getByLabelText("从者三零九")).toHaveClass("operation-log-face--highlighted");
  });

  it("renders selected NP and command-card picks with fallback faces", () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      if (cmd === "get_servant_face_path") return null;
      return null;
    });

    const { container } = renderTaskWindow(
      <StatusBar
        servants={LOG_SERVANTS}
        operationLogOpen
        operationLogs={[
          {
            time: "19:57:35",
            message: "1/3 选择 servant_3_np → NP3",
            level: "info",
            attack: {
              frontServantIds: [284, 16, 309],
              selectedPick: {
                step: 1,
                total: 3,
                fromPriority: "servant_3_np",
                kind: "np",
                slot: 2,
                servantId: 309,
              },
            },
          },
          {
            time: "19:57:35",
            message: "2/3 选择 servant_3_all → C3 (q/309)",
            level: "info",
            attack: {
              frontServantIds: [284, 16, 309],
              selectedPick: {
                step: 2,
                total: 3,
                fromPriority: "servant_3_all",
                kind: "card",
                slot: 2,
                suit: "q",
                servantId: 309,
              },
            },
          },
        ]}
      />
    );

    expect(screen.getAllByText(/选择/)).toHaveLength(2);
    expect(screen.queryByText(/servant_3_/)).not.toBeInTheDocument();
    expect(screen.getAllByText("宝具")).toHaveLength(2);
    expect(screen.getByText("任意卡")).toBeInTheDocument();
    expect(screen.getByText("指令卡三")).toBeInTheDocument();
    expect(container.querySelector(".operation-log-suit-dot--q")).not.toBeNull();
    expect(container.querySelectorAll(".operation-log-face")).toHaveLength(4);
  });

  it("shows the requested code next to the suit and distinguishes a strict skip from a submitted pick", () => {
    const card = { step: 1, total: 3, fromPriority: "servant_1_buster", kind: "card" as const, slot: 1, suit: "b" };
    const frontServantIds: [null, null, null] = [null, null, null];
    const entries = (["matched", "colorFallback", "strictSkip"] as const).map((outcome, i) => ({
      time: "12:00:00", level: "info" as const,
      message: outcome === "strictSkip" ? "第 1 手：纹章 #103 未命中，严格模式跳过" : "选择指令卡",
      attack: { frontServantIds, selectedPick: outcome === "strictSkip" ? null : card,
        commandCode: { id: 101 + i, name: i === 1 ? "火箭拳" : "万圣节帽", iconPath: `/icons/${101 + i}.png`, suit: "b", outcome } },
    }));
    renderTaskWindow(<StatusBar operationLogOpen operationLogs={entries} />);
    for (const { attack } of entries) {
      const code = attack.commandCode;
      const image = screen.getAllByRole("img", { name: code.name }).find(icon => icon.parentElement?.dataset.outcome === code.outcome)!;
      expect(image.parentElement).toHaveAttribute("title", code.name);
      expect(image).toHaveAttribute("src", expect.stringContaining(code.iconPath));
      expect(image.parentElement).toHaveAttribute("data-outcome", code.outcome);
      expect(image.parentElement?.previousElementSibling).toHaveClass("operation-log-suit-dot--b");
    }
    expect(screen.getByText("按颜色补选")).toBeVisible();
    expect(screen.getByText(/严格模式跳过/)).toBeVisible();
    expect(screen.getAllByText("指令卡二")).toHaveLength(2);
  });

  it("opens a popover from the left status bar group and exposes settings inside it", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      return null;
    });
    const onOpenSettings = vi.fn();
    const user = userEvent.setup();

    renderTaskWindow(<StatusBar onOpenSettings={onOpenSettings} />);

    expect(screen.queryByRole("button", { name: "设置" })).not.toBeInTheDocument();
    const trigger = screen.getByRole("button", { name: "管理账号配置" });
    expect(trigger.parentElement).toContainElement(screen.getByRole("button", { name: "操作日志" }));
    await user.click(trigger);
    expect(screen.getByRole("dialog", { name: "账号配置" })).toBeVisible();
    expect(onOpenSettings).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "设置" }));

    expect(onOpenSettings).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("dialog", { name: "账号配置" })).not.toBeInTheDocument();
  });

  it("logs recovery for the saved remote device and allows retry after failed verification", async () => {
    const serial = "android.local:5565";
    const failure = `ADB 连接未恢复：${serial}。请在设备上允许 ADB 调试后重试`;
    const success = `ADB 连接已恢复：${serial}`;
    let reportStep: AdbResetListener | undefined;
    vi.mocked(listen).mockImplementation(async (event, cb) => {
      if (event === "adb-reset-status") reportStep = cb as AdbResetListener;
      return () => {};
    });
    const reset = vi.fn()
      .mockResolvedValueOnce({ serial, ok: false, message: failure })
      .mockResolvedValueOnce({ serial, ok: true, message: success });
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      if (cmd === "reset_adb_connection") {
        reportStep?.({
          event: "adb-reset-status",
          id: 1,
          payload: `正在重置 ADB 连接：${serial}`,
        });
        return reset();
      }
      return null;
    });
    const onLogEntry = vi.fn();
    const onOpenChange = vi.fn();
    const user = userEvent.setup();
    renderTaskWindow(
      <StatusBar onLogEntry={onLogEntry} onOperationLogOpenChange={onOpenChange} />,
    );

    await user.click(await screen.findByRole("button", { name: /游戏未连接/ }));
    const resetButton = screen.getByRole("button", { name: "重置 ADB" });
    await user.click(resetButton);

    expect(invoke).toHaveBeenCalledWith("reset_adb_connection");
    expect(onOpenChange).toHaveBeenCalledWith(true);
    expect(onLogEntry).toHaveBeenCalledWith(`正在重置 ADB 连接：${serial}`);
    expect(onLogEntry).toHaveBeenCalledWith(failure);
    expect(onLogEntry).not.toHaveBeenCalledWith(success);
    expect(resetButton).toBeEnabled();

    await user.click(resetButton);
    expect(onLogEntry).toHaveBeenCalledWith(success);
    expect(reset).toHaveBeenCalledTimes(2);
  });

  it("keeps the connected device and allows retry when the target device is busy", async () => {
    const serial = "127.0.0.1:5555";
    const busy = "设备正在被其他账号使用";
    const reset = vi.fn()
      .mockRejectedValueOnce(busy)
      .mockResolvedValueOnce({ serial, ok: true, message: `ADB 连接已恢复：${serial}` });
    vi.mocked(invoke).mockImplementation(async (command: string) => {
      if (command === "get_server") return "JP";
      if (command === "get_device_connection") return generalConnection;
      if (command === "check_device") return { connected: true, deviceName: serial };
      if (command === "reset_adb_connection") return reset();
      return null;
    });
    const onLogEntry = vi.fn();
    const user = userEvent.setup();
    renderTaskWindow(<StatusBar onLogEntry={onLogEntry} />);

    await user.click(await screen.findByRole("button", { name: /游戏已连接/ }));
    const resetButton = screen.getByRole("button", { name: "重置 ADB" });
    await user.click(resetButton);

    expect(onLogEntry).toHaveBeenCalledWith(`ADB 连接重置失败：${busy}`);
    expect(screen.getByRole("button", { name: /游戏已连接/ })).toBeVisible();
    expect(screen.getByText(serial)).toBeVisible();
    expect(resetButton).toBeEnabled();

    await user.click(resetButton);
    expect(reset).toHaveBeenCalledTimes(2);
  });

  it("logs a late reset result for its original device after selecting another device", async () => {
    const original = "android.local:5565";
    const local = "emulator-5554";
    const message = `ADB 连接已恢复：${original}`;
    let finishReset: (value: unknown) => void = () => {};
    const poll = vi.fn(() => ({ connected: true, deviceName: original }));
    vi.mocked(invoke).mockImplementation(async (command: string) => {
      if (command === "get_server") return "JP";
      if (command === "get_device_connection") return generalConnection;
      if (command === "check_device") return poll();
      if (command === "reset_adb_connection") {
        return new Promise((resolve) => { finishReset = resolve; });
      }
      if (command === "refresh_devices") {
        return [{ serial: local, description: "", previewPath: "/tmp/emulator.png", selected: false }];
      }
      if (command === "select_device") return { connected: true, deviceName: local };
      return null;
    });
    const onLogEntry = vi.fn();
    const user = userEvent.setup();
    renderTaskWindow(<StatusBar onLogEntry={onLogEntry} />);

    await user.click(await screen.findByRole("button", { name: /游戏已连接/ }));
    await user.click(screen.getByRole("button", { name: "重置 ADB" }));
    expect(screen.getByRole("button", { name: "重置中…" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "选择设备" }));
    await user.click(await screen.findByRole("button", { name: new RegExp(local) }));

    const pollsBeforeCompletion = poll.mock.calls.length;
    await act(async () => finishReset({ serial: original, ok: true, message }));
    expect(onLogEntry).toHaveBeenCalledWith(message);
    expect(poll).toHaveBeenCalledTimes(pollsBeforeCompletion);
    if (!screen.queryByText(local)) {
      await user.click(screen.getByRole("button", { name: /游戏已连接/ }));
    }
    expect(screen.getByText(local)).toBeVisible();
    expect(screen.getByRole("button", { name: "重置 ADB" })).toBeEnabled();
  });

  it("opens the device selection dialog with a loading state before showing previews", async () => {
    let resolveDevices: (value: unknown) => void = () => {};
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      if (cmd === "refresh_devices") {
        return new Promise((resolve) => {
          resolveDevices = resolve;
        });
      }
      return null;
    });
    const user = userEvent.setup();
    renderTaskWindow(<StatusBar />);

    await user.click(screen.getByRole("button", { name: /游戏未连接/ }));
    await user.click(screen.getByRole("button", { name: "选择设备" }));

    expect(screen.getByText("正在读取现有 ADB 设备…")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("refresh_devices", { expectedRevision: 0 });

    act(() => {
      resolveDevices([
        {
          serial: "127.0.0.1:5555",
          description: "product:bluestacks",
          previewPath: "/tmp/device.png",
          selected: true,
          selectedMumu: true,
        },
      ]);
    });

    expect(await screen.findByText("127.0.0.1:5555")).toBeInTheDocument();
    expect(screen.getByText("已自动选择：127.0.0.1:5555")).toBeInTheDocument();
    expect(screen.getByText("所选 MuMu 设备")).toBeInTheDocument();
  });

  it("selects an adb device without letting an older poll overwrite its status", async () => {
    let resolvePoll: (value: unknown) => void = () => {};
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") {
        return new Promise((resolve) => { resolvePoll = resolve; });
      }
      if (cmd === "refresh_devices") {
        return [
          {
            serial: "emulator-5554",
            description: "model:Pixel",
            previewPath: "/tmp/emulator.png",
            selected: false,
            selectedMumu: false,
          },
        ];
      }
      if (cmd === "select_device") {
        const serial = typeof args === "object" && args != null && "serial" in args
          ? (args as { serial: string }).serial
          : null;
        return { connected: true, deviceName: serial };
      }
      return null;
    });
    const user = userEvent.setup();
    renderTaskWindow(<StatusBar />);

    await user.click(screen.getByRole("button", { name: /游戏未连接/ }));
    await user.click(screen.getByRole("button", { name: "选择设备" }));
    await user.click(await screen.findByRole("button", { name: /emulator-5554/ }));
    expect(screen.queryByText("所选 MuMu 设备")).not.toBeInTheDocument();

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("select_device", { expectedRevision: 0, serial: "emulator-5554" });
    });
    expect(await screen.findByText("游戏已连接")).toBeInTheDocument();
    await act(async () => { resolvePoll({ connected: false, deviceName: null }); });
    expect(screen.getByRole("button", { name: "游戏已连接" })).toBeInTheDocument();
  });

  it("offers one rescan action after an ADB scan fails and after an empty result", async () => {
    let scans = 0;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      if (cmd === "refresh_devices") {
        if (++scans === 1) throw new Error("设备扫描失败");
        return [];
      }
      return null;
    });
    const user = userEvent.setup();
    renderTaskWindow(<StatusBar />);

    await user.click(screen.getByRole("button", { name: /游戏未连接/ }));
    await user.click(screen.getByRole("button", { name: "选择设备" }));

    expect(await screen.findByText(/设备扫描失败/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "重新扫描" }));
    expect(await screen.findByText("未检测到可用 ADB 设备")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "重新扫描" })).toBeEnabled();
  });

  it("rescans an empty list without running a connection check", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      if (cmd === "refresh_devices") return [];
      return null;
    });
    const user = userEvent.setup();
    renderTaskWindow(<StatusBar />);

    await user.click(screen.getByRole("button", { name: /游戏未连接/ }));
    await user.click(screen.getByRole("button", { name: "选择设备" }));
    await screen.findByText("未检测到可用 ADB 设备");

    const scanCalls = () => vi.mocked(invoke).mock.calls
      .filter(([command]) => command === "refresh_devices");
    const pollCount = vi.mocked(invoke).mock.calls
      .filter(([command]) => command === "check_device").length;
    expect(scanCalls()).toEqual([["refresh_devices", { expectedRevision: 0 }]]);

    await user.click(screen.getByRole("button", { name: "重新扫描" }));

    await screen.findByText("未检测到可用 ADB 设备");
    expect(scanCalls()).toEqual([
      ["refresh_devices", { expectedRevision: 0 }],
      ["refresh_devices", { expectedRevision: 0 }],
    ]);
    expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "check_device"))
      .toHaveLength(pollCount);
  });

  it.each(["127.0.0.1", "192.168.1.42"])("adds %s with a custom port and displays the connected device", async (host) => {
    const serial = `${host}:5565`;
    let added = false;
    vi.mocked(invoke).mockImplementation(async (cmd: string, args) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      if (cmd === "connect_adb_device") {
        expect(args).toEqual({ host, port: "5565" });
        added = true;
        return serial;
      }
      if (cmd === "refresh_devices") {
        if (!added) return [];
        expect(args).toEqual({ expectedRevision: 0 });
        return [{ serial, description: "", previewPath: "/tmp/adb-preview.png", selected: false }];
      }
      return null;
    });
    const user = userEvent.setup();
    renderTaskWindow(<StatusBar />);

    await user.click(screen.getByRole("button", { name: /游戏未连接/ }));
    await user.click(screen.getByRole("button", { name: "选择设备" }));
    await screen.findByText("未检测到可用 ADB 设备");
    await user.click(screen.getByRole("button", { name: "手动添加" }));

    const addressInput = await screen.findByRole("textbox", { name: "地址" });
    expect(addressInput).toHaveValue("127.0.0.1");
    if (host !== "127.0.0.1") {
      await user.clear(addressInput);
      await user.type(addressInput, host);
    }
    const portInput = screen.getByRole("textbox", { name: "端口" });
    expect(portInput).toHaveValue("5555");
    await user.clear(portInput);
    await user.type(portInput, "5565");
    await user.click(screen.getByRole("button", { name: "添加" }));

    expect(await screen.findByRole("button", { name: new RegExp(serial) })).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "手动添加 ADB 设备" })).not.toBeInTheDocument();
  });

  it("shows a manual ADB connection error and allows retrying", async () => {
    const serial = "127.0.0.1:5555";
    let attempts = 0;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      if (cmd === "connect_adb_device") {
        attempts += 1;
        if (attempts === 1) throw new Error("Connection refused");
        return serial;
      }
      if (cmd === "refresh_devices") {
        return attempts < 2 ? [] : [{ serial, description: "", previewPath: "/tmp/adb-preview.png", selected: false }];
      }
      return null;
    });
    const user = userEvent.setup();
    renderTaskWindow(<StatusBar />);

    await user.click(screen.getByRole("button", { name: /游戏未连接/ }));
    await user.click(screen.getByRole("button", { name: "选择设备" }));
    await user.click(await screen.findByRole("button", { name: "手动添加" }));
    await user.click(screen.getByRole("button", { name: "添加" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Connection refused");
    expect(screen.getByRole("textbox", { name: "端口" })).toHaveValue("5555");
    await user.click(screen.getByRole("button", { name: "添加" }));
    expect(await screen.findByRole("button", { name: /127\.0\.0\.1:5555/ })).toBeInTheDocument();
  });

  it("keeps the device chooser closed after a dismissed connection succeeds", async () => {
    let resolveConnection: (serial: string) => void = () => {};
    const connection = new Promise<string>((resolve) => { resolveConnection = resolve; });
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      if (cmd === "connect_adb_device") return connection;
      if (cmd === "refresh_devices") return [];
      return null;
    });
    const user = userEvent.setup();
    renderTaskWindow(<StatusBar />);

    await user.click(screen.getByRole("button", { name: /游戏未连接/ }));
    await user.click(screen.getByRole("button", { name: "选择设备" }));
    await user.click(await screen.findByRole("button", { name: "手动添加" }));
    await user.click(screen.getByRole("button", { name: "添加" }));
    await user.click(screen.getByRole("button", { name: "关闭" }));
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "选择 ADB 设备" })).not.toBeInTheDocument();

    await act(async () => { resolveConnection("127.0.0.1:5555"); });
    expect(screen.queryByRole("dialog", { name: "选择 ADB 设备" })).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "手动添加 ADB 设备" })).not.toBeInTheDocument();
  });

  it("hides debug-level entries by default and reveals them via the toggle", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      return null;
    });
    const user = userEvent.setup();
    renderTaskWindow(
      <StatusBar
        operationLogs={[
          { time: "12:34:56", message: "用户可见消息", level: "info" },
          { time: "12:34:57", message: "调试诊断输出", level: "debug" },
        ]}
        operationLogOpen
      />
    );

    // Info entry is always visible; debug entry hidden by default.
    expect(screen.getByText("用户可见消息")).toBeInTheDocument();
    expect(screen.queryByText("调试诊断输出")).not.toBeInTheDocument();

    expect(screen.getByRole("button", { name: "操作日志" })).toBeInTheDocument();

    // Flip the toggle: the debug entry should now appear.
    await user.click(screen.getByRole("checkbox", { name: /显示调试/ }));
    expect(screen.getByText("调试诊断输出")).toBeInTheDocument();
  });

  it("shows local debug entries only after enabling debug logs in dev builds", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      return null;
    });
    const user = userEvent.setup();
    renderTaskWindow(
      <StatusBar
        operationLogs={[
          { time: "12:34:56", message: "用户可见消息", level: "info" },
          { time: "12:34:57", message: "本地滚动诊断", level: "localDebug" },
        ]}
        operationLogOpen
      />
    );

    expect(screen.getByText("用户可见消息")).toBeInTheDocument();
    expect(screen.queryByText("本地滚动诊断")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "操作日志" })).toBeInTheDocument();

    await user.click(screen.getByRole("checkbox", { name: /显示调试/ }));
    expect(screen.getByText("本地滚动诊断")).toBeInTheDocument();
  });

  it("shows the update action in the status bar when an update is available", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_server") return "JP";
      if (cmd === "get_use_bluestack") return false;
      if (cmd === "get_device_connection") return generalConnection;
      if (cmd === "check_device") return { connected: false, deviceName: null };
      return null;
    });
    const onInstallUpdate = vi.fn();
    const user = userEvent.setup();
    renderTaskWindow(
      <StatusBar
        operationLogOpen
        availableUpdate={{ version: "2.0.0", currentVersion: "1.0.0" }}
        onInstallUpdate={onInstallUpdate}
      />
    );

    await user.click(screen.getByRole("button", { name: "更新" }));

    expect(onInstallUpdate).toHaveBeenCalledTimes(1);
  });
});

it("uses native polling and instance selection without exposing Android controls", async () => {
  vi.mocked(listen).mockImplementation(async () => () => {});
  vi.mocked(invoke).mockImplementation(async command => {
    if (command === "get_device_connection") return nativeConnection;
    if (command === "check_device") return { connected: true, deviceName: "MuMu #0" };
    if (command === "refresh_devices") return [{ serial: "1", description: "测试实例 · 未启动", previewPath: "" }];
    if (command === "select_device") return { connected: false, deviceName: "测试实例 #1 · 未启动" };
    return null;
  });
  const user = userEvent.setup();
  renderTaskWindow(<StatusBar />);
  await user.click(await screen.findByRole("button", { name: /MuMu · 实例 #0/ }));
  expect(screen.queryByText("重置 ADB")).toBeNull();
  expect(screen.getByText("发现安装目录")).toBeVisible();
  await user.click(screen.getByText("选择设备"));
  expect(screen.queryByText("手动添加")).toBeNull();
  await user.click(await screen.findByRole("button", { name: /测试实例/ }));
  expect(invoke).toHaveBeenCalledWith("select_device", { serial: "1", expectedRevision: 1 });
  expect(vi.mocked(invoke).mock.calls.some(([cmd]) => cmd.includes("adb"))).toBe(false);
});

it("switches the popover and the next status query to the selected backend", async () => {
  vi.mocked(listen).mockImplementation(async () => () => {});
  let current = generalConnection;
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === "get_device_connection") return current;
    if (command === "set_device_backend") {
      expect(args).toMatchObject({ backend: "mumu", expectedRevision: 0 });
      current = nativeConnection;
      return current;
    }
    if (command === "check_device") return { connected: true, deviceName: current.backend };
    return null;
  });
  const user = userEvent.setup();
  renderTaskWindow(<StatusBar />);
  await user.click(await screen.findByRole("button", { name: /游戏已连接/ }));
  expect(screen.getByText("重置 ADB")).toBeVisible();
  await user.click(screen.getByRole("radio", { name: "MuMu" }));
  expect(await screen.findByRole("button", { name: /MuMu · 实例 #0/ })).toBeVisible();
  expect(screen.queryByText("重置 ADB")).toBeNull();
  expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "check_device")).toHaveLength(2);
});
