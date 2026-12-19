import { ResourceProgress } from "./ResourceProgress";
import { useDownloadProgress } from "./useDownloadProgress";
import { useCallback, useEffect, useState } from "react";
import { Button, Spinner, Text } from "@radix-ui/themes";
import { DownloadIcon, UploadIcon } from "@radix-ui/react-icons";
import { invoke } from "../../tauri";
import { SettingsResourceAction, SettingsResourceRow } from "./SettingsResourceRow";
import type {
  RuntimeDownloadInstallResult,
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
  const { progress, setDownloading } = useDownloadProgress("runtime-download-progress", setMessage);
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

  const handleDownload = useCallback(async () => {
    setBusyAction("download");
    setMessage(null);
    setDownloading(true);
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
    } catch (err) {
      setMessage(String(err).includes("已取消") ? "下载已取消。" : `下载失败：${String(err)}`);
    } finally {
      setDownloading(false);
      setBusyAction(null);
    }
  }, [needsInstall, onInstalled, refreshStatus, setDownloading]);

  const handleImport = useCallback(async () => {
    setBusyAction("import");
    setMessage(null);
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

  const downloading = busyAction === "download";

  if (layout === "settings") {
    const importing = busyAction === "import";
    const downloadUrl = status && !status.runtimeInstalled ? status.runtimeDownloadUrl : null;
    return (
      <SettingsResourceRow
        label="CV 运行时"
        description={settingsDescription(status)}
        progress={downloading ? progress : undefined}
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
    <div className="asset-import-block">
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
      {downloading && <ResourceProgress label="CV 运行时" progress={progress} />}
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
