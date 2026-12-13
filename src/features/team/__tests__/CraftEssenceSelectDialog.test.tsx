import { beforeEach, describe, it, expect, vi } from "vitest";
import { screen, fireEvent, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { CraftEssenceSelectDialog } from "../CraftEssenceSelectDialog";
import type { CraftEssence } from "../../../types/craftEssence";
import type { ComponentProps } from "react";
import { useCraftEssencePickerData } from "../useCraftEssencePickerData";

vi.mock("../useCraftEssencePickerData", () => ({ useCraftEssencePickerData: vi.fn() }));

beforeEach(() => {
  vi.mocked(useCraftEssencePickerData).mockImplementation((catalog) => ({
    craftEssences: catalog, recommendedIds: catalog.map((ce) => ce.id),
    bonusDetails: {}, emptyReason: null, loading: false, error: null,
  }));
});

const FIXTURE: CraftEssence[] = [
  { id: 1, rarity: 5, category: "normal", name: "Kaleidoscope" },
  { id: 2, rarity: 5, category: "normal", name: "Black Grail" },
  { id: 3, rarity: 4, category: "event", name: "The Imaginary Element" },
  { id: 4, rarity: 3, category: "bond", name: "Heaven's Feel" },
];

function setup(
  overrides?: Partial<ComponentProps<typeof CraftEssenceSelectDialog>>
) {
  const onSelect = overrides?.onSelect ?? vi.fn();
  const onOpenChange = overrides?.onOpenChange ?? vi.fn();
  const utils = renderWithTheme(
    <CraftEssenceSelectDialog
      open={overrides?.open ?? true}
      onOpenChange={onOpenChange}
      onSelect={onSelect}
      craftEssences={overrides?.craftEssences ?? FIXTURE}
      mlbRequired={overrides?.mlbRequired}
      onMlbRequiredChange={overrides?.onMlbRequiredChange}
      disabledIds={overrides?.disabledIds}
      grandBondOnly={overrides?.grandBondOnly}
      servantId={overrides?.servantId}
      onGrandBondCeModeChange={overrides?.onGrandBondCeModeChange}
    />
  );
  return { ...utils, onSelect, onOpenChange };
}

describe("CraftEssenceSelectDialog", () => {
  it("defaults to ordered recommendations, keeps all types accessible, and resets on close", async () => {
    vi.mocked(useCraftEssencePickerData).mockReturnValue({
      craftEssences: FIXTURE, recommendedIds: [3, 1], bonusDetails: {},
      emptyReason: null, loading: false, error: null,
    });
    const user = userEvent.setup();
    setup();
    const group = screen.getByRole("group", { name: "礼装类型筛选" });
    expect(within(group).getAllByRole("button").map((button) => button.textContent)).toEqual([
      "全部类型", "推荐", "常规", "魔力棱镜/进阶关卡礼装", "活动礼装", "活动报酬礼装",
    ]);
    expect(screen.getByRole("button", { name: "推荐" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "#3The Imaginary Element", "#1Kaleidoscope",
    ]);
    await user.click(screen.getByRole("button", { name: "全部类型" }));
    expect(screen.getByText("Heaven's Feel")).toBeInTheDocument();
    fireEvent.keyDown(screen.getByPlaceholderText("搜索礼装名称"), { key: "Escape" });
    expect(screen.getByRole("button", { name: "推荐" })).toHaveAttribute("aria-pressed", "true");
  });

  it("renders MLB details after the card and name, with full details on hover", async () => {
    vi.mocked(useCraftEssencePickerData).mockReturnValue({
      craftEssences: FIXTURE, recommendedIds: [1], bonusDetails: { 1: [
        { text: "+2", icons: [{ path: "/assets/icons/items/10.png", name: "武藏乌冬" }] },
        { text: "[兽科] 牵绊10%" },
      ] },
      emptyReason: null, loading: false, error: null,
    });
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_craft_essence_card_path" ? "/tmp/ces/1/card_ce.png" : null
    );
    const user = userEvent.setup();
    setup();
    const summary = screen.getByText("+2").closest(".ce-bonus-summary")!;
    const thumbnail = await waitFor(() => {
      const trigger = document.querySelector<HTMLElement>(".ce-card-thumbnail-trigger");
      expect(trigger).toBeInTheDocument();
      return trigger!;
    });
    expect(screen.getByRole("option")).toContainElement(thumbnail);
    expect(summary).not.toHaveTextContent("满破：");
    expect(summary.previousElementSibling).toHaveClass("ce-option-text");
    expect(summary.previousElementSibling?.previousElementSibling).toBe(thumbnail);
    expect(within(summary as HTMLElement).getAllByAltText("武藏乌冬")).toHaveLength(1);
    expect(screen.getByText("[兽科] 牵绊10%")).toBeInTheDocument();
    expect(screen.queryByText(/掉落获得数增加/)).not.toBeInTheDocument();
    await user.hover(summary);
    await waitFor(() => expect(screen.getAllByText("+2").length).toBeGreaterThan(1));
  });

  it("combines recommendations with search and rarity filters without duplicating entries", async () => {
    vi.mocked(useCraftEssencePickerData).mockReturnValue({
      craftEssences: FIXTURE, recommendedIds: [3, 1], bonusDetails: { 1: [{ text: "活动道具 +1" }, { text: "牵绊 +5%" }] },
      emptyReason: null, loading: false, error: null,
    });
    const user = userEvent.setup();
    setup();
    await user.click(screen.getByRole("button", { name: "★5" }));
    await user.type(screen.getByPlaceholderText("搜索礼装名称"), "kal");
    expect(screen.getAllByRole("option")).toHaveLength(1);
    expect(screen.getByText("Kaleidoscope")).toBeInTheDocument();
    expect(screen.getByText("活动道具 +1")).toBeInTheDocument();
    expect(screen.getByText("牵绊 +5%")).toBeInTheDocument();
  });

  it("bypasses recommendation and rarity filters for the servant's sole grand bond CE", () => {
    vi.mocked(useCraftEssencePickerData).mockReturnValue({
      craftEssences: [FIXTURE[3]], recommendedIds: [], bonusDetails: {},
      emptyReason: null, loading: false, error: null,
    });
    setup({ grandBondOnly: true, servantId: 2 });
    expect(screen.queryByRole("group", { name: "礼装类型筛选" })).not.toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "礼装星级筛选" })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.getByText("Heaven's Feel")).toBeInTheDocument();
    expect(useCraftEssencePickerData).toHaveBeenCalledWith(FIXTURE, true, 2);
  });

  it.each(["请先选择冠位从者", "未找到该从者的牵绊礼装数据"])("shows backend empty state: %s", (emptyReason) => {
    vi.mocked(useCraftEssencePickerData).mockReturnValue({
      craftEssences: [], recommendedIds: [], bonusDetails: {},
      emptyReason, loading: false, error: null,
    });
    setup({ grandBondOnly: true });
    expect(screen.getByText(emptyReason)).toBeInTheDocument();
    expect(screen.queryByRole("option")).not.toBeInTheDocument();
  });

  it("focuses the sole candidate and keeps keyboard actions in their own control", async () => {
    const user = userEvent.setup();
    vi.mocked(useCraftEssencePickerData).mockReturnValue({
      craftEssences: [FIXTURE[3]], recommendedIds: [], bonusDetails: {},
      emptyReason: null, loading: false, error: null,
    });
    const onMode = vi.fn();
    const { onSelect } = setup({ grandBondOnly: true, servantId: 2,
      onMlbRequiredChange: vi.fn(), onGrandBondCeModeChange: onMode });
    const choice = screen.getByRole("button", { name: /Heaven/ });
    expect(choice).toHaveFocus();
    await user.click(screen.getByLabelText("冠位牵绊礼装形态"));
    await user.keyboard("{End}{Enter}");
    expect(onMode).toHaveBeenCalledWith("bondNp");
    expect(onSelect).not.toHaveBeenCalled();
    choice.focus();
    await user.keyboard("{Enter}");
    expect(onSelect).toHaveBeenCalledExactlyOnceWith(FIXTURE[3]);
  });

  it("keeps the user's focus when a late bond result arrives without artwork", async () => {
    const real = await vi.importActual<typeof import("../useCraftEssencePickerData")>("../useCraftEssencePickerData");
    vi.mocked(useCraftEssencePickerData).mockImplementation(real.useCraftEssencePickerData);
    let resolve!: (value: unknown) => void;
    const pending = new Promise(done => { resolve = done; });
    vi.mocked(invoke).mockImplementation(async command =>
      command === "get_craft_essence_picker_data" ? pending : null);
    const { onSelect } = setup({ grandBondOnly: true, servantId: 2,
      onMlbRequiredChange: vi.fn(), onGrandBondCeModeChange: vi.fn() });
    expect(screen.getByRole("status")).toHaveTextContent("正在加载");
    const mode = screen.getByLabelText("冠位牵绊礼装形态");
    mode.focus();
    resolve({ craftEssences: [FIXTURE[3]], recommendedIds: [], bonusDetails: {} });
    expect(await screen.findByRole("button", { name: /Heaven/ })).toBeVisible();
    expect(mode).toHaveFocus();
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("loads the current server's sole bond result again after reopening", async () => {
    const real = await vi.importActual<typeof import("../useCraftEssencePickerData")>("../useCraftEssencePickerData");
    vi.mocked(useCraftEssencePickerData).mockImplementation(real.useCraftEssencePickerData);
    const names = { CN: "星之王冠", JP: "星の王冠" };
    let server: keyof typeof names = "CN";
    vi.mocked(invoke).mockImplementation(async command => command === "get_craft_essence_picker_data"
      ? { craftEssences: [{ ...FIXTURE[3], id: 191, name: names[server] }], recommendedIds: [], bonusDetails: {} }
      : null);
    const opts = { grandBondOnly: true, servantId: 2 };
    const first = setup(opts);
    expect(await screen.findByText(names.CN)).toBeVisible();
    first.unmount();
    server = "JP";
    const { onSelect } = setup({ ...opts, disabledIds: [191] });
    const row = await screen.findByRole("button", { name: /星の王冠/ });
    expect(row).toBeDisabled();
    expect(row).toHaveTextContent("已选择");
    expect(screen.queryByText(names.CN)).toBeNull();
    await userEvent.click(row);
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("still lets users search all types after a recommendation failure", async () => {
    vi.mocked(useCraftEssencePickerData).mockReturnValue({
      craftEssences: FIXTURE, recommendedIds: [], bonusDetails: {},
      emptyReason: null, loading: false, error: "目录读取失败",
    });
    setup();
    expect(screen.getByText(/目录读取失败/)).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "全部类型" }));
    expect(screen.getByText("4 张")).toBeVisible();
    expect(screen.getByText("Black Grail")).toBeVisible();
  });

  it("renders the dialog with the title and search field when open", () => {
    setup();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(screen.getByText("选择礼装")).toBeInTheDocument();
    expect(
      screen.getByPlaceholderText("搜索礼装名称")
    ).toBeInTheDocument();
  });

  it("filters CEs by case-insensitive substring match", async () => {
    const user = userEvent.setup();
    setup();

    // Initial render: every fixture row is visible (small list, no
    // virtualization elision).
    expect(screen.getByText("Kaleidoscope")).toBeInTheDocument();
    expect(screen.getByText("Black Grail")).toBeInTheDocument();

    const search = screen.getByPlaceholderText("搜索礼装名称");
    await user.type(search, "kal");

    expect(screen.getByText("Kaleidoscope")).toBeInTheDocument();
    expect(screen.queryByText("Black Grail")).not.toBeInTheDocument();
    expect(
      screen.queryByText("The Imaginary Element")
    ).not.toBeInTheDocument();
  });

  it("shows the resolved CE card art in its row", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_craft_essence_card_path") {
        const { craftEssenceId } = (args ?? {}) as { craftEssenceId?: number };
        return craftEssenceId === 1 ? "/tmp/ces/1/card_ce.png" : null;
      }
      return null;
    });
    setup();

    await waitFor(() => {
      const thumbnail = document.querySelector(".ce-card-thumbnail");
      expect(thumbnail).toHaveAttribute("src", "asset:///tmp/ces/1/card_ce.png");
    });
  });

  it("shows a full-size preview when hovering a CE card thumbnail", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_craft_essence_card_path") {
        const { craftEssenceId } = (args ?? {}) as { craftEssenceId?: number };
        return craftEssenceId === 1 ? "/tmp/ces/1/card_ce.png" : null;
      }
      return null;
    });
    setup();

    const thumbnail = await waitFor(() => {
      const image = document.querySelector(".ce-card-thumbnail");
      expect(image).toBeInstanceOf(HTMLImageElement);
      return image as HTMLImageElement;
    });
    await user.hover(thumbnail);

    expect(await screen.findByAltText("Kaleidoscope 卡面预览")).toHaveAttribute(
      "src",
      "asset:///tmp/ces/1/card_ce.png"
    );
  });

  it("filters by the supported category and rarity", async () => {
    const user = userEvent.setup();
    setup({
      craftEssences: [
        ...FIXTURE,
        {
          id: 5,
          rarity: 4,
          category: "manaExchange",
          name: "Mana Prism CE",
        },
        {
          id: 6,
          rarity: 4,
          category: "eventReward",
          name: "Event Reward CE",
        },
        { id: 7, rarity: 4, category: "other", name: "Chocolate CE" },
      ],
    });

    const categoryGroup = screen.getByRole("group", { name: "礼装类型筛选" });
    const rarityGroup = screen.getByRole("group", { name: "礼装星级筛选" });
    expect(within(categoryGroup).getAllByRole("button")).toHaveLength(6);
    expect(within(rarityGroup).getAllByRole("button")).toHaveLength(6);
    expect(
      within(categoryGroup).queryByRole("button", { name: "巧克力礼装" })
    ).not.toBeInTheDocument();

    await user.click(
      within(categoryGroup).getByRole("button", {
        name: "魔力棱镜/进阶关卡礼装",
      })
    );
    await user.click(within(rarityGroup).getByRole("button", { name: "★4" }));

    expect(screen.getByText("Mana Prism CE")).toBeInTheDocument();
    expect(screen.queryByText("Event Reward CE")).not.toBeInTheDocument();
    expect(screen.queryByText("Chocolate CE")).not.toBeInTheDocument();
  });

  it("matches translation aliases while displaying the fixed CE name", async () => {
    const user = userEvent.setup();
    setup({
      craftEssences: [
        {
          id: 2234,
          rarity: 5,
          category: "normal",
          name: "心愿之味",
          nameAliases: ["心意的滋味"],
        },
        {
          id: 2237,
          rarity: 5,
          category: "normal",
          name: "去往大海",
          nameAliases: ["向着大海"],
        },
      ],
    });

    const search = screen.getByPlaceholderText("搜索礼装名称");
    await user.type(search, "心意的滋味");

    expect(screen.getByText("心愿之味")).toBeInTheDocument();
    expect(screen.queryByText("心意的滋味")).not.toBeInTheDocument();
    expect(screen.queryByText("去往大海")).not.toBeInTheDocument();
  });

  it("shows the empty-state message when no CE matches the query", async () => {
    const user = userEvent.setup();
    setup();
    const search = screen.getByPlaceholderText("搜索礼装名称");
    await user.type(search, "zzzzzz-no-such-ce");

    expect(
      screen.getByText("未找到匹配的礼装")
    ).toBeInTheDocument();
  });

  it("selects a CE on click and closes the dialog", async () => {
    const user = userEvent.setup();
    const { onSelect, onOpenChange } = setup();

    await user.click(screen.getByText("Black Grail"));

    expect(onSelect).toHaveBeenCalledTimes(1);
    expect(onSelect).toHaveBeenCalledWith(
      expect.objectContaining({ id: 2, name: "Black Grail" })
    );
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("disables already selected CEs to prevent duplicates", async () => {
    const user = userEvent.setup();
    const { onSelect } = setup({ disabledIds: [1] });
    const option = screen.getByRole("option", { name: "#1 Kaleidoscope" });
    expect(option).toBeDisabled();
    await user.click(option);
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("selects via keyboard: ArrowDown + Enter picks the second row", async () => {
    const user = userEvent.setup();
    const { onSelect } = setup();

    const search = screen.getByPlaceholderText("搜索礼装名称");
    await user.click(search);
    await user.keyboard("{ArrowDown}{Enter}");

    expect(onSelect).toHaveBeenCalledTimes(1);
    // Initial activeIndex is 0 (Kaleidoscope); ArrowDown moves to index
    // 1 (Black Grail), Enter commits.
    expect(onSelect).toHaveBeenCalledWith(
      expect.objectContaining({ id: 2, name: "Black Grail" })
    );
  });

  it("ArrowUp at the top of the list stays on the first row", async () => {
    const user = userEvent.setup();
    const { onSelect } = setup();

    const search = screen.getByPlaceholderText("搜索礼装名称");
    await user.click(search);
    await user.keyboard("{ArrowUp}{Enter}");

    expect(onSelect).toHaveBeenCalledWith(
      expect.objectContaining({ id: 1, name: "Kaleidoscope" })
    );
  });

  it("Enter is a no-op when the filtered list is empty", async () => {
    const user = userEvent.setup();
    const { onSelect } = setup();

    const search = screen.getByPlaceholderText("搜索礼装名称");
    await user.type(search, "zzz-nothing-matches");
    await user.keyboard("{Enter}");

    expect(onSelect).not.toHaveBeenCalled();
  });

  it("virtualizes large lists: only mounts a window of rows, not all 500", () => {
    const big: CraftEssence[] = Array.from({ length: 500 }, (_, i) => ({
      id: i + 1,
      rarity: 5,
      category: "normal",
      name: `CE ${i + 1}`,
    }));
    setup({ craftEssences: big });

    const options = screen.queryAllByRole("option");
    // Only the viewport and overscan should be mounted.
    // rows mounted and definitely fewer than the full 500.
    expect(options.length).toBeGreaterThan(0);
    expect(options.length).toBeLessThan(100);

  });

  it("clears the search when the dialog is closed via onOpenChange", async () => {
    const user = userEvent.setup();
    const onOpenChange = vi.fn();
    const { rerender } = renderWithTheme(
      <CraftEssenceSelectDialog
        open={true}
        onOpenChange={onOpenChange}
        onSelect={vi.fn()}
        craftEssences={FIXTURE}
      />
    );

    const search = screen.getByPlaceholderText(
      "搜索礼装名称"
    ) as HTMLInputElement;
    await user.type(search, "kal");
    expect(search.value).toBe("kal");

    // Close by pressing Escape — Radix Dialog forwards this through the
    // controlled `onOpenChange`. Our handler clears the search input
    // for next open.
    fireEvent.keyDown(search, { key: "Escape", code: "Escape" });

    await waitFor(() => {
      expect(onOpenChange).toHaveBeenCalledWith(false);
    });

    // Reopen the dialog: the search input should now be empty again.
    rerender(
      <CraftEssenceSelectDialog
        open={true}
        onOpenChange={onOpenChange}
        onSelect={vi.fn()}
        craftEssences={FIXTURE}
      />
    );
    const reopened = screen.getByPlaceholderText(
      "搜索礼装名称"
    ) as HTMLInputElement;
    expect(reopened.value).toBe("");
  });
});
