import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { AddRowTrigger } from "../AddRowTrigger";

describe("AddRowTrigger", () => {
  it("supports a transparent icon background and custom icon size", () => {
    renderWithTheme(
      <AddRowTrigger transparentIconBackground iconSize={36}>
        添加礼装
      </AddRowTrigger>
    );

    const trigger = screen.getByRole("button", { name: "添加礼装" });
    const icon = trigger.querySelector(".add-row-trigger-icon");

    expect(trigger).toHaveClass("is-icon-background-transparent");
    expect(icon).toHaveStyle({ width: "36px", height: "36px", flexBasis: "36px" });
  });

  it("uses the stylesheet size again when a custom icon size is cleared", () => {
    const row = (iconSize?: number) => (
      <>
        <style>{".add-row-trigger-icon { width: 42px; height: 42px; flex-basis: 42px; }"}</style>
        <AddRowTrigger iconSize={iconSize}>添加礼装</AddRowTrigger>
      </>
    );
    const { rerender } = renderWithTheme(row(36));
    const icon = () => screen.getByRole("button", { name: "添加礼装" }).querySelector(".add-row-trigger-icon");

    expect(icon()).toHaveStyle({ width: "36px", height: "36px", flexBasis: "36px" });
    rerender(row());
    expect(icon()).toHaveStyle({ width: "42px", height: "42px", flexBasis: "42px" });
  });
});
