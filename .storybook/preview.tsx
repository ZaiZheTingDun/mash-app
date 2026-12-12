import type { Preview } from "@storybook/react-vite";
import { APP_FONT_SCALES, isAppColorTheme } from "../src/types/theme";
import { MashPreview } from "./MashPreview";
import { resetPreviewSettings } from "./tauri";
import "../src/styles/index.css";
import "./preview.css";

const fontSizes = APP_FONT_SCALES.map(String);

const preview: Preview = {
  beforeEach: resetPreviewSettings,
  globalTypes: {
    appearance: {
      description: "明暗模式",
      toolbar: {
        title: "外观", dynamicTitle: true,
        items: [{ value: "light", title: "浅色" }, { value: "dark", title: "深色" }],
      },
    },
    palette: {
      description: "主题配色",
      toolbar: {
        title: "配色", dynamicTitle: true,
        items: [
          { value: "violet", title: "紫色" },
          { value: "blue", title: "蓝色" },
          { value: "gold", title: "香槟金" },
        ],
      },
    },
    fontScale: {
      description: "文字大小",
      toolbar: {
        title: "字号", dynamicTitle: true,
        items: fontSizes.map(value => ({ value, title: `字号 ${value}%` })),
      },
    },
  },
  initialGlobals: { appearance: "light", palette: "violet", fontScale: "100" },
  decorators: [
    (Story, { globals }) => (
      <MashPreview
        appearance={globals.appearance === "dark" ? "dark" : "light"}
        palette={isAppColorTheme(globals.palette) ? globals.palette : "violet"}
        fontScale={fontSizes.includes(String(globals.fontScale)) ? String(globals.fontScale) : "100"}
      >
        <Story />
      </MashPreview>
    ),
  ],
  parameters: {
    layout: "fullscreen",
    backgrounds: { disable: true },
    viewport: {
      options: {
        desktop: { name: "默认窗口", styles: { width: "1100px", height: "702px" } },
        compact: { name: "紧凑窗口", styles: { width: "850px", height: "702px" } },
        narrow: { name: "窄窗口", styles: { width: "600px", height: "702px" } },
      },
    },
  },
};

export default preview;
