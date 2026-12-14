import { expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { AlertDialog, Dialog, PickerHeader } from "../MashDialog";

it("keeps keyboard navigation inside the picker and returns focus on close", async () => {
  const user = userEvent.setup();
  renderWithTheme(<Dialog.Root>
    <Dialog.Trigger><button>打开</button></Dialog.Trigger>
    <Dialog.Content aria-describedby={undefined}>
      <PickerHeader title="选择从者" count="2 位" />
      <button>候选</button>
    </Dialog.Content>
  </Dialog.Root>);
  const trigger = screen.getByText("打开");
  await user.click(trigger);
  expect(screen.getByRole("dialog", { name: "选择从者" })).toBeVisible();
  const close = screen.getByRole("button", { name: "关闭" });
  await user.tab({ shift: true });
  expect(screen.getByText("候选")).toHaveFocus();
  await user.tab();
  expect(close).toHaveFocus();
  await user.click(close);
  await waitFor(() => expect(trigger).toHaveFocus());
});

it("focuses cancel and keeps cancellation separate from an alert action", async () => {
  const user = userEvent.setup();
  const onDelete = vi.fn();
  renderWithTheme(<AlertDialog.Root>
    <AlertDialog.Trigger><button>删除</button></AlertDialog.Trigger>
    <AlertDialog.Content>
      <AlertDialog.Title>删除队伍</AlertDialog.Title>
      <AlertDialog.Description>此操作无法撤销</AlertDialog.Description>
      <AlertDialog.Actions>
        <AlertDialog.Cancel><button>取消</button></AlertDialog.Cancel>
        <AlertDialog.Action><button onClick={onDelete}>确认</button></AlertDialog.Action>
      </AlertDialog.Actions>
    </AlertDialog.Content>
  </AlertDialog.Root>);
  const trigger = screen.getByText("删除");
  await user.click(trigger);
  expect(screen.getByRole("alertdialog", { name: "删除队伍" })).toBeVisible();
  expect(screen.getByText("取消")).toHaveFocus();
  expect(screen.queryByLabelText("关闭")).toBeNull();
  await user.keyboard("{Escape}");
  await waitFor(() => expect(trigger).toHaveFocus());
  expect(onDelete).not.toHaveBeenCalled();
});
