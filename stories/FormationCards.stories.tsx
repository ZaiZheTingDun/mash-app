import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, fn, within, userEvent } from "storybook/test";
import { craftEssences, previewPinRead, previewPinnedSupport, previewServantCatalog } from "../.storybook/tauri";
import { ContentGrid, type SlotItem } from "../src/features/team/ContentGrid";
import { createInitialProjectSlots } from "../src/features/team/projectSlots";
import { editPreviewProject } from "../src/projectDevMock";
import type { CraftEssence } from "../src/types/craftEssence";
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
    apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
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
  beforeEach: ({ args }) => previewServantCatalog(args.servants),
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
const presets = formation(true, false);
presets.activeProject.slots[0].emptyGrandMode = "grand";
presets.activeProject.slots[1].emptyGrandMode = "auto";

export const EmptyModes: Story = {
  name: "空槽补全模式",
  args: presets,
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    const trigger = canvas.getByLabelText("第 1 位补全模式");
    await expect(trigger).toHaveTextContent("冠位");
    await expect(canvas.getByLabelText("第 2 位补全模式")).toHaveTextContent("自动");
    trigger.focus();
    await userEvent.keyboard("{Enter}");
    await within(canvasElement.ownerDocument.body).findByRole("option", { name: "自动" });
    await userEvent.keyboard("{End}{Enter}");
    await expect(args.onFormationChange).toHaveBeenCalledWith({ type: "setEmptyGrandMode", slotId: "slot-0", mode: "auto" });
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
function bondLimitFormation() {
  const { slots, activeProject } = formation(false, false);
  activeProject.slots[0] = { ...activeProject.slots[0], bondLimitTarget: 14 };
  return { slots, activeProject, bondLimitReleaseSupported: true };
}

export const BondLimitRelease: Story = {
  name: "自动喂梦火",
  args: bondLimitFormation(),
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByRole("button", { name: "自动喂梦火：到 14 级" })).toHaveTextContent("梦火 14");
    await userEvent.click(canvas.getByRole("button", { name: "自动喂梦火：关闭" }));
    const menu = within(canvasElement.ownerDocument.body);
    await userEvent.click(await menu.findByRole("menuitemradio", { name: "12 级" }));
    await expect(args.onFormationChange).toHaveBeenCalledWith(expect.objectContaining({ type: "setBondLimitTarget", target: 12 }));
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

const candidates: Servant[] = [
  {id: 2, variantKey: "2:1", name_cn: "阿尔托莉雅·潘德拉贡", name_jp: "アルトリア・ペンドラゴン", name_en: "", class: "Saber", rarity: 5, noblePhantasmName: "誓约胜利之剑"},
  {id: 284, variantKey: "284:1", name_cn: "阿尔托莉雅·卡斯特", name_jp: "アルトリア・キャスター", name_en: "", class: "Caster", rarity: 5, noblePhantasmName: "环抱着你的希望之星"},
  {id: 316, variantKey: "316:1", name_cn: "奥伯龙", name_jp: "オベロン", name_en: "", class: "Pretender", rarity: 5, noblePhantasmName: "于彼方点缀的梦之童话"},
  {id: 215, variantKey: "215:1", name_cn: "斯卡哈·斯卡蒂", name_jp: "スカサハ＝スカディ", name_en: "", class: "Caster", rarity: 5, noblePhantasmName: "通往死亡满溢的魔境之门"},
  {id: 150, variantKey: "150:1", name_cn: "梅林", name_jp: "マーリン", name_en: "", class: "Caster", rarity: 5, noblePhantasmName: "永世隔绝的理想乡"},
  {id: 37, variantKey: "37:1", name_cn: "诸葛孔明〔埃尔梅罗Ⅱ世〕", name_jp: "諸葛孔明〔エルメロイⅡ世〕", name_en: "", class: "Caster", rarity: 5, noblePhantasmName: "石兵八阵"},
  {id: 258, variantKey: "258:1", name_cn: "陈宫", name_jp: "陳宮", name_en: "", class: "Caster", rarity: 2, noblePhantasmName: "掎角一阵"},
  {id: 1, variantKey: "1:1", name_cn: "玛修·基列莱特", name_jp: "マシュ・キリエライト", name_en: "", class: "Shielder", rarity: 4, noblePhantasmName: "假想宝具 拟似展开/人理之础"},
  {id: 16, variantKey: "16:1", name_cn: "阿拉什", name_jp: "アーラシュ", name_en: "", class: "Archer", rarity: 1, noblePhantasmName: "流星一条"},
  {id: 11, variantKey: "11:1", name_cn: "卫宫", name_jp: "エミヤ", name_en: "", class: "Archer", rarity: 4, noblePhantasmName: "无限剑制"},
  {id: 12, variantKey: "12:1", name_cn: "吉尔伽美什", name_jp: "ギルガメッシュ", name_en: "", class: "Archer", rarity: 5, noblePhantasmName: "天地乖离开辟之星"},
  {id: 17, variantKey: "17:1", name_cn: "库·丘林", name_jp: "クー・フーリン", name_en: "", class: "Lancer", rarity: 3, noblePhantasmName: "穿刺死棘之枪"},
  {id: 85, variantKey: "85:1", name_cn: "迦尔纳", name_jp: "カルナ", name_en: "", class: "Lancer", rarity: 5, noblePhantasmName: "日轮啊，顺从死亡"},
  {id: 196, variantKey: "196:1", name_cn: "埃列什基伽勒", name_jp: "エレシュキガル", name_en: "", class: "Lancer", rarity: 5, noblePhantasmName: "灵峰踏抱冥府之鞴"},
  {id: 206, variantKey: "206:1", name_cn: "阿喀琉斯", name_jp: "アキレウス", name_en: "", class: "Rider", rarity: 5, noblePhantasmName: "疾风怒涛的不死战车"},
  {id: 154, variantKey: "154:1", name_cn: "“山中老人”", name_jp: "“山の翁”", name_en: "", class: "Assassin", rarity: 5, noblePhantasmName: "死告天使"},
  {id: 239, variantKey: "239:1", name_cn: "迦摩", name_jp: "カーマ", name_en: "", class: "Assassin", rarity: 5, noblePhantasmName: "持爱却枯，无恋也"},
  {id: 51, variantKey: "51:1", name_cn: "坂田金时", name_jp: "坂田金時", name_en: "", class: "Berserker", rarity: 5, noblePhantasmName: "黄金冲击"},
  {id: 59, variantKey: "59:1", name_cn: "贞德", name_jp: "ジャンヌ・ダルク", name_en: "", class: "Ruler", rarity: 5, noblePhantasmName: "吾主在此"},
  {id: 106, variantKey: "106:1", name_cn: "贞德〔Alter〕", name_jp: "ジャンヌ・ダルク〔オルタ〕", name_en: "", class: "Avenger", rarity: 5, noblePhantasmName: "咆哮吧，吾之愤怒"},
  {id: 166, variantKey: "166:1", name_cn: "BB", name_jp: "ＢＢ", name_en: "", class: "Moon Cancer", rarity: 4, noblePhantasmName: "C.C.C."},
  {id: 209, variantKey: "209:1", name_cn: "冲田总司〔Alter〕", name_jp: "沖田総司〔オルタ〕", name_en: "", class: "Alterego", rarity: 5, noblePhantasmName: "绝剑·无穹三段"},
  {id: 198, variantKey: "198:1", name_cn: "葛饰北斋", name_jp: "葛飾北斎", name_en: "", class: "Foreigner", rarity: 5, noblePhantasmName: "富岳三十六景"},
  {id: 377, variantKey: "377:1", name_cn: "所多玛之兽／德拉科", name_jp: "ソドムズビースト／ドラコー", name_en: "", class: "Beast", rarity: 5, noblePhantasmName: "拥抱融解的黄金剧场"},
  {id: 3, variantKey: "3:1", name_cn: "阿尔托莉雅·潘德拉贡〔Alter〕", name_jp: "アルトリア・ペンドラゴン〔オルタ〕", name_en: "", class: "Saber", rarity: 4, noblePhantasmName: "誓约胜利之剑"},
  {id: 5, variantKey: "5:1", name_cn: "尼禄·克劳狄乌斯", name_jp: "ネロ・クラウディウス", name_en: "", class: "Saber", rarity: 4, noblePhantasmName: "童女讴歌的荣华帝政"},
  {id: 142, variantKey: "142:1", name_cn: "伊什塔尔", name_jp: "イシュタル", name_en: "", class: "Archer", rarity: 5, noblePhantasmName: "山脉震撼明星之薪"},
  {id: 177, variantKey: "177:1", name_cn: "尼托克丽丝", name_jp: "ニトクリス", name_en: "", class: "Assassin", rarity: 4, noblePhantasmName: "洗刷污秽吧，青色美丽的尼罗河"},
  {id: 386, variantKey: "386:1", name_cn: "阿尔托莉雅·卡斯特", name_jp: "アルトリア・キャスター", name_en: "", class: "Berserker", rarity: 5, noblePhantasmName: "承继宿愿希望之剑"},
  {id: 357, variantKey: "357:1", name_cn: "斯卡哈·斯卡蒂", name_jp: "スカサハ＝スカディ", name_en: "", class: "Ruler", rarity: 5, noblePhantasmName: "通往生命满溢的大海之门"},
  {id: 114, variantKey: "114:1", name_cn: "源赖光", name_jp: "源頼光", name_en: "", class: "Berserker", rarity: 5, noblePhantasmName: "牛王招雷·天网恢恢"},
  {id: 120, variantKey: "120:1", name_cn: "尼托克丽丝", name_jp: "ニトクリス", name_en: "", class: "Caster", rarity: 4, noblePhantasmName: "冥镜宝典"},
];

const pinArgs = { ...formation(true, false), servants: candidates, pinSupportEnabled: true };

export const PinnedSupportLoading: Story = {
  name: "固定助战 · 读取中",
  args: { ...formation(false, true), pinSupportEnabled: true },
  beforeEach: () => previewPinRead("loading"),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(await canvas.findByText("正在读取助战…")).toBeVisible();
    await expect(canvas.queryByLabelText("编辑助战筛选设置")).toBeNull();
    await expect(canvas.getByLabelText("礼装：万华镜")).toBeVisible();
  },
};

export const PinnedSupportReadError: Story = {
  name: "固定助战 · 读取失败后重试",
  args: { ...formation(false, true), pinSupportEnabled: true },
  beforeEach: () => previewPinRead("failed"),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(await canvas.findByText("固定状态未知")).toBeVisible();
    await expect(canvas.queryByLabelText("编辑助战筛选设置")).toBeNull();
    await userEvent.click(canvas.getByRole("button", { name: "重新读取" }));
    await expect(await canvas.findByLabelText("编辑助战筛选设置")).toBeVisible();
  },
};

export const PinnedSupportPicker: Story = {
  name: "固定助战 · 选择游戏画面中的助战",
  args: pinArgs,
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.pointer({ keys: "[MouseRight]", target: await body.findByText("助战") });
    await userEvent.click(await body.findByRole("menuitem", { name: "固定助战" }));
    await body.findByRole("button", { name: /星空下的迦勒底御主/ });
  },
};

export const PinnedSupport: Story = {
  name: "固定助战 · 完整立绘",
  args: pinArgs,
  beforeEach: async () => { await previewPinnedSupport("0"); },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(await canvas.findByTitle("星空下的迦勒底御主")).toBeVisible();
    await expect(canvas.getByTitle("玛修·基列莱特")).toBeVisible();
  },
};

export const PinnedSupportFallback: Story = {
  name: "固定助战 · 从者身份未确认",
  args: pinArgs,
  beforeEach: async () => { await previewPinnedSupport("1"); },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(await canvas.findByText("从者身份未确认")).toBeVisible();
    await expect(canvas.getByTitle("未识别")).toBeVisible();
    await expect(canvas.queryByRole("img")).toBeNull();
    await expect(canvas.queryByText(/无法确认是否与配置一致/)).toBeNull();
  },
};

export const PinnedSupportMismatch: Story = {
  name: "固定助战 · 从者与配置不一致",
  args: { ...grandFormation(true), pinSupportEnabled: true },
  beforeEach: async () => {
    await previewPinnedSupport("0", "固定的是玛修·基列莱特，战斗仍按斯卡哈·斯卡蒂的指令执行，请检查技能和出卡。");
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(await canvas.findByLabelText("固定助战配置提醒")).toBeVisible();
    await expect(canvas.getByRole("img", { name: "玛修·基列莱特" })).toBeVisible();
    await expect(canvas.queryByText(/仍按斯卡哈/)).toBeNull();
  },
};

export const PinnedSupportPreview: Story = {
  name: "固定助战 · 查看原始截图",
  args: pinArgs,
  beforeEach: async () => { await previewPinnedSupport("1"); },
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(await body.findByRole("button", { name: "查看原始截图" }));
    await expect(await body.findByAltText("固定时选中的助战行")).toBeVisible();
  },
};

export const ServantPicker: Story = {
  name: "选择从者", args: { ...formation(true, false), servants: candidates },
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(body.getAllByText("选择从者")[0]);
    await body.findByText("阿尔托莉雅·潘德拉贡");
  },
};

export const ServantGrid: Story = {
  name: "从者网格", args: ServantPicker.args,
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(body.getAllByText("选择从者")[0]);
    await body.findByText("阿尔托莉雅·潘德拉贡");
    await userEvent.click(body.getByRole("button", { name: "切换为网格布局" }));
    await body.findByRole("button", { name: "调整头像大小（当前：中）" });
  },
};

export const ServantSearch: Story = {
  name: "选择从者 · 搜索花名", args: ServantPicker.args,
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(body.getAllByText("选择从者")[0]);
    await userEvent.type(await body.findByRole("textbox", { name: "搜索从者" }), "C呆");
    const match = await body.findByRole("option", { name: /阿尔托莉雅·卡斯特/ });
    await expect(match).toHaveTextContent("环抱着你的希望之星");
    await expect(body.getByText("1 位")).toBeVisible();
  },
};

export const EssencePicker: Story = {
  name: "选择礼装", args: formation(true, false),
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(body.getByLabelText("选择礼装"));
    await body.findByText("迦勒底午茶时光");
  },
};

function grandFormation(support: boolean) {
  const { activeProject, slots } = formation(true, false);
  if (support) {
    activeProject.supportGrandMode = true;
    activeProject.supportServantId = 215;
    activeProject.supportGrandBondCeMode = "bondNp";
  } else {
    slots[0].servant = candidates[0];
    activeProject.slots[0] = { ...activeProject.slots[0], servantId: 2, ownedGrandMode: true };
  }
  return { activeProject, slots, servants: candidates };
}

const swapEssences: CraftEssence[] = [
  { id: 330, name: "迦勒底午餐时光", rarity: 5, category: "manaExchange" },
  { id: 910, name: "迦勒底午茶时光", rarity: 5, category: "manaExchange" },
  { id: 988, name: "贝拉·丽莎", rarity: 5, category: "manaExchange" },
  { id: 80, name: "蒙娜丽莎", rarity: 5, category: "manaExchange" },
  { id: 191, name: "星之王冠", rarity: 4, category: "bond" },
  { id: 862, name: "诸神遗留之爱", rarity: 4, category: "bond" },
];

function swapProject(): Project {
  const { activeProject } = grandFormation(true);
  activeProject.slots[0] = {
    ...activeProject.slots[0], servantId: 2, ownedGrandMode: true,
    craftEssenceId: 330, craftEssenceIds: [330],
    ownedGrandBondCraftEssenceId: 191, ownedGrandCraftEssenceId: 910,
  };
  activeProject.slots[1].servantId = 37;
  return {
    ...activeProject,
    supportGrandCraftEssenceIds: [910, 862, 80],
    supportGrandCraftEssenceIdLists: [[910, 988], [862], [80]],
    supportGrandCraftEssenceMlbRequired: [true, false, false],
  };
}

function SwapFormation({ servants }: { servants: Servant[] }) {
  const [project, setProject] = useState(swapProject);
  const slots = project.slots.map(slot => ({
    ...slot,
    servant: servants.find(s => s.id === slot.servantId) ?? null,
    craftEssence: swapEssences.find(ce => ce.id === slot.craftEssenceId) ?? null,
  }));
  async function edit(command: Parameters<typeof editPreviewProject>[0], args: Record<string, unknown>) {
    const projects = [project];
    editPreviewProject(command, { projectId: project.id, ...args }, {
      projects, battleScenesByProject: new Map(), advancedBattleScenesByProject: new Map(),
      bondCeId: id => id === 215 ? 862 : undefined,
    });
    setProject(projects[0]);
  }
  return (
    <ContentGrid
      activeProject={project} servants={servants} craftEssences={swapEssences} slots={slots}
      onFormationChange={change => change.type === "deleteServant"
        ? edit("delete_slot_servant", { slotId: change.slotId })
        : edit("mutate_formation", { change })}
      onUpdateActiveProject={patch => edit("patch_project", { patch })}
      onUpdateOwnedGrandSlot={(_, slotId, servantId, change) =>
        edit("update_owned_grand_slot", { slotId, servantId, change })}
    />
  );
}

export const Swaps: Story = {
  name: "交换从者和礼装",
  args: { servants: candidates },
  render: ({ servants }) => <SwapFormation servants={servants} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByLabelText("冠位礼装 1：迦勒底午茶时光等 2 张")).toBeVisible();
    await expect(canvas.getByLabelText("选择礼装")).toBeVisible();
  },
};

export const OwnedBond: Story = {
  name: "自有冠位牵绊礼装", args: grandFormation(false),
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(body.getByLabelText("选择羁绊礼装"));
    await body.findByText("星之王冠");
  },
};

export const SupportBond: Story = {
  name: "助战冠位牵绊礼装", args: grandFormation(true),
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(body.getByLabelText("选择冠位礼装 2"));
    await body.findByText("诸神遗留之爱");
  },
};

export const ManageSupport: Story = {
  name: "助战礼装管理", args: formation(false, true),
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(body.getByLabelText("编辑助战筛选设置"));
    await userEvent.click(await body.findByLabelText("配置助战礼装"));
    await userEvent.click(await body.findByText("添加礼装"));
    await body.findByText("迦勒底午茶时光");
  },
};
