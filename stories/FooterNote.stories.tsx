import type { Meta, StoryObj } from "@storybook/react-vite";
import { FooterNote } from "../src/components/common/FooterNote";

const meta = {
  title: "公共组件/FooterNote",
  component: FooterNote,
  args: { role: "note", children: "此处为开发者选项，请勿更改。" },
  argTypes: {
    children: { name: "文案", control: "text" },
    role: { name: "提示类型", options: ["note", "status", "alert"], control: "inline-radio" },
  },
  parameters: { controls: { include: ["文案", "提示类型"] } },
} satisfies Meta<typeof FooterNote>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Note: Story = { name: "说明" };
export const Saving: Story = { name: "保存中", args: { role: "status", children: "保存中…" } };
export const ErrorMessage: Story = {
  name: "保存失败",
  args: { role: "alert", children: "运行设置保存失败，已保留输入。" },
};
