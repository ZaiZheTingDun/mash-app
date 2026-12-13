import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useGlobals } from "storybook/preview-api";
import { expect, within } from "storybook/test";
import { SettingsBasicPage } from "../src/features/settings/SettingsBasicPage";
import { AppFontScaleContext } from "../src/features/settings/useAppFontScale";
import type { MysticCodeGender } from "../src/types/appUiSettings";
import { isAppColorTheme, isAppFontScale } from "../src/types/theme";

function SettingsPreview({ readError, palette, scale, change }: {
  readError: boolean;
  palette: unknown;
  scale: number;
  change: (values: Record<string, string>) => void;
}) {
  const [gender, setGender] = useState<MysticCodeGender>("female");
  const [failed, setFailed] = useState(readError);
  return (
    <div className="settings-page-body">
      <AppFontScaleContext.Provider value={{
        value: isAppFontScale(scale) ? scale : 100,
        error: undefined,
        pending: false,
        request: async next => {
          if (next !== undefined) change({ fontScale: String(next) });
        },
      }}>
        <SettingsBasicPage
          active
          colorTheme={failed ? undefined : isAppColorTheme(palette) ? palette : "violet"}
          colorThemeError={failed ? "主题配色读取失败，请重试。" : undefined}
          onColorThemeReload={async () => setFailed(false)}
          onColorThemeChange={async value => change({ palette: value })}
          mysticCodeGender={gender}
          onMysticCodeGenderChange={setGender}
        />
      </AppFontScaleContext.Provider>
    </div>
  );
}

const meta = {
  id: "basic-settings",
  title: "业务组件/基础设置",
  args: { readError: false },
  parameters: { controls: { disable: true } },
  render: function Preview({ readError }) {
    const [globals, updateGlobals] = useGlobals();
    return <SettingsPreview readError={readError} palette={globals.palette}
      scale={Number(globals.fontScale)} change={updateGlobals} />;
  },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    for (const name of ["外观", "运行", "牵绊"]) {
      await expect(canvas.getByRole("region", { name })).toBeVisible();
    }
    await canvas.findByText("简易模式（Chaldea 模式）");
    if (args.readError) {
      await expect(canvas.getByRole("alert")).toHaveTextContent("主题配色读取失败");
      const retry = canvas.getByRole("button", { name: "重试" });
      await expect(retry).toBeEnabled();
      await canvasElement.ownerDocument.fonts.ready;
      const bounds = canvas.getByRole("region", { name: "外观" }).getBoundingClientRect();
      await expect(retry.getBoundingClientRect().right).toBeLessThanOrEqual(bounds.right);
      await expect(retry.getBoundingClientRect().left).toBeGreaterThanOrEqual(bounds.left);
      await expect(canvas.getByRole("combobox", { name: "字号" })).toBeEnabled();
    }
  },
} satisfies Meta<{ readError: boolean }>;

export default meta;
type Story = StoryObj<typeof meta>;
export const Default: Story = { name: "全部分组" };
export const Retry: Story = { name: "主题读取失败", args: { readError: true } };
