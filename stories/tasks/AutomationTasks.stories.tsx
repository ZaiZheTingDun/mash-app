import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { previewAutomationControl } from "../../.storybook/tauri";
import { CraftEssenceEnhancementPage } from "../../src/features/craft-essence-enhancement/CraftEssenceEnhancementPage";
import { EnhancementPage } from "../../src/features/enhancement/EnhancementPage";
import { LotteryDrawPage } from "../../src/features/lottery-draw/LotteryDrawPage";
import { TaskWindow } from "./TaskWindow";

const meta = {
  title: "任务/执行控制",
  id: "automation-tasks",
  decorators: [(Story) => <TaskWindow><Story /></TaskWindow>],
} satisfies Meta;

export default meta;
type Story = StoryObj<typeof meta>;

export const Lottery: Story = {
  name: "奖池抽取已暂停",
  render: () => <LotteryDrawPage onBack={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await canvas.findByText("等待启动");
    await userEvent.click(canvas.getByRole("button", { name: "开始抽取" }));
    await userEvent.hover(await canvas.findByRole("button", { name: "停止" }));
    await userEvent.click(await canvas.findByRole("button", { name: "暂停任务" }));
    await expect(await canvas.findByRole("button", { name: "继续任务" })).toBeEnabled();
    await expect(canvas.getByRole("button", { name: "选择位置" })).toBeVisible();
    await expect(canvas.getByRole("button", { name: "停止" })).toBeEnabled();
  },
};

export const CraftEssence: Story = {
  name: "概念礼装强化等待继续",
  beforeEach: () => previewAutomationControl({
    kind: "craftEssenceEnhancement", runId: "craft", phase: "paused", manualPause: true, device: "awaitingResume",
  }),
  render: () => <CraftEssenceEnhancementPage onBack={() => {}} />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(await canvas.findByRole("button", { name: "继续任务" })).toBeEnabled();
    await expect(canvas.getByRole("radio", { name: "节省 QP 策略" })).toBeDisabled();
    await expect(canvas.getByRole("button", { name: "停止" })).toBeEnabled();
  },
};

export const Servant: Story = {
  name: "从者强化正在暂停",
  beforeEach: () => previewAutomationControl({
    kind: "servantEnhancement", runId: "servant", phase: "pausing", manualPause: true, device: "available",
  }),
  render: () => (
    <EnhancementPage onBack={() => {}} servants={[
      { id: 1, variantKey: "1:1", name_cn: "玛修", name_jp: "マシュ", name_en: "Mash", class: "Shielder", rarity: 4 },
    ]} />
  ),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await waitFor(() => expect(canvas.getByRole("button", { name: "停止" })).toBeEnabled());
    await expect(await canvas.findByText("正在暂停")).toBeVisible();
    await expect(canvas.queryByRole("button", { name: /暂停|继续/ })).toBeNull();
    await expect(canvas.getByRole("button", { name: /玛修/ })).toBeDisabled();
  },
};

export const ServantRunning: Story = {
  ...Servant,
  name: "从者强化运行中",
  beforeEach: () => previewAutomationControl({
    kind: "servantEnhancement", runId: "servant", phase: "running", manualPause: false, device: "available",
  }),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await canvas.findByRole("button", { name: "暂停任务" });
    const stop = canvas.getByRole("button", { name: "停止" });
    await canvasElement.ownerDocument.fonts.ready;
    const initial = stop.getBoundingClientRect();
    await userEvent.hover(stop);
    const pause = canvas.getByRole("button", { name: "暂停任务" });
    await expect(pause.getBoundingClientRect().top).toBeGreaterThanOrEqual(
      canvasElement.querySelector(".enhancement-summary")!.getBoundingClientRect().bottom,
    );
    await userEvent.click(pause);
    const resume = await canvas.findByRole("button", { name: "继续任务" });
    await expect(resume.getBoundingClientRect().x).toEqual(initial.x);
    await expect(resume.getBoundingClientRect().y).toEqual(initial.y);
    await userEvent.hover(resume);
    await userEvent.click(canvas.getByRole("button", { name: "停止" }));
    await expect(canvas.getByRole("button", { name: "开始" })).toBeEnabled();
  },
};
