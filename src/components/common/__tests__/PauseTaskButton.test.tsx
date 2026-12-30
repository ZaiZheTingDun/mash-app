import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { PauseTaskButton } from "../PauseTaskButton";
import { TaskActionButton } from "../TaskActionButton";

describe("PauseTaskButton", () => {
  it.each(["暂停任务", "继续任务"] as const)("keeps %s until the caller confirms a change", async label => {
    const onClick = vi.fn();
    renderWithTheme(<PauseTaskButton label={label} onClick={onClick} />);

    const button = screen.getByRole("button", { name: label });
    expect(button).toHaveTextContent(label);
    await userEvent.setup().click(button);
    expect(onClick).toHaveBeenCalledOnce();
    expect(button).toHaveAccessibleName(label);
  });

  it("allows stopping while a pause request is pending", async () => {
    const user = userEvent.setup();
    const pause = vi.fn();
    const stop = vi.fn();
    renderWithTheme(
      <>
        <PauseTaskButton label="暂停任务" pending onClick={pause} />
        <TaskActionButton running onClick={stop} />
      </>,
    );

    const pending = screen.getByRole("button", { name: "暂停任务" });
    expect(pending).toBeDisabled();
    expect(pending).toHaveAttribute("aria-busy", "true");
    await user.click(pending);
    await user.click(screen.getByRole("button", { name: "停止任务" }));
    expect(pause).not.toHaveBeenCalled();
    expect(stop).toHaveBeenCalledOnce();
  });
});
