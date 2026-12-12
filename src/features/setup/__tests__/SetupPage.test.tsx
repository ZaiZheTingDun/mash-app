import { describe, expect, it, vi } from "vitest";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { ResourceManagementPanel, SetupPage } from "../SetupPage";
import type { AssetBundleStatus } from "../../../types/assets";
import type { RuntimeStatus } from "../../../types/runtime";

function runtimeStatus(installed: boolean): RuntimeStatus {
  return {
    requiredRuntimeVersion: "2026.05.08-runtime1",
    installedRuntimeVersion: installed ? "2026.05.08-runtime1" : null,
    runtimeInstalled: installed,
    installed,
    platform: "darwin-aarch64",
    runtimeDownloadUrl: "https://cdn.example.com/runtime.zip",
    runtimeExpectedSha256: "runtime-sha",
    runtimeInstallDir: "/tmp/runtime/base",
    executablePath: "/tmp/runtime/base/mash-cv-runtime/mash-cv",
  };
}

function assetStatus(installed: boolean): AssetBundleStatus {
  return {
    installed,
    importedServants: installed,
    importedCraftEssences: installed,
    servantFiles: installed ? 12 : 0,
    craftEssenceFiles: installed ? 8 : 0,
    installDir: "/tmp/mash-assets",
    currentVersion: installed ? 2 : null,
    appAssetsVersion: 2,
    remoteLatestVersion: null,
    remoteLatestBaseVersion: null,
    targetVersion: null,
    updateAvailable: false,
    updateDownloadSize: 0,
    updatePlan: "none",
    latestUrl: "https://mash.xiaotongx.com/mash/assets/latest.json",
    remoteManifestUrl: null,
    updateCheckError: null,
  };
}

function staleAssetStatus(): AssetBundleStatus {
  return {
    ...assetStatus(false),
    importedServants: true,
    importedCraftEssences: true,
    servantFiles: 12,
    craftEssenceFiles: 8,
    currentVersion: 1,
    targetVersion: 2,
    updateAvailable: true,
    updatePlan: "pending",
  };
}

function recoveryStatus(): AssetBundleStatus {
  return {
    ...assetStatus(false),
    updatePlan: "force-base",
    updateCheckError: "素材恢复未完成，请重新安装完整素材包",
  };
}

function observeSharedUpdates() {
  let notify: () => void;
  vi.mocked(listen).mockImplementation(async (name, handler) => {
    if (name === "catalogs-updated") notify = handler as () => void;
    return () => {};
  });
  return () => notify();
}

describe("SetupPage", () => {
  it("completes setup after importing the missing runtime locally", async () => {
    const onReady = vi.fn();
    let installed = false;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_runtime_status") return runtimeStatus(installed);
      if (cmd === "get_asset_bundle_status") return assetStatus(true);
      if (cmd === "pick_runtime_bundle") return "/tmp/runtime.zip";
      if (cmd === "import_runtime_bundle") {
        installed = true;
        return {
          installedKind: "runtime",
          installedVersion: "2026.05.08-runtime1",
          platform: "darwin-aarch64",
          installDir: "/tmp/runtime",
          executablePath: "/tmp/runtime/mash-cv-runtime/mash-cv",
        };
      }
      return null;
    });
    const user = userEvent.setup();
    renderWithTheme(<SetupPage onReady={onReady} />);

    await screen.findByText("需要安装 CV 运行时");
    const runtimeSection = screen.getByText("CV 运行时").closest(".setup-requirement");
    await user.click(within(runtimeSection as HTMLElement).getByRole("button", { name: "从本地导入" }));

    await waitFor(() => expect(onReady).toHaveBeenCalledTimes(1));
    expect(screen.getByText("CV 运行时已安装")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("import_runtime_bundle", { zipPath: "/tmp/runtime.zip" });
  });

  it("calls onReady when runtime and assets are installed", async () => {
    const onReady = vi.fn();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_runtime_status") return runtimeStatus(true);
      if (cmd === "get_asset_bundle_status") return assetStatus(true);
      return null;
    });

    renderWithTheme(<SetupPage onReady={onReady} />);

    await waitFor(() => expect(onReady).toHaveBeenCalledTimes(1));
  });

  it("shows setup requirements when anything is missing", async () => {
    const onReady = vi.fn();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_runtime_status") return runtimeStatus(false);
      if (cmd === "get_asset_bundle_status") return assetStatus(false);
      return null;
    });

    renderWithTheme(<SetupPage onReady={onReady} />);

    expect(await screen.findByText("资源管理")).toBeInTheDocument();
    expect(screen.getByText("需要安装 CV 运行时")).toBeInTheDocument();
    expect(
      screen.getByText("需要下载包含 assets/servants 和 assets/ces 的素材包")
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "手动上传" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "手动导入" })).not.toBeInTheDocument();
    expect(onReady).not.toHaveBeenCalled();
  });

  it("keeps setup open when assets need a configured-version update", async () => {
    const onReady = vi.fn();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_runtime_status") return runtimeStatus(true);
      if (cmd === "get_asset_bundle_status") return staleAssetStatus();
      return null;
    });

    renderWithTheme(<SetupPage onReady={onReady} />);

    expect(await screen.findByText("需要更新素材包 v1 → v2")).toBeInTheDocument();
    expect(onReady).not.toHaveBeenCalled();
  });

  it("keeps management mode open even when runtime and assets are installed", async () => {
    const onReady = vi.fn();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_runtime_status") return runtimeStatus(true);
      if (cmd === "get_asset_bundle_status") return assetStatus(true);
      return null;
    });

    renderWithTheme(<SetupPage mode="manage" onReady={onReady} />);

    expect(await screen.findByText("资源管理")).toBeInTheDocument();
    expect(screen.getByText("CV 运行时已安装")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "手动上传" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "手动导入" })).not.toBeInTheDocument();
    expect(onReady).not.toHaveBeenCalled();
  });

  it("checks each resource status once when management mode mounts", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_runtime_status") return runtimeStatus(true);
      if (cmd === "get_asset_bundle_status") return assetStatus(true);
      return null;
    });

    renderWithTheme(<SetupPage mode="manage" />);

    await screen.findByText("CV 运行时已安装");
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "get_runtime_status"))
      .toHaveLength(1);
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "get_asset_bundle_status"))
      .toHaveLength(1);
  });

  it("calls onBack from the management cancel button", async () => {
    const onBack = vi.fn();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_runtime_status") return runtimeStatus(true);
      if (cmd === "get_asset_bundle_status") return assetStatus(true);
      return null;
    });
    const user = userEvent.setup();

    renderWithTheme(<SetupPage mode="manage" onBack={onBack} />);

    await user.click(await screen.findByRole("button", { name: "取消" }));

    expect(invoke).toHaveBeenCalledWith("cancel_resource_downloads");
    expect(onBack).toHaveBeenCalledTimes(1);
  });

  it("calls onBack from the management done button without cancelling downloads", async () => {
    const onBack = vi.fn();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_runtime_status") return runtimeStatus(true);
      if (cmd === "get_asset_bundle_status") return assetStatus(true);
      return null;
    });
    const user = userEvent.setup();

    renderWithTheme(<SetupPage mode="manage" onBack={onBack} />);

    await user.click(await screen.findByRole("button", { name: "完成" }));

    expect(invoke).not.toHaveBeenCalledWith("cancel_resource_downloads");
    expect(onBack).toHaveBeenCalledTimes(1);
  });

  it("disables management exit while assets need an update", async () => {
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_runtime_status") return Promise.resolve(runtimeStatus(true));
      if (cmd === "get_asset_bundle_status") return Promise.resolve(staleAssetStatus());
      return Promise.resolve(null);
    });

    renderWithTheme(<SetupPage mode="manage" onBack={vi.fn()} />);

    const done = await screen.findByRole("button", { name: "完成" });
    expect(done).toBeDisabled();
    expect(screen.getByRole("button", { name: "取消" })).toBeDisabled();
  });

  it("disables management exit while a resource download is running", async () => {
    const confirmSpy = vi.spyOn(window, "confirm").mockReturnValue(true);
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_runtime_status") return Promise.resolve(runtimeStatus(true));
      if (cmd === "get_asset_bundle_status") return Promise.resolve(assetStatus(true));
      if (cmd === "download_asset_bundles") return new Promise(() => {});
      return Promise.resolve(null);
    });
    const user = userEvent.setup();

    renderWithTheme(<SetupPage mode="manage" onBack={vi.fn()} />);

    const done = await screen.findByRole("button", { name: "完成" });
    expect(done).toBeEnabled();
    const assetSection = screen.getByText("素材包").closest(".setup-requirement");
    expect(assetSection).not.toBeNull();
    await user.click(within(assetSection as HTMLElement).getByRole("button", { name: "重新下载" }));

    expect(done).toBeDisabled();
    expect(screen.getByRole("button", { name: "取消" })).toBeDisabled();
    confirmSpy.mockRestore();
  });

  it.each(["setup", "settings"])("requires confirmation to repair assets in %s", async (layout) => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValueOnce(false).mockReturnValue(true);
    let status = recoveryStatus();
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "get_runtime_status") return runtimeStatus(true);
      if (cmd === "get_asset_bundle_status") return status;
      if (cmd === "download_asset_bundles") {
        status = assetStatus(true);
        return { installed: true, installedVersion: 2 };
      }
      return null;
    });

    try {
      const user = userEvent.setup();
      renderWithTheme(
        <ResourceManagementPanel
          mode={layout === "setup" ? "setup" : "manage"}
          embedded={layout === "settings"}
        />
      );
      await screen.findByText("素材恢复未完成，请重新安装完整素材包");
      const section = layout === "settings"
        ? screen.getByRole("region", { name: "素材包" })
        : screen.getByText("素材包").closest<HTMLElement>(".setup-requirement")!;
      const retry = within(section).getByRole("button", { name: "重新下载" });
      await user.click(retry);
      expect(confirm).toHaveBeenCalledWith(expect.stringContaining("覆盖本地从者和礼装素材"));
      expect(vi.mocked(invoke).mock.calls.some(([cmd]) => cmd === "download_asset_bundles")).toBe(false);
      await user.click(retry);
      expect(confirm).toHaveBeenCalledTimes(2);
      expect(invoke).toHaveBeenCalledWith("download_asset_bundles", { forceBase: true });
      expect(await screen.findByText("重新下载完成：素材包 v2")).toBeInTheDocument();
      expect(screen.queryByText("素材恢复未完成，请重新安装完整素材包")).not.toBeInTheDocument();
    } finally {
      confirm.mockRestore();
    }
  });

  it.each([
    ["下载已取消", "在线更新已取消。"],
    ["网络中断", "下载失败：网络中断"],
  ])("shows the committed patch and retains feedback after %s", async (failure, message) => {
    let currentVersion = 22;
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "get_runtime_status") return runtimeStatus(true);
      if (cmd === "get_asset_bundle_status") {
        return { ...staleAssetStatus(), currentVersion, appAssetsVersion: 24, targetVersion: 24 };
      }
      if (cmd === "download_asset_bundles") {
        currentVersion = 23;
        throw failure;
      }
      return null;
    });
    const user = userEvent.setup();
    const onReady = vi.fn();
    renderWithTheme(<SetupPage onReady={onReady} />);
    await screen.findByText("需要更新素材包 v22 → v24");
    await user.click(screen.getByRole("button", { name: "在线更新" }));

    expect(await screen.findByText("需要更新素材包 v23 → v24")).toBeInTheDocument();
    expect(screen.getByText(message)).toBeInTheDocument();
    expect(onReady).not.toHaveBeenCalled();
  });

  it("keeps backup details and refreshes the settings repair action after an import failure", async () => {
    const notify = observeSharedUpdates();
    let status = staleAssetStatus();
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "get_runtime_status") return runtimeStatus(true);
      if (cmd === "get_asset_bundle_status") return status;
      if (cmd === "pick_asset_bundle") return ["/tmp/update.zip"];
      if (cmd === "import_asset_bundle") {
        status = recoveryStatus();
        notify();
        throw "回滚失败，备份保留在 /tmp/assets-backup";
      }
      return null;
    });
    const user = userEvent.setup();
    renderWithTheme(<ResourceManagementPanel mode="manage" embedded />);
    const assets = within(screen.getByRole("region", { name: "素材包" }));
    await assets.findByText("有可用更新");
    await user.click(assets.getByRole("button", { name: "从本地导入" }));

    expect(await assets.findByText("导入失败：回滚失败，备份保留在 /tmp/assets-backup")).toBeInTheDocument();
    expect(assets.getByRole("button", { name: "重新下载" })).toBeEnabled();
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "get_asset_bundle_status")).toHaveLength(2);
  });

  it("keeps the failed reinstall details across a shared update and a runtime check failure", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
    const notify = observeSharedUpdates();
    let status = assetStatus(true);
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "get_runtime_status") throw "运行时检查中断";
      if (cmd === "get_asset_bundle_status") return status;
      if (cmd === "download_asset_bundles") {
        status = recoveryStatus();
        throw "素材恢复未完成，请重新安装完整素材包。备份位置：/tmp/assets-backup";
      }
      return null;
    });
    try {
      const user = userEvent.setup();
      renderWithTheme(<ResourceManagementPanel mode="manage" embedded />);
      const assets = within(screen.getByRole("region", { name: "素材包" }));
      await assets.findByText("已安装 · v2");
      await user.click(assets.getByRole("button", { name: "重新下载" }));
      expect(invoke).toHaveBeenCalledWith("download_asset_bundles", { forceBase: true });
      expect(await assets.findByText("需要重新安装")).toBeInTheDocument();
      expect(screen.getByText("检查失败：运行时检查中断")).toBeInTheDocument();

      status = assetStatus(true);
      await act(async () => notify());
      expect(await assets.findByText("已安装 · v2")).toBeInTheDocument();
      expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "get_runtime_status")).toHaveLength(1);
      expect(assets.getByText(/下载失败：.*备份位置：\/tmp\/assets-backup/)).toBeInTheDocument();
    } finally {
      confirm.mockRestore();
    }
  });

  it("refreshes a mounted panel on another account's update and ignores outdated readiness", async () => {
    const notify = observeSharedUpdates();
    let resolveOld!: (status: AssetBundleStatus) => void;
    const previous = new Promise<AssetBundleStatus>((resolve) => { resolveOld = resolve; });
    let updated = false;
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "get_runtime_status") return runtimeStatus(true);
      if (cmd === "get_asset_bundle_status") return updated ? recoveryStatus() : previous;
      return null;
    });
    const onReady = vi.fn();
    renderWithTheme(<SetupPage onReady={onReady} />);
    updated = true;
    await act(async () => notify());
    expect(await screen.findByText("素材恢复未完成，请重新安装完整素材包")).toBeInTheDocument();

    await act(async () => resolveOld(assetStatus(true)));
    expect(screen.getByText("素材恢复未完成，请重新安装完整素材包")).toBeInTheDocument();
    expect(onReady).not.toHaveBeenCalled();
  });
});
