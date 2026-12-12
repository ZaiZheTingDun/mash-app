import type { Meta, StoryObj } from "@storybook/react-vite";
import { fn } from "storybook/test";
import { TaskActionButton } from "../src/components/common/TaskActionButton";

const meta = {
  title: "公共组件/TaskActionButton",
  component: TaskActionButton,
  args: { running: false, disabled: false, onClick: fn() },
  argTypes: {
    running: { name: "运行中", control: "boolean" },
    disabled: { name: "禁用", control: "boolean" },
    label: { name: "按钮文案", control: "text" },
    eyebrow: { name: "英文标注", control: "text" },
  },
  parameters: { controls: { include: ["运行中", "禁用", "按钮文案", "英文标注"] } },
} satisfies Meta<typeof TaskActionButton>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Start: Story = { name: "开始任务" };
export const Stop: Story = { name: "停止任务", args: { running: true } };
export const Disabled: Story = { name: "未选择队伍", args: { disabled: true } };
