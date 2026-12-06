import { useCallback, useEffect, useState } from "react";
import { Button, Spinner, Text } from "@radix-ui/themes";
import { DownloadIcon, UploadIcon } from "@radix-ui/react-icons";
import { invoke, listen } from "../../tauri";
import { SettingsResourceAction, SettingsResourceRow } from "./SettingsResourceRow";
import type {
  RuntimeDownloadInstallResult,
  RuntimeDownloadProgress,
  RuntimeInstallResult,
  RuntimeStatus,
} from "../../types/runtime";

interface RuntimeBundleButtonProps {
  status?: RuntimeStatus | null;
  layout?: "setup" | "settings";
  onInstalled?: () => void;
  onBusyChange?: (busy: boolean) => void;
}

function statusText(status: RuntimeStatus | null): string {
  if (!status) return "正在检查 CV 运行时…";
  if (status.installed) return `CV 运行时已安装：${status.requiredRuntimeVersion}`;
  const version = status.installedRuntimeVersion
    ? `${status.installedRuntimeVersion} → ${status.requiredRuntimeVersion}`
    : status.requiredRuntimeVersion;
  return `CV 运行时未就绪：需要 ${version}`;
}

function settingsDescription(status: RuntimeStatus | null) {
  if (!status) return "安装状态未知";
  if (status.installed) return `已安装 · v${status.installedRuntimeVersion ?? status.requiredRuntimeVersion}`;
  if (!status.requiredRuntimeVersion) return <Text color="amber">未安装</Text>;
  const requiredVersion = `v${status.requiredRuntimeVersion}`;
  return (
    <Text color="amber">
      {status.installedRuntimeVersion
        ? `需要更新 · v${status.installedRuntimeVersion} → ${requiredVersion}`
        : `未安装 · 需要 ${requiredVersion}`}
    </Text>
  );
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

function progressLabel(progress: RuntimeDownloadProgress | null): string {
  if (!progress) {
    return "";
  }
  const target = "CV 运行时";
  if (progress.phase === "connecting") {
    return `正在连接 ${target} 下载源…`;
  }
  if (progress.phase === "installing") {
    return `正在安装 ${target}…`;
  }
  if (progress.phase === "installed") {
    return `${target} 安装完成`;
  }
  if (progress.phase === "downloaded") {
    return `${target} 下载完成`;
  }

  const total = progress.totalBytes ? ` / ${formatBytes(progress.totalBytes)}` : "";
  const speed = progress.bytesPerSecond
    ? ` · ${formatBytes(progress.bytesPerSecond)}/s`
    : "";
  const eta = progress.etaSeconds != null
    ? ` · 预计剩余 ${formatSeconds(progress.etaSeconds)}`
    : "";
  return `正在下载 ${target}：${formatBytes(progress.downloadedBytes)}${total}${speed}${eta}`;
}

function progressPercent(progress: RuntimeDownloadProgress | null): number | null {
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

export function RuntimeBundleButton({
  status: controlledStatus,
  layout = "setup",
  onInstalled,
  onBusyChange,
}: RuntimeBundleButtonProps) {
  const [localStatus, setLocalStatus] = useState<RuntimeStatus | null>(null);
  const [busyAction, setBusyAction] = useState<"download" | "import" | null>(null);
  const busy = busyAction !== null;
  const [message, setMessage] = useState<string | null>(null);
  const [downloadProgress, setDownloadProgress] = useState<RuntimeDownloadProgress | null>(null);
  const status = controlledStatus !== undefined ? controlledStatus : localStatus;
  const usesControlledStatus = controlledStatus !== undefined;
  const needsInstall = !status?.installed;

  const refreshStatus = useCallback(async () => {
    if (usesControlledStatus) return;
    const next = await invoke<RuntimeStatus>("get_runtime_status");
    setLocalStatus(next);
  }, [usesControlledStatus]);

  useEffect(() => {
    refreshStatus().catch((err) => setMessage(`检查失败：${String(err)}`));
  }, [refreshStatus]);

  useEffect(() => {
    onBusyChange?.(busy);
  }, [busy, onBusyChange]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    listen<RuntimeDownloadProgress>("runtime-download-progress", (event) => {
      setDownloadProgress(event.payload);
    })
      .then((next) => {
        if (disposed) {
          next();
        } else {
          unlisten = next;
        }
      })
      .catch((err) => setMessage(`监听下载进度失败：${String(err)}`));
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const handleDownload = useCallback(async () => {
    setBusyAction("download");
    setMessage(null);
    setDownloadProgress(null);
    try {
      const result = await invoke<RuntimeDownloadInstallResult>("download_runtime_bundles", {
        force: !needsInstall,
      });
      if (result.installed.length === 0) {
        setMessage("CV 运行时已是最新。");
      } else {
        const installed = result.installed
          .map((item) => item.installedVersion)
          .join(" / ");
        setMessage(`${needsInstall ? "安装完成" : "重新下载完成"}：${installed}`);
      }
      await refreshStatus();
      onInstalled?.();
      setDownloadProgress(null);
    } catch (err) {
      setMessage(`下载失败：${String(err)}`);
    } finally {
      setBusyAction(null);
    }
  }, [needsInstall, onInstalled, refreshStatus]);

  const handleImport = useCallback(async () => {
    setBusyAction("import");
    setMessage(null);
    setDownloadProgress(null);
    try {
      const zipPath = await invoke<string | null>("pick_runtime_bundle");
      if (!zipPath) return;

      const result = await invoke<RuntimeInstallResult>("import_runtime_bundle", { zipPath });
      setMessage(`导入完成：${result.installedVersion}`);
      await refreshStatus();
      onInstalled?.();
    } catch (err) {
      setMessage(`导入失败：${String(err)}`);
    } finally {
      setBusyAction(null);
    }
  }, [onInstalled, refreshStatus]);

  const progressValue = progressPercent(downloadProgress);

  if (layout === "settings") {
    const downloading = busyAction === "download";
    const importing = busyAction === "import";
    const downloadUrl = status && !status.runtimeInstalled ? status.runtimeDownloadUrl : null;
    return (
      <SettingsResourceRow
        label="CV 运行时"
        description={settingsDescription(status)}
        progress={downloading ? {
          value: progressValue,
          label: downloadProgress ? progressLabel(downloadProgress) : "正在准备下载…",
        } : undefined}
        feedback={(downloadUrl || message) && (
          <>
            {downloadUrl && <Text size="1" color="gray">{downloadUrl}</Text>}
            {message && (
              <Text size="1" color={message.includes("失败：") ? "red" : "gray"} role="status">{message}</Text>
            )}
          </>
        )}
      >
        {!downloading && (
          <SettingsResourceAction
            variant={needsInstall ? "soft" : "ghost"}
            disabled={busy || !status}
            onClick={handleDownload}
          >
            <DownloadIcon />{needsInstall ? "开始下载" : "重新下载"}
          </SettingsResourceAction>
        )}
        <SettingsResourceAction disabled={busy || !status} onClick={handleImport}>
          {importing ? <Spinner size="1" /> : <UploadIcon />}
          {importing ? "导入中…" : "从本地导入"}
        </SettingsResourceAction>
      </SettingsResourceRow>
    );
  }

  return (
    <div className="asset-import-block runtime-import-block">
      <div className="runtime-actions">
        <Button
          type="button"
          variant="soft"
          color={needsInstall ? "blue" : "gray"}
          disabled={busy || !status}
          onClick={handleDownload}
        >
          {busyAction === "download" ? <Spinner size="1" /> : null}
          <Text size="2" weight="medium">
            {busyAction === "download" ? "下载中…" : needsInstall ? "开始下载" : "重新下载"}
          </Text>
        </Button>
        <Button
          type="button"
          variant="soft"
          color="gray"
          disabled={busy || !status}
          onClick={handleImport}
        >
          {busyAction === "import" ? <Spinner size="1" /> : null}
          <Text size="2" weight="medium">
            {busyAction === "import" ? "导入中…" : "从本地导入"}
          </Text>
        </Button>
      </div>
      <Text size="1" color={needsInstall ? "amber" : "gray"}>
        {statusText(status)}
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
      {status?.runtimeDownloadUrl && !status.runtimeInstalled && (
        <Text size="1" color="gray" className="runtime-download-url">
          {status.runtimeDownloadUrl}
        </Text>
      )}
      {message && (
        <Text
          size="1"
          color={
            message.startsWith("安装失败") || message.startsWith("下载失败") || message.startsWith("导入失败")
              ? "red"
              : "gray"
          }
        >
          {message}
        </Text>
      )}
    </div>
  );
}
