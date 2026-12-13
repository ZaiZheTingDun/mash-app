import { Box } from "@radix-ui/themes";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { MashSelect } from "../src/components/common/MashSelect";
import { SettingsRow } from "../src/features/settings/SettingsRow";

const modes = { guided: "经典模式", simple: "简易模式（Chaldea 模式）" };

const meta = {
  title: "公共组件/MashSelect",
  component: MashSelect,
  args: { label: "技能设置", defaultValue: "guided", disabled: false, onValueChange: fn() },
  argTypes: {
    defaultValue: { name: "初始选项", options: Object.keys(modes), control: { type: "radio", labels: modes } },
    disabled: { name: "禁用", control: "boolean" },
  },
  parameters: { controls: { include: ["初始选项", "禁用"] } },
  render: args => (
    <Box className="settings-basic" width="100%" maxWidth="720px">
      <SettingsRow label={args.label} description="可切换经典模式或简易模式（Chaldea 模式）">
        <MashSelect key={args.defaultValue} {...args}>
          {Object.entries(modes).map(([value, name]) => (
            <MashSelect.Item key={value} value={value}>{name}</MashSelect.Item>
          ))}
        </MashSelect>
      </SettingsRow>
    </Box>
  ),
} satisfies Meta<typeof MashSelect>;

export default meta;
type Story = StoryObj<typeof meta>;

export const SkillMode: Story = {
  name: "技能设置",
  play: async ({ canvasElement, args }) => {
    const trigger = within(canvasElement).getByRole("combobox", { name: args.label });
    if (args.disabled) return;
    await userEvent.click(trigger);
    const menu = await within(canvasElement.ownerDocument.body).findByRole("listbox");
    await expect(canvasElement).not.toContainElement(menu);
    await waitFor(() => expect(within(menu).getByRole("option", { name: modes.simple })).toBeVisible());
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(trigger).toHaveAttribute("aria-expanded", "false"));
  },
};

export const LongOption: Story = {
  name: "长选项",
  args: { defaultValue: "simple" },
  play: async ({ canvasElement, args }) => {
    const trigger = within(canvasElement).getByRole("combobox", { name: args.label });
    const label = await within(trigger).findByText(args.defaultValue === "simple" ? modes.simple : modes.guided);
    await canvasElement.ownerDocument.fonts.ready;
    const slot = label.parentElement!;
    await expect(slot.scrollWidth).toBeLessThanOrEqual(slot.clientWidth);
  },
};

export const Disabled: Story = { name: "保存中禁用", args: { disabled: true } };
