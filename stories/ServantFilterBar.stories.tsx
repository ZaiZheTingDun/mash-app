import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, within } from "storybook/test";
import { ServantFilterBar } from "../src/components/common/ServantFilterBar";
import { CLASS_FILTER_OPTIONS } from "../src/features/team/servantClassIcons";

const CLASS_OPTIONS = CLASS_FILTER_OPTIONS.filter((option) =>
  ["", "Saber", "Caster", "Shielder"].includes(option.value),
);

function Preview() {
  const [classFilter, setClassFilter] = useState("");
  const [rarityFilter, setRarityFilter] = useState<number | null>(null);
  return (
    <div style={{ maxWidth: 720, padding: 16 }}>
      <ServantFilterBar
        classOptions={CLASS_OPTIONS}
        classFilter={classFilter}
        onClassFilterChange={setClassFilter}
        rarityFilter={rarityFilter}
        onRarityFilterChange={setRarityFilter}
      />
    </div>
  );
}

const meta = {
  id: "servant-filter-bar",
  title: "公共组件/从者筛选栏",
  parameters: { controls: { disable: true } },
  render: () => <Preview />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const allClasses = canvas.getByRole("button", { name: "全部职阶" });
    const caster = canvas.getByRole("button", { name: "术阶" });
    await expect(allClasses).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(caster);
    await expect(caster).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(canvas.getByRole("button", { name: "★5" }));
    await expect(canvas.getByRole("button", { name: "★5" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  },
} satisfies Meta;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = { name: "职阶与稀有度筛选" };
