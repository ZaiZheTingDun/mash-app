import { Box } from "@radix-ui/themes";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useGlobals, useState } from "storybook/preview-api";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { FontScaleSetting } from "../src/features/settings/FontScaleSetting";
import { AppFontScaleContext } from "../src/features/settings/useAppFontScale";
import { APP_FONT_SCALES, isAppFontScale } from "../src/types/theme";

type PreviewState = "ready" | "saving" | "readError" | "saveError";

const meta = {
  id: "font-scale-setting",
  title: "业务组件/字号设置",
  component: FontScaleSetting,
  args: { state: "ready" },
  parameters: { controls: { disable: true } },
  render: function Preview({ state }) {
    const [globals, updateGlobals] = useGlobals();
    const [recovered, setRecovered] = useState(false);
    const scale = Number(globals.fontScale);
    const readError = state === "readError" && !recovered;
    const saveError = state === "saveError" && !recovered;

    return (
      <Box className="settings-basic" width="100%" maxWidth="720px">
        <AppFontScaleContext.Provider value={{
          value: readError ? undefined : isAppFontScale(scale) ? scale : 100,
          pending: state === "saving",
          error: readError ? "字号读取失败，请重试。" : saveError ? "字号保存失败，请重新选择。" : undefined,
          request: async next => {
            setRecovered(true);
            if (next !== undefined) updateGlobals({ fontScale: String(next) });
          },
        }}>
          <FontScaleSetting />
        </AppFontScaleContext.Provider>
      </Box>
    );
  },
} satisfies Meta<{ state: PreviewState }>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Ready: Story = {
  name: "切换字号",
  play: async ({ canvasElement, globals }) => {
    const trigger = within(canvasElement).getByRole("combobox", { name: "字号" });
    await expect(trigger).toHaveTextContent(`${globals.fontScale}%`);
    await userEvent.click(trigger);
    const menu = await within(canvasElement.ownerDocument.body).findByRole("listbox");
    await waitFor(() => expect(within(menu).getAllByRole("option").map(item => item.textContent))
      .toEqual(APP_FONT_SCALES.map(scale => `${scale}%`)));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(trigger).toHaveFocus());
  },
};

export const Saving: Story = {
  name: "保存中",
  args: { state: "saving" },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole("combobox", { name: "字号" })).toBeDisabled();
  },
};

export const ReadError: Story = { name: "读取失败", args: { state: "readError" } };
export const SaveError: Story = { name: "保存失败", args: { state: "saveError" } };
