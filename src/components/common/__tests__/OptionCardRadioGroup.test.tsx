import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { OptionCardRadioGroup } from "../OptionCardRadioGroup";

describe("OptionCardRadioGroup", () => {
  it.each(["title", "radio", "keyboard"])("initializes and commits once via %s", async (entry) => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    const onChange = vi.fn();
    function Harness() {
      const [value, setValue] = useState("first");
      return <OptionCardRadioGroup
        value={value}
        onValueChange={(next) => { onChange(next); setValue(next); }}
        options={[
          { value: "first", title: "第一项" },
          { value: "second", title: "第二项", onSelect },
        ]}
      />;
    }
    renderWithTheme(<Harness />);
    const second = screen.getByRole("radio", { name: "第二项" });
    if (entry === "keyboard") {
      await user.click(screen.getByRole("radio", { name: "第一项" }));
      await user.keyboard("{ArrowDown>}");
      await waitFor(() => expect(second).toHaveFocus());
      await user.keyboard("{/ArrowDown}");
    } else {
      await user.click(entry === "title" ? screen.getByText("第二项") : second);
    }
    await waitFor(() => expect(second).toBeChecked());
    expect(onSelect).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledExactlyOnceWith("second");
    expect(onSelect).toHaveBeenCalledBefore(onChange);
  });
});
