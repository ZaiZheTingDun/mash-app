import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it, vi } from "vitest";
import { checkApplicationUpdate } from "../applicationUpdate";

vi.unmock("@tauri-apps/api/core");

afterEach(clearMocks);

describe("checkApplicationUpdate", () => {
  it("reuses the verified download resource if the installer fails to launch", async () => {
    const ipc = vi.fn((command: string) => {
      switch (command) {
        case "check_application_update":
          return {
            rid: 42,
            currentVersion: "1.0.0",
            version: "2.0.0",
            rawJson: { version: "2.0.0" },
          };
        case "plugin:updater|download":
          return 43;
        case "plugin:updater|install":
          throw new Error("安装器启动失败");
        default:
          throw new Error(`Unexpected IPC command: ${command}`);
      }
    });
    mockIPC(ipc);

    const update = await checkApplicationUpdate();
    expect(update?.version).toBe("2.0.0");
    if (!update) throw new Error("Expected an update");
    await update.download();
    await expect(update.install()).rejects.toThrow("安装器启动失败");
    await expect(update.install()).rejects.toThrow("安装器启动失败");

    expect(ipc.mock.calls.map(([command]) => command)).toEqual([
      "check_application_update",
      "plugin:updater|download",
      "plugin:updater|install",
      "plugin:updater|install",
    ]);
    expect(ipc).toHaveBeenNthCalledWith(2, "plugin:updater|download", expect.objectContaining({ rid: 42 }));
    expect(ipc).toHaveBeenNthCalledWith(3, "plugin:updater|install", { updateRid: 42, bytesRid: 43 });
    expect(ipc).toHaveBeenNthCalledWith(4, "plugin:updater|install", { updateRid: 42, bytesRid: 43 });
  });

  it("returns null when the native updater finds no new release", async () => {
    mockIPC(() => null);

    await expect(checkApplicationUpdate()).resolves.toBeNull();
  });
});
