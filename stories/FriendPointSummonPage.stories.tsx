import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, within } from "storybook/test";
import { FriendPointSummonPage } from "../src/features/friend-point-summon/FriendPointSummonPage";
import { useWindowTasks, WindowTasks } from "../src/features/status/useWindowTasks";

function SummonPreview() {
  const tasks = useWindowTasks();
  return (
    <WindowTasks.Provider value={tasks}>
      <div className="main-content" style={{ height: "calc(100vh - 96px)" }}>
        <FriendPointSummonPage onBack={() => {}} />
      </div>
    </WindowTasks.Provider>
  );
}

const meta = {
  title: "任务/友情点召唤",
  id: "friend-point-summon",
  component: SummonPreview,
} satisfies Meta<typeof SummonPreview>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Plan: Story = {
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText("共 300 次")).toBeVisible();
  },
};

export const Capacity: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const page = within(canvasElement.ownerDocument.body);
    await userEvent.click(canvas.getByRole("button", { name: "从者仓满时" }));
    await userEvent.click(await page.findByLabelText("出售 4 星狗粮"));
    await userEvent.click(page.getByRole("button", { name: "确定" }));
    await expect(canvas.getByText(/★4 狗粮/)).toBeVisible();
    await userEvent.click(canvas.getByRole("button", { name: "礼装仓满时" }));
    await userEvent.click(await page.findByRole("radio", { name: "制作丸子 · 节省 QP" }));
    await userEvent.click(page.getByRole("button", { name: "确定" }));
    await expect(canvas.getByText("制作丸子 · 节省 QP")).toBeVisible();
  },
};

export const Cleanup: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: "单独清理" }));
    await expect(canvas.getByRole("button", { name: "开始清理" })).toBeVisible();
    await expect(canvas.getAllByText("不处理")).toHaveLength(2);
  },
};
