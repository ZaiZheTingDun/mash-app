import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke, listen, type Event } from "../../../tauri";
import type { CleanupScope, StorageDirectories, StorageMigrationProgress } from "../../../types/storageManagement";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { SettingsStoragePage } from "../SettingsStoragePage";

vi.mock("../../../tauri", () => ({ invoke: vi.fn(), listen: vi.fn().mockResolvedValue(() => {}) }));

const original = {
  assets: { path: "/app/assets", usedBytes: 2048, unavailable: null },
  captures: { path: "/app", usedBytes: 3072, unavailable: null },
};
const empty = { groups: [], legacyDirectories: [] };
const ordinary = { category: "oldRuntimes", files: 2, bytes: 2048, fingerprint: "old", recommended: true };
const photos = { category: "screenshots", files: 3, bytes: 4096, fingerprint: "photos", recommended: false };

beforeEach(() => {
  vi.mocked(listen).mockReset().mockResolvedValue(() => {});
});

describe("storage management", () => {
  it("shows paths and usage for both types and shares the selected capture location", async () => {
    let current = original;
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_storage_directories") return current;
      if (command === "list_storage_cleanup") return empty;
      current = { ...original, captures: { ...original.captures, path: "/external/captures" } };
      return current;
    });
    renderWithTheme(<SettingsStoragePage />);
    const capture = within(screen.getByRole("group", { name: "抓包记录目录" }));
    expect(await capture.findByText("/app")).toBeInTheDocument();
    expect(capture.getByText("当前占用 3 KiB")).toBeInTheDocument();
    expect(screen.getByText("当前占用 2 KiB")).toBeInTheDocument();
    expect(capture.queryByText("所有账号共用这个位置设置")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /打开目录|恢复默认/ })).not.toBeInTheDocument();

    fireEvent.click(capture.getByRole("button", { name: "更改位置" }));
    expect(invoke).toHaveBeenCalledWith("move_storage_directory", { kind: "captures", migrationId: expect.any(String) });
    expect(await capture.findByText("/external/captures")).toBeInTheDocument();
  });

  it.each(["成功", "失败"])("shows migration progress until the move ends (%s)", async (outcome) => {
    let report!: (event: Event<StorageMigrationProgress>) => void;
    let migrationId = "";
    let complete!: (directories: StorageDirectories) => void;
    let fail!: (reason: Error) => void;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "storage-migration-progress") report = handler;
      return () => {};
    });
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_storage_directories") return original;
      if (command === "list_storage_cleanup") return empty;
      migrationId = (args as { migrationId: string }).migrationId;
      return new Promise<StorageDirectories>((resolve, reject) => {
        complete = resolve;
        fail = reject;
      });
    });

    renderWithTheme(<SettingsStoragePage />);
    const assets = within(screen.getByRole("group", { name: "素材目录" }));
    expect(await assets.findByText("/app/assets")).toBeInTheDocument();
    fireEvent.click(assets.getByRole("button", { name: "更改位置" }));
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();

    function send(
      phase: StorageMigrationProgress["phase"],
      percent: number | null,
      id = migrationId,
      etaSeconds: number | null = null,
    ) {
      act(() => report({ event: "storage-migration-progress", id: 1, payload: { migrationId: id, phase, percent, etaSeconds } }));
    }

    send("preparing", null);
    const bar = screen.getByRole("progressbar", { name: "存储位置迁移进度" });
    expect(bar).not.toHaveAttribute("value");
    expect(screen.getByText("正在扫描原目录…")).toBeInTheDocument();
    send("copying", 24, migrationId, 65);
    expect(bar).toHaveAttribute("value", "24");
    expect(screen.getByText(/本阶段预计还需 1 分 5 秒/)).toBeInTheDocument();
    send("copying", 30, "older-request");
    expect(bar).toHaveAttribute("value", "24");
    send("verifying", 76, migrationId, 8);
    expect(bar).toHaveAttribute("value", "76");
    expect(screen.getByText(/正在校验文件.*本阶段预计还需 8 秒/)).toBeInTheDocument();

    if (outcome === "成功") {
      send("switching", 99);
      expect(screen.getByText("正在切换存储位置…")).toBeInTheDocument();
      expect(screen.queryByText(/本阶段预计还需/)).not.toBeInTheDocument();
      await act(async () => complete(original));
      expect(screen.getByText(/目录已更新/)).toBeInTheDocument();
    } else {
      await act(async () => fail(new Error("无法访问目标磁盘")));
      expect(screen.getByRole("alert")).toHaveTextContent("无法访问目标磁盘");
      expect(assets.getByText("/app/assets")).toBeInTheDocument();
    }
    send("verifying", 85);
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
    expect(assets.getByRole("button", { name: "更改位置" })).toBeEnabled();
  });

  it("shows category summaries and cleanup notes without exposing file locations", async () => {
    let cleaned = false;
    vi.mocked(invoke).mockClear().mockImplementation(async (command, args) => {
      if (command === "get_storage_directories") return original;
      if (command === "list_storage_cleanup") {
        return { ...empty, groups: cleaned ? [ordinary] : [ordinary, photos] };
      }
      if (command === "preview_storage_cleanup") {
        const { target } = args as { target: CleanupScope };
        return target.kind === "category" && target.category === "screenshots" ? photos : ordinary;
      }
      cleaned = true;
      return { files: 3, bytes: 4096, warnings: [] };
    });
    renderWithTheme(<SettingsStoragePage />);
    const cleanup = within(screen.getByRole("region", { name: "清理数据" }));
    expect(await cleanup.findByText("2 个文件 · 2 KiB")).toBeInTheDocument();
    expect(cleanup.queryByText(/当前可清理|\/app\//)).not.toBeInTheDocument();
    expect(cleanup.getAllByRole("button").map((button) => button.textContent))
      .toEqual(["重新扫描", "清理所选数据"]);
    fireEvent.click(cleanup.getByRole("button", { name: "重新扫描" }));
    await waitFor(() => {
      expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "list_storage_cleanup")).toHaveLength(2);
      expect(cleanup.getByRole("checkbox", { name: "旧版 CV 运行库" })).toBeChecked();
    });
    expect(invoke).toHaveBeenCalledWith("preview_storage_cleanup", {
      target: { kind: "category", category: "screenshots" },
    });
    expect(screen.queryByLabelText("截止日期")).not.toBeInTheDocument();
    const oldRuntimes = screen.getByRole("checkbox", { name: /旧版 CV 运行库/ });
    const screenshots = screen.getByRole("checkbox", { name: /历史调试截图/ });
    expect(oldRuntimes).toBeChecked();
    expect(screenshots).not.toBeChecked();
    expect(screen.queryByRole("checkbox", { name: "当前账号的抓包记录" })).not.toBeInTheDocument();
    fireEvent.click(oldRuntimes);
    const clean = cleanup.getByRole("button", { name: "清理所选数据" });
    expect(clean).toBeDisabled();
    expect(cleanup.getByRole("button", { name: "重新扫描" })).toBeEnabled();

    fireEvent.click(screenshots);
    const selection = cleanup.getByRole("status");
    expect(selection).toHaveClass("footer-note");
    expect(selection).toHaveTextContent("已选 3 个文件，预计释放 4 KiB");
    fireEvent.click(clean);
    expect(invoke).not.toHaveBeenCalledWith("clean_storage", expect.anything());
    fireEvent.click(screen.getByRole("button", { name: "确认清理" }));
    const result = await cleanup.findByText("已清理 3 个文件，共 4 KiB。");
    expect(result.closest('[role="status"]')).toHaveClass("footer-note");
    expect(invoke).toHaveBeenCalledWith("clean_storage", {
      selections: [{ category: "screenshots", fingerprint: "photos" }],
    });
    expect(await cleanup.findByText("已选 2 个文件，预计释放 2 KiB")).toBeInTheDocument();
    expect(cleanup.queryByRole("checkbox", { name: "历史调试截图" })).not.toBeInTheDocument();
  });

  it("uses the categories and fingerprint already confirmed when another account triggers a rescan", async () => {
    let broadcast!: (event: Event<unknown>) => void;
    let scans = 0;
    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "storage-directories-changed") broadcast = handler;
      return () => {};
    });
    vi.mocked(invoke).mockClear().mockImplementation(async (command, args) => {
      if (command === "get_storage_directories") return original;
      if (command === "list_storage_cleanup") {
        scans++;
        return { ...empty, groups: [ordinary, photos] };
      }
      if (command === "preview_storage_cleanup") {
        const { target } = args as { target: CleanupScope };
        return target.kind === "category" && target.category === "screenshots"
          ? { ...photos, fingerprint: scans === 1 ? "photos" : "different-photos" }
          : ordinary;
      }
      if (command === "clean_storage") return { files: 3, bytes: 4096, warnings: [] };
      throw new Error(command);
    });

    renderWithTheme(<SettingsStoragePage />);
    const cleanup = within(screen.getByRole("region", { name: "清理数据" }));
    expect(await cleanup.findByText("3 个文件 · 4 KiB")).toBeInTheDocument();
    fireEvent.click(cleanup.getByRole("checkbox", { name: "旧版 CV 运行库" }));
    fireEvent.click(cleanup.getByRole("checkbox", { name: "历史调试截图" }));
    fireEvent.click(cleanup.getByRole("button", { name: "清理所选数据" }));
    const dialog = within(screen.getByRole("alertdialog", { name: "清理所选数据" }));
    expect(dialog.getByText(/将删除 3 个文件/)).toBeInTheDocument();

    act(() => broadcast({ event: "storage-directories-changed", id: 1, payload: undefined }));
    expect(await cleanup.findByText("已选 2 个文件，预计释放 2 KiB")).toBeInTheDocument();
    expect(dialog.getByText(/将删除 3 个文件/)).toBeInTheDocument();
    fireEvent.click(dialog.getByRole("button", { name: "确认清理" }));

    expect(await cleanup.findByText("已清理 3 个文件，共 4 KiB。")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("clean_storage", {
      selections: [{ category: "screenshots", fingerprint: "photos" }],
    });
  });

  it.each(["pending", "failed"])("can clean a category while its size is %s", async (estimateState) => {
    let cleaned = false;
    vi.mocked(invoke).mockClear().mockImplementation(async (command, args) => {
      if (command === "get_storage_directories") return original;
      if (command === "list_storage_cleanup") return { ...empty, groups: cleaned ? [ordinary] : [ordinary, photos] };
      if (command === "preview_storage_cleanup") {
        const { target } = args as { target: CleanupScope };
        if (target.kind === "category" && target.category === "oldRuntimes") return ordinary;
        if (estimateState === "failed") throw new Error("统计失败");
        return new Promise(() => {});
      }
      if (command === "clean_storage") {
        cleaned = true;
        return { files: 3, bytes: 4096, warnings: [] };
      }
      throw new Error(command);
    });

    renderWithTheme(<SettingsStoragePage />);
    const cleanup = within(screen.getByRole("region", { name: "清理数据" }));
    expect(await cleanup.findByText("2 个文件 · 2 KiB")).toBeInTheDocument();
    expect(cleanup.getByText(estimateState === "pending" ? "正在统计大小…" : "大小暂不可用")).toBeInTheDocument();
    fireEvent.click(cleanup.getByRole("checkbox", { name: "旧版 CV 运行库" }));
    fireEvent.click(cleanup.getByRole("checkbox", { name: "历史调试截图" }));
    const button = cleanup.getByRole("button", { name: "清理所选数据" });
    expect(button).toBeEnabled();
    fireEvent.click(button);
    const dialog = within(screen.getByRole("alertdialog", { name: "清理所选数据" }));
    expect(dialog.getByText(/将清理所选类别中符合条件的文件/)).toBeInTheDocument();
    fireEvent.click(dialog.getByRole("button", { name: "确认清理" }));
    expect(await cleanup.findByText("已清理 3 个文件，共 4 KiB。")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("clean_storage", { selections: [{ category: "screenshots" }] });
    await waitFor(() => expect(cleanup.queryByRole("checkbox", { name: "历史调试截图" })).not.toBeInTheDocument());
  });

  it.each(["ready", "failed"])("confirms separate legacy cleanup with size %s", async (estimateState) => {
    const legacy = { id: 1, path: "/app/com.mash.app", files: 2, bytes: 8192, fingerprint: "legacy" };
    let cleaned = false;
    vi.mocked(invoke).mockClear().mockImplementation(async (command) => {
      if (command === "get_storage_directories") return original;
      if (command === "list_storage_cleanup") {
        return { ...empty, legacyDirectories: cleaned ? [] : [legacy] };
      }
      if (command === "preview_storage_cleanup") {
        if (estimateState === "failed") throw new Error("统计失败");
        return legacy;
      }
      if (command === "clean_legacy_storage") {
        cleaned = true;
        return { files: 2, bytes: 8192, warnings: [] };
      }
      throw new Error(command);
    });

    renderWithTheme(<SettingsStoragePage />);
    expect(await screen.findByText(legacy.path)).toBeInTheDocument();
    expect(await screen.findByText(estimateState === "ready" ? "可清理 8 KiB" : "大小暂不可用")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /归档/ })).not.toBeInTheDocument();
    expect(screen.getByText("当前没有可批量清理的数据。")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "清理" }));
    const dialog = within(screen.getByRole("alertdialog", { name: "清理旧版数据目录" }));
    expect(dialog.getByText(legacy.path)).toBeInTheDocument();
    expect(dialog.getByText(/旧版项目和设置.*抓包记录会保留/)).toBeInTheDocument();
    fireEvent.click(dialog.getByRole("button", { name: "取消" }));
    expect(invoke).not.toHaveBeenCalledWith("clean_legacy_storage", expect.anything());

    fireEvent.click(screen.getByRole("button", { name: "清理" }));
    fireEvent.click(screen.getByRole("button", { name: "确认清理" }));
    expect(await screen.findByText("已清理 2 个文件，共 8 KiB。")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("clean_legacy_storage", { id: 1, expectedFingerprint: estimateState === "ready" ? "legacy" : null });
    expect(screen.queryByText(legacy.path)).not.toBeInTheDocument();
  });
});
