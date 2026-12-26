import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { previewAutofillNoCapture, previewGrandAutofill, previewJpAutofill } from "../.storybook/tauri";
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

function openProjectDialog(action: string): Story["play"] {
  return async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(body.getByRole("button", { name: "队伍操作" }));
    await userEvent.click(await body.findByRole("menuitem", { name: action }));
    await body.findByRole(action === "删除当前队伍" ? "alertdialog" : "dialog");
    if (action === "新建队伍") {
      const field = body.getByLabelText("队伍名称");
      await userEvent.clear(field);
      await userEvent.type(field, "宝物库 · 六加成");
    }
  };
}

export const Create: Story = { name: "新建队伍", args: { sample: true }, play: openProjectDialog("新建队伍") };
export const Delete: Story = { name: "删除队伍", args: { sample: true }, play: openProjectDialog("删除当前队伍") };
export const DeleteLong: Story = { name: "删除长名称队伍", args: { longName: true }, play: openProjectDialog("删除当前队伍") };
export const Manage: Story = {
  name: "管理所有队伍", args: { sample: true },
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(body.getByRole("button", { name: "极级种火 · 三回合" }));
    await userEvent.click(await body.findByText("管理所有队伍…"));
    await body.findByRole("dialog", { name: "管理所有队伍" });
  },
};

export const Settings: Story = { name: "队伍设置", play: openProjectDialog("队伍设置") };
const openAutofill: NonNullable<Story["play"]> = async context => {
  await openProjectDialog("自动补全")!(context);
  const body = within(context.canvasElement.ownerDocument.body);
  const grid = within(await body.findByRole("table", { name: "补全预览" }));
  await expect(grid.getAllByRole("row")).toHaveLength(7);
  await expect(grid.getByRole("button", { name: "梅林优先" })).toHaveAttribute("aria-pressed", "false");
};
export const Autofill: Story = {
  name: "自动补全", args: { autofillSample: true }, beforeEach: previewGrandAutofill,
  play: async context => {
    await openAutofill(context);
    const body = within(context.canvasElement.ownerDocument.body);
    const grid = within(body.getByRole("table", { name: "补全预览" }));
    await expect(grid.getAllByText("冠位")).toHaveLength(2);
    await expect(grid.getByText("普通")).toBeVisible();
    await expect(grid.getByText("抓包中的戴冠资料不完整")).toBeVisible();
  },
};
export const AutofillPriority: Story = {
  name: "自动补全 · 多人优先", args: Autofill.args,
  play: async context => {
    await openAutofill(context);
    const body = within(context.canvasElement.ownerDocument.body);
    for (const name of ["阿尔托莉雅·潘德拉贡优先", "梅林优先"]) {
      await userEvent.click(await body.findByRole("button", { name, pressed: false }));
      await body.findByRole("button", { name, pressed: true });
    }
    await expect(body.getByRole("button", { name: "排除阿拉什" })).toBeVisible();
    await expect(body.getByText(/优先收益.*2 人/)).toBeVisible();
  },
};
export const AutofillJp: Story = {
  name: "自动补全 · 日服与剧情上限", args: Autofill.args, beforeEach: previewJpAutofill,
  play: async context => {
    await openProjectDialog("自动补全")!(context);
    const body = within(context.canvasElement.ownerDocument.body);
    await body.findByRole("button", { name: "更改 Cost" });
    await expect(body.getByText("諸葛孔明〔エルメロイⅡ世〕")).toBeVisible();
    await expect(body.getByText("上限待定")).toBeVisible();
  },
};
export const AutofillNoCapture: Story = {
  name: "自动补全 · 无抓包管理排除名单", args: Autofill.args, beforeEach: previewAutofillNoCapture,
  play: async context => {
    await openProjectDialog("自动补全")!(context);
    const body = within(context.canvasElement.ownerDocument.body);
    await body.findByRole("button", { name: "前往数据抓包" });
    await expect(body.queryByRole("table", { name: "补全预览" })).not.toBeInTheDocument();
    await userEvent.click(await body.findByRole("button", { name: "排除名单 2" }));
    const list = within(await body.findByRole("dialog", { name: "排除名单" }));
    await expect(list.getAllByRole("button", { name: /^从排除名单移除/ })).toHaveLength(2);
    await expect(list.queryByRole("searchbox")).not.toBeInTheDocument();
  },
};

export const Chaldea: Story = {
  name: "导入 Chaldea 编队", args: { sample: true },
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(body.getByRole("button", { name: "队伍操作" }));
    await userEvent.click(await body.findByRole("menuitem", { name: "新建队伍" }));
    await userEvent.type(await body.findByRole("textbox", { name: "导入编队" }), "77881");
    await userEvent.click(await body.findByText(/核对指令与分面/, {}, { timeout: 3000 }));
    await userEvent.click(body.getByRole("checkbox", { name: "第 2 回合进入下一面" }));
    await expect(body.getByText(/核对指令与分面（共 2 面）/)).toBeVisible();
  },
};

export const ChaldeaGrand: Story = {
  name: "导入 Chaldea 戴冠战", args: { sample: true },
  play: async ({ canvasElement }) => {
    const body = within(canvasElement.ownerDocument.body);
    await userEvent.click(body.getByRole("button", { name: "队伍操作" }));
    await userEvent.click(await body.findByRole("menuitem", { name: "新建队伍" }));
    await userEvent.type(await body.findByRole("textbox", { name: "导入编队" }), "77881");
    await body.findByText("Chaldea #77881", {}, { timeout: 3000 });
    await userEvent.click(body.getByRole("combobox", { name: "队伍模式" }));
    await userEvent.click(await body.findByRole("option", { name: "戴冠战模式" }));
    await expect(body.getByRole("combobox", { name: "冠位职阶" })).toHaveTextContent("剑阶冠位");
    await userEvent.click(body.getByText("核对指令"));
    await expect(body.getByText("第 3 回合")).toBeVisible();
    await expect(body.queryByText(/进入下一面/)).not.toBeInTheDocument();
    body.getByText("1 号位宝具").scrollIntoView({ block: "nearest" });
  },
};
