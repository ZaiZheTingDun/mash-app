import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { MashSelect } from "../MashSelect";

it("keeps a labelled placeholder and supports keyboard selection", async () => {
  const change = vi.fn();
  const user = userEvent.setup();
  renderWithTheme(
    <MashSelect label="区服" placeholder="选择区服" onValueChange={change}>
      <MashSelect.Item value="JP">日服</MashSelect.Item>
      <MashSelect.Item value="CN">国服</MashSelect.Item>
    </MashSelect>,
  );
  const trigger = screen.getByRole("combobox", { name: "区服" });
  expect(trigger).toHaveTextContent("选择区服");
  await user.tab();
  await user.keyboard("{Enter}{End}{Enter}");
  expect(change).toHaveBeenCalledWith("CN");
  expect(trigger).toHaveTextContent("国服");
  expect(trigger).toHaveFocus();
});
