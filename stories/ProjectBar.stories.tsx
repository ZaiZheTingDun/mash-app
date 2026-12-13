import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { ProjectBarPreview } from "./ProjectBarPreview";

const meta = {
  id: "project-bar",
  title: "业务组件/队伍选择",
  component: ProjectBarPreview,
  args: { disabled: false, longName: false },
  argTypes: {
    disabled: { name: "运行中", control: "boolean" },
    longName: { name: "长队伍名", control: "boolean" },
  },
  render: args => <ProjectBarPreview key={String(args.longName)} {...args} />,
} satisfies Meta<typeof ProjectBarPreview>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Switch: Story = {
  name: "搜索与切换",
  play: async ({ canvasElement, args }) => {
    if (args.disabled || args.longName) return;
    const canvas = within(canvasElement);
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(canvas.getByRole("button", { name: "日常周回" }));
    const search = await body.findByRole("textbox", { name: "搜索队伍" });
    await userEvent.type(search, "素材");
    await userEvent.click(await body.findByText("素材收集"));
    await waitFor(() => expect(search).not.toBeInTheDocument());
    await expect(canvas.getByRole("button", { name: "素材收集" })).toBeVisible();
  },
};
export const LongName: Story = { name: "长队伍名", args: { longName: true } };
export const Running: Story = { name: "运行中", args: { disabled: true } };
