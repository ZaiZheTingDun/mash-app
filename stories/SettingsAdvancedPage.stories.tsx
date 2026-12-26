import type { Meta, StoryObj } from "@storybook/react-vite";
import { SettingsAdvancedPage } from "../src/features/settings/SettingsAdvancedPage";

const meta = {
  id: "advanced-settings",
  title: "业务组件/高级设置",
  component: SettingsAdvancedPage,
  args: { active: true },
  render: args => <div className="settings-page-body"><SettingsAdvancedPage {...args} /></div>,
} satisfies Meta<typeof SettingsAdvancedPage>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};
