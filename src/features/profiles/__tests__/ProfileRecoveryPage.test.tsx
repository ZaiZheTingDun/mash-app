import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ProfileRecoveryPage } from "../ProfileRecoveryPage";

it("keeps recovery available after a failed retry and lets the user open another account", async () => {
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === "get_startup_profile_recovery") {
      return { failedProfileId: "first", error: "ADB 设置格式错误" };
    }
    if (command === "list_profiles") {
      return [
        { id: "first", name: "原账号", server: "CN" },
        { id: "second", name: "其他账号", server: "JP" },
      ];
    }
    if (command === "open_profile" && args && "id" in args && args.id === "first") {
      throw "ADB 设置仍无法读取";
    }
    return undefined;
  });
  const user = userEvent.setup();
  render(<ProfileRecoveryPage />);

  expect(await screen.findByText("ADB 设置格式错误")).toBeVisible();
  expect(invoke).not.toHaveBeenCalledWith("open_profile", expect.anything());
  await user.click(await screen.findByRole("button", { name: "重试 原账号" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("ADB 设置仍无法读取");
  await user.click(screen.getByRole("button", { name: "打开 其他账号" }));
  expect(invoke).toHaveBeenCalledWith("open_profile", { id: "second" });
});
