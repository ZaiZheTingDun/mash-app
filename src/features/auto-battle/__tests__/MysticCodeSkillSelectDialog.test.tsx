import { describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithTheme } from "../../../test/renderWithTheme";
import type { MysticCodeSkillOption } from "../autoBattleModel";
import { MysticCodeSkillSelectDialog } from "../MysticCodeSkillSelectDialog";

const OPTIONS: MysticCodeSkillOption[] = [
  {
    iconKey: "skill_00704",
    iconPath: null,
    label: "换人 / Order Change",
    codeNames: ["魔术礼装·迦勒底战斗服", "决战用迦勒底制服"],
  },
  {
    iconKey: "skill_00508",
    iconPath: null,
    label: "Gandr",
    codeNames: ["魔术礼装·迦勒底战斗服"],
  },
];

describe("MysticCodeSkillSelectDialog", () => {
  it("starts from the saved keys and confirms the changed selection", async () => {
    const onConfirm = vi.fn();
    const onOpenChange = vi.fn();
    renderWithTheme(
      <MysticCodeSkillSelectDialog
        onOpenChange={onOpenChange}
        options={OPTIONS}
        selectedIconKeys={["skill_00704"]}
        onConfirm={onConfirm}
      />
    );

    const orderChange = await screen.findByRole("option", { name: "换人 / Order Change" });
    expect(orderChange).toHaveAttribute("aria-selected", "true");
    expect(screen.getByText("已选 1 个技能")).toBeInTheDocument();

    const user = userEvent.setup();
    await user.click(screen.getByRole("option", { name: "Gandr" }));
    await user.click(screen.getByRole("button", { name: "确定" }));

    expect(onConfirm).toHaveBeenCalledWith(["skill_00704", "skill_00508"]);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("filters by skill or mystic code name and cancels without committing", async () => {
    const onConfirm = vi.fn();
    renderWithTheme(
      <MysticCodeSkillSelectDialog
        onOpenChange={vi.fn()}
        options={OPTIONS}
        selectedIconKeys={[]}
        onConfirm={onConfirm}
      />
    );

    const user = userEvent.setup();
    await user.type(screen.getByPlaceholderText("搜索技能或礼装名称..."), "决战用");

    expect(screen.getByRole("option", { name: "换人 / Order Change" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Gandr" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "取消" }));
    expect(onConfirm).not.toHaveBeenCalled();
  });
});
