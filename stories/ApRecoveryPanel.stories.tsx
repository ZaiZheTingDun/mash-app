import type { Meta, StoryObj } from "@storybook/react-vite";
import { useArgs } from "storybook/preview-api";
import { fn } from "storybook/test";
import { ApRecoveryPanel } from "../src/features/battle/ApRecoveryPanel";

const meta = {
  id: "ap-recovery",
  title: "战斗/行动力恢复",
  component: ApRecoveryPanel,
  args: {
    order: ["bronze", "gold", "copper", "rainbow", "silver"],
    items: ["gold", "bronze", "copper", "rainbow"],
    limits: { copper: 1, gold: 2 },
    disabled: false,
    onChange: fn(),
  },
  render: function Preview(args) {
    const [, updateArgs] = useArgs();
    return (
      <div className="battle-page">
        <ApRecoveryPanel {...args} onChange={patch => {
          args.onChange(patch);
          updateArgs({
            order: patch.apRecoveryOrder ?? args.order,
            items: patch.apRecoveryItems ?? args.items,
            limits: { ...args.limits, ...patch.apRecoveryLimits },
          });
        }} />
      </div>
    );
  },
} satisfies Meta<typeof ApRecoveryPanel>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Sortable: Story = { name: "道具排序" };
export const Running: Story = { name: "运行中", args: { disabled: true } };
