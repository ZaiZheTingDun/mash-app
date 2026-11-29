import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { renderWithTheme } from "../../../test/renderWithTheme";
import type { Profile } from "../../../types/profile";
import { ProfileMenu } from "../ProfileMenu";

const current: Profile = { id: "cn-main", name: "国服主号", server: "CN" };
const secondary: Profile = { id: "cn-alt", name: "国服小号", server: "CN" };

describe("ProfileMenu", () => {
  beforeEach(() => {
    let visible = current;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      const payload = args as Partial<Profile> | undefined;
      switch (command) {
        case "current_profile": return visible;
        case "list_profiles": return [visible, secondary];
        case "create_profile": return { id: "new-profile", server: payload?.server, name: payload?.name };
        case "rename_profile":
          visible = { ...visible, name: payload?.name ?? visible.name };
          return visible;
        default: return undefined;
      }
    });
  });

  it("opens the selected same-server profile by id", async () => {
    const user = userEvent.setup();
    renderWithTheme(<ProfileMenu server="CN" />);
    await user.click(await screen.findByRole("button", { name: "管理账号配置" }));
    expect(await screen.findByText("国服主号 · 国服")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "打开 国服小号" }));
    expect(invoke).toHaveBeenCalledWith("open_profile", { id: "cn-alt" });
  });

  it("creates and opens the profile returned by the backend", async () => {
    const user = userEvent.setup();
    renderWithTheme(<ProfileMenu server="JP" />);
    await user.click(screen.getByRole("button", { name: "管理账号配置" }));
    await user.click(await screen.findByRole("button", { name: "新建账号配置" }));
    await user.type(screen.getByRole("textbox", { name: "账号配置名称" }), "日服二号");
    await user.click(screen.getByRole("button", { name: "创建并打开" }));
    expect(invoke).toHaveBeenCalledWith("create_profile", { name: "日服二号", server: "JP" });
    expect(invoke).toHaveBeenCalledWith("open_profile", { id: "new-profile" });
  });

  it("updates the current name after renaming without changing its id", async () => {
    const user = userEvent.setup();
    renderWithTheme(<ProfileMenu server="CN" />);
    await user.click(screen.getByRole("button", { name: "管理账号配置" }));
    await user.click(await screen.findByRole("button", { name: "重命名 国服主号" }));
    const name = screen.getByRole("textbox", { name: "账号配置名称" });
    await user.clear(name);
    await user.type(name, "国服新主号");
    await user.click(screen.getByRole("button", { name: "保存名称" }));
    expect(invoke).toHaveBeenCalledWith("rename_profile", { id: "cn-main", name: "国服新主号" });
    expect(await screen.findByText("国服新主号 · 国服")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "关闭" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "管理账号配置" })).toHaveTextContent("国服新主号"));
  });
});
