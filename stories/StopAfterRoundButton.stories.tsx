import { useState } from "react";
import { Flex } from "@radix-ui/themes";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { invoke, previewAutomationControl, previewBattleRun, previewControlReadFailure } from "../.storybook/tauri";
import { battleSnapshot } from "../src/test/battleRun";
import { StopAfterRoundButton } from "../src/components/common/StopAfterRoundButton";
import { TaskActionButton } from "../src/components/common/TaskActionButton";
import { TaskControl } from "../src/features/status/TaskControl";
import { useWindowTasks, WindowTasks } from "../src/features/status/useWindowTasks";
import type { ActiveAutomationControl } from "../src/types/automationControl";

const battle: ActiveAutomationControl = {
  kind: "battle", runId: "battle-preview", phase: "running", manualPause: false, device: "available",
};
const pausing: ActiveAutomationControl = { ...battle, phase: "pausing", manualPause: true };

const meta = {
  title: "公共组件/StopAfterRoundButton",
  component: StopAfterRoundButton,
  args: { disabled: false, onClick: fn() },
  beforeEach: () => previewBattleRun(battleSnapshot({ status: "running", runId: battle.runId })),
  argTypes: { disabled: { name: "禁用本轮结束按钮", control: "boolean" } },
  parameters: { controls: { include: ["禁用本轮结束按钮"] } },
  decorators: [
    (Story) => (
      <Flex direction="column" justify="end" className="battle-page" style={{ minHeight: 240 }}>
        <Flex justify="end" align="center" className="battle-footer" gap="3"><Story /></Flex>
      </Flex>
    ),
  ],
  render: function BattleActions({ disabled, onClick }) {
    const tasks = useWindowTasks();
    const running = tasks.battle.busy;
    const [requested, setRequested] = useState(false);
    return (
      <WindowTasks.Provider value={tasks}>
        <Flex align="center" justify="end" className="battle-task-actions">
          {running && (
            <>
              <StopAfterRoundButton disabled={disabled} selected={requested} onClick={() => {
                setRequested(true);
                onClick();
              }} />
              <span className="battle-task-action-divider" aria-hidden="true" />
            </>
          )}
          <TaskControl kind="battle" source="battle" running={running}>
            <TaskActionButton running={running} onClick={() => {
              setRequested(false);
              void invoke(running ? "stop_automation" : "start_automation");
            }} />
          </TaskControl>
        </Flex>
      </WindowTasks.Provider>
    );
  },
} satisfies Meta<typeof StopAfterRoundButton>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Running: Story = {
  name: "战斗运行中",
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await canvas.findByRole("button", { name: "暂停任务" });
    previewAutomationControl(pausing);
    await waitFor(() => expect(canvas.queryByRole("button", { name: /暂停|继续/ })).toBeNull());
    await expect(canvas.getByRole("status")).toHaveTextContent("正在暂停");
    previewAutomationControl({ ...pausing, phase: "paused" });
    await userEvent.click(await canvas.findByRole("button", { name: "继续任务" }));
    await expect(await canvas.findByRole("button", { name: "暂停任务" })).toBeEnabled();
  },
};

export const PausePopup: Story = {
  name: "悬停显示暂停任务",
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await canvas.findByRole("button", { name: "暂停任务" });
    await userEvent.hover(canvas.getByRole("button", { name: "停止任务" }));
    await expect(canvas.getByRole("button", { name: "暂停任务" })).toBeEnabled();
  },
};

export const Pausing: Story = {
  name: "战斗正在暂停",
  beforeEach: () => previewAutomationControl(pausing),
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    await expect(await canvas.findByRole("button", { name: "停止任务" })).toBeEnabled();
    await expect(await canvas.findByText("正在暂停")).toBeVisible();
    await expect(canvas.queryByRole("button", { name: /暂停|继续/ })).toBeNull();
    const afterRound = canvas.getByRole("button", { name: "运行完当前轮次后停止" });
    if (args.disabled) await expect(afterRound).toBeDisabled();
    else await expect(afterRound).toBeEnabled();
  },
};

export const Retry: Story = {
  name: "控制读取失败仍可停止",
  beforeEach: () => previewControlReadFailure(true),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(await canvas.findByRole("button", { name: "停止任务" })).toBeEnabled();
    await expect(canvas.queryByRole("alert")).toBeNull();
    await expect(canvas.queryByRole("button", { name: "重新读取" })).toBeNull();
  },
};

export const Paused: Story = {
  name: "战斗已暂停",
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.hover(await canvas.findByRole("button", { name: "停止任务" }));
    await userEvent.click(await canvas.findByRole("button", { name: "暂停任务" }));
    const resume = await canvas.findByRole("button", { name: "继续任务" });
    await expect(resume).toBeEnabled();
    await userEvent.hover(resume);
    await expect(canvas.queryByText(/已暂停/)).toBeNull();
    await expect(canvas.getByRole("button", { name: "停止任务" })).toBeEnabled();
  },
};

export const Requested: Story = {
  name: "本轮结束后将停止",
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    const button = await canvas.findByRole("button", { name: "运行完当前轮次后停止" });
    if (args.disabled) {
      await expect(button).toBeDisabled();
      return;
    }
    await userEvent.click(button);
    await userEvent.hover(await canvas.findByRole("button", { name: "停止任务" }));
    await userEvent.click(await canvas.findByRole("button", { name: "暂停任务" }));
    await userEvent.click(await canvas.findByRole("button", { name: "继续任务" }));
    await expect(await canvas.findByRole("button", { name: "暂停任务" })).toBeEnabled();
    const requested = await canvas.findByRole("button", { name: "本轮结束后将停止" });
    await expect(requested).toHaveAttribute("aria-pressed", "true");
    await expect(requested).toBeDisabled();
    await expect(args.onClick).toHaveBeenCalledTimes(1);
    await expect(canvas.getByRole("button", { name: "停止任务" })).toBeEnabled();
  },
};
