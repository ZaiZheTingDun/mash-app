import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, within } from "storybook/test";
import { craftEssences } from "../.storybook/tauri";
import { ContentGrid, type SlotItem } from "../src/features/team/ContentGrid";
import { createInitialProjectSlots } from "../src/features/team/projectSlots";
import type { Project } from "../src/types/project";
import type { Servant } from "../src/types/servant";

const servants: Servant[] = [
  { id: 1, variantKey: "1", name_cn: "玛修", name_jp: "マシュ", name_en: "Mash", class: "Shielder", rarity: 4 },
  { id: 37, variantKey: "37", name_cn: "诸葛孔明〔埃尔梅罗二世〕", name_jp: "諸葛孔明", name_en: "Zhuge Liang", class: "Caster", rarity: 5 },
  { id: 284, variantKey: "284", name_cn: "阿尔托莉雅·卡斯特", name_jp: "アルトリア・キャスター", name_en: "Altria Caster", class: "Caster", rarity: 5 },
];

function formation(empty: boolean, support: boolean) {
  const slots: SlotItem[] = createInitialProjectSlots().map(({ id, type }, index) => ({
    id, type,
    servant: !empty && index < 2 ? servants[index] : null,
    craftEssence: !empty && index === 0 ? craftEssences[0] : null,
  }));
  const activeProject: Project = {
    id: "preview", name: "日常周回", repeatMission: false,
    slots: createInitialProjectSlots().map((slot, index) => {
      const { servant, craftEssence } = slots[index];
      return {
        ...slot,
        servantId: servant?.id ?? null,
        servantVariantKey: servant?.variantKey ?? null,
        craftEssenceId: craftEssence?.id ?? null,
        craftEssenceIds: craftEssence ? [craftEssence.id] : [],
      };
    }),
    supportServantId: support ? servants[2].id : null,
    supportServantLevelMin: support ? 90 : null,
    supportNoblePhantasmLevelMin: support ? 5 : null,
    supportSkillLevelMins: support ? [10, 10, 10] : [null, null, null],
  };
  return { slots, activeProject };
}

const meta = {
  id: "formation-cards",
  title: "业务组件/编队卡片",
  component: ContentGrid,
  parameters: { controls: { disable: true } },
  args: {
    servants, craftEssences,
    ...formation(false, false),
    onFormationChange: fn(async () => {}),
    onUpdateActiveProject: fn(async () => {}),
    onUpdateOwnedGrandSlot: fn(async () => {}),
  },
} satisfies Meta<typeof ContentGrid>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Empty: Story = {
  name: "空队伍",
  args: formation(true, false),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getAllByText("选择从者")).toHaveLength(5);
    await expect(canvas.getByLabelText("选择礼装")).toBeVisible();
  },
};
export const Party: Story = {
  name: "从者与礼装",
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("玛修")).toBeVisible();
    await expect(canvas.getByLabelText("礼装：万华镜")).toBeVisible();
  },
};
export const Support: Story = {
  name: "指定助战与技能要求",
  args: formation(false, true),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("阿尔托莉雅·卡斯特")).toBeVisible();
    await expect(canvas.getByLabelText("编辑助战筛选设置")).toBeVisible();
    await expect(canvas.getByLabelText("持有技能 1 至少 10 级")).toBeVisible();
  },
};
