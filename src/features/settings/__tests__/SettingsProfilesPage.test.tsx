import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { renderWithTheme } from "../../../test/renderWithTheme";
import type { Profile } from "../../../types/profile";
import { SettingsProfilesPage } from "../SettingsProfilesPage";

const current: Profile = { id: "cn-main", name: "国服主号", server: "CN" };
const secondary: Profile = { id: "cn-alt", name: "国服小号", server: "CN" };

function mockProfiles(openError?: string) {
  let profiles = [current, secondary];
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    const payload = args as Pick<Profile, "id" | "name" | "server"> & { confirmation?: string };
    switch (command) {
      case "current_profile": return profiles[0];
      case "list_profiles": return profiles;
      case "rename_profile": {
        const renamed = { ...secondary, name: payload.name };
        profiles = profiles.map((profile) => profile.id === payload.id ? renamed : profile);
        return renamed;
      }
      case "create_profile": {
        if (profiles.some((profile) => profile.name === payload.name)) {
          throw "已存在同名账号配置";
        }
        const created = { id: "new-profile", name: payload.name, server: payload.server };
        profiles = [...profiles, created];
        return created;
      }
      case "delete_profile":
        if (profiles.find((profile) => profile.id === payload.id)?.name !== payload.confirmation) {
          throw "输入的名称与当前账号配置不一致";
        }
        profiles = profiles.filter((profile) => profile.id !== payload.id);
        return null;
      case "open_profile":
        if (openError) throw new Error(openError);
        return undefined;
    }
  });
}

describe("SettingsProfilesPage", () => {
  beforeEach(() => {
    mockProfiles();
    vi.mocked(listen).mockImplementation(async () => () => {});
  });

  it("replaces the chosen account name and action in place while renaming", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsProfilesPage />);
    await screen.findByText("国服小号");
    expect(screen.queryByText("国服", { exact: true })).not.toBeInTheDocument();

    const row = within(screen.getAllByRole("listitem")[1]);
    await user.click(row.getByRole("button", { name: "编辑 国服小号" }));
    expect(row.queryByText("国服小号")).not.toBeInTheDocument();
    expect(row.queryByRole("button", { name: /编辑|删除/ })).not.toBeInTheDocument();
    expect(row.getByRole("button", { name: "取消" })).toBeVisible();
    const name = row.getByRole("textbox", { name: "账号配置名称" });
    expect(name).toHaveValue("国服小号");
    expect(name).toHaveFocus();
    await user.clear(name);
    await user.type(name, "国服二号");
    await user.click(row.getByRole("button", { name: "保存" }));

    expect(invoke).toHaveBeenCalledWith("rename_profile", { id: "cn-alt", name: "国服二号" });
    expect(await screen.findByRole("button", { name: "编辑 国服二号" })).toBeVisible();
    expect(screen.getByRole("button", { name: "编辑 国服主号" })).toBeVisible();
    expect(invoke).not.toHaveBeenCalledWith("open_profile", expect.anything());
  });

  it("restores the original account row when cancelling a rename", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsProfilesPage />);
    await user.click(await screen.findByRole("button", { name: "编辑 国服小号" }));
    await user.type(screen.getByRole("textbox", { name: "账号配置名称" }), "改名草稿");
    await user.click(screen.getByRole("button", { name: "取消" }));

    expect(screen.getByText("国服小号")).toBeVisible();
    expect(screen.getByRole("button", { name: "编辑 国服小号" })).toBeVisible();
    expect(screen.queryByRole("textbox", { name: "账号配置名称" })).not.toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalledWith("rename_profile", expect.anything());
  });

  it("only enables deletion when the account name is entered exactly", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsProfilesPage />);
    await user.click(await screen.findByRole("button", { name: "删除 国服小号" }));
    const dialog = within(screen.getByRole("alertdialog", { name: "删除账号配置" }));
    const confirmation = dialog.getByRole("textbox", { name: "确认配置名称" });
    const deleteButton = dialog.getByRole("button", { name: "确认删除" });
    expect(deleteButton).toBeDisabled();
    await user.type(confirmation, "国服主号");
    expect(deleteButton).toBeDisabled();
    expect(invoke).not.toHaveBeenCalledWith("delete_profile", expect.anything());

    await user.clear(confirmation);
    await user.type(confirmation, "国服小号");
    await user.click(deleteButton);

    expect(invoke).toHaveBeenCalledWith("delete_profile", { id: "cn-alt", confirmation: "国服小号" });
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "编辑 国服小号" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "编辑 国服主号" })).toBeVisible();
  });

  it.each([true, false])("lets the user confirm deletion after a rename in another window (event received: %s)", async (eventReceived) => {
    let notify: () => void = () => { throw new Error("profile listener was not registered"); };
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "profiles-changed") {
        notify = () => handler({ event, id: 0, payload: null });
      }
      return () => {};
    });
    const user = userEvent.setup();
    renderWithTheme(<SettingsProfilesPage />);

    await user.click(await screen.findByRole("button", { name: "删除 国服小号" }));
    const dialog = within(screen.getByRole("alertdialog", { name: "删除账号配置" }));
    const confirmation = dialog.getByRole("textbox", { name: "确认配置名称" });
    const remove = dialog.getByRole("button", { name: "确认删除" });
    await user.type(confirmation, secondary.name);
    expect(remove).toBeEnabled();

    await act(async () => {
      await invoke("rename_profile", { id: secondary.id, name: "国服二号" });
      if (eventReceived) notify();
    });
    if (!eventReceived) {
      await user.click(remove);
      expect(await dialog.findByRole("alert")).toHaveTextContent("输入的名称与当前账号配置不一致");
    }

    expect(await dialog.findByText(/请输入「国服二号」/)).toBeVisible();
    expect(confirmation).toHaveValue("");
    expect(remove).toBeDisabled();
    await user.type(confirmation, "国服二号");
    await user.click(remove);
    expect(invoke).toHaveBeenCalledWith("delete_profile", { id: secondary.id, confirmation: "国服二号" });
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("keeps the creation dialog and its draft visible if the name is already in use", async () => {
    const user = userEvent.setup();
    renderWithTheme(<SettingsProfilesPage />);
    await user.click(screen.getByRole("button", { name: "新建账号配置" }));
    const dialog = within(screen.getByRole("dialog", { name: "新建账号配置" }));
    const name = dialog.getByRole("textbox", { name: "账号配置名称" });
    await user.type(name, current.name);
    await user.click(dialog.getByRole("button", { name: "创建并打开" }));

    expect(await dialog.findByRole("alert")).toHaveTextContent("已存在同名账号配置");
    expect(name).toHaveValue(current.name);
    expect(invoke).not.toHaveBeenCalledWith("open_profile", expect.anything());
  });

  it.each([undefined, "账号窗口启动失败"])("keeps a created account listed after attempting to open it (%s)", async (openError) => {
    mockProfiles(openError);
    const user = userEvent.setup();
    renderWithTheme(<SettingsProfilesPage />);
    await screen.findByRole("button", { name: "编辑 国服主号" });
    await user.click(screen.getByRole("button", { name: "新建账号配置" }));
    const dialog = within(screen.getByRole("dialog", { name: "新建账号配置" }));
    expect(dialog.getByRole("combobox", { name: "区服" })).toHaveTextContent("国服");
    await user.click(dialog.getByRole("combobox", { name: "区服" }));
    await user.click(screen.getByRole("option", { name: "日服" }));
    await user.type(dialog.getByRole("textbox", { name: "账号配置名称" }), "日服二号");
    await user.click(dialog.getByRole("button", { name: "创建并打开" }));

    expect(invoke).toHaveBeenCalledWith("create_profile", { name: "日服二号", server: "JP" });
    expect(invoke).toHaveBeenCalledWith("open_profile", { id: "new-profile" });
    expect(await screen.findByRole("button", { name: "编辑 日服二号" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "创建并打开" })).not.toBeInTheDocument();
    if (openError) expect(await screen.findByRole("alert")).toHaveTextContent(openError);
  });
});
