import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Theme } from "@radix-ui/themes";
import { invoke } from "@tauri-apps/api/core";
import { listen, type Event } from "@tauri-apps/api/event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderTaskWindow } from "../../../test/renderTaskWindow";
import { FriendPointSummonPage } from "../FriendPointSummonPage";

describe("FriendPointSummonPage", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("shows the shared page header, summon details and initial progress", () => {
    const onBack = vi.fn();
    renderTaskWindow(<FriendPointSummonPage onBack={onBack} />);

    expect(screen.getByRole("heading", { name: "友情点召唤", level: 1 })).toBeInTheDocument();
    const mode = screen.getByRole("region", { name: "召唤方式" });
    expect(within(mode).getByText("100 次召唤")).toBeInTheDocument();
    expect(within(mode).getByText("仅支持国服")).toBeInTheDocument();
    const progress = screen.getByRole("region", { name: "召唤进度" });
    expect(within(progress).getByText("已完成批次")).toBeInTheDocument();
    expect(within(progress).getByText("累计召唤")).toBeInTheDocument();
    expect(within(progress).getAllByRole("definition").map((item) => item.textContent)).toEqual(["0批", "0次"]);
    expect(screen.getByRole("status")).toHaveTextContent("当前页面：等待启动");

    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(onBack).toHaveBeenCalledOnce();
  });

  it("starts and stops the friendship point automation", async () => {
    const onAutomationStart = vi.fn();
    renderTaskWindow(<FriendPointSummonPage onBack={vi.fn()} onAutomationStart={onAutomationStart} />);

    fireEvent.click(screen.getByRole("button", { name: "开始" }));
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("start_friend_point_summon_automation", {
        options: { cleanupOnly: false, batchLimit: null, sellServants: false, emberStars: [], craftMode: null },
      });
    });
    expect(onAutomationStart).toHaveBeenCalledOnce();
    expect(screen.queryByRole("button", { name: "开始" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "返回" })).toBeDisabled();
    expect(screen.getByRole("status")).toHaveTextContent("当前页面：正在识别…");

    fireEvent.click(screen.getByRole("button", { name: "停止" }));
    expect(invoke).toHaveBeenCalledWith("stop_friend_point_summon_automation");
  });

  it("never starts an unlimited task from malformed or out-of-range batches", () => {
    const onAutomationStart = vi.fn();
    renderTaskWindow(<FriendPointSummonPage onBack={vi.fn()} onAutomationStart={onAutomationStart} />);
    const input = screen.getByLabelText("召唤批次");
    const start = screen.getByRole("button", { name: "开始" });
    for (const value of ["2e", "-", "3e-", "0", "1.5", "4294967296"]) {
      fireEvent.change(input, { target: { value } });
      fireEvent.click(start);
      expect(input).toHaveValue(value);
      expect(input).toHaveAttribute("aria-invalid", "true");
      expect(screen.getByRole("alert")).toHaveTextContent("整数批次");
    }
    expect(onAutomationStart).not.toHaveBeenCalled();
    expect(invoke).not.toHaveBeenCalledWith("start_friend_point_summon_automation", expect.anything());
    fireEvent.change(input, { target: { value: "2" } });
    fireEvent.click(start);
    expect(invoke).toHaveBeenCalledWith("start_friend_point_summon_automation", {
      options: expect.objectContaining({ batchLimit: 2 }),
    });
  });

  it.each(["light", "dark"] as const)("submits only explicitly selected cleanup options in %s mode", (appearance) => {
    renderTaskWindow(<Theme appearance={appearance}><FriendPointSummonPage onBack={vi.fn()} /></Theme>);
    fireEvent.change(screen.getByLabelText("召唤批次"), { target: { value: "3" } });
    fireEvent.click(screen.getByLabelText("出售 4 星狗粮"));
    fireEvent.click(screen.getByLabelText("搓丸子"));
    expect(screen.getByText("连续制作至素材耗尽")).toBeInTheDocument();
    fireEvent.click(screen.getByText("快速策略"));
    fireEvent.click(screen.getByRole("button", { name: "开始" }));
    expect(invoke).toHaveBeenCalledWith("start_friend_point_summon_automation", {
      options: { cleanupOnly: false, batchLimit: 3, sellServants: false, emberStars: [4], craftMode: "fast" },
    });
    expect(screen.getByLabelText("出售从者")).toBeDisabled();
    expect(screen.getByLabelText("出售 4 星狗粮")).toBeDisabled();
  });

  it("runs cleanup alone without any summon count", () => {
    renderTaskWindow(<FriendPointSummonPage onBack={vi.fn()} />);
    fireEvent.click(screen.getByText("单独清理"));
    fireEvent.click(screen.getByLabelText("出售从者"));
    expect(screen.queryByLabelText("召唤批次")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "开始清理" }));
    expect(invoke).toHaveBeenCalledWith("start_friend_point_summon_automation", {
      options: { cleanupOnly: true, batchLimit: null, sellServants: true, emberStars: [], craftMode: null },
    });
  });

  it("restores the start action and back navigation when startup fails", async () => {
    vi.mocked(invoke).mockRejectedValueOnce("设备未连接");
    const onLogEntry = vi.fn();
    renderTaskWindow(<FriendPointSummonPage onBack={vi.fn()} onLogEntry={onLogEntry} />);

    fireEvent.click(screen.getByRole("button", { name: "开始" }));

    expect(await screen.findByRole("button", { name: "开始" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "返回" })).toBeEnabled();
    expect(onLogEntry).toHaveBeenCalledWith("启动失败: 设备未连接");
  });

  it("shows backend-owned progress and unlocks after completion", async () => {
    type Payload = {
      state: string;
      status: "running" | "finished";
      currentScreen: string;
      message: string;
      completedBatches: number;
      summonedCount: number;
    };
    let eventHandler: ((event: Event<Payload>) => void) | undefined;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "friend-point-summon-automation-status") {
        eventHandler = handler as typeof eventHandler;
      }
      return () => {};
    });

    renderTaskWindow(<FriendPointSummonPage onBack={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "开始" }));

    await waitFor(() => expect(eventHandler).toBeDefined());
    act(() => {
      eventHandler?.({
        event: "friend-point-summon-automation-status",
        id: 1,
        payload: {
          state: "Running",
          status: "running",
          currentScreen: "FriendPointSummonResult",
          message: "完成第 2 批",
          completedBatches: 2,
          summonedCount: 200,
        },
      });
    });

    const progress = screen.getByRole("region", { name: "召唤进度" });
    expect(within(progress).getAllByRole("definition").map((item) => item.textContent)).toEqual(["2批", "200次"]);
    expect(screen.getByRole("status")).toHaveTextContent("当前页面：召唤结果");
    expect(screen.getByText("完成第 2 批")).toBeInTheDocument();
    expect(screen.getByLabelText("搓丸子")).toBeDisabled();

    act(() => {
      eventHandler?.({
        event: "friend-point-summon-automation-status",
        id: 2,
        payload: {
          state: "Finished",
          status: "finished",
          currentScreen: "FriendPointSummonResult",
          message: "完成",
          completedBatches: 2,
          summonedCount: 200,
        },
      });
    });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "开始" })).toBeEnabled();
    });
    expect(screen.getByRole("button", { name: "返回" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "停止" })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "开始" }));
    expect(within(progress).getAllByRole("definition").map((item) => item.textContent)).toEqual(["0批", "0次"]);
  });

  it("displays unknown progress for a running snapshot and retains stop across a failed refresh", async () => {
    const read = vi.fn()
      .mockResolvedValueOnce({ status: "running" })
      .mockRejectedValueOnce("窗口暂时无响应")
      .mockResolvedValueOnce({ status: "running" });
    vi.mocked(invoke).mockImplementation(async (command) =>
      command === "get_friend_point_summon_automation_status" ? read() : null);
    const page = <FriendPointSummonPage onBack={vi.fn()} />;
    const view = renderTaskWindow(page);
    expect(await screen.findByRole("button", { name: "停止" })).toBeEnabled();
    expect(screen.getByLabelText("出售从者")).toBeDisabled();
    expect(screen.getByLabelText("出售 4 星狗粮")).toBeDisabled();
    expect(screen.getAllByRole("definition").map(item => item.textContent)).toEqual(["—批", "—次"]);
    view.rerender(<div />);
    view.rerender(page);
    expect(await screen.findByRole("alert")).toHaveTextContent("窗口暂时无响应");
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "重新读取" }));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "停止" }));
    expect(invoke).toHaveBeenCalledWith("stop_friend_point_summon_automation");
    expect(read).toHaveBeenCalledTimes(3);
  });
});
