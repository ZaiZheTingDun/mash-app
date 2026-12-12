import type { StorybookConfig } from "@storybook/react-vite";

const config: StorybookConfig = {
  stories: ["../stories/**/*.stories.tsx"],
  storySorts: [{ order: ["设计基础", "公共组件", "业务组件"] }],
  features: { sidebarOnboardingChecklist: false },
  framework: {
    name: "@storybook/react-vite",
    // The app's Vite config binds the Tauri dev server and HMR to their own ports.
    options: { builder: { viteConfigPath: ".storybook/vite.config.ts" } },
  },
  core: { disableTelemetry: true, disableWhatsNewNotifications: true },
};

export default config;
