import type { Meta, StoryObj } from "@storybook/react-vite";
import { fn } from "storybook/test";
import { AddRowTrigger } from "../src/components/common/AddRowTrigger";

const meta = {
  title: "公共组件/AddRowTrigger",
  component: AddRowTrigger,
  args: { children: "添加礼装", iconSize: 36, transparentIconBackground: true, disabled: false, onClick: fn() },
  argTypes: {
    children: { name: "文案", control: "text" },
    iconSize: { name: "图标尺寸", control: "number" },
    transparentIconBackground: { name: "透明图标背景", control: "boolean" },
    disabled: { name: "禁用", control: "boolean" },
  },
  parameters: { controls: { include: ["文案", "图标尺寸", "透明图标背景", "禁用"] } },
} satisfies Meta<typeof AddRowTrigger>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  name: "默认尺寸",
  args: { children: "添加规则", iconSize: undefined, transparentIconBackground: false },
};
export const CraftEssence: Story = { name: "添加礼装" };
export const Skill: Story = { name: "添加技能指令", args: { children: "添加技能指令", iconSize: 16 } };
