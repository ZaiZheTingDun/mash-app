import type { Meta, StoryObj } from "@storybook/react-vite";
import { SectionHeading } from "../src/components/common/SectionHeading";
import { DiamondSwitch } from "../src/components/common/DiamondSwitch";

const meta = {
  title: "公共组件/SectionHeading",
  component: SectionHeading,
  args: { children: "完成方式", english: "MODE", rail: true, stacked: true },
  argTypes: {
    children: { name: "标题", control: "text" },
    english: { name: "英文标注", control: "text" },
    rail: { name: "显示标记" },
    stacked: { name: "上下排列" },
  },
} satisfies Meta<typeof SectionHeading>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Stacked: Story = { name: "双行标题" };
export const Inline: Story = {
  name: "单行标题",
  args: { children: "前排", english: "FRONTLINE", stacked: false },
};
export const Accessory: Story = {
  name: "带开关",
  args: {
    children: "助战筛选", english: "SUPPORT",
    accessory: <DiamondSwitch aria-label="助战筛选" defaultChecked />,
  },
};
