import { ConfirmationDialog } from "../../components/common/MashDialog";
import { useCallback, useEffect, useRef, useState } from "react";
import { Button, Spinner, Text } from "@radix-ui/themes";
import { Cross2Icon, DownloadIcon, UploadIcon } from "@radix-ui/react-icons";
import { invoke, listen } from "../../tauri";
import { SettingsResourceAction, SettingsResourceRow } from "./SettingsResourceRow";
import type {
  AssetBundleImportResult,
  AssetBundleStatus,
  AssetDownloadInstallResult,
  AssetDownloadProgress,
} from "../../types/assets";

interface AssetBundleButtonProps {
  status?: AssetBundleStatus | null;
  layout?: "setup" | "settings";
  onImported?: () => void;
  onRefresh?: () => void;
  onBusyChange?: (busy: boolean) => void;
}

function formatBytes(value: number): string {
  if (value >= 1024 * 1024) {
    return `${(value / 1024 / 1024).toFixed(1)} MB`;
  }
  if (value >= 1024) {
    return `${(value / 1024).toFixed(1)} KB`;
  }
  return `${value} B`;
}

function formatSeconds(value: number): string {
  if (value >= 60) {
    const minutes = Math.floor(value / 60);
    const seconds = value % 60;
    return `${minutes}分${seconds.toString().padStart(2, "0")}秒`;
  }
  return `${value}秒`;
}

function versionLabel(value: number | null | undefined): string {
  return value == null ? "未安装" : `v${value}`;
}

function statusText(status: AssetBundleStatus | null): string {
  if (!status) {
    return "正在检查素材包…";
  }
  if (status.updatePlan === "force-base") return "素材包需要重新安装";
  if (status.updateAvailable && status.targetVersion != null) {
    const size =
      status.updateDownloadSize > 0 ? `（${formatBytes(status.updateDownloadSize)}）` : "";
    return `素材包需要更新：${versionLabel(status.currentVersion)} → v${status.targetVersion}${size}`;
  }
  if (!status.installed) {
    return "素材包未安装：需要下载包含 servants / ces 的资源包";
  }
  if (status.updateCheckError) {
    return `素材包已安装：${versionLabel(status.currentVersion)}（检查更新失败）`;
  }
  return `素材包已安装：${versionLabel(status.currentVersion)}`;
}

function settingsDescription(status: AssetBundleStatus | null) {
  if (!status) return "安装状态未知";
  if (status.updatePlan === "force-base") return <Text color="amber">需要重新安装</Text>;
  if (status.updateAvailable) {
    return (
      <>
        <Text color="amber">有可用更新</Text>
        {status.targetVersion != null && ` · ${versionLabel(status.currentVersion)} → v${status.targetVersion}`}
        {status.updateDownloadSize > 0 && ` · ${formatBytes(status.updateDownloadSize)}`}
      </>
    );
  }
  if (!status.installed) return <Text color="amber">未安装 · 需要 v{status.appAssetsVersion}</Text>;
  return `已安装 · ${versionLabel(status.currentVersion)}`;
}

function progressLabel(progress: AssetDownloadProgress | null): string {
  if (!progress) {
    return "";
  }
  if (progress.phase === "connecting") {
    return `正在连接 ${progress.kind} 下载源…`;
  }
  if (progress.phase === "installing") {
    return `正在安装 ${progress.kind}…`;
  }
  if (progress.phase === "installed") {
    return `${progress.kind} 安装完成`;
  }
  if (progress.phase === "downloaded") {
    return `${progress.kind} 下载完成`;
  }

  const total = progress.totalBytes ? ` / ${formatBytes(progress.totalBytes)}` : "";
  const speed = progress.bytesPerSecond
    ? ` · ${formatBytes(progress.bytesPerSecond)}/s`
    : "";
  const eta = progress.etaSeconds != null
    ? ` · 预计剩余 ${formatSeconds(progress.etaSeconds)}`
    : "";
  return `正在下载 ${progress.kind}：${formatBytes(progress.downloadedBytes)}${total}${speed}${eta}`;
}

function progressPercent(progress: AssetDownloadProgress | null): number | null {
  if (!progress) {
    return null;
  }
  if (
    progress.phase === "downloaded" ||
    progress.phase === "installing" ||
    progress.phase === "installed"
  ) {
    return 100;
  }
  if (!progress.totalBytes) {
    return null;
  }
  return Math.min(100, (progress.downloadedBytes / progress.totalBytes) * 100);
}

function isCancelledError(error: unknown): boolean {
  return String(error).includes("已取消");
}

export function AssetBundleButton({
  status: controlledStatus,
  layout = "setup",
  onImported,
  onRefresh,
  onBusyChange,
}: AssetBundleButtonProps) {
  const [localBundleStatus, setLocalBundleStatus] = useState<AssetBundleStatus | null>(null);
  const [busyAction, setBusyAction] = useState<"download" | "import" | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const [downloadProgress, setDownloadProgress] = useState<AssetDownloadProgress | null>(null);
  const bundleStatus = controlledStatus !== undefined ? controlledStatus : localBundleStatus;
  const usesControlledStatus = controlledStatus !== undefined;
  const busy = busyAction !== null;

  const forceBase = bundleStatus?.updatePlan === "force-base"
    || Boolean(bundleStatus?.installed && !bundleStatus.updateAvailable);
  const operationActive = useRef(false);
  const statusRequest = useRef<symbol | null>(null);

  const refreshStatus = useCallback(async () => {
    if (usesControlledStatus) {
      onRefresh?.();
      return;
    }
    const request = Symbol();
    statusRequest.current = request;
    try {
      const next = await invoke<AssetBundleStatus>("get_asset_bundle_status");
      if (request === statusRequest.current) setLocalBundleStatus(next);
    } catch (err) {
      if (request === statusRequest.current) {
        setStatus((previous) => previous ?? "检查失败：" + String(err));
      }
    }
  }, [usesControlledStatus, onRefresh]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    listen<AssetDownloadProgress>("asset-download-progress", (event) => {
      setDownloadProgress(event.payload);
    })
      .then((next) => {
        if (disposed) {
          next();
        } else {
          unlisten = next;
        }
      })
      .catch((err) => setStatus(`监听下载进度失败：${String(err)}`));
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    // Controlled panels share their window's resource subscription.
    if (usesControlledStatus) return;
    let disposed = false;
    const unlisten = listen("catalogs-updated", () => {
      // A local operation always queries the final state, including after a partial update.
      if (!disposed && !operationActive.current) void refreshStatus();
    }).catch((err) => console.warn("监听素材更新失败", err));
    void refreshStatus();
    return () => {
      disposed = true;
      statusRequest.current = null;
      void unlisten.then((stop) => stop?.());
    };
  }, [refreshStatus, usesControlledStatus]);

  const startOperation = useCallback((action: "import" | "download") => {
    operationActive.current = true;
    onBusyChange?.(true);
    setBusyAction(action);
    setCancelling(false);
    setStatus(null);
    setDownloadProgress(null);
  }, [onBusyChange]);

  const finishOperation = useCallback((completed: boolean) => {
    operationActive.current = false;
    onBusyChange?.(false);
    setBusyAction(null);
    setCancelling(false);
    if (completed) onImported?.();
    if (!completed || !usesControlledStatus || !onImported) void refreshStatus();
  }, [onBusyChange, onImported, refreshStatus, usesControlledStatus]);

  const [confirming, setConfirming] = useState(false);
  const download = useCallback(async (forceBase: boolean) => {
    startOperation("download");
    try {
      const result = forceBase
        ? await invoke<AssetDownloadInstallResult>("download_asset_bundles", {
            forceBase: true,
          })
        : await invoke<AssetDownloadInstallResult>("download_asset_bundles");
      if (!result.installed) {
        setStatus("素材包已是最新。");
      } else {
        setStatus(
          forceBase
            ? `重新下载完成：素材包 v${result.installedVersion}`
            : `安装完成：素材包 v${result.installedVersion}`
        );
      }
      finishOperation(true);
    } catch (err) {
      setStatus(isCancelledError(err) ? "在线更新已取消。" : `下载失败：${String(err)}`);
      finishOperation(false);
    }
  }, [startOperation, finishOperation]);

  function handleDownload() {
    if (forceBase) setConfirming(true);
    else void download(false);
  }

  const confirmation = (
    <ConfirmationDialog open={confirming} title="重新下载素材包" action="确认重新下载" destructive
      onCancel={() => setConfirming(false)}
      onConfirm={() => {
        setConfirming(false);
        void download(true);
      }}>
      这会重新下载完整素材包，并覆盖本地从者和礼装素材。
    </ConfirmationDialog>
  );

  const handleImport = useCallback(async () => {
    const zipPaths = await invoke<string[] | null>("pick_asset_bundle").catch((err) => {
      setStatus("导入失败：" + String(err));
      return null;
    });
    if (!zipPaths?.length) return;

    startOperation("import");
    try {
      const result = await invoke<AssetBundleImportResult>("import_asset_bundle", { zipPaths });
      setStatus(`导入完成：素材包 v${result.installedVersion}`);
      finishOperation(true);
    } catch (err) {
      setStatus(isCancelledError(err) ? "导入已取消。" : `导入失败：${String(err)}`);
      finishOperation(false);
    }
  }, [startOperation, finishOperation]);

  const handleCancel = useCallback(async () => {
    setCancelling(true);
    try {
      await invoke("cancel_asset_operation");
    } catch (err) {
      setStatus(`取消失败：${String(err)}`);
      setCancelling(false);
    }
  }, []);

  const progressValue = progressPercent(downloadProgress);

  if (layout === "settings") {
    const downloading = busyAction === "download";
    const importing = busyAction === "import";
    const hasFiles = bundleStatus && (bundleStatus.importedServants || bundleStatus.importedCraftEssences);
    const cancelIcon = cancelling ? <Spinner size="1" /> : <Cross2Icon />;
    return (
      <SettingsResourceRow
        label="素材包"
        description={settingsDescription(bundleStatus)}
        help={hasFiles && (
          <Text size="1" color="gray">
            从者 {bundleStatus.servantFiles.toLocaleString()} 个文件 · 礼装 {bundleStatus.craftEssenceFiles.toLocaleString()} 个文件
          </Text>
        )}
        progress={downloading ? {
          value: progressValue,
          label: downloadProgress ? progressLabel(downloadProgress) : "正在准备下载…",
        } : undefined}
        feedback={(importing || status || bundleStatus?.updateCheckError) && (
          <>
            {importing && <Text size="1" color="gray" role="status">正在导入素材包…</Text>}
            {bundleStatus?.updateCheckError && (
              <Text size="1" color="gray">
                {bundleStatus.updatePlan !== "force-base" && "检查更新失败："}
                {bundleStatus.updateCheckError}
              </Text>
            )}
            {status && (
              <Text size="1" color={status.includes("失败：") ? "red" : "gray"} role="status">{status}</Text>
            )}
          </>
        )}
      >
        {confirmation}
        {downloading ? (
          <SettingsResourceAction color="gray" disabled={cancelling} onClick={handleCancel}>
            {cancelIcon}{cancelling ? "正在取消…" : "取消下载"}
          </SettingsResourceAction>
        ) : (
          <SettingsResourceAction
            variant={forceBase ? "ghost" : "soft"}
            disabled={busy || !bundleStatus}
            onClick={handleDownload}
          >
            <DownloadIcon />{forceBase ? "重新下载" : "在线更新"}
          </SettingsResourceAction>
        )}
        {importing ? (
          <SettingsResourceAction color="gray" disabled={cancelling} onClick={handleCancel}>
            {cancelIcon}{cancelling ? "正在取消…" : "取消导入"}
          </SettingsResourceAction>
        ) : (
          <SettingsResourceAction disabled={busy} onClick={handleImport}>
            <UploadIcon />从本地导入
          </SettingsResourceAction>
        )}
      </SettingsResourceRow>
    );
  }

  return (
    <div className="asset-import-block runtime-import-block">
      {confirmation}
      <div className="runtime-actions">
        <Button
          type="button"
          variant="soft"
          color={forceBase ? "gray" : "blue"}
          disabled={busy || !bundleStatus}
          onClick={handleDownload}
        >
          {busyAction === "download" ? <Spinner size="1" /> : null}
          <Text size="2" weight="medium">
            {busyAction === "download" ? "下载中…" : forceBase ? "重新下载" : "在线更新"}
          </Text>
        </Button>
        <Button
          type="button"
          variant="soft"
          color="gray"
          disabled={busy}
          onClick={handleImport}
        >
          {busyAction === "import" ? <Spinner size="1" /> : null}
          <Text size="2" weight="medium">
            {busyAction === "import" ? "导入中…" : "从本地导入"}
          </Text>
        </Button>
        {busy && (
          <Button
            type="button"
            variant="soft"
            color="gray"
            aria-label={busyAction === "download" ? "取消在线更新" : "取消导入"}
            disabled={cancelling}
            onClick={handleCancel}
          >
            {cancelling ? <Spinner size="1" /> : null}
            <Text size="2" weight="medium">
              {cancelling ? "正在取消…" : "取消"}
            </Text>
          </Button>
        )}
      </div>
      <Text size="1" color={bundleStatus?.updateAvailable || !bundleStatus?.installed ? "amber" : "gray"}>
        {statusText(bundleStatus)}
      </Text>
      {downloadProgress && (
        <div className="runtime-download-progress">
          <progress
            className="runtime-progress-bar"
            max={100}
            value={progressValue ?? undefined}
          />
          <Text size="1" color="gray">
            {progressLabel(downloadProgress)}
          </Text>
        </div>
      )}
      {bundleStatus?.updateCheckError && (
        <Text size="1" color="gray" className="runtime-download-url">
          {bundleStatus.updateCheckError}
        </Text>
      )}
      {status && (
        <Text size="1" color={status.startsWith("导入失败") ? "red" : "gray"}>
          {status}
        </Text>
      )}
    </div>
  );
}
