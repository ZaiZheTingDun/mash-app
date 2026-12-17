import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { renderWithTheme } from "../../../test/renderWithTheme";
import type { MysticCode } from "../../../types/mysticCode";
import { HomePage } from "../HomePage";

const codes: MysticCode[] = [470, 20].map((id) => ({
  id,
  name: `御主 ${id}`,
  itemMalePath: null,
  itemFemalePath: null,
  masterFigureMalePath: `/assets/mystic-codes/${id}/master-figure-male.png`,
  masterFigureFemalePath: `/assets/mystic-codes/${id}/master-figure-female.png`,
  masterFaceMalePath: `/assets/mystic-codes/${id}/master-face-male.png`,
  masterFaceFemalePath: `/assets/mystic-codes/${id}/master-face-female.png`,
  skills: [],
}));

function renderHome(overrides: Partial<React.ComponentProps<typeof HomePage>> = {}) {
  const onSelectFigure = vi.fn(async () => {});
  renderWithTheme(
    <HomePage
      mysticCodes={codes}
      figureId={470}
      gender="female"
      showSummon
      showEnhancement
      showRankUpQuest
      showInterlude
      showAutoBattle
      onSelectFigure={onSelectFigure}
      onOpenTeam={vi.fn()}
      onOpenSummon={vi.fn()}
      onOpenPacketCapture={vi.fn()}
      onOpenLotteryDraw={vi.fn()}
      onOpenCraftEssenceEnhancement={vi.fn()}
      onOpenRankUpQuest={vi.fn()}
      onOpenInterlude={vi.fn()}
      onOpenServantEnhancement={vi.fn()}
      onOpenAutoBattle={vi.fn()}
      {...overrides}
    />,
  );
  return onSelectFigure;
}

describe("HomePage", () => {
  it("routes each task card to its existing action", async () => {
    const onOpenTeam = vi.fn();
    const onOpenCraftEssenceEnhancement = vi.fn();
    const onOpenRankUpQuest = vi.fn();
    const onOpenServantEnhancement = vi.fn();
    const onOpenAutoBattle = vi.fn();
    renderHome({
      onOpenTeam,
      onOpenCraftEssenceEnhancement,
      onOpenRankUpQuest,
      onOpenServantEnhancement,
      onOpenAutoBattle,
    });
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "强化" }));
    expect(onOpenCraftEssenceEnhancement).toHaveBeenCalledOnce();
    await user.click(screen.getByRole("button", { name: "从者强化" }));
    expect(onOpenServantEnhancement).toHaveBeenCalledOnce();
    await user.click(screen.getByRole("button", { name: "战斗" }));
    await user.click(screen.getByRole("button", { name: "编队/开始" }));
    expect(onOpenTeam).toHaveBeenCalledOnce();
    await user.click(screen.getByRole("button", { name: "强化任务" }));
    expect(onOpenRankUpQuest).toHaveBeenCalledOnce();
    await user.click(screen.getByRole("button", { name: "自动战斗" }));
    expect(onOpenAutoBattle).toHaveBeenCalledOnce();
  });

  it("opens the benchmark page from the top-right test button", async () => {
    const onOpenBench = vi.fn();
    renderHome({ onOpenBench });
    await userEvent.setup().click(screen.getByRole("button", { name: "测试" }));
    expect(onOpenBench).toHaveBeenCalledOnce();
  });

  it("hides the test entry when the feature toggle is off", () => {
    renderHome();
    expect(screen.queryByRole("button", { name: "测试" })).not.toBeInTheDocument();
  });

  it("keeps disabled feature entries hidden in both menus", async () => {
    renderHome({
      showSummon: false,
      showEnhancement: false,
      showRankUpQuest: false,
      showAutoBattle: false,
    });
    expect(screen.queryByRole("button", { name: "强化" })).not.toBeInTheDocument();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "工具" }));
    expect(screen.queryByRole("button", { name: "友情点召唤" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "奖池抽取" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "返回" }));
    await user.click(screen.getByRole("button", { name: "战斗" }));
    expect(screen.getByRole("button", { name: "编队/开始" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "强化任务" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "自动战斗" })).not.toBeInTheDocument();
  });

  it("shows the tools description and routes its three entries in order", async () => {
    const onOpenSummon = vi.fn();
    const onOpenPacketCapture = vi.fn();
    const onOpenLotteryDraw = vi.fn();
    renderHome({ onOpenSummon, onOpenPacketCapture, onOpenLotteryDraw });
    const user = userEvent.setup();
    const tools = screen.getByRole("button", { name: "工具" });
    expect(tools).toHaveTextContent("友情点召唤、数据抓取与无限池");
    await user.click(tools);
    const menu = within(screen.getByRole("navigation", { name: "工具菜单" }));
    const entries = menu.getAllByRole("button").slice(1);
    expect(entries.map((entry) => entry.getAttribute("aria-label"))).toEqual([
      "友情点召唤", "数据抓取", "奖池抽取",
    ]);
    await user.click(entries[0]);
    await user.click(entries[1]);
    await user.click(entries[2]);
    expect(onOpenSummon).toHaveBeenCalledOnce();
    expect(onOpenPacketCapture).toHaveBeenCalledOnce();
    expect(onOpenLotteryDraw).toHaveBeenCalledOnce();
    await user.click(menu.getByRole("button", { name: "返回" }));
    expect(screen.getByRole("navigation", { name: "主页菜单" })).toBeInTheDocument();
  });

  it("returns from the battle menu with an icon-only heading button", async () => {
    renderHome();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "战斗" }));
    expect(screen.getByRole("heading", { name: "战斗" })).toBeInTheDocument();
    const back = screen.getByRole("button", { name: "返回" });
    expect(back).not.toHaveTextContent("返回");
    await user.click(back);
    expect(screen.getByRole("heading", { name: "选择任务" })).toBeInTheDocument();
  });

  it("opens the resource figure picker on right click and saves a separate selection", async () => {
    const onSelectFigure = renderHome();
    const figure = screen.getByRole("img", { name: "御主 470" });
    await userEvent.setup().click(figure);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    fireEvent.contextMenu(figure);
    expect(screen.getByText("只更换主页立绘，不影响队伍的御主礼装。")).toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("button", { name: "御主 20" }));
    await waitFor(() => expect(onSelectFigure).toHaveBeenCalledWith(20));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("ignores right clicks on transparent parts of the figure image", () => {
    const getContext = vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
      drawImage: vi.fn(),
      getImageData: () => ({
        width: 2,
        height: 2,
        data: new Uint8ClampedArray([0, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
      }),
    } as unknown as CanvasRenderingContext2D);
    try {
      renderHome();
      const figure = screen.getByRole("img", { name: "御主 470" });
      Object.defineProperties(figure, {
        naturalWidth: { value: 2 },
        naturalHeight: { value: 2 },
      });
      vi.spyOn(figure, "getBoundingClientRect").mockReturnValue({
        left: 0, top: 0, width: 20, height: 20,
      } as DOMRect);
      fireEvent.load(figure);
      expect(figure).toHaveStyle({ clipPath: "inset(0% 50% 50% 0%)" });
      // 透明留白只影响右键命中区域，不能额外移动 Figma 定位的图片。
      expect(figure.style.transform).toBe("");

      fireEvent.contextMenu(figure, { clientX: 15, clientY: 5 });
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
      fireEvent.contextMenu(figure, { clientX: 5, clientY: 5 });
      expect(screen.getByRole("dialog", { name: "更换御主立绘" })).toBeInTheDocument();
    } finally {
      getContext.mockRestore();
    }
  });

  it("uses the current display gender and keeps navigation available without assets", () => {
    renderHome({ mysticCodes: [], gender: "male" });
    expect(screen.getByText("未找到御主立绘，请更新资源包")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "战斗" })).toBeEnabled();
  });

  it("shows the matching male figure when the display gender is male", () => {
    renderHome({ gender: "male" });
    expect(screen.getByRole("img", { name: "御主 470" })).toHaveAttribute(
      "src",
      expect.stringContaining("master-figure-male.png"),
    );
  });
});
