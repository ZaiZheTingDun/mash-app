import type { Meta, StoryObj } from "@storybook/react-vite";
import { useArgs } from "storybook/preview-api";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { OptionCardRadioGroup } from "../src/components/common/OptionCardRadioGroup";

const meta = {
  title: "公共组件/OptionCardRadioGroup",
  component: OptionCardRadioGroup,
  args: {
    value: "single",
    disabled: false,
    indicator: "round",
    onValueChange: fn(),
    options: [
      { value: "single", title: "单次", description: "完成一次后停止" },
      { value: "all", title: "连续", description: "按设置的次数重复执行" },
    ],
  },
  parameters: { controls: { include: ["disabled", "indicator"] } },
  render: function Preview(args) {
    const [, updateArgs] = useArgs();
    return (
      <OptionCardRadioGroup {...args} onValueChange={value => {
        args.onValueChange(value);
        updateArgs({ value });
      }} />
    );
  },
} satisfies Meta<typeof OptionCardRadioGroup>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  name: "切换选项",
  play: async ({ canvasElement, args }) => {
    if (args.disabled) return;
    const canvas = within(canvasElement);
    const group = canvas.getAllByRole("radio");
    await userEvent.click(canvas.getByText("连续"));
    await waitFor(() => expect(group[1]).toBeChecked());
    await userEvent.click(group[1]);
    await userEvent.keyboard("{ArrowUp>}");
    await waitFor(() => expect(group[0]).toHaveFocus());
    await userEvent.keyboard("{/ArrowUp}");
    await waitFor(() => expect(group[0]).toBeChecked());
  },
};

export const QuestModes: Story = {
  name: "强化任务长文案",
  decorators: [Story => <div className="battle-page rank-up-quest-page"><Story /></div>],
  args: {
    indicator: "diamond",
    className: "battle-repeat-cards rank-up-quest-modes",
    options: [
      { value: "single", title: "完成指定强化任务", description: "截图后从当前画面选择一个可强化任务" },
      { value: "all", title: "按顺序完成所有强化任务", description: "从列表顶部开始，依次完成所有亮色任务" },
    ],
  },
};

export const Disabled: Story = {
  name: "运行中禁用",
  args: { disabled: true, value: "all" },
};
