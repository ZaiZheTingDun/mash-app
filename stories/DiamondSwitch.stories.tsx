import { Box } from "@radix-ui/themes";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { DiamondSwitch } from "../src/components/common/DiamondSwitch";
import { SettingsRow } from "../src/features/settings/SettingsRow";

const meta = {
  title: "公共组件/DiamondSwitch",
  component: DiamondSwitch,
  args: { defaultChecked: false, disabled: false, onCheckedChange: fn() },
  argTypes: {
    defaultChecked: { name: "初始开启", control: "boolean" },
    disabled: { name: "禁用", control: "boolean" },
  },
  parameters: { controls: { include: ["初始开启", "禁用"] } },
  render: args => (
    <Box className="settings-basic" width="100%" maxWidth="720px">
      <SettingsRow label="升级自动停止" description="任意牵绊升级后自动停止">
        <DiamondSwitch key={String(args.defaultChecked)} aria-label="升级自动停止" {...args} />
      </SettingsRow>
    </Box>
  ),
} satisfies Meta<typeof DiamondSwitch>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Toggle: Story = {
  name: "升级自动停止",
  play: async ({ canvasElement, args }) => {
    const control = within(canvasElement).getByRole("switch", { name: "升级自动停止" });
    if (args.disabled) return;
    const initial = control.getAttribute("aria-checked") === "true";
    await userEvent.click(control);
    await expect(control).toHaveAttribute("aria-checked", String(!initial));
    await expect(args.onCheckedChange).toHaveBeenCalledWith(!initial);
    await userEvent.click(control);
    await expect(control).toHaveAttribute("aria-checked", String(initial));
  },
};

export const Disabled: Story = { name: "已开启且禁用", args: { defaultChecked: true, disabled: true } };
