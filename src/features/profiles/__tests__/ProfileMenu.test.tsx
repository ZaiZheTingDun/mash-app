import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { renderWithTheme } from "../../../test/renderWithTheme";
import type { Profile } from "../../../types/profile";
import { ProfileMenu } from "../ProfileMenu";

const current: Profile = { id: "cn-main", name: "国服主号", server: "CN" };
const secondary: Profile = { id: "cn-alt", name: "国服小号", server: "CN" };

async function openMenu(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("button", { name: "管理账号配置" }));
  return within(screen.getByRole("dialog", { name: "账号配置" }));
}

describe("ProfileMenu", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "current_profile") return current;
      if (command === "list_profiles") return [current, secondary];
      return undefined;
    });
  });

  it("highlights the current account and keeps management actions out of the switcher", async () => {
    const user = userEvent.setup();
    renderWithTheme(<ProfileMenu onOpenSettings={vi.fn()} />);
    const menu = await openMenu(user);
    const currentRow = await menu.findByRole("button", { name: "国服主号", current: true });

    expect(menu.getByRole("button", { name: "国服小号", current: false })).toBeVisible();
    expect(menu.getByRole("button", { name: "设置" })).toBeVisible();
    expect(menu.queryByRole("button", { name: /重命名|新建/ })).not.toBeInTheDocument();

    await user.click(currentRow);
    expect(invoke).not.toHaveBeenCalledWith("open_profile", expect.anything());
  });

  it("opens another account directly when its row is selected", async () => {
    const user = userEvent.setup();
    renderWithTheme(<ProfileMenu />);
    const menu = await openMenu(user);
    await user.click(await menu.findByRole("button", { name: /国服小号/ }));

    expect(invoke).toHaveBeenCalledWith("open_profile", { id: "cn-alt" });
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "账号配置" })).not.toBeInTheDocument());
  });

  it("keeps the menu available for retry when an account window fails to open", async () => {
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "current_profile") return current;
      if (command === "list_profiles") return [current, secondary];
      throw new Error("账号窗口启动失败");
    });
    const user = userEvent.setup();
    renderWithTheme(<ProfileMenu />);
    const menu = await openMenu(user);
    const row = await menu.findByRole("button", { name: /国服小号/ });
    await user.click(row);

    expect(await menu.findByRole("alert")).toHaveTextContent("账号窗口启动失败");
    expect(row).toBeEnabled();
  });
});
