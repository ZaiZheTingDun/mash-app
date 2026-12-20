import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, within } from "storybook/test";
import { SectionHeading } from "../src/components/common/SectionHeading";
import { CommandWorkspace } from "../src/features/battle/CommandWorkspace";
import { EnemyTargetSelector } from "../src/features/battle/EnemyTargetSelector";
import { AdvancedCommandCardButton } from "../src/features/advanced/AdvancedCommandCardButton";
import { GrandCardStrategyPanel } from "../src/features/advanced/AdvancedGrandStrategyPanel";
import { GrandAttackEditor } from "../src/features/advanced/GrandAttackEditor";
import { defaultCommandCard, defaultRuleSlot, RULE_COLOR_OPTIONS } from "../src/features/advanced/advancedCommandModel";
import { toPartyMembers } from "../src/features/team/partyServants";
import type { AdvancedBattleTurn, AdvancedCommandCardCondition } from "../src/types/command";
import type { GrandCardRuleSlotConfig, GrandCardStrategy, GrandRuleColor } from "../src/types/project";

const meta = {
  id: "command-cards",
  title: "业务组件/指令卡",
  decorators: [
    (Story, { parameters }) => parameters.withSidebar ? (
      <CommandWorkspace advanced={parameters.grand} wave={0} waveCount={3} turn={parameters.grand ? 1 : 0} turns={[{ id: "1" }, { id: "2" }]}
        step="attack" onStep={fn()} onTurn={fn()} onWave={fn()}
        onAddWave={fn()} onDeleteWave={fn()} onAddTurn={fn()} onDeleteTurn={fn()}>
        <Story />
      </CommandWorkspace>
    ) : (
      <div className="command-workspace is-grand command-preview" style={{ maxWidth: parameters.commandWidth }}>
        <div className="command-content">
          <div className="command-scroll-region">
            <fieldset className="command-edit-surface"><Story /></fieldset>
          </div>
        </div>
      </div>
    ),
  ],
} satisfies Meta;
export default meta;

function PreparedTarget() {
  const [target, setTarget] = useState<string | null>(null);
  return <EnemyTargetSelector value={target} preparationTarget="enemy_2" onChange={setTarget} />;
}

export const PreparationTarget: StoryObj = {
  name: "敌方目标 · 准备阶段已选敌",
  render: () => <PreparedTarget />,
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(canvas.getByRole("button", { name: "敌人 3" }));
    await expect(canvas.getByText("准备阶段最后选中敌人 2，攻击前选择敌人 3")).toBeVisible();
    await userEvent.click(canvas.getByRole("button", { name: "清除目标" }));
    await expect(canvas.getByText("准备阶段最后选中敌人 2，攻击前不再选敌")).toBeVisible();
  },
};

const partyMembers = toPartyMembers([
  { id: 37, variantKey: "37:1", name_cn: "诸葛孔明〔埃尔梅罗二世〕", name_jp: "", name_en: "", class: "Caster", rarity: 5, noblePhantasmCard: "arts" },
  { id: 2, variantKey: "2:1", name_cn: "阿尔托莉雅·潘德拉贡", name_jp: "", name_en: "", class: "Saber", rarity: 5, noblePhantasmCard: "buster" },
]);

const initialCards: AdvancedCommandCardCondition[] = [
  { ...defaultCommandCard(0), suit: "buster" },
  { ...defaultCommandCard(1), suit: "arts" },
  { ...defaultCommandCard(2), suit: "quick" },
  defaultCommandCard(3),
  { ...defaultCommandCard(4), servant: "servant_1", servantId: 37, suit: "arts", minCritChance: 80 },
];

function StartupCards({ onChange }: { onChange: (card: AdvancedCommandCardCondition) => void }) {
  const [cards, setCards] = useState(initialCards);
  function cycleSuit(card: AdvancedCommandCardCondition) {
    const index = RULE_COLOR_OPTIONS.indexOf(card.suit);
    const next = { ...card, suit: RULE_COLOR_OPTIONS[(index + 1) % RULE_COLOR_OPTIONS.length] };
    setCards(cards.map((item) => item.slot === card.slot ? next : item));
    onChange(next);
  }
  return (
    <section className="battle-phase advanced-strategy-section">
      <SectionHeading rail english="STARTUP">启动条件</SectionHeading>
      <div className="advanced-card-row">
        {cards.map((card) => (
          <AdvancedCommandCardButton key={card.slot} card={card} partyMembers={partyMembers}
            faces={{}} onClick={() => cycleSuit(card)} />
        ))}
      </div>
    </section>
  );
}

export const Startup: StoryObj<typeof StartupCards> = {
  name: "启动条件 · 点击切换卡色",
  args: { onChange: fn() },
  render: (args) => <StartupCards {...args} />,
};

function command(color: GrandRuleColor): GrandCardRuleSlotConfig {
  return { ...defaultRuleSlot(), kind: "command", color };
}

const initialStrategy: GrandCardStrategy = {
  customRules: [
    { id: "mighty", name: "自定义规则", slots: [command("buster"), command("arts"), command("quick")] },
    { id: "np", name: "先释放宝具再补任意指令卡", slots: [
      { kind: "np", color: "any", slotIndex: 0, servantId: 37 },
      command("any"),
      defaultRuleSlot(),
    ] },
  ],
};

function RulePanel({ initial = initialStrategy, onChange }: {
  initial?: GrandCardStrategy;
  onChange: (strategy: GrandCardStrategy) => void;
}) {
  const [strategy, setStrategy] = useState(initial);
  return (
    <GrandCardStrategyPanel embedded partyMembers={partyMembers} faces={{}} strategy={strategy}
      onChange={(next) => { setStrategy(next); onChange(next); }} />
  );
}

export const Rules: StoryObj<typeof RulePanel> = {
  name: "规则排序 · 宝具与长名称",
  args: { onChange: fn() },
  render: (args) => <RulePanel {...args} />,
};

export const Workspace: StoryObj<typeof RulePanel> = {
  ...Rules,
  name: "指令导航与出卡规则",
  parameters: { withSidebar: true },
};

function GrandTurn({ autoSwap = false }: { autoSwap?: boolean }) {
  const [turn, setTurn] = useState<AdvancedBattleTurn>({
    id: "2",
    actions: [],
    grandCardStrategy: initialStrategy,
    attackPriority: [
      { id: "np", card: "servant_2_np" },
      { id: "second", card: null },
      { id: "third", card: null },
      { id: "fallback", card: "servant_3_quick" },
    ],
  });
  const members = toPartyMembers([
    { id: 478, variantKey: "478:1", name_cn: "泳装莉莉丝", name_jp: "", name_en: "", class: "Lancer", rarity: 5 },
    ...partyMembers.map(member => member.servant),
    { id: 65, variantKey: "65:1", name_cn: "德雷克", name_jp: "", name_en: "", class: "Rider", rarity: 5 },
    null, null,
  ]);
  return <GrandAttackEditor turn={turn} members={members}
    autoOrderChangeSlot={autoSwap ? 3 : null}
    attackOrder={autoSwap ? [0, 1, 2, 3, null, null] : [3, 1, 2, null, null, null]}
    faces={{}} onChange={setTurn} />;
}

export const GrandAutomaticSwap: StoryObj = {
  name: "戴冠战 · 普通出卡与自动换位",
  parameters: { withSidebar: true, grand: true },
  render: () => <GrandTurn autoSwap />,
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(canvas.getByRole("button", { name: "普通出卡" }));
    await userEvent.click(canvas.getAllByRole("button", { name: "未设置攻击" })[0]);
    await expect(canvas.getByRole("button", { name: "泳装莉莉丝" })).toBeVisible();
    await expect(canvas.getByRole("button", { name: "德雷克" })).toBeVisible();
  },
};

export const GrandNormalAttack: StoryObj = {
  name: "戴冠战 · 普通出卡与递补从者",
  parameters: { withSidebar: true, grand: true },
  render: () => <GrandTurn />,
  play: async ({ canvas, userEvent }) => {
    const normal = canvas.getByRole("button", { name: "普通出卡" });
    await userEvent.click(normal);
    await userEvent.click(canvas.getAllByRole("button", { name: "未设置攻击" })[0]);
    await expect(canvas.queryByRole("button", { name: "泳装莉莉丝" })).not.toBeInTheDocument();
    await userEvent.click(canvas.getByRole("button", { name: "德雷克" }));
    await userEvent.click(canvas.getByRole("button", { name: "蓝卡" }));
    await userEvent.click(canvas.getAllByRole("button", { name: "选择纹章" })[0]);
    const dialog = await within(document.body).findByRole("dialog");
    await userEvent.click(await within(dialog).findByRole("button", { name: /纹章：人类/ }));
    await userEvent.click(canvas.getByRole("button", { name: "戴冠战策略" }));
    await expect(canvas.getByRole("button", { name: "第 1 张，任意从者，指令卡，红" })).toBeVisible();
    await userEvent.click(normal);
    await expect(canvas.getByRole("button", { name: "德雷克 蓝卡攻击" })).toBeVisible();
    await expect(await canvas.findByRole("button", { name: "更换纹章，纹章：人类" })).toBeVisible();
  },
};

export const Narrow: StoryObj<typeof RulePanel> = {
  ...Rules,
  name: "窄窗口 · 纹章图标",
  // The command area in a 600px app window, after the sidebar and page insets.
  parameters: { commandWidth: 422 },
  args: {
    onChange: fn(),
    initial: {
      customRules: [{
        id: "codes", name: "自定义规则",
        slots: [command("buster"), { ...command("arts"), commandCodeId: 8400010 }, command("quick")],
      }],
    },
  },
  play: async ({ canvas }) => {
    const code = await canvas.findByRole("button", { name: "更换纹章，纹章：人类" });
    const card = canvas.getByRole("button", { name: "第 2 张，任意从者，指令卡，蓝" });
    await document.fonts.ready;
    await expect(code).toBeVisible();
    await expect(code.innerText).toBe("");
    const icon = code.getBoundingClientRect();
    const slot = card.getBoundingClientRect();
    await expect(icon.left).toBeGreaterThanOrEqual(slot.right);
    await expect(icon.top + icon.height / 2).toBeGreaterThan(slot.top);
    await expect(icon.top + icon.height / 2).toBeLessThan(slot.bottom);
    for (const text of ["任意从者", "指令卡 · 红", "指令卡 · 蓝", "指令卡 · 绿"]) {
      for (const label of canvas.getAllByText(text)) {
        await expect(label).toBeVisible();
        await expect(label.scrollWidth, text).toBeLessThanOrEqual(label.clientWidth + 1);
      }
    }
  },
};

export const EditRule: StoryObj<typeof RulePanel> = {
  ...Rules,
  name: "编辑规则 · 选择卡色",
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(canvas.getByRole("button", { name: "第 1 张，任意从者，指令卡，红" }));
    await userEvent.click(canvas.getByRole("button", { name: "任意从者" }));
    await userEvent.click(canvas.getByRole("button", { name: "指令卡" }));
    await expect(canvas.getByRole("group", { name: "指令卡颜色" })).toBeVisible();
  },
};
