import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn } from "storybook/test";
import { SectionHeading } from "../src/components/common/SectionHeading";
import { AdvancedCommandCardButton } from "../src/features/advanced/AdvancedCommandCardButton";
import { GrandCardStrategyPanel } from "../src/features/advanced/AdvancedGrandStrategyPanel";
import { defaultCommandCard, defaultRuleSlot, RULE_COLOR_OPTIONS } from "../src/features/advanced/advancedCommandModel";
import { toPartyMembers } from "../src/features/team/partyServants";
import type { AdvancedCommandCardCondition } from "../src/types/command";
import type { GrandCardRuleSlotConfig, GrandCardStrategy, GrandRuleColor } from "../src/types/project";

const meta = {
  id: "command-cards",
  title: "业务组件/指令卡",
  // Keep the command-body container queries without mounting the navigation sidebar.
  decorators: [
    (Story) => (
      <div className="command-workspace is-grand command-preview">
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

const partyMembers = toPartyMembers([
  { id: 37, variantKey: "37:1", name_cn: "诸葛孔明〔埃尔梅罗二世〕", name_jp: "", name_en: "", class: "Caster", rarity: 5, noblePhantasmCard: "arts" },
  { id: 2, variantKey: "2:1", name_cn: "阿尔托莉雅·潘德拉贡", name_jp: "", name_en: "", class: "Saber", rarity: 5, noblePhantasmCard: "buster" },
]);

const initialCards: AdvancedCommandCardCondition[] = [
  { ...defaultCommandCard(0), suit: "buster" },
  { ...defaultCommandCard(1), suit: "arts" },
  { ...defaultCommandCard(2), suit: "quick" },
  defaultCommandCard(3),
  { ...defaultCommandCard(4), servant: "servant_1", servantId: 37, suit: "arts" },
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

function RulePanel({ onChange }: { onChange: (strategy: GrandCardStrategy) => void }) {
  const [strategy, setStrategy] = useState(initialStrategy);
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
