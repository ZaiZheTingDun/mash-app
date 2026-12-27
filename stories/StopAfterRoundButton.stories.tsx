import { useState } from "react";
import { Flex } from "@radix-ui/themes";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { PauseTaskButton } from "../src/components/common/PauseTaskButton";
import { StopAfterRoundButton } from "../src/components/common/StopAfterRoundButton";
import { TaskActionButton } from "../src/components/common/TaskActionButton";

const meta = {
  title: "公共组件/StopAfterRoundButton",
  component: StopAfterRoundButton,
  args: { disabled: false, onClick: fn() },
  argTypes: { disabled: { name: "禁用本轮结束按钮", control: "boolean" } },
  parameters: { controls: { include: ["禁用本轮结束按钮"] } },
  decorators: [
    (Story) => (
      <div className="battle-page">
        <Flex justify="end" align="center" className="battle-footer" gap="3"><Story /></Flex>
      </div>
    ),
  ],
  render: function BattleActions({ disabled, onClick }) {
    const [running, setRunning] = useState(true);
    const [requested, setRequested] = useState(false);
    const [paused, setPaused] = useState(false);
    return (
      <Flex align="center" justify="end" className="battle-task-actions">
        {running && (
          <>
            <PauseTaskButton paused={paused} onClick={() => setPaused(!paused)} />
            <span className="battle-task-action-divider" aria-hidden="true" />
            <StopAfterRoundButton disabled={disabled} selected={requested} onClick={() => {
              setRequested(true);
              onClick();
            }} />
            <span className="battle-task-action-divider" aria-hidden="true" />
          </>
        )}
        <TaskActionButton running={running} onClick={() => {
          setRequested(false);
          setRunning(!running);
        }} />
      </Flex>
    );
  },
} satisfies Meta<typeof StopAfterRoundButton>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Running: Story = { name: "战斗运行中" };
export const Requested: Story = {
  name: "本轮结束后将停止",
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    const button = canvas.getByRole("button", { name: "运行完当前轮次后停止" });
    if (args.disabled) return;
    await userEvent.click(button);
    const requested = await canvas.findByRole("button", { name: "本轮结束后将停止" });
    await expect(requested).toHaveAttribute("aria-pressed", "true");
    await expect(requested).toBeDisabled();
    await expect(args.onClick).toHaveBeenCalledTimes(1);
    await expect(canvas.getByRole("button", { name: "停止任务" })).toBeEnabled();
  },
};
