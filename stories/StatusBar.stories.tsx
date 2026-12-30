import { useState } from "react";
import { Box } from "@radix-ui/themes";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { StatusBar } from "../src/features/status/StatusBar";
import { UpdateRestartDialog } from "../src/features/settings/UpdateRestartDialog";
import { useWindowTasks, WindowTasks } from "../src/features/status/useWindowTasks";
import { EMPTY_AP_RECOVERY_USAGE } from "../src/types/battleRunStatus";
import { battleSnapshot } from "../src/test/battleRun";
import {
  invoke, previewAutomationControl, previewBattleRun, previewControlReadFailure, previewPinnedSupportPause,
} from "../.storybook/tauri";
import type { ActiveAutomationControl } from "../src/types/automationControl";

const availableUpdate = { currentVersion: "0.5.4", version: "0.5.5", body: "状态栏更新示例" };

const meta = {
  id: "status-bar",
  title: "业务组件/状态栏",
  component: StatusBar,
  args: {
    themePreference: "system",
    onThemeChange: fn(),
    onOpenSettings: fn(),
    onOpenDebug: fn(),
    onInstallUpdate: fn(),
  },
  parameters: { controls: { include: ["updateProgressText"] } },
  render: function Preview(args, { globals }) {
    const tasks = useWindowTasks();
    const showRestart = args?.onShowUpdateRestart;
    const [restartOpen, setRestartOpen] = useState(false);
    const [panel, setPanel] = useState<"log" | "run" | "update" | null>(null);
    return (
      <WindowTasks.Provider value={tasks}>
        <Box position="fixed" left="0" right="0" bottom="0">
          <StatusBar
            {...args}
            onShowUpdateRestart={showRestart && (() => {
              showRestart();
              setRestartOpen(true);
            })}
            theme={globals.appearance === "dark" ? "dark" : "light"}
            operationLogOpen={panel === "log"}
            onOperationLogOpenChange={open => setPanel(open ? "log" : null)}
            battleRunStatus={tasks.battle.runStatus}
            onStopBattle={() => void invoke("stop_automation")}
            battleRunStatusOpen={panel === "run"}
            onBattleRunStatusOpenChange={open => setPanel(open ? "run" : null)}
            updateLogOpen={panel === "update"}
            onUpdateLogOpenChange={open => setPanel(open ? "update" : null)}
          />
          {showRestart && (
            <UpdateRestartDialog version="0.38.0" open={restartOpen} onOpenChange={setRestartOpen} />
          )}
        </Box>
      </WindowTasks.Provider>
    );
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const doc = canvasElement.ownerDocument;
    await canvas.findByText("默认配置");
    await doc.fonts.ready;
    const bar = canvasElement.querySelector<HTMLElement>(".status-bar")!;
    const bounds = bar.getBoundingClientRect();
    let right = bounds.left;
    for (const button of within(bar).getAllByRole("button")) {
      const rect = button.getBoundingClientRect();
      await expect(button).toHaveAccessibleName();
      await expect(button.scrollWidth).toBeLessThanOrEqual(button.clientWidth);
      await expect(rect.left).toBeGreaterThanOrEqual(right);
      await expect(rect.right).toBeLessThanOrEqual(bounds.right);
      right = rect.right;
      if (!button.matches(":disabled")) {
        const hit = doc.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2);
        await expect(button.contains(hit)).toBe(true);
      }
    }
    const log = canvas.getByRole("button", { name: "操作日志" });
    await userEvent.click(log);
    await userEvent.click(await canvas.findByRole("button", { name: "关闭操作日志" }));
    await expect(log).toHaveAttribute("aria-pressed", "false");
  },
} satisfies Meta<typeof StatusBar>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  name: "常规",
  play: async context => {
    await meta.play(context);
    const canvas = within(context.canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: "运行状态" }));
    await expect(await canvas.findByText("尚无运行记录")).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "停止战斗" })).toBeNull();
    await userEvent.click(canvas.getByRole("button", { name: "关闭运行状态" }));
  },
};

const draw: ActiveAutomationControl = {
  kind: "lotteryDraw", runId: "draw", phase: "paused", manualPause: true, device: "unavailable",
};

export const DeviceWait: Story = {
  name: "设备恢复后等待继续",
  beforeEach: () => previewAutomationControl(draw),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.click(await canvas.findByRole("button", { name: "运行状态 · 已暂停" }));
    await expect(await canvas.findByText(/设备不可用/)).toBeVisible();
    await expect(canvas.getByText(/手动暂停/)).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "继续任务" })).toBeNull();
    previewAutomationControl({ ...draw, device: "awaitingResume" });
    await expect(await canvas.findByText(/设备已恢复，等待继续/)).toBeVisible();
    await expect(canvas.getByRole("button", { name: "继续任务" })).toBeEnabled();
  },
};

export const ControlRetry: Story = {
  name: "重新读取当前任务",
  beforeEach: () => {
    previewAutomationControl({ ...draw, device: "available" });
    previewControlReadFailure(true);
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.click(await canvas.findByRole("button", { name: "运行状态" }));
    await expect(await canvas.findByText(/读取控制状态失败/)).toBeVisible();
    await expect(canvas.getByRole("button", { name: "重新读取" })).toBeEnabled();
    previewControlReadFailure(false);
  },
};

export const PinnedSupportPaused: Story = {
  name: "运行状态中的固定助战",
  beforeEach: async () => {
    previewBattleRun(battleSnapshot({
      runId: "run", status: "paused", completedRuns: 2, maxRuns: 10, apRecoveryUsage: { ...EMPTY_AP_RECOVERY_USAGE, gold: 1 },
      startedAtMs: Date.now() - 150_000, lastCompletedAtMs: Date.now() - 10_000,
    }));
    await previewPinnedSupportPause();
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const run = await canvas.findByRole("button", { name: "运行状态 · 已暂停" });
    await expect(canvas.queryByRole("alertdialog")).toBeNull();
    await expect(canvas.queryByRole("button", { name: "重新查找" })).toBeNull();
    await userEvent.click(run);
    await expect(await canvas.findByText(/刷新 99 次后仍未找到/)).toBeVisible();
  },
};
export const Running: Story = {
  name: "运行次数和可用更新",
  beforeEach: () => previewBattleRun(battleSnapshot({
    status: "running", completedRuns: 128, maxRuns: 300,
    startedAtMs: Date.now() - 3_600_000, lastCompletedAtMs: Date.now() - 10_000,
  })),
  args: {
    availableUpdate,
    battleDailyStatistics: {
      dayStartMs: new Date().setHours(0, 0, 0, 0), calculatedAtMs: Date.now(),
      completedRuns: 128, durationMs: 3_600_000, apRecoveryUsage: EMPTY_AP_RECOVERY_USAGE,
    },
  },
  play: async context => {
    await meta.play(context);
    const canvas = within(context.canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: /运行状态/ }));
    await expect(await canvas.findByRole("button", { name: "停止战斗" })).toBeEnabled();
    const label = await canvas.findByText("单轮时间：");
    await expect(label.nextElementSibling).toHaveTextContent("28 秒");
    await expect(label.offsetHeight).toBeLessThanOrEqual(Math.ceil(parseFloat(getComputedStyle(label).lineHeight)));
    const lastRow = canvas.getByText("今日道具：");
    lastRow.scrollIntoView({ block: "nearest" });
    const bounds = lastRow.getBoundingClientRect();
    await expect(lastRow.ownerDocument.elementFromPoint(bounds.left + 1, bounds.bottom - 1)).toBe(lastRow);
    await userEvent.click(canvas.getByRole("button", { name: "关闭运行状态" }));
  },
};
export const Failed: Story = {
  name: "启动失败",
  beforeEach: () => {
    const endedAtMs = Date.now();
    previewBattleRun(battleSnapshot({
      source: "interlude", mode: "all", status: "error", errorMessage: "连接设备失败",
      startedAtMs: endedAtMs - 5_000, endedAtMs,
    }));
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.click(await canvas.findByRole("button", { name: /运行状态（0 次）/ }));
    await expect(await canvas.findByText(/连接设备失败/)).toBeVisible();
    await expect(canvas.getByText("运行时间：").nextElementSibling).toHaveTextContent("5 秒");
    await expect(canvas.getByText("单轮时间：").nextElementSibling).toHaveTextContent("—");
    await expect(canvas.queryByRole("button", { name: "停止战斗" })).toBeNull();
  },
};
export const Stopped: Story = {
  name: "从运行状态停止 MCP 战斗",
  beforeEach: () => {
    const now = Date.now();
    previewBattleRun(battleSnapshot({
      source: "mcp", status: "running", completedRuns: 2, maxRuns: 5,
      startedAtMs: now - 210_000, lastCompletedAtMs: now - 30_000,
    }));
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.click(await canvas.findByRole("button", { name: /运行状态（2\/5 次）/ }));
    await userEvent.click(await canvas.findByRole("button", { name: "停止战斗" }));
    await waitFor(() => expect(canvas.queryByRole("button", { name: "停止战斗" })).toBeNull());
    await expect(canvas.getByText("运行轮次：").nextElementSibling).toHaveTextContent("2 次 / 5 次");
    await expect(canvas.getByText("单轮时间：").nextElementSibling).toHaveTextContent("1 分钟 30 秒");
  },
};
export const Installing: Story = {
  name: "更新安装进度",
  args: { availableUpdate, updateInstalling: true, updateProgressText: "下载完成，准备安装" },
};
export const RestartPending: Story = {
  name: "更新后重启",
  args: { onShowUpdateRestart: fn() },
};
