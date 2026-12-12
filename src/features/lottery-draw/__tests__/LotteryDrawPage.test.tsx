import { invoke } from "@tauri-apps/api/core";
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { renderTaskWindow } from "../../../test/renderTaskWindow";
import type { LotteryDrawPosition } from "../../../types/lotteryDraw";
import { LotteryDrawPage } from "../LotteryDrawPage";

const SCREENSHOT = "data:image/png;base64,shot";

function setup(initialPosition: LotteryDrawPosition | null = null) {
  let savedPosition = initialPosition;
  const capture = vi.fn(async () => SCREENSHOT);
  const save = vi.fn(async (point: LotteryDrawPosition) => {
    savedPosition = point;
    return savedPosition;
  });
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    switch (command) {
      case "get_lottery_draw_status": return { status: "idle" };
      case "capture_lottery_draw_screen": return capture();
      case "get_lottery_draw_position": return savedPosition;
      case "save_lottery_draw_position":
        if (!args || !("point" in args)) throw new Error("Missing lottery draw position");
        return save(args.point as LotteryDrawPosition);
      default: return null;
    }
  });
  const user = userEvent.setup();
  renderTaskWindow(<LotteryDrawPage onBack={vi.fn()} />);
  return {
    user,
    capture,
    save,
    open: () => user.click(screen.getByRole("button", { name: "选择位置" })),
  };
}

async function gameImage() {
  const img = await screen.findByRole("img", { name: "游戏画面" });
  vi.spyOn(img, "getBoundingClientRect").mockReturnValue(new DOMRect(100, 200, 400, 225));
  return img;
}

describe("LotteryDrawPage position selection", () => {
  it("keeps directly starting available before taking a screenshot", async () => {
    const { user, capture } = setup();
    await screen.findByText("等待启动");
    const start = screen.getByRole("button", { name: "开始抽取" });
    const selection = screen.getByRole("button", { name: "选择位置" });
    expect(selection.nextElementSibling).toBe(start);
    await user.click(start);
    expect(invoke).toHaveBeenCalledWith("start_lottery_draw");
    expect(capture).not.toHaveBeenCalled();
  });

  it("maps a click on the rendered image, then shows the saved point when reopened", async () => {
    const { open, save } = setup();
    await open();
    const img = await gameImage();
    fireEvent.click(screen.getByRole("dialog"), { clientX: 50, clientY: 215 });
    expect(save).not.toHaveBeenCalled();
    fireEvent.click(img, { clientX: 300, clientY: 350 });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(save).toHaveBeenCalledExactlyOnceWith({ x: 0.5, y: 2 / 3 });
    expect(invoke).not.toHaveBeenCalledWith("start_lottery_draw");

    await open();
    expect(await screen.findByRole("img", { name: "已保存的位置" })).toHaveStyle({ left: "50%" });
    fireEvent.click(await gameImage(), { clientX: 400, clientY: 245 });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(save).toHaveBeenLastCalledWith({ x: 0.75, y: 0.2 });
  });

  it("discards a late capture after cancelling without changing the saved point", async () => {
    const { open, user, capture, save } = setup({ x: 0.25, y: 0.5 });
    let resolveCapture!: (value: string) => void;
    capture.mockImplementationOnce(() => new Promise((resolve) => { resolveCapture = resolve; }));
    await open();
    expect(screen.getByText("正在读取游戏画面…")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "取消" }));
    await open();
    const currentImage = await gameImage();
    await act(async () => resolveCapture("data:image/png;base64,older"));

    expect(currentImage).toHaveAttribute("src", SCREENSHOT);
    expect(screen.getByRole("img", { name: "已保存的位置" })).toHaveStyle({ left: "25%" });
    expect(save).not.toHaveBeenCalled();
  });

  it("lets a user retry both a failed screenshot and a failed save", async () => {
    const { open, user, capture, save } = setup({ x: 0.25, y: 0.5 });
    capture.mockRejectedValueOnce("设备未连接");
    save.mockRejectedValueOnce("写入失败");
    await open();

    expect(await screen.findByRole("alert")).toHaveTextContent("设备未连接");
    await user.click(screen.getByRole("button", { name: "重新截图" }));
    fireEvent.click(await gameImage(), { clientX: 400, clientY: 245 });
    expect(await screen.findByRole("alert")).toHaveTextContent("写入失败");
    expect(screen.getByRole("img", { name: "已保存的位置" })).toHaveStyle({ left: "25%" });

    await user.click(screen.getByRole("button", { name: "重试保存" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(save).toHaveBeenCalledTimes(2);
    expect(save).toHaveBeenLastCalledWith({ x: 0.75, y: 0.2 });
  });
});
