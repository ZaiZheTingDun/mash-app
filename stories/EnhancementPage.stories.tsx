import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { setPreviewServer } from "../.storybook/tauri";
import { EnhancementPage } from "../src/features/enhancement/EnhancementPage";
import type { Servant } from "../src/types/servant";

const SERVANTS: Servant[] = [
  {
    id: 1,
    variantKey: "1:1",
    faceId: 1,
    name_cn: "玛修·基列莱特",
    name_jp: "マシュ・キリエライト",
    name_en: "Mash Kyrielight",
    class: "Shielder",
    rarity: 4,
  },
  {
    id: 2,
    variantKey: "2:1",
    faceId: 1,
    name_cn: "阿尔托莉雅·潘德拉贡",
    name_jp: "アルトリア・ペンドラゴン",
    name_en: "Altria Pendragon",
    class: "Saber",
    rarity: 5,
  },
];

interface PreviewArgs {
  onBack: () => void;
  onAutomationStart?: () => void;
  onLogEntry?: (message: string) => void;
}

const meta = {
  id: "enhancement-page",
  title: "页面/从者强化",
  args: {
    onBack: fn(),
    onAutomationStart: fn(),
    onLogEntry: fn(),
  },
  parameters: { controls: { disable: true } },
  beforeEach: () => {
    setPreviewServer("CN");
  },
  render: (args: PreviewArgs) => (
    <EnhancementPage servants={SERVANTS} {...args} />
  ),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await canvas.findByText("玛修·基列莱特");
    await expect(canvas.queryByText(/仅支持国服/)).not.toBeInTheDocument();
    await expect(canvas.getByText("第 1 / 2 页")).toBeVisible();
    await expect(
      canvas.getByRole("combobox", { name: "强化配置" }),
    ).toHaveTextContent("默认配置");

    await expect(canvas.getByRole("group", { name: "职阶筛选" })).toBeVisible();
    await userEvent.click(canvas.getByRole("button", { name: "术阶" }));
    await expect(canvas.getByText("诸葛孔明〔埃尔梅罗二世〕")).toBeVisible();
    await expect(canvas.queryByText("吉尔伽美什")).not.toBeInTheDocument();
  },
} satisfies Meta<PreviewArgs>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = { name: "队列分页与筛选" };
