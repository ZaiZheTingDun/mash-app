import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, within } from "storybook/test";
import { PageHeader } from "../src/components/common/PageHeader";
import { ProjectBarPreview } from "./ProjectBarPreview";

const meta = {
  title: "公共组件/PageHeader",
  component: PageHeader,
  args: { title: "运行设置", english: "RUN SETTINGS", onBack: fn(), children: null },
  parameters: { controls: { include: ["title", "english", "backDisabled"] } },
  decorators: [Story => <div className="workspace-page"><Story /></div>],
  play: async ({ canvasElement, args }) => {
    await canvasElement.ownerDocument.fonts.ready;
    const canvas = within(canvasElement);
    const title = canvas.getByRole("heading", { name: args.title });
    const english = canvas.getByText(args.english);
    const header = canvas.getByRole("banner").getBoundingClientRect();
    // Measure the text itself, excluding the extra leading in each line box.
    const range = canvasElement.ownerDocument.createRange();
    range.selectNodeContents(english);
    await expect(range.getBoundingClientRect().top).toBeGreaterThanOrEqual(header.top);
    range.selectNodeContents(title);
    await expect(range.getBoundingClientRect().bottom).toBeLessThanOrEqual(header.bottom);
    const menu = canvas.queryByRole("button", { name: "队伍操作" });
    if (menu) await expect(menu.getBoundingClientRect().right).toBeLessThanOrEqual(title.getBoundingClientRect().left);
  },
} satisfies Meta<typeof PageHeader>;

export default meta;
type Story = StoryObj<typeof meta>;

export const WithParty: Story = { name: "队伍与双语标题", args: { children: <ProjectBarPreview longName /> } };
export const Running: Story = {
  name: "任务运行中",
  args: { title: "幕间物语", english: "INTERLUDE", backDisabled: true, children: <ProjectBarPreview disabled /> },
};
export const NoParty: Story = { name: "无队伍选择", args: { title: "奖池抽取", english: "LOTTERY DRAW" } };
