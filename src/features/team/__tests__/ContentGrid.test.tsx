import { describe, it, expect, vi } from "vitest";
import { act, fireEvent, screen, within } from "@testing-library/react";
import { Theme } from "@radix-ui/themes";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { mockServantSearch } from "../../../test/mockServantSearch";
import { invokeDevMock } from "../../../devMock";
import { editPreviewProject } from "../../../projectDevMock";
import { ProjectBar } from "../../projects/ProjectBar";
import { useProjects } from "../../projects/useProjects";
import { ContentGrid as ActualContentGrid, type SlotItem } from "../ContentGrid";
import type { ComponentProps } from "react";
import { createInitialProjectSlots } from "../projectSlots";
import type { Servant } from "../../../types/servant";
import type { CraftEssence } from "../../../types/craftEssence";
import type { GrandClassDefinition, Project } from "../../../types/project";
import { useCraftEssencePickerData } from "../useCraftEssencePickerData";

// jsdom has no layout. Give the two cards (or two individual CE slots)
// distinct bounds and exercise the real sensor, collision and drop handlers.
async function dragGrid(from: Element, to: Element) {
  for (const [index, node] of [from, to].entries()) {
    const target = node.matches(".formation-portrait-select")
      ? node.closest(".slot-drag-wrapper")! : node;
    vi.spyOn(target, "getBoundingClientRect").mockReturnValue(new DOMRect(100 * index, 10, 90, 50));
  }
  await userEvent.setup().pointer([
    { target: from, keys: "[MouseLeft>]", coords: { clientX: 30, clientY: 30 } },
    { target: from, coords: { clientX: 40, clientY: 30 } },
    { target: to, coords: { clientX: 130, clientY: 30 } },
    { target: to, keys: "[/MouseLeft]" },
  ]);
}

vi.mock("../useCraftEssencePickerData", () => ({
  useCraftEssencePickerData: vi.fn((catalog: CraftEssence[], grandBondOnly: boolean, servantId: number | null) => ({
    craftEssences: grandBondOnly ? servantId == null ? [] : catalog.slice(1, 2) : catalog,
    recommendedIds: catalog.map((ce) => ce.id),
    bonusDetails: {}, emptyReason: grandBondOnly && servantId == null ? "请先选择冠位从者" : null,
    loading: false, error: null,
  })),
}));

const GRAND_CLASS_DEFINITIONS: GrandClassDefinition[] = [
  { id: "saber", label: "剑阶冠位", servantClass: "Saber", roles: [], cardPriorityEnabled: true, autoOrderChangeRoles: [], validationMessage: "" },
  { id: "lancer", label: "枪阶冠位", servantClass: "Lancer", roles: [], cardPriorityEnabled: false, autoOrderChangeRoles: [], validationMessage: "" },
  { id: "berserker", label: "狂阶冠位", servantClass: "Berserker", roles: [], cardPriorityEnabled: true, autoOrderChangeRoles: [], validationMessage: "" },
];

type GridProps = ComponentProps<typeof ActualContentGrid>;

function ContentGrid(props: Omit<GridProps, "onUpdateOwnedGrandSlot"> & Partial<Pick<GridProps, "onUpdateOwnedGrandSlot">>) {
  return <ActualContentGrid onUpdateOwnedGrandSlot={vi.fn()} {...props} grandClassDefinitions={GRAND_CLASS_DEFINITIONS} />;
}

function buildSlots(): SlotItem[] {
  return createInitialProjectSlots().map((s) => ({
    id: s.id,
    type: s.type,
    servant: null,
    craftEssence: null,
  }));
}

const MASH: Servant = {
  id: 1,
  variantKey: "1",
  name_cn: "玛修",
  name_jp: "マシュ・キリエライト",
  name_en: "Mash Kyrielight",
  class: "Shielder",
  rarity: 4,
};

const MASH_VARIANT: Servant = {
  ...MASH,
  variantKey: "1:1",
  faceId: 800170,
  noblePhantasmName: "已然遥远的理想之城",
};

const ALTRIA_CASTER: Servant = {
  id: 284,
  variantKey: "284",
  name_cn: "阿尔托莉雅·卡斯特",
  name_jp: "アルトリア・キャスター",
  name_en: "Altria Caster",
  class: "Caster",
  rarity: 5,
};

const ALTRIA_SABER: Servant = {
  id: 2,
  variantKey: "2",
  name_cn: "阿尔托莉雅",
  name_jp: "アルトリア",
  name_en: "Altria",
  class: "Saber",
  rarity: 5,
};

const HERACLES: Servant = {
  id: 3,
  variantKey: "3",
  name_cn: "赫拉克勒斯",
  name_jp: "ヘラクレス",
  name_en: "Heracles",
  class: "Berserker",
  rarity: 4,
};

const SERVANTS: Servant[] = [MASH, ALTRIA_CASTER];
const GRAND_SERVANTS: Servant[] = [ALTRIA_CASTER, ALTRIA_SABER, HERACLES];

const CES: CraftEssence[] = [
  { id: 1, rarity: 5, category: "normal", name: "Kaleidoscope" },
  { id: 2, rarity: 5, category: "normal", name: "Black Grail" },
];

const PROJECT: Project = {
  apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
  id: "p1",
  name: "Test Project",
  supportServantId: null,
  slots: createInitialProjectSlots(),
  repeatMission: false,
};

describe("createInitialProjectSlots", () => {
  it("returns six slots with the support pinned at index 2", () => {
    const slots = createInitialProjectSlots();
    expect(slots).toHaveLength(6);
    expect(slots.map((s) => s.id)).toEqual([
      "slot-0",
      "slot-1",
      "slot-2",
      "slot-3",
      "slot-4",
      "slot-5",
    ]);
    expect(slots[2].type).toBe("support");
    for (const s of slots) {
      expect(s.servantId).toBeNull();
      expect(s.servantVariantKey).toBeNull();
      expect(s.craftEssenceId).toBeNull();
      expect(s.craftEssenceIds).toEqual([]);
      expect(s.craftEssenceMultiSelect).toBe(false);
    }
  });
});

describe("ContentGrid", () => {
  it("keeps empty owned slots as one servant picker and exposes the support CE picker", () => {
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    // Empty owned slots use a single picker; support filters retain a CE picker.
    const placeholders = screen.getAllByLabelText("选择礼装");
    expect(placeholders).toHaveLength(1);

    // The 5 party servant slots show "选择从者"; the support slot shows
    // its dedicated "助战" affordance instead, so we expect 5 picks of
    // the party label.
    const servantPlaceholders = screen.getAllByText("选择从者");
    expect(servantPlaceholders).toHaveLength(5);
  });

  it("shows six numbered slots and renders filter requirements only for support", () => {
    const slots = buildSlots();
    slots[0] = { ...slots[0], servant: MASH, craftEssence: CES[0] };
    const { container } = renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={slots}
        onFormationChange={vi.fn()}
        activeProject={{ ...PROJECT, supportSkillLevelMins: [10, 8, null], supportAppendSkillLevelMins: [null, 5, null, null, 10] }}
        onUpdateActiveProject={vi.fn()}
      />
    );
    expect(screen.getByText("前排 · FRONTLINE")).toBeInTheDocument();
    expect(screen.getByText("后排 · BACKLINE")).toBeInTheDocument();
    expect(Array.from(container.querySelectorAll(".formation-slot-number"), item => item.textContent)).toEqual(["01", "02", "03", "04", "05", "06"]);
    const owned = screen.getByText("玛修").closest(".slot-card") as HTMLElement;
    expect(owned.querySelector(".formation-levels")).toBeNull();
    expect(screen.queryByLabelText("从者等级未记录")).not.toBeInTheDocument();
    expect(owned.querySelector(".servant-portrait .ce-overlay")).toBeNull();
    expect(owned.querySelector(".formation-card-details .ce-overlay")).not.toBeNull();
    expect(screen.getByLabelText("持有技能 1 至少 10 级")).toBeInTheDocument();
    expect(screen.getByLabelText("追加技能 5 至少 10 级")).toBeInTheDocument();
    const support = screen.getByLabelText("编辑助战筛选设置");
    expect(support.querySelectorAll(".formation-levels-skills .skill")).toHaveLength(3);
    expect(support.querySelectorAll(".formation-levels-append .append")).toHaveLength(5);
    expect(screen.getAllByLabelText("编辑助战筛选设置")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: "助战筛选设置" })).not.toBeInTheDocument();
  });

  it("opens the CE picker dialog when an empty CE plate is clicked", async () => {
    const user = userEvent.setup();
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    // Click the first empty CE plate (located via its aria-label).
    const placeholder = screen.getAllByLabelText("选择礼装")[0];
    await user.click(placeholder);

    const dialog = await screen.findByRole("dialog");
    expect(dialog).toBeInTheDocument();
    expect(within(dialog).getByText("选择礼装")).toBeInTheDocument();
  });

  it("falls back to the CE name in the scrim when the card art is missing", () => {
    // The setup mock returns null for `get_craft_essence_card_path`,
    // so a pinned CE renders the fallback scrim instead of an
    // `<img>` — the scrim shows the CE name as text.
    const slots = buildSlots();
    slots[0] = { ...slots[0], craftEssence: CES[0] };
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={slots}
        onFormationChange={vi.fn()}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    expect(screen.getByText("Kaleidoscope")).toBeInTheDocument();
    // Filled plate is labelled with the CE name (not "选择礼装").
    expect(screen.getByLabelText("礼装：Kaleidoscope")).toBeInTheDocument();
    // Five remaining CE slots still show the empty placeholder.
    expect(screen.getAllByLabelText("选择礼装")).toHaveLength(1);
    // Filled plates expose a clear button (Cross2Icon
    // `aria-label="清除礼装"`).
    expect(screen.getByLabelText("清除礼装")).toBeInTheDocument();
  });

  it("renders the CE card <img> when the resolver returns a path", async () => {
    // Override the default "no card on disk" stub so CE #1 resolves
    // to a real on-disk path. `convertFileSrc` (mocked to return
    // `asset://...`) wraps it for use as `<img src>`.
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_craft_essence_card_path") {
        const { craftEssenceId } = (args ?? {}) as { craftEssenceId?: number };
        return craftEssenceId === 1
          ? "/abs/src-tauri/assets/ces/1/card_ce.png"
          : null;
      }
      return null;
    });

    const slots = buildSlots();
    slots[0] = { ...slots[0], craftEssence: CES[0] };

    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={slots}
        onFormationChange={vi.fn()}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    const img = await screen.findByAltText("Kaleidoscope");
    expect(img.tagName).toBe("IMG");
    expect(img.getAttribute("src")).toBe(
      "asset:///abs/src-tauri/assets/ces/1/card_ce.png"
    );
  });

  it.each([
    [2, 0, [2, 1, 0, 3, 4, 5]],
    [0, 3, [3, 1, 2, 0, 4, 5]],
    [0, 5, [5, 1, 2, 3, 4, 0]],
  ] as const)("swaps only slots %i and %i even with a matching support or an empty slot", async (from, to, order) => {
    const slots = buildSlots();
    slots[0].servant = MASH;
    slots[3].servant = ALTRIA_CASTER;
    const onFormationChange = vi.fn();
    const { container } = renderWithTheme(<ContentGrid servants={SERVANTS} craftEssences={CES} slots={slots}
      activeProject={{ ...PROJECT, supportServantId: MASH.id }}
      onFormationChange={onFormationChange} onUpdateActiveProject={vi.fn()} />);
    const portraits = container.querySelectorAll(".formation-portrait-select");
    await dragGrid(portraits[from], portraits[to]);
    expect(onFormationChange).toHaveBeenCalledTimes(1);
    expect(onFormationChange).toHaveBeenCalledWith({
      type: "reorder", slotIds: order.map(index => slots[index].id),
    });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("drags a fixed support onto the same owned servant by slot, leaving both identities intact", async () => {
    const slots = buildSlots();
    slots[4].servant = MASH;
    const onFormationChange = vi.fn();
    const target = {
      masterName: "星星", servantName: "玛修", servantId: MASH.id, variantKey: MASH.variantKey,
      avatarPng: "YXZhdGFy", warning: null,
    };
    await vi.mocked(invoke).withImplementation(async cmd => cmd === "get_pinned_support" ? target : null, async () => {
      const { container } = renderWithTheme(<ContentGrid servants={SERVANTS} craftEssences={CES} slots={slots}
        activeProject={PROJECT} pinSupportEnabled
        onFormationChange={onFormationChange} onUpdateActiveProject={vi.fn()} />);
      await screen.findByText("固定助战");
      const portraits = container.querySelectorAll(".formation-portrait-select");
      await dragGrid(portraits[2], portraits[4]);
    });
    expect(onFormationChange).toHaveBeenCalledExactlyOnceWith({
      type: "reorder", slotIds: [0, 1, 4, 3, 2, 5].map(index => slots[index].id),
    });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  describe("equipment drag targets", () => {
    function renderEquipment(supportGrandMode = true) {
      const slots = buildSlots();
      slots[0].servant = MASH;
      slots[1].servant = ALTRIA_CASTER;
      const raw = createInitialProjectSlots();
      Object.assign(raw[0], {
        servantId: MASH.id, ownedGrandMode: true, craftEssenceId: 1,
        ownedGrandBondCraftEssenceId: 191, ownedGrandCraftEssenceId: 2,
      });
      raw[1].servantId = ALTRIA_CASTER.id;
      raw[2].craftEssenceIds = [1, 2];
      const project: Project = {
        ...PROJECT, slots: raw, supportGrandMode, supportServantId: MASH.id,
        supportGrandCraftEssenceIdLists: [[1, 2], [191], []],
      };
      const change = vi.fn().mockResolvedValue(undefined);
      renderWithTheme(<ContentGrid servants={SERVANTS} craftEssences={CES} slots={slots}
        activeProject={project} onFormationChange={change} onUpdateActiveProject={vi.fn()} />);
      return change;
    }

    it.each([
      ["普通礼装：Kaleidoscope", "冠位礼装：Black Grail", 0, "first", 0, "third"],
      ["冠位礼装：Black Grail", "选择礼装", 0, "third", 1, "first"],
      ["冠位礼装 1：Kaleidoscope等 2 张", "选择冠位礼装 3", 2, "first", 2, "third"],
    ] as const)("submits one equipment swap from %s to %s", async (source, target, a, first, b, second) => {
      const change = renderEquipment();
      await dragGrid(screen.getByLabelText(source), screen.getByLabelText(target));
      expect(change).toHaveBeenCalledExactlyOnceWith({
        type: "swapCraftEssences",
        from: { slotId: `slot-${a}`, position: first },
        to: { slotId: `slot-${b}`, position: second },
      });
      expect(screen.queryByRole("dialog")).toBeNull();
    });

    it.each([
      ["羁绊礼装：未识别 #191", "选择礼装", true],
      ["普通礼装：Kaleidoscope", "羁绊礼装：未识别 #191", true],
      ["冠位礼装 2：未识别 #191", "选择冠位礼装 3", true],
      ["冠位礼装 1：Kaleidoscope等 2 张", "选择礼装", true],
      ["冠位礼装：Black Grail", "选择冠位礼装 3", true],
      ["礼装：Kaleidoscope等 2 张", "选择礼装", false],
    ] as const)("does not drag equipment or the entire card from %s onto %s", async (source, target, grand) => {
      const change = renderEquipment(grand);
      await dragGrid(screen.getByLabelText(source), screen.getByLabelText(target));
      expect(change).not.toHaveBeenCalled();
      expect(screen.queryByRole("dialog")).toBeNull();
    });

    it("keeps both slots after a failed swap and accepts a retry", async () => {
      const change = renderEquipment().mockRejectedValueOnce("写入失败");
      const swap = () => dragGrid(screen.getByLabelText("普通礼装：Kaleidoscope"), screen.getByLabelText("冠位礼装：Black Grail"));
      await swap();
      expect(await screen.findByRole("alert")).toHaveTextContent("写入失败");
      await swap();
      expect(change).toHaveBeenCalledTimes(2);
      expect(screen.queryByRole("alert")).toBeNull();
    });

    it("swaps a missing item in a partial CN catalog and restores it when reopening with JP data", async () => {
      const slots = buildSlots();
      slots[0].servant = MASH;
      slots[1].servant = ALTRIA_CASTER;
      const raw = createInitialProjectSlots();
      Object.assign(raw[0], { servantId: MASH.id, craftEssenceId: 330, craftEssenceIds: [330] });
      Object.assign(raw[1], { servantId: ALTRIA_CASTER.id, craftEssenceId: 80, craftEssenceIds: [80] });
      const projects: Project[] = [{ ...PROJECT, slots: raw }];
      const cn = [{ ...CES[0], id: 330, name: "迦勒底午餐时光" }];
      const jp = [{ ...CES[0], id: 330, name: "カルデア・ランチタイム" }, { ...CES[1], id: 80, name: "モナ・リザ" }];
      const open = (catalog: CraftEssence[]) => renderWithTheme(<ContentGrid servants={SERVANTS}
        craftEssences={catalog} slots={slots} activeProject={projects[0]} onUpdateActiveProject={vi.fn()}
        onFormationChange={async change => {
          editPreviewProject("mutate_formation", { projectId: PROJECT.id, change }, {
            projects, battleScenesByProject: new Map(), advancedBattleScenesByProject: new Map(),
            bondCeId: () => undefined,
          });
        }} />);
      const first = open(cn);
      await dragGrid(screen.getByLabelText("礼装：迦勒底午餐时光"), screen.getByLabelText("礼装：未识别 #80"));
      first.unmount();
      const { container } = open(jp);
      const cards = container.querySelectorAll(".slot-card");
      expect(within(cards[0] as HTMLElement).getByLabelText("礼装：モナ・リザ")).toBeVisible();
      expect(within(cards[1] as HTMLElement).getByLabelText("礼装：カルデア・ランチタイム")).toBeVisible();
    });
  });

  it.each([MASH, ALTRIA_CASTER])("checks a second owned pick of $name_cn made before the first save returns", async (second) => {
    const user = userEvent.setup();
    const project = await invokeDevMock<Project>("create_project", { name: "连续选择" });
    let finish!: () => void;
    const delay = new Promise<void>((resolve) => { finish = resolve; });
    function GridWithProjects() {
      const { activeProject, handleFormationChange, projectProps } = useProjects(true);
      if (!activeProject) return null;
      const slots = buildSlots().map((slot, index) => ({
        ...slot,
        servant: SERVANTS.find((item) => item.id === activeProject.slots[index].servantId) ?? null,
      }));
      return <>
        <ProjectBar {...projectProps} onOpenProjectSettings={vi.fn()} />
        <ContentGrid servants={SERVANTS} craftEssences={CES} slots={slots}
          activeProject={activeProject} onFormationChange={handleFormationChange} onUpdateActiveProject={vi.fn()} />
      </>;
    }

    try {
      await vi.mocked(invoke).withImplementation(async (command, args) => {
        if (command === "mutate_formation") await delay;
        if (command === "create_formation_share") return { code: "MASH", characters: 4, copied: true };
        return invokeDevMock(command, args as Record<string, unknown>);
      }, async () => {
        renderWithTheme(<GridWithProjects />);
        const pick = async (index: number, servant: Servant) => {
          await user.click((await screen.findAllByText("选择从者"))[index]);
          const dialog = within(await screen.findByRole("dialog"));
          await user.click(await dialog.findByText(servant.name_cn));
        };
        await pick(0, MASH);
        await pick(1, second);
        await act(async () => finish());
        if (second.id === MASH.id) {
          expect(await screen.findByRole("alert")).toHaveTextContent("已在其他自有位置");
          expect(screen.getAllByText(MASH.name_cn)).toHaveLength(1);
          // A refused selection left the second slot empty. Sharing that
          // saved team must not require filling the slot with another member.
          await user.click(screen.getByRole("button", { name: "队伍操作" }));
          await user.click(await screen.findByRole("menuitem", { name: "分享编队" }));
          expect(await screen.findByLabelText("可手动复制的分享码")).toHaveValue("MASH");
          await user.keyboard("{Escape}");
          await pick(0, ALTRIA_CASTER);
        }
        expect(await screen.findByText(ALTRIA_CASTER.name_cn)).toBeVisible();
        expect(screen.queryByRole("alert")).toBeNull();
        const teams = await invokeDevMock<Project[]>("list_projects");
        const saved = teams.find((team) => team.id === project.id)!;
        expect(saved.slots.slice(0, 2).map((slot) => slot.servantId)).toEqual([MASH.id, ALTRIA_CASTER.id]);
      });
    } finally {
      await invokeDevMock("delete_project", { id: project.id });
    }
  });

  it("clears only slot 2 when TW cannot display the CN equipment in slot 1", async () => {
    const onFormationChange = vi.fn();
    const raw = createInitialProjectSlots();
    Object.assign(raw[0], { craftEssenceId: 2509, craftEssenceIds: [2509] });
    Object.assign(raw[1], { craftEssenceId: 34, craftEssenceIds: [34] });
    const slots = buildSlots();
    const visible = { ...CES[0], id: 34 };
    slots[1].craftEssence = visible;
    renderWithTheme(<ContentGrid servants={SERVANTS} craftEssences={[visible]} slots={slots}
      activeProject={{ ...PROJECT, slots: raw }} onFormationChange={onFormationChange} onUpdateActiveProject={vi.fn()} />);
    expect(screen.getByLabelText("礼装：未识别 #2509")).toBeVisible();
    const second = screen.getByLabelText(`礼装：${visible.name}`);
    await userEvent.setup().click(within(second).getByLabelText("清除礼装"));
    expect(onFormationChange).toHaveBeenCalledWith({ type: "setCraftEssences", slotId: "slot-1", craftEssenceIds: [] });
  });

  it("clearing a pinned CE calls onFormationChange with the slot's CE nulled", async () => {
    const user = userEvent.setup();
    const onFormationChange = vi.fn();
    const slots = buildSlots();
    slots[0] = { ...slots[0], craftEssence: CES[0] };

    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={slots}
        onFormationChange={onFormationChange}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    await user.click(screen.getByLabelText("清除礼装"));

    expect(onFormationChange).toHaveBeenCalledTimes(1);
    expect(onFormationChange).toHaveBeenCalledWith({ type: "setCraftEssences", slotId: "slot-0", craftEssenceIds: [] });
  });

  it("preserves unavailable alternatives when editing the visible support CE", async () => {
    const user = userEvent.setup();
    const raw = createInitialProjectSlots();
    const slots = buildSlots();
    Object.assign(raw[2], {
      craftEssenceId: 2509, craftEssenceIds: [2509, CES[0].id],
      craftEssenceMultiSelect: true, craftEssenceMlbRequired: false,
    });
    slots[2].craftEssence = CES[0];
    const onFormationChange = vi.fn();
    renderWithTheme(<ContentGrid servants={SERVANTS} craftEssences={CES} slots={slots}
      activeProject={{ ...PROJECT, slots: raw }} onFormationChange={onFormationChange} onUpdateActiveProject={vi.fn()} />);
    await user.click(screen.getByLabelText("清除礼装"));
    expect(onFormationChange).toHaveBeenCalledWith({
      type: "setCraftEssences", slotId: "slot-2", craftEssenceIds: [2509],
    });
  });

  it("keeps unavailable support CEs when adding the first visible alternative", async () => {
    const user = userEvent.setup();
    const raw = createInitialProjectSlots();
    Object.assign(raw[2], { craftEssenceId: 2509, craftEssenceIds: [2509] });
    const onFormationChange = vi.fn();
    renderWithTheme(<ContentGrid servants={SERVANTS} craftEssences={CES} slots={buildSlots()}
      activeProject={{ ...PROJECT, slots: raw }} onFormationChange={onFormationChange} onUpdateActiveProject={vi.fn()} />);
    expect(screen.getByLabelText("礼装：未识别 #2509")).toBeVisible();
    await user.click(screen.getByLabelText("新增礼装"));
    await user.click(await screen.findByText("Black Grail"));
    expect(onFormationChange).toHaveBeenCalledWith({
      type: "setCraftEssences", slotId: "slot-2", craftEssenceIds: [2509, CES[1].id],
    });
  });

  it("adds another support CE from the external plus button without a multi-select toggle", async () => {
    const user = userEvent.setup();
    const onFormationChange = vi.fn();
    const slots = buildSlots();
    slots[2] = { ...slots[2], craftEssence: CES[0], craftEssences: [CES[0]] };
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={slots}
        onFormationChange={onFormationChange}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    await user.click(screen.getByLabelText("新增礼装"));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByText("多选礼装")).not.toBeInTheDocument();
    expect(
      within(dialog).getByRole("option", { name: "#1 Kaleidoscope" })
    ).toBeDisabled();
    await user.click(within(dialog).getByText("Black Grail"));

    expect(onFormationChange).toHaveBeenCalledWith({ type: "setCraftEssences", slotId: "slot-2", craftEssenceIds: CES.map((ce) => ce.id) });
  });

  it("opens the management page from a configured CE and supports delete and replace", async () => {
    const user = userEvent.setup();
    const onFormationChange = vi.fn();
    const thirdCe: CraftEssence = {
      id: 3,
      rarity: 4,
      category: "normal",
      name: "Imaginary Element",
    };
    const slots = buildSlots();
    slots[2] = {
      ...slots[2],
      craftEssence: CES[0],
      craftEssences: CES,
      craftEssenceMultiSelect: true,
    };
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={[...CES, thirdCe]}
        slots={slots}
        onFormationChange={onFormationChange}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    await user.click(screen.getByLabelText("礼装：Kaleidoscope等 2 张"));
    const manageDialog = await screen.findByRole("dialog", { name: "管理礼装" });
    expect(within(manageDialog).getByText("2/10")).toBeInTheDocument();
    expect(
      within(manageDialog).getByRole("button", { name: "删除礼装 Kaleidoscope" })
    ).toBeInTheDocument();
    expect(
      within(manageDialog).getByRole("button", { name: "添加礼装" })
    ).toBeInTheDocument();

    await user.click(
      within(manageDialog).getByRole("button", { name: "更改礼装 Black Grail" })
    );
    const picker = await screen.findByRole("dialog", { name: "选择礼装" });
    await user.click(within(picker).getByText("Imaginary Element"));
    expect(onFormationChange).toHaveBeenCalledWith({ type: "setCraftEssences", slotId: "slot-2", craftEssenceIds: [CES[0].id, thirdCe.id] });
  });

  it("hides the management add row after reaching the CE selection limit", async () => {
    const user = userEvent.setup();
    const selectedCraftEssences = Array.from({ length: 10 }, (_, index) => ({
      id: index + 1,
      rarity: 5,
      category: "normal" as const,
      name: `CE ${index + 1}`,
    }));
    const slots = buildSlots();
    slots[2] = {
      ...slots[2],
      craftEssence: selectedCraftEssences[0],
      craftEssences: selectedCraftEssences,
      craftEssenceMultiSelect: true,
    };
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={selectedCraftEssences}
        slots={slots}
        onFormationChange={vi.fn()}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    await user.click(screen.getByLabelText("礼装：CE 1等 10 张"));
    const manageDialog = await screen.findByRole("dialog", { name: "管理礼装" });

    expect(within(manageDialog).getByText("10/10")).toBeInTheDocument();
    expect(
      within(manageDialog).queryByRole("button", { name: "添加礼装" })
    ).not.toBeInTheDocument();
  });

  describe.each([
    { position: "ordinary", grandIndex: null, label: "礼装" },
    { position: "grand first", grandIndex: 0, label: "冠位礼装 1" },
    { position: "grand third", grandIndex: 2, label: "冠位礼装 3" },
  ])("support CEs missing from the server catalog ($position)", ({ grandIndex, label }) => {
    function renderSelection(total: number, appearance: "light" | "dark") {
      const catalog = Array.from({ length: 10 }, (_, index) => ({
        ...CES[0], id: index + 1, name: `CE ${index + 1}`,
      }));
      const visible = catalog.slice(0, total - 1);
      const saved = [2509, ...visible.map(ce => ce.id)];
      const slots = buildSlots();
      const project: Project = { ...PROJECT, slots: createInitialProjectSlots() };
      if (grandIndex == null) {
        Object.assign(project.slots[2], {
          craftEssenceId: 2509, craftEssenceIds: saved, craftEssenceMultiSelect: true,
        });
        Object.assign(slots[2], { craftEssence: visible[0], craftEssences: visible });
      } else {
        project.supportGrandMode = true;
        project.supportGrandCraftEssenceIdLists = [[], [], []];
        project.supportGrandCraftEssenceIdLists[grandIndex] = saved;
      }
      const update = vi.fn();
      renderWithTheme(<Theme appearance={appearance}>
        <ContentGrid servants={SERVANTS} craftEssences={catalog} slots={slots}
          activeProject={project} onFormationChange={update} onUpdateActiveProject={update} />
      </Theme>);
      const submitted = () => {
        const [change] = update.mock.lastCall!;
        return grandIndex == null ? change.craftEssenceIds : change.supportGrandCraftEssenceIdLists[grandIndex];
      };
      return { user: userEvent.setup(), saved, submitted };
    }

    it.each(["删除", "更改"])("counts unavailable IDs toward the limit and permits %s", async (action) => {
      const { user, saved, submitted } = renderSelection(10, "dark");
      expect(screen.queryByLabelText(`新增${label}`)).toBeNull();
      await user.click(screen.getByLabelText(new RegExp(`^${label}：.*等 10 张$`)));
      const manager = within(await screen.findByRole("dialog", { name: "管理礼装" }));
      expect(manager.getByText("10/10")).toBeVisible();
      expect(manager.queryByRole("button", { name: "添加礼装" })).toBeNull();
      expect(manager.getByText("当前服区未收录")).toBeVisible();
      await user.click(manager.getByRole("button", { name: `${action}礼装 未识别 #2509` }));
      if (action === "更改") await user.click(await screen.findByText("CE 10"));
      expect(submitted()).toEqual(action === "更改" ? [10, ...saved.slice(1)] : saved.slice(1));
    });

    it("can add one more CE when nine are saved including an unavailable ID", async () => {
      const { user, saved, submitted } = renderSelection(9, "light");
      await user.click(screen.getByLabelText(`新增${label}`));
      await user.click(await screen.findByText("CE 10"));
      expect(submitted()).toEqual([...saved, 10]);
    });
  });

  it("renders selected support CEs as a stack and confirms before clearing all", async () => {
    const user = userEvent.setup();
    const onFormationChange = vi.fn();
    const slots = buildSlots();
    slots[2] = {
      ...slots[2],
      craftEssence: CES[0],
      craftEssences: CES,
      craftEssenceMultiSelect: true,
    };
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={slots}
        onFormationChange={onFormationChange}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    expect(screen.getByLabelText("礼装：Kaleidoscope等 2 张")).toBeInTheDocument();
    expect(screen.getByText("2", { selector: ".ce-overlay-count" })).toBeInTheDocument();
    await user.click(screen.getByLabelText("清除全部礼装"));

    expect(onFormationChange).not.toHaveBeenCalled();
    expect(screen.getByText("确认清空礼装")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "删除全部" }));

    expect(onFormationChange).toHaveBeenCalledWith({ type: "setCraftEssences", slotId: "slot-2", craftEssenceIds: [] });
  });

  it("requests variant portraits by the variant asset id", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_servant_portrait_path") {
        const { servantId, faceId } = (args ?? {}) as {
          servantId?: number;
          faceId?: number | null;
        };
        return servantId === 1 && faceId === 800170
          ? "/abs/src-tauri/assets/servants/1/narrow_servant_800170.png"
          : null;
      }
      return null;
    });

    const slots = buildSlots();
    slots[0] = { ...slots[0], servant: MASH_VARIANT };

    renderWithTheme(
      <ContentGrid
        servants={[MASH_VARIANT, ALTRIA_CASTER]}
        craftEssences={CES}
        slots={slots}
        onFormationChange={vi.fn()}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    const img = await screen.findByAltText("玛修");
    expect(img.getAttribute("src")).toBe(
      "asset:///abs/src-tauri/assets/servants/1/narrow_servant_800170.png"
    );
    expect(invoke).toHaveBeenCalledWith("get_servant_portrait_path", {
      servantId: 1,
      faceId: 800170,
      variantKey: "1:1",
    });
  });

  it("renders a placeholder card with the servant name when the resolver returns null", async () => {
    // Default mock from setup.ts already returns null for
    // `get_servant_portrait_path`, so a servant without an on-disk
    // portrait should fall back to the placeholder card.
    const slots = buildSlots();
    slots[0] = { ...slots[0], servant: ALTRIA_CASTER };

    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={slots}
        onFormationChange={vi.fn()}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    // No <img> for this servant, but the placeholder shows the name.
    expect(screen.queryByAltText("阿尔托莉雅·卡斯特")).not.toBeInTheDocument();
    expect(screen.getByText("阿尔托莉雅·卡斯特")).toBeInTheDocument();
  });

  it("always confirms before deleting a configured servant", async () => {
    const user = userEvent.setup();
    const onUpdateActiveProject = vi.fn();
    const slots = buildSlots();
    slots[0] = { ...slots[0], servant: MASH, craftEssence: CES[0] };
    const onFormationChange = vi.fn();
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={slots}
        onFormationChange={onFormationChange}
        activeProject={PROJECT}
        onUpdateActiveProject={onUpdateActiveProject}
      />
    );

    fireEvent.contextMenu(screen.getByText("玛修"));
    await user.click(await screen.findByRole("menuitem", { name: "删除" }));

    expect(screen.getByText("确认删除从者")).toBeInTheDocument();
    expect(onFormationChange).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "确认" }));
    expect(onFormationChange).toHaveBeenCalledWith({ type: "deleteServant", slotId: "slot-0" });
    expect(onUpdateActiveProject).not.toHaveBeenCalled();
  });

  it("hides every owned variant on another owned slot but can borrow the same servant", async () => {
    const user = userEvent.setup();
    const slots = buildSlots();
    slots[0].servant = MASH;
    const change = vi.fn();
    mockServantSearch(() => [MASH_VARIANT.variantKey, MASH.variantKey]);
    renderWithTheme(
      <ContentGrid
        servants={[...SERVANTS, MASH_VARIANT]} craftEssences={CES} slots={slots}
        onFormationChange={change} activeProject={PROJECT} onUpdateActiveProject={vi.fn()}
      />
    );
    await user.click(screen.getAllByText("选择从者")[0]);
    await user.type(screen.getByRole("textbox", { name: "搜索从者" }), "学妹");
    expect(await screen.findByText("未找到匹配的从者")).toBeVisible();
    await user.keyboard("{Enter}{Escape}");
    expect(change).not.toHaveBeenCalled();

    await user.click(screen.getByText("助战"));
    await user.type(screen.getByRole("textbox", { name: "搜索从者" }), "学妹");
    expect(await screen.findByText("2 位")).toBeVisible();
    await user.keyboard("{Enter}");
    expect(change).toHaveBeenCalledExactlyOnceWith({
      type: "setServant", slotId: slots[2].id, servantId: MASH.id, servantVariantKey: MASH_VARIANT.variantKey,
    });
  });

  it("defaults servant selection filter to Saber in default grand battle projects", async () => {
    const user = userEvent.setup();
    mockServantSearch(() => [ALTRIA_CASTER.variantKey, ALTRIA_SABER.variantKey]);
    renderWithTheme(
      <ContentGrid
        servants={GRAND_SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{ ...PROJECT, advancedMode: true }}
        onUpdateActiveProject={vi.fn()}
      />
    );

    await user.click(screen.getAllByText("选择从者")[0]);

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("button", { name: "剑阶" })).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    expect(within(dialog).getByText("阿尔托莉雅")).toBeInTheDocument();
    expect(within(dialog).queryByText("赫拉克勒斯")).not.toBeInTheDocument();
    expect(within(dialog).queryByText("阿尔托莉雅·卡斯特")).not.toBeInTheDocument();

    const search = within(dialog).getByRole("textbox", { name: "搜索从者" });
    await user.type(search, "aetly");
    expect(within(dialog).getByRole("option")).toHaveTextContent("阿尔托莉雅");
    await user.click(within(dialog).getByRole("button", { name: "全部职阶" }));
    expect(within(dialog).getByRole("option", { selected: true })).toHaveTextContent("阿尔托莉雅·卡斯特");
    await user.clear(search);

    expect(within(dialog).getByText("阿尔托莉雅")).toBeInTheDocument();
    expect(within(dialog).getByText("赫拉克勒斯")).toBeInTheDocument();
    expect(within(dialog).getByText("阿尔托莉雅·卡斯特")).toBeInTheDocument();
  });

  it("defaults support selection filter to Berserker in berserker grand battle projects", async () => {
    const user = userEvent.setup();
    renderWithTheme(
      <ContentGrid
        servants={GRAND_SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{ ...PROJECT, advancedMode: true, grandClass: "berserker" }}
        onUpdateActiveProject={vi.fn()}
      />
    );

    await user.click(screen.getByText("助战"));

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("button", { name: "狂阶" })).toHaveAttribute(
      "aria-pressed",
      "true"
    );
    expect(within(dialog).getByText("赫拉克勒斯")).toBeInTheDocument();
    expect(within(dialog).queryByText("阿尔托莉雅")).not.toBeInTheDocument();
    expect(within(dialog).queryByText("阿尔托莉雅·卡斯特")).not.toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "全部职阶" }));

    expect(within(dialog).getByText("阿尔托莉雅")).toBeInTheDocument();
    expect(within(dialog).getByText("赫拉克勒斯")).toBeInTheDocument();
    expect(within(dialog).getByText("阿尔托莉雅·卡斯特")).toBeInTheDocument();
  });

  // --- Support badge -------------------------------------------------

  it("shows a support settings badge on an empty support slot", () => {
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    // The support marker also opens the filter settings.
    const badges = screen.getAllByText("支援");
    expect(badges).toHaveLength(1);
  });

  it("keeps the support settings badge when the support slot has a pinned servant", () => {
    const projectWithSupport: Project = {
      ...PROJECT,
      supportServantId: MASH.id,
    };

    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={projectWithSupport}
        onUpdateActiveProject={vi.fn()}
      />
    );

    expect(screen.getAllByText("支援")).toHaveLength(1);
  });

  it("opens support skill settings and persists confirmed requirements", async () => {
    const user = userEvent.setup();
    const onUpdateActiveProject = vi.fn();

    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={PROJECT}
        onUpdateActiveProject={onUpdateActiveProject}
      />
    );

    expect(document.querySelector(".support-requirement-summary")).toBeNull();
    await user.click(screen.getByRole("button", { name: "助战筛选设置" }));
    expect(await screen.findByRole("dialog")).toHaveTextContent("助战筛选设置");
    await user.type(screen.getByRole("spinbutton", { name: "从者等级" }), "120");
    expect(screen.getByRole("spinbutton", { name: "从者等级" })).toHaveValue(120);
    expect(screen.getByRole("spinbutton", { name: "星图分值" })).toBeInTheDocument();
    expect(screen.queryByRole("spinbutton", { name: "冠位星图分值" })).not.toBeInTheDocument();
    await user.type(screen.getByRole("spinbutton", { name: "星图分值" }), "40");

    await user.click(screen.getByRole("button", { name: "宝具等级" }));
    await user.click(await screen.findByRole("radio", { name: "2" }));
    await user.click(screen.getByRole("button", { name: "确认" }));
    await user.click(screen.getByRole("button", { name: "持有技能 1" }));
    await user.click(await screen.findByRole("radio", { name: "10" }));
    await user.click(screen.getByRole("button", { name: "确认" }));
    await user.click(screen.getByRole("button", { name: "应用并关闭" }));

    expect(onUpdateActiveProject).toHaveBeenCalledWith({
      supportServantLevelMin: 120,
      supportStarMapScoreMin: 40,
      supportNoblePhantasmLevelMin: 2,
      supportSkillLevelMins: [10, null, null],
    });
  });

  it("explicitly clears previously saved filters without changing grand mode", async () => {
    const user = userEvent.setup();
    const onUpdateActiveProject = vi.fn();
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS} craftEssences={CES} slots={buildSlots()} onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT, supportGrandMode: true, supportServantLevelMin: 120, supportGrandStarMapScoreMin: 16,
          supportSkillLevelMins: [10, 8, null], supportAppendSkillLevelMins: [null, 5, null, null, 10],
        }}
        onUpdateActiveProject={onUpdateActiveProject}
      />
    );
    await user.click(screen.getByLabelText("编辑助战筛选设置"));
    await user.click(screen.getByRole("button", { name: "清空配置" }));
    await user.click(screen.getByRole("button", { name: "应用并关闭" }));
    expect(onUpdateActiveProject).toHaveBeenCalledWith({
      supportServantLevelMin: null, supportStarMapScoreMin: null,
      supportGrandStarMapScoreMin: null, supportNoblePhantasmLevelMin: null,
      supportSkillLevelMins: [null, null, null], supportAppendSkillLevelMins: [null, null, null, null, null],
    });
  });

  it("shows and persists both score thresholds for grand support", async () => {
    const user = userEvent.setup();
    const onUpdateActiveProject = vi.fn();
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{ ...PROJECT, supportGrandMode: true }}
        onUpdateActiveProject={onUpdateActiveProject}
      />
    );

    await user.click(screen.getByRole("button", { name: "助战筛选设置" }));
    await user.type(screen.getByRole("spinbutton", { name: "星图分值" }), "62");
    await user.type(screen.getByRole("spinbutton", { name: "冠位星图分值" }), "16");
    await user.click(screen.getByRole("button", { name: "应用并关闭" }));

    expect(onUpdateActiveProject).toHaveBeenCalledWith(
      expect.objectContaining({
        supportStarMapScoreMin: 62,
        supportGrandStarMapScoreMin: 16,
      })
    );
  });

  it("renders configured support requirements and opens settings from the summary", async () => {
    const user = userEvent.setup();
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT,
          supportNoblePhantasmLevelMin: 2,
          supportSkillLevelMins: [10, null, 9],
          supportAppendSkillLevelMins: [null, 10, null, null, null],
        }}
        onUpdateActiveProject={vi.fn()}
      />
    );

    expect(screen.getByText("宝具 2")).toBeInTheDocument();
    expect(screen.getByLabelText("持有技能 1 至少 10 级")).toBeInTheDocument();
    expect(screen.getByLabelText("追加技能 2 至少 10 级")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "助战筛选设置" })
    ).not.toBeInTheDocument();

    await user.click(screen.getByLabelText("编辑助战筛选设置"));
    expect(await screen.findByRole("dialog")).toHaveTextContent("助战筛选设置");
  });

  it("separates servant level from the score threshold row", () => {
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT,
          supportGrandMode: true,
          supportServantLevelMin: 100,
          supportStarMapScoreMin: 62,
          supportGrandStarMapScoreMin: 16,
        }}
        onUpdateActiveProject={vi.fn()}
      />
    );

    const scoreRow = document.querySelector(".support-requirement-score-row");
    expect(scoreRow).not.toBeNull();
    expect(document.querySelector(".formation-levels-stats")).toHaveTextContent("Lv.100");
    expect(scoreRow).not.toHaveTextContent("Lv.100");
    expect(scoreRow).toHaveTextContent("星图 62");
    expect(scoreRow).toHaveTextContent("冠位 16");
    expect(scoreRow?.querySelectorAll(".support-requirement-chip")).toHaveLength(2);
  });

  it.each([false, true])("shows grand score filters only while grand mode is %s", (grandMode) => {
    renderWithTheme(<ContentGrid servants={SERVANTS} craftEssences={CES} slots={buildSlots()}
      onFormationChange={vi.fn()} activeProject={{ ...PROJECT, supportGrandMode: grandMode, supportGrandStarMapScoreMin: 16 }}
      onUpdateActiveProject={vi.fn()} />);
    if (grandMode) {
      expect(screen.getByLabelText("冠位至少 16")).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "助战筛选设置" })).not.toBeInTheDocument();
    } else {
      expect(screen.queryByLabelText("冠位至少 16")).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "助战筛选设置" })).toBeInTheDocument();
      expect(document.querySelector(".support-requirement-summary")).toBeNull();
    }
  });

  it("toggles grand support mode from the support slot", async () => {
    const user = userEvent.setup();
    const onUpdateActiveProject = vi.fn();
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={PROJECT}
        onUpdateActiveProject={onUpdateActiveProject}
      />
    );

    await user.click(screen.getByRole("button", { name: "开启冠位模式" }));

    expect(onUpdateActiveProject).toHaveBeenCalledWith(
      expect.objectContaining({
        supportGrandMode: true,
      })
    );
  });

  it("renders and persists three grand support craft essence slots", async () => {
    const user = userEvent.setup();
    const onUpdateActiveProject = vi.fn();
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT,
          supportServantId: ALTRIA_CASTER.id,
          supportGrandMode: true,
          supportGrandCraftEssenceIds: [1, null, 2],
        }}
        onUpdateActiveProject={onUpdateActiveProject}
      />
    );

    expect(screen.getByLabelText("冠位礼装 1：Kaleidoscope")).toBeInTheDocument();
    expect(screen.getByLabelText("选择冠位礼装 2")).toBeInTheDocument();
    expect(screen.getByLabelText("冠位礼装 3：Black Grail")).toBeInTheDocument();

    await user.click(screen.getByLabelText("选择冠位礼装 2"));
    expect(useCraftEssencePickerData).toHaveBeenCalledWith(CES, true, ALTRIA_CASTER.id);
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("button", { name: /Black Grail/ })).toBeEnabled();
    await user.click(within(dialog).getByText("Black Grail"));
    expect(onUpdateActiveProject).toHaveBeenCalledWith(
      expect.objectContaining({
        supportGrandCraftEssenceIds: [1, 2, 2],
      })
    );

    await user.click(screen.getByRole("button", { name: "清除冠位礼装 1" }));
    expect(onUpdateActiveProject).toHaveBeenCalledWith(
      expect.objectContaining({
        supportGrandCraftEssenceIds: [null, null, 2],
      })
    );
  });

  it("saves only the empty slot mode and lets users retry a failed edit", async () => {
    const user = userEvent.setup();
    const change = vi.fn().mockRejectedValueOnce(new Error("保存失败")).mockResolvedValue(undefined);
    const slots = buildSlots();
    const grid = (selected: boolean) => <ContentGrid
      servants={SERVANTS} craftEssences={CES} slots={slots}
      onFormationChange={change} onUpdateActiveProject={vi.fn()} onUpdateOwnedGrandSlot={vi.fn()}
      activeProject={{ ...PROJECT, slots: PROJECT.slots.map((slot, i) => {
        if (i === 1) return { ...slot, servantId: 99999 };
        return i === 0 && selected ? { ...slot, emptyGrandMode: "auto" } : slot;
      }) }}
    />;
    const { rerender } = renderWithTheme(grid(false));
    const mode = screen.getByRole("combobox", { name: "第 1 位补全模式" });
    expect(screen.queryByLabelText("第 2 位补全模式")).toBeNull();
    expect(screen.queryByLabelText("第 3 位补全模式")).toBeNull();
    for (let attempt = 1; attempt <= 2; attempt++) {
      expect(mode).toHaveTextContent("普通");
      await user.click(mode);
      await user.click(await screen.findByRole("option", { name: "自动" }));
      expect(change).toHaveBeenCalledTimes(attempt);
      expect(change).toHaveBeenLastCalledWith({ type: "setEmptyGrandMode", slotId: "slot-0", mode: "auto" });
      expect(screen.queryByRole("dialog")).toBeNull();
      if (attempt === 1) expect(await screen.findByRole("alert")).toHaveTextContent("保存失败");
    }
    rerender(grid(true));
    expect(mode).toHaveTextContent("自动");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("applies the selected capture's resolved mode and reopens the saved formation", async () => {
    const user = userEvent.setup();
    const { id } = await invokeDevMock<Project>("create_project", { name: "补全测试" });
    function Team() {
      const { activeProject, handleFormationChange, acceptProject, projectProps } = useProjects(true);
      if (!activeProject) return null;
      const slots = activeProject.slots.map(({ id, type, servantId }) => ({
        id, type, servant: SERVANTS.find((s) => s.id === servantId) ?? null, craftEssence: null,
      }));
      return <>
        <ProjectBar {...projectProps} onOpenProjectSettings={vi.fn()} autofill={{
          server: "CN", assetRevision: 0, servants: SERVANTS, craftEssences: CES,
          openCapture: vi.fn(), applied: acceptProject,
        }} />
        <ContentGrid servants={SERVANTS} craftEssences={CES} slots={slots} activeProject={activeProject}
          onFormationChange={handleFormationChange} onUpdateActiveProject={vi.fn()} />
      </>;
    }
    let fail = true;
    try {
      await vi.mocked(invoke).withImplementation(async (cmd, args) => {
        if (cmd === "mutate_formation" && fail) {
          fail = false;
          throw new Error("写入失败");
        }
        if (cmd === "list_team_autofill_sources") return ["a", "b"].map((id, i) => ({
          id, server: "CN", capturedAt: 1700000000000 - i * 86400000,
        }));
        if (cmd === "preview_team_autofill") {
          const { captureId } = args as { captureId: string };
          const grand = captureId === "b";
          return {
            previewId: captureId, beforeCost: 0, afterCost: 16, cap: 112, before: 0,
            priorityCount: 0, priorityBefore: 0, priorityAfter: 0,
            after: grand ? 1364000 : 1240000, blockers: [], warnings: [], tiers: [], rewardTiers: [], forms: [],
            slots: PROJECT.slots.map((s, i) => ({
              id: s.id, support: i === 2, servantId: i === 0 ? 284 : null,
              variant: null, ceId: null, mlb: null, addedMember: i === 0, addedGrand: i === 0 && grand,
              priority: false, grandNotice: null,
              bond: i === 0 ? { captured: 8, rank: 8, cap: 10, manual: false, state: "earning" } : null,
              reward: i === 0 && grand ? { ceId: 2, mlb: true, added: true } : undefined,
              addedCe: false, note: null, before: 0, after: i === 0 ? (grand ? 1364000 : 1240000) : 0, bonuses: [],
            })),
          };
        }
        if (cmd === "apply_team_autofill") {
          expect(args).toEqual({ previewId: "b" });
          const saved = (await invokeDevMock<Project[]>("list_projects")).find(p => p.id === id)!;
          expect(saved.slots[0].emptyGrandMode).toBe("auto");
          expect(saved.slots[1].emptyGrandMode).toBe("grand");
          return invokeDevMock("patch_project", { projectId: id, patch: { slots: saved.slots.map((s, i) =>
            i === 0 ? { ...s, servantId: 284, ownedGrandMode: true, ownedGrandCraftEssenceId: 2, emptyGrandMode: undefined } : s) } });
        }
        return invokeDevMock(cmd, args as Record<string, unknown>);
      }, async () => {
        const first = renderWithTheme(<Team />);
        const select = async (position: number, label: string) => {
          await user.click(await screen.findByLabelText(`第 ${position} 位补全模式`));
          await user.click(await screen.findByRole("option", { name: label }));
        };
        await select(4, "冠位");
        expect(await screen.findByRole("alert")).toHaveTextContent("写入失败");
        await select(1, "自动");
        await select(2, "冠位");
        await user.click(screen.getByRole("button", { name: "队伍操作" }));
        await user.click(await screen.findByRole("menuitem", { name: "自动补全" }));
        expect(await screen.findByText("0 → 1.24")).toBeVisible();
        await user.click(screen.getByRole("combobox", { name: "游戏数据" }));
        await user.click(screen.getAllByRole("option")[1]);
        expect(await screen.findByText("0 → 1.364")).toBeVisible();
        expect(screen.getByText("0 → 16")).toBeVisible();
        await user.click(screen.getByRole("button", { name: "应用补全" }));
        expect(await screen.findByLabelText("冠位礼装：Black Grail")).toBeVisible();
        first.unmount();
        renderWithTheme(<Team />);
        expect(await screen.findByLabelText("关闭冠位模式")).toBeVisible();
        expect(screen.getByLabelText("第 2 位补全模式")).toHaveTextContent("冠位");
        expect(screen.getByLabelText("第 4 位补全模式")).toHaveTextContent("普通");
      });
    } finally {
      await invokeDevMock("delete_project", { id });
    }
  });

  it("shows the owned Grand switch only on an occupied card and restores all three positions", async () => {
    const user = userEvent.setup();
    const onUpdateOwnedGrandSlot = vi.fn().mockResolvedValue(undefined);
    const slots = buildSlots();
    slots[0] = { ...slots[0], servant: MASH, craftEssence: CES[0] };
    const grid = (enabled: boolean) => <ContentGrid
      servants={SERVANTS} craftEssences={CES} slots={slots}
      onFormationChange={vi.fn()} onUpdateActiveProject={vi.fn()} onUpdateOwnedGrandSlot={onUpdateOwnedGrandSlot}
      activeProject={{ ...PROJECT, slots: PROJECT.slots.map((slot, index) => index === 0 ? {
        ...slot, servantId: MASH.id, ownedGrandMode: enabled,
        ownedGrandBondCraftEssenceId: 2, ownedGrandCraftEssenceId: 1,
      } : slot) }}
    />;
    const { container, rerender } = renderWithTheme(grid(false));
    const cards = container.querySelectorAll<HTMLElement>(".slot-card");
    const owned = within(cards[0]);
    expect(within(cards[1]).queryByRole("button", { name: /冠位模式/ })).not.toBeInTheDocument();
    await user.click(owned.getByRole("button", { name: "开启冠位模式" }));
    expect(onUpdateOwnedGrandSlot).toHaveBeenLastCalledWith("p1", "slot-0", MASH.id, { type: "mode", enabled: true });
    rerender(grid(true));
    expect(owned.getByLabelText("普通礼装：Kaleidoscope")).toBeInTheDocument();
    expect(owned.getByLabelText("羁绊礼装：Black Grail")).toBeInTheDocument();
    expect(owned.getByLabelText("冠位礼装：Kaleidoscope")).toBeInTheDocument();
    await user.click(owned.getByRole("button", { name: "关闭冠位模式" }));
    expect(onUpdateOwnedGrandSlot).toHaveBeenLastCalledWith("p1", "slot-0", MASH.id, { type: "mode", enabled: false });
    rerender(grid(false));
    expect(owned.queryByLabelText("羁绊礼装：Black Grail")).not.toBeInTheDocument();
    rerender(grid(true));
    expect(owned.getByLabelText("羁绊礼装：Black Grail")).toBeInTheDocument();
  });

  it("offers a lantern goal only for owned servants on supported servers", async () => {
    const user = userEvent.setup();
    const onFormationChange = vi.fn().mockResolvedValue(undefined);
    const slots = buildSlots();
    slots[0] = { ...slots[0], servant: MASH };
    const grid = (supported: boolean, target: number | null) => <ContentGrid
      servants={SERVANTS} craftEssences={CES} slots={slots}
      onFormationChange={onFormationChange} onUpdateActiveProject={vi.fn()}
      bondLimitReleaseSupported={supported}
      activeProject={{ ...PROJECT, supportServantId: MASH.id, slots: PROJECT.slots.map((slot, index) =>
        index === 0 ? { ...slot, servantId: MASH.id, bondLimitTarget: target } : slot) }}
    />;
    const { rerender } = renderWithTheme(grid(false, 14));
    expect(screen.queryByRole("button", { name: /自动喂梦火/ })).not.toBeInTheDocument();
    rerender(grid(true, null));
    // The borrowed copy of the same servant never gets the menu.
    expect(screen.getAllByRole("button", { name: /自动喂梦火/ })).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "自动喂梦火：关闭" }));
    expect(screen.getAllByRole("menuitemradio").map((item) => item.textContent)).toEqual(
      ["关闭", "11 级", "12 级", "13 级", "14 级", "15 级"]);
    await user.click(screen.getByRole("menuitemradio", { name: "14 级" }));
    expect(onFormationChange).toHaveBeenLastCalledWith({
      type: "setBondLimitTarget", slotId: "slot-0", servantId: MASH.id, target: 14,
    });
    rerender(grid(true, 14));
    await user.click(screen.getByRole("button", { name: "自动喂梦火：到 14 级" }));
    expect(screen.getByRole("menuitemradio", { name: "14 级" })).toBeChecked();
    await user.click(screen.getByRole("menuitemradio", { name: "关闭" }));
    expect(onFormationChange).toHaveBeenLastCalledWith({
      type: "setBondLimitTarget", slotId: "slot-0", servantId: MASH.id, target: null,
    });
    // Choosing a level must not reach the card and open the servant picker.
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("selects and clears owned Grand CEs independently without support filters or alternatives", async () => {
    const user = userEvent.setup();
    const onUpdateOwnedGrandSlot = vi.fn().mockResolvedValue(undefined);
    const onFormationChange = vi.fn();
    const slots = buildSlots();
    slots[0] = { ...slots[0], servant: MASH, craftEssence: CES[0] };
    const { container } = renderWithTheme(<ContentGrid
      servants={SERVANTS} craftEssences={CES} slots={slots} onFormationChange={onFormationChange}
      onUpdateActiveProject={vi.fn()} onUpdateOwnedGrandSlot={onUpdateOwnedGrandSlot}
      activeProject={{ ...PROJECT, supportServantId: ALTRIA_CASTER.id, slots: PROJECT.slots.map((slot, index) =>
        index === 0 ? { ...slot, servantId: MASH.id, ownedGrandMode: true, ownedGrandCraftEssenceId: 1 } : slot,
      ) }}
    />);
    const owned = within(container.querySelector<HTMLElement>(".slot-card")!);
    expect(owned.queryByRole("button", { name: /^新增/ })).not.toBeInTheDocument();
    await user.click(owned.getByLabelText("选择羁绊礼装"));
    let dialog = screen.getByRole("dialog", { name: "选择冠位牵绊礼装" });
    expect(useCraftEssencePickerData).toHaveBeenCalledWith(CES, true, MASH.id);
    expect(within(dialog).queryByText("满破礼装")).not.toBeInTheDocument();
    await user.click(within(dialog).getByText("Black Grail"));
    expect(onUpdateOwnedGrandSlot).toHaveBeenLastCalledWith("p1", "slot-0", MASH.id, {
      type: "bondCraftEssence", craftEssenceId: 2,
    });

    await user.click(owned.getByLabelText("冠位礼装：Kaleidoscope"));
    dialog = screen.getByRole("dialog", { name: "选择礼装" });
    await user.click(within(dialog).getByText("Black Grail"));
    expect(onUpdateOwnedGrandSlot).toHaveBeenLastCalledWith("p1", "slot-0", MASH.id, {
      type: "grandCraftEssence", craftEssenceId: 2,
    });
    await user.click(owned.getByRole("button", { name: "清除冠位礼装" }));
    expect(onUpdateOwnedGrandSlot).toHaveBeenLastCalledWith("p1", "slot-0", MASH.id, {
      type: "grandCraftEssence", craftEssenceId: null,
    });

    await user.click(owned.getByLabelText("普通礼装：Kaleidoscope"));
    dialog = screen.getByRole("dialog", { name: "选择礼装" });
    await user.click(within(dialog).getByText("Black Grail"));
    expect(onFormationChange).toHaveBeenCalledWith({ type: "setCraftEssences", slotId: "slot-0", craftEssenceIds: [CES[1].id] });
    expect(onUpdateOwnedGrandSlot).toHaveBeenCalledTimes(3);
  });

  it("can clear either owned Grand CE after switching to a catalog without it", async () => {
    const user = userEvent.setup();
    const onUpdateOwnedGrandSlot = vi.fn().mockResolvedValue(undefined);
    const slots = buildSlots();
    slots[0] = { ...slots[0], servant: ALTRIA_SABER };
    const project = {
      ...PROJECT,
      slots: PROJECT.slots.map((slot, index) => index === 0 ? {
        ...slot, servantId: ALTRIA_SABER.id, ownedGrandMode: true,
        ownedGrandBondCraftEssenceId: 2, ownedGrandCraftEssenceId: 2223,
      } : slot),
    };
    const regionalCatalog: CraftEssence[] = [
      ...CES, { id: 2223, rarity: 5, category: "normal", name: "固有时制御" },
    ];
    const grid = (catalog: CraftEssence[]) => <ContentGrid
      servants={[ALTRIA_SABER]} craftEssences={catalog} slots={slots}
      onFormationChange={vi.fn()} onUpdateActiveProject={vi.fn()}
      onUpdateOwnedGrandSlot={onUpdateOwnedGrandSlot} activeProject={project}
    />;
    const { container, rerender } = renderWithTheme(grid(regionalCatalog));
    const owned = within(container.querySelector<HTMLElement>(".slot-card")!);
    expect(owned.getByRole("button", { name: "羁绊礼装：Black Grail" })).toBeVisible();
    expect(owned.getByRole("button", { name: "冠位礼装：固有时制御" })).toBeVisible();

    rerender(grid(CES.slice(0, 1)));
    expect(owned.getByRole("button", { name: "羁绊礼装：未识别 #2" })).toBeVisible();
    expect(owned.getByRole("button", { name: "冠位礼装：未识别 #2223" })).toBeVisible();
    await user.click(owned.getByRole("button", { name: "清除冠位礼装" }));
    await user.click(owned.getByRole("button", { name: "清除羁绊礼装" }));
    expect(onUpdateOwnedGrandSlot.mock.calls).toEqual([
      ["p1", "slot-0", ALTRIA_SABER.id, { type: "grandCraftEssence", craftEssenceId: null }],
      ["p1", "slot-0", ALTRIA_SABER.id, { type: "bondCraftEssence", craftEssenceId: null }],
    ]);
  });

  it("supports managed multi-select for grand CE slots 1 and 3 but keeps slot 2 single-select", async () => {
    const user = userEvent.setup();
    const onUpdateActiveProject = vi.fn();
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT,
          supportGrandMode: true,
          supportGrandCraftEssenceIds: [1, 2, 2],
          supportGrandCraftEssenceIdLists: [[1, 2], [2], [2]],
        }}
        onUpdateActiveProject={onUpdateActiveProject}
      />
    );

    expect(
      screen.getByLabelText("冠位礼装 1：Kaleidoscope等 2 张")
    ).toBeInTheDocument();
    expect(screen.getByLabelText("新增冠位礼装 1")).toBeInTheDocument();
    expect(screen.queryByLabelText("新增冠位礼装 2")).not.toBeInTheDocument();
    expect(screen.getByLabelText("新增冠位礼装 3")).toBeInTheDocument();

    await user.click(screen.getByLabelText("冠位礼装 1：Kaleidoscope等 2 张"));
    expect(await screen.findByRole("dialog", { name: "管理礼装" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "完成" }));

    await user.click(screen.getByLabelText("冠位礼装 2：Black Grail"));
    expect(await screen.findByRole("dialog", { name: "选择冠位牵绊礼装" })).toBeInTheDocument();
  });

  it("requires a pinned servant before offering a grand second-slot CE", async () => {
    const user = userEvent.setup();
    renderWithTheme(<ContentGrid servants={SERVANTS} craftEssences={CES} slots={buildSlots()}
      onFormationChange={vi.fn()} activeProject={{ ...PROJECT, supportGrandMode: true }}
      onUpdateActiveProject={vi.fn()} />);
    await user.click(screen.getByLabelText("选择冠位礼装 2"));
    expect(screen.getByText("请先选择冠位从者")).toBeInTheDocument();
    expect(screen.queryByRole("option")).not.toBeInTheDocument();
  });

  it("stacks grand support craft essences and falls back when card art fails", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "get_craft_essence_card_path") {
        const { craftEssenceId } = (args ?? {}) as { craftEssenceId?: number };
        return craftEssenceId ? `/abs/ces/${craftEssenceId}/card_ce.png` : null;
      }
      return null;
    });

    const { container } = renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT,
          supportGrandMode: true,
          supportGrandCraftEssenceIds: [1, null, 2],
        }}
        onUpdateActiveProject={vi.fn()}
      />
    );

    const supportPortrait = container.querySelector(
      ".servant-portrait.support.grand-support",
    );
    expect(supportPortrait).toBeInTheDocument();
    expect(
      supportPortrait?.closest(".slot-card")?.querySelectorAll(".grand-ce-overlay .grand-ce-slot"),
    ).toHaveLength(3);

    const image = await screen.findByAltText("Kaleidoscope");
    fireEvent.error(image);

    expect(screen.getByText("Kaleidoscope")).toBeInTheDocument();
  });

  it("renders placeholder slots for unconfigured skills so configured chips keep their position", () => {
    // Only the 3rd owned skill and 2nd append skill are configured;
    // the rendered chip rows must still show all 3 owned + 5 append
    // slots (with `-` placeholders) so the user can tell which slot
    // each value belongs to.
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT,
          supportSkillLevelMins: [null, null, 5],
          supportAppendSkillLevelMins: [null, 7, null, null, null],
        }}
        onUpdateActiveProject={vi.fn()}
      />
    );

    expect(screen.getByLabelText("持有技能 1 任意等级")).toBeInTheDocument();
    expect(screen.getByLabelText("持有技能 2 任意等级")).toBeInTheDocument();
    expect(screen.getByLabelText("持有技能 3 至少 5 级")).toBeInTheDocument();
    // Scalar requirements do not add an empty stats row.
    expect(screen.queryByLabelText("宝具任意等级")).not.toBeInTheDocument();

    expect(screen.getByLabelText("追加技能 1 任意等级")).toBeInTheDocument();
    expect(screen.getByLabelText("追加技能 2 至少 7 级")).toBeInTheDocument();
    expect(screen.getByLabelText("追加技能 3 任意等级")).toBeInTheDocument();
    expect(screen.getByLabelText("追加技能 4 任意等级")).toBeInTheDocument();
    expect(screen.getByLabelText("追加技能 5 任意等级")).toBeInTheDocument();
  });

  it("renders only the stats row when only NP is configured", () => {
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT,
          supportNoblePhantasmLevelMin: 5,
        }}
        onUpdateActiveProject={vi.fn()}
      />
    );

    expect(screen.getByLabelText("宝具至少 5 级")).toBeInTheDocument();
    expect(screen.queryByLabelText("持有技能 1 任意等级")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("持有技能 2 任意等级")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("持有技能 3 任意等级")).not.toBeInTheDocument();
    expect(
      screen.queryByLabelText("追加技能 1 任意等级"),
    ).not.toBeInTheDocument();
  });

  it("hides the append row when unconfigured", () => {
    // NP / owned skills set, append untouched: the append row should
    // not render any placeholder chips since there's nothing real to
    // align against in that row.
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT,
          supportNoblePhantasmLevelMin: 4,
          supportSkillLevelMins: [10, null, null],
        }}
        onUpdateActiveProject={vi.fn()}
      />
    );

    expect(screen.getByLabelText("持有技能 1 至少 10 级")).toBeInTheDocument();
    expect(
      screen.queryByLabelText("追加技能 1 任意等级"),
    ).not.toBeInTheDocument();
  });

  it("styles skill level picker options by requirement threshold", async () => {
    const user = userEvent.setup();
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT,
          supportSkillLevelMins: [5, null, null],
        }}
        onUpdateActiveProject={vi.fn()}
      />
    );

    await user.click(screen.getByLabelText("编辑助战筛选设置"));
    await user.click(screen.getByRole("button", { name: "持有技能 1" }));

    const picker = await screen.findByRole("radiogroup", { name: "技能等级选择" });
    const pickerScope = within(picker);
    expect(pickerScope.getByRole("radio", { name: "4" })).toHaveClass("hint");
    expect(pickerScope.getByRole("radio", { name: "5" })).toHaveClass("current");
    expect(pickerScope.getByRole("radio", { name: "6" })).toHaveClass("meets");
  });

  it("uses threshold picker styling for noble phantasm levels", async () => {
    const user = userEvent.setup();
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT,
          supportNoblePhantasmLevelMin: 3,
        }}
        onUpdateActiveProject={vi.fn()}
      />
    );

    await user.click(screen.getByLabelText("编辑助战筛选设置"));
    await user.click(screen.getByRole("button", { name: "宝具等级" }));
    const npPicker = await screen.findByRole("radiogroup", {
      name: "宝具等级选择",
    });
    const pickerScope = within(npPicker);
    expect(pickerScope.queryByRole("radio", { name: "6" })).not.toBeInTheDocument();
    expect(pickerScope.getByRole("radio", { name: "2" })).toHaveClass("hint");
    expect(pickerScope.getByRole("radio", { name: "3" })).toHaveClass("current");
    expect(pickerScope.getByRole("radio", { name: "4" })).toHaveClass("meets");
  });

  it("does not apply level picker changes when cancelled", async () => {
    const user = userEvent.setup();
    renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={buildSlots()}
        onFormationChange={vi.fn()}
        activeProject={{
          ...PROJECT,
          supportNoblePhantasmLevelMin: 3,
          supportSkillLevelMins: [5, null, null],
        }}
        onUpdateActiveProject={vi.fn()}
      />
    );

    await user.click(screen.getByLabelText("编辑助战筛选设置"));
    const npButton = screen.getByRole("button", { name: "宝具等级" });
    await user.click(npButton);
    await user.click(await screen.findByRole("radio", { name: "4" }));
    await user.click(screen.getByRole("button", { name: "取消等级选择" }));
    expect(npButton).toHaveTextContent("3");

    const skillButton = screen.getByRole("button", { name: "持有技能 1" });
    await user.click(skillButton);
    await user.click(await screen.findByRole("radio", { name: "7" }));
    await user.click(screen.getByRole("button", { name: "取消等级选择" }));
    expect(skillButton).toHaveTextContent("5");
  });

  it("retains saved support conditions after closing without picking a card", async () => {
    const user = userEvent.setup();
    const save = vi.fn().mockResolvedValue(undefined);
    const slots = buildSlots();
    const project = { ...PROJECT, supportGrandMode: true, supportServantId: ALTRIA_CASTER.id };
    const grid = (current: Project) => <ContentGrid servants={SERVANTS} craftEssences={CES}
      slots={slots} onFormationChange={vi.fn()} activeProject={current} onUpdateActiveProject={save} />;
    const { rerender } = renderWithTheme(grid(project));
    await user.click(screen.getByLabelText("选择冠位礼装 2"));
    await user.click(screen.getByRole("switch", { name: "满破礼装" }));
    const first = save.mock.calls[0][0];
    expect(first.supportGrandCraftEssenceMlbRequired[1]).toBe(false);
    rerender(grid({ ...project, ...first }));
    await user.click(screen.getByLabelText("冠位牵绊礼装形态"));
    await user.click(await screen.findByRole("option", { name: "冠位连接牵绊" }));
    expect(save).toHaveBeenLastCalledWith({ supportGrandBondCeMode: "bondNp" });
    rerender(grid({ ...project, ...first, supportGrandBondCeMode: "bondNp" }));
    await user.keyboard("{Escape}");
    await user.click(screen.getByLabelText("选择冠位礼装 2"));
    expect(screen.getByRole("switch", { name: "满破礼装" })).not.toBeChecked();
    expect(screen.getByLabelText("冠位牵绊礼装形态")).toHaveTextContent("冠位连接牵绊");
    expect(save).toHaveBeenCalledTimes(2);
  });

  it("keeps unapplied support drafts while managing craft essences", async () => {
    const user = userEvent.setup();
    const onUpdateActiveProject = vi.fn();
    renderWithTheme(<ContentGrid servants={SERVANTS} craftEssences={CES} slots={buildSlots()}
      onFormationChange={vi.fn()} activeProject={PROJECT} onUpdateActiveProject={onUpdateActiveProject} />);
    await user.click(screen.getByRole("button", { name: "助战筛选设置" }));
    await user.type(screen.getByRole("spinbutton", { name: "从者等级" }), "120");
    await user.click(screen.getByRole("button", { name: "配置助战礼装" }));
    expect(await screen.findByRole("dialog", { name: "管理礼装" })).toBeInTheDocument();
    await user.click(screen.getByText("添加礼装"));
    await user.click(await screen.findByText("Black Grail"));
    expect(screen.getByRole("dialog", { name: "管理礼装" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "完成" }));
    expect(screen.getByRole("dialog", { name: "助战筛选设置" })).toBeInTheDocument();
    expect(screen.getByRole("spinbutton", { name: "从者等级" })).toHaveValue(120);
    expect(onUpdateActiveProject).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "应用并关闭" }));
    expect(onUpdateActiveProject).toHaveBeenCalledWith(expect.objectContaining({ supportServantLevelMin: 120 }));
  });

  // --- Rarity frame --------------------------------------------------

  it("tags the portrait frame class by servant rarity", () => {
    // 1-2 ★ → brass, 3 ★ → silver, 4-5 ★ → gold. Slot 0 holds Mash
    // (4 ★ → gold), slot 1 holds Altria Caster (5 ★ → also gold);
    // the support row is empty so it stays default-framed.
    const slots = buildSlots();
    slots[0] = { ...slots[0], servant: MASH };
    slots[1] = { ...slots[1], servant: ALTRIA_CASTER };

    const { container } = renderWithTheme(
      <ContentGrid
        servants={SERVANTS}
        craftEssences={CES}
        slots={slots}
        onFormationChange={vi.fn()}
        activeProject={PROJECT}
        onUpdateActiveProject={vi.fn()}
      />
    );

    const portraits = container.querySelectorAll(".servant-portrait");
    expect(portraits).toHaveLength(6);
    // Filled slots get a rarity class (gold for both fixtures).
    expect(portraits[0].className).toMatch(/\brarity-gold\b/);
    expect(portraits[1].className).toMatch(/\brarity-gold\b/);
    // Empty slots get no rarity class — only the default frame applies.
    for (let i = 2; i < portraits.length; i++) {
      expect(portraits[i].className).not.toMatch(/\brarity-/);
    }
  });
});
