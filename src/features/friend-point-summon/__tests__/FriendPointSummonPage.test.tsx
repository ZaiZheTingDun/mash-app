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

  function click(name: string) {
    fireEvent.click(screen.getByRole("button", { name }));
  }

  it("defaults to three batches with both automatic cleanup actions off", () => {
    const onBack = vi.fn();
    renderTaskWindow(<FriendPointSummonPage onBack={onBack} />);

    expect(screen.getByRole("heading", { name: "友情点召唤", level: 1 })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "指定批次" })).toBeChecked();
    expect(screen.getByLabelText("召唤批次")).toHaveValue("3");
    expect(screen.getByText("共 300 次")).toBeInTheDocument();
    expect(screen.getAllByText("停止召唤")).toHaveLength(2);
    expect(screen.getByRole("note")).toHaveTextContent("目标友情池");

    fireEvent.click(screen.getByRole("button", { name: "返回" }));
    expect(onBack).toHaveBeenCalledOnce();
  });

  it("starts and stops the friendship point automation", async () => {
    const onAutomationStart = vi.fn();
    renderTaskWindow(<FriendPointSummonPage onBack={vi.fn()} onAutomationStart={onAutomationStart} />);

    fireEvent.click(screen.getByRole("button", { name: "开始召唤" }));
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("start_friend_point_summon_automation", {
        options: { cleanupOnly: false, batchLimit: 3, sellServants: false, emberStars: [], craftMode: null },
      });
    });
    expect(onAutomationStart).toHaveBeenCalledOnce();
    expect(screen.queryByRole("button", { name: "开始召唤" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "返回" })).toBeDisabled();
    expect(screen.getByRole("status")).toHaveTextContent("当前页面：正在识别…");

    fireEvent.click(screen.getByRole("button", { name: "停止召唤" }));
    expect(invoke).toHaveBeenCalledWith("stop_friend_point_summon_automation");
  });

  it("never starts an unlimited task from malformed or out-of-range batches", () => {
    const onAutomationStart = vi.fn();
    renderTaskWindow(<FriendPointSummonPage onBack={vi.fn()} onAutomationStart={onAutomationStart} />);
    const input = screen.getByLabelText("召唤批次");
    const start = screen.getByRole("button", { name: "开始召唤" });
    for (const value of ["", "2e", "-", "3e-", "0", "1.5", "4294967296"]) {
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

  it("requires an explicit continuous plan for an unlimited run", () => {
    renderTaskWindow(<FriendPointSummonPage onBack={vi.fn()} />);
    fireEvent.change(screen.getByLabelText("召唤批次"), { target: { value: "" } });
    fireEvent.click(screen.getByRole("radio", { name: "持续召唤" }));
    expect(screen.queryByLabelText("召唤批次")).toBeNull();
    expect(screen.getByText("不限批次")).toBeInTheDocument();
    click("开始召唤");
    expect(invoke).toHaveBeenCalledWith("start_friend_point_summon_automation", {
      options: expect.objectContaining({ cleanupOnly: false, batchLimit: null }),
    });
  });

  it.each(["light", "dark"] as const)("applies only confirmed capacity options in %s mode", appearance => {
    renderTaskWindow(<Theme appearance={appearance}><FriendPointSummonPage onBack={vi.fn()} /></Theme>);
    click("从者仓满时");
    fireEvent.click(screen.getByLabelText("出售从者"));
    click("取消");
    click("从者仓满时");
    expect(screen.getByLabelText("出售从者")).not.toBeChecked();
    fireEvent.click(screen.getByLabelText("出售 4 星狗粮"));
    click("确定");
    expect(screen.getByText(/★4 狗粮 · 出售后无法撤回/)).toBeInTheDocument();
    click("礼装仓满时");
    fireEvent.click(screen.getByRole("radio", { name: "制作丸子 · 快速策略" }));
    click("确定");
    click("开始召唤");
    expect(invoke).toHaveBeenCalledWith("start_friend_point_summon_automation", {
      options: { cleanupOnly: false, batchLimit: 3, sellServants: false, emberStars: [4], craftMode: "fast" },
    });
    expect(screen.getByText("自动变还 · ★4 狗粮")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "单独清理" })).toBeNull();
  });

  it("does not enable automatic sales after configuring a standalone sale", () => {
    renderTaskWindow(<FriendPointSummonPage onBack={vi.fn()} />);
    click("单独清理");
    click("灵基变还");
    fireEvent.click(screen.getByLabelText("出售从者"));
    fireEvent.click(screen.getByLabelText("出售 5 星狗粮"));
    click("确定");
    click("返回");
    click("开始召唤");
    expect(invoke).toHaveBeenCalledWith("start_friend_point_summon_automation", {
      options: { cleanupOnly: false, batchLimit: 3, sellServants: false, emberStars: [], craftMode: null },
    });
  });

  it("isolates cleanup drafts, ignores the batch input and restores a running cleanup on remount", () => {
    const onBack = vi.fn();
    const page = <FriendPointSummonPage onBack={onBack} />;
    const view = renderTaskWindow(page);
    fireEvent.change(screen.getByLabelText("召唤批次"), { target: { value: "-" } });
    click("从者仓满时");
    fireEvent.click(screen.getByLabelText("出售 5 星狗粮"));
    click("确定");
    click("单独清理");
    expect(screen.getAllByText("不处理")).toHaveLength(2);
    click("开始清理");
    expect(screen.getByRole("alert")).toHaveTextContent("请选择至少一项清理操作");
    expect(invoke).not.toHaveBeenCalledWith("start_friend_point_summon_automation", expect.anything());
    click("灵基变还");
    fireEvent.click(screen.getByLabelText("出售从者"));
    click("确定");
    click("概念礼装强化");
    fireEvent.click(screen.getByRole("radio", { name: "制作丸子 · 节省 QP" }));
    click("确定");
    click("返回");
    expect(onBack).not.toHaveBeenCalled();
    expect(screen.getByText(/★5 狗粮/)).toBeInTheDocument();
    expect(screen.queryByText("制作丸子 · 节省 QP")).toBeNull();
    click("单独清理");
    click("开始清理");
    expect(invoke).toHaveBeenCalledWith("start_friend_point_summon_automation", {
      options: { cleanupOnly: true, batchLimit: null, sellServants: true, emberStars: [], craftMode: "qpEfficient" },
    });
    view.rerender(<div />);
    view.rerender(page);
    expect(screen.getByRole("main", { name: "库存清理" })).toBeInTheDocument();
    expect(screen.getByText("制作丸子 · 节省 QP")).toBeInTheDocument();
    expect(screen.queryByLabelText("召唤批次")).toBeNull();
    click("停止清理");
    expect(invoke).toHaveBeenCalledWith("stop_friend_point_summon_automation");
  });

  it("restores the start action and back navigation when startup fails", async () => {
    vi.mocked(invoke).mockRejectedValueOnce("设备未连接");
    const onLogEntry = vi.fn();
    renderTaskWindow(<FriendPointSummonPage onBack={vi.fn()} onLogEntry={onLogEntry} />);

    fireEvent.click(screen.getByRole("button", { name: "开始召唤" }));

    expect(await screen.findByRole("button", { name: "开始召唤" })).toBeEnabled();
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
    fireEvent.click(screen.getByRole("button", { name: "开始召唤" }));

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
    expect(within(progress).getAllByRole("definition").map((item) => item.textContent)).toEqual(["2 / 3批", "200次"]);
    expect(screen.getByRole("status")).toHaveTextContent("当前页面：召唤结果");
    expect(screen.getByText("完成第 2 批")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "礼装仓满时" })).toBeNull();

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
      expect(screen.getByRole("button", { name: "开始召唤" })).toBeEnabled();
    });
    expect(screen.getByRole("button", { name: "返回" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "停止召唤" })).not.toBeInTheDocument();

    expect(screen.getByText("上次召唤")).toBeInTheDocument();
    click("开始召唤");
    expect(screen.getAllByRole("definition").map(item => item.textContent)).toEqual(["0 / 3批", "0次"]);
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
    expect(await screen.findByRole("button", { name: "停止召唤" })).toBeEnabled();
    expect(screen.queryByRole("region", { name: "满仓处理" })).toBeNull();
    expect(screen.getAllByRole("definition").map(item => item.textContent)).toEqual(["—批", "—次"]);
    view.rerender(<div />);
    view.rerender(page);
    expect(await screen.findByRole("alert")).toHaveTextContent("窗口暂时无响应");
    expect(screen.getByRole("button", { name: "停止召唤" })).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "重新读取" }));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "停止召唤" }));
    expect(invoke).toHaveBeenCalledWith("stop_friend_point_summon_automation");
    expect(read).toHaveBeenCalledTimes(3);
  });
});
