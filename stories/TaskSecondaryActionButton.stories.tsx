import type { ComponentProps } from "react";
import { Flex } from "@radix-ui/themes";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { fn } from "storybook/test";
import { TaskActionButton } from "../src/components/common/TaskActionButton";
import { TaskSecondaryActionButton } from "../src/components/common/TaskSecondaryActionButton";

type CaptureActions = ComponentProps<typeof TaskSecondaryActionButton> & { running: boolean };
const onTaskClick = fn();

const meta = {
  title: "公共组件/TaskSecondaryActionButton",
  component: TaskSecondaryActionButton,
  args: { label: "环境配置", eyebrow: "SETUP", disabled: false, running: false, onClick: fn() },
  argTypes: {
    label: { name: "按钮文案", control: "text" },
    eyebrow: { name: "英文标注", control: "text" },
    disabled: { name: "禁用配置", control: "boolean" },
    running: { name: "抓包中", control: "boolean" },
  },
  parameters: { controls: { include: ["按钮文案", "英文标注", "禁用配置", "抓包中"] } },
  render: ({ running, ...args }) => (
    <Flex className="page-footer capture-footer" justify="end" gap="5">
      <TaskSecondaryActionButton {...args} disabled={args.disabled || running} />
      <TaskActionButton running={running} label={running ? "停止" : "开始"} onClick={onTaskClick} />
    </Flex>
  ),
} satisfies Meta<CaptureActions>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Ready: Story = { name: "环境配置" };
export const Capturing: Story = { name: "抓包中禁用配置", args: { running: true } };
