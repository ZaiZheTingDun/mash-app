import { useState, useCallback, useEffect, useRef } from "react";
import type { DownloadEvent, Update } from "@tauri-apps/plugin-updater";
import { invoke, listen } from "../../tauri";
import { checkApplicationUpdate } from "./applicationUpdate";

function localDateKey(date: Date): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

export function useApplicationUpdate(
  appendOperationLog: (message: string, level?: "warn") => void,
  handleOperationLogOpenChange: (open: boolean) => void,
  handleUpdateLogOpenChange: (open: boolean) => void,
) {
  const [availableUpdate, setAvailableUpdate] = useState<Update | null>(null);
  const [updateChecking, setUpdateChecking] = useState(false);
  const [updateInstalling, setUpdateInstalling] = useState(false);
  const [updateProgressText, setUpdateProgressText] = useState<string | null>(null);
  const [updateInstallError, setUpdateInstallError] = useState<string | null>(null);
  const [restartVersion, setRestartVersion] = useState<string | null>(null);
  const [restartDialogOpen, setRestartDialogOpen] = useState(false);
  const updateInProgress = useRef(false);
  const downloadedUpdate = useRef<Update | null>(null);
  useEffect(() => {
    return () => {
      if (availableUpdate) void availableUpdate.close().catch(console.error);
    };
  }, [availableUpdate]);

  useEffect(() => {
    let cancelled = false;
    const unlisten = listen<string>("application-restart-pending", ({ payload }) => {
      if (!cancelled) setRestartVersion(payload);
    }).catch(console.error);
    void unlisten.then(() => invoke<string | null>("pending_restart_version"))
      .then((version) => {
        if (!cancelled && version) setRestartVersion((current) => current ?? version);
      })
      .catch(console.error);
    return () => {
      cancelled = true;
      void unlisten.then((fn) => fn?.());
    };
  }, []);

  // Another account may have installed the version shown in this window.
  useEffect(() => {
    if (availableUpdate?.version === restartVersion && !updateInstalling) {
      downloadedUpdate.current = null;
      setAvailableUpdate(null);
      handleUpdateLogOpenChange(false);
    }
  }, [availableUpdate, restartVersion, updateInstalling, handleUpdateLogOpenChange]);

  const checkForUpdates = useCallback(async (manual: boolean) => {
    if (updateInProgress.current) return;
    updateInProgress.current = true;
    setUpdateChecking(true);
    setUpdateProgressText(null);
    try {
      const update = await checkApplicationUpdate();
      downloadedUpdate.current = null;
      setAvailableUpdate(update);
      setUpdateInstallError(null);
      if (update?.version === restartVersion) {
        if (manual) setRestartDialogOpen(true);
      } else if (update) {
        handleUpdateLogOpenChange(true);
      } else {
        handleUpdateLogOpenChange(false);
        if (manual) {
          handleOperationLogOpenChange(true);
          appendOperationLog("当前已是最新版本");
        }
      }
    } catch (err) {
      if (manual) handleOperationLogOpenChange(true);
      appendOperationLog(`检查更新失败: ${String(err)}`, "warn");
    } finally {
      updateInProgress.current = false;
      setUpdateChecking(false);
    }
  }, [appendOperationLog, handleOperationLogOpenChange, handleUpdateLogOpenChange, restartVersion]);

  const handleInstallUpdate = useCallback(async () => {
    if (!availableUpdate || updateInProgress.current) return;
    updateInProgress.current = true;
    setUpdateInstalling(true);
    setUpdateInstallError(null);
    handleUpdateLogOpenChange(true);

    let downloaded = 0;
    const formatProgress = (event: DownloadEvent) => {
      if (event.event === "Started") {
        downloaded = 0;
        const total = event.data.contentLength;
        setUpdateProgressText(total ? `0 / ${(total / 1024 / 1024).toFixed(1)} MB` : "开始下载");
        return;
      }
      if (event.event === "Progress") {
        downloaded += event.data.chunkLength;
        setUpdateProgressText(`${(downloaded / 1024 / 1024).toFixed(1)} MB`);
        return;
      }
      setUpdateProgressText("下载完成，准备安装");
    };

    let updating = false;
    let installedVersion: string | null = null;
    try {
      if (downloadedUpdate.current !== availableUpdate) {
        setUpdateProgressText("准备下载");
        appendOperationLog(`开始下载更新 ${availableUpdate.version}…`);
        await availableUpdate.download(formatProgress);
        downloadedUpdate.current = availableUpdate;
      }
      setUpdateProgressText("准备安装");
      await invoke("begin_application_update");
      updating = true;
      setUpdateProgressText("正在安装");
      await availableUpdate.install();
      installedVersion = availableUpdate.version;
      appendOperationLog("更新已安装，重启软件后生效");
      downloadedUpdate.current = null;
      setAvailableUpdate(null);
      setUpdateProgressText(null);
      handleOperationLogOpenChange(true);
    } catch (err) {
      appendOperationLog(`安装更新失败: ${String(err)}`);
      setUpdateInstallError(String(err));
    } finally {
      if (updating) {
        const version = await invoke<string | null>("finish_application_update", { installedVersion })
          .catch(console.error);
        if (version) {
          setRestartVersion(version);
          setRestartDialogOpen(true);
        }
      }
      updateInProgress.current = false;
      setUpdateInstalling(false);
    }
  }, [appendOperationLog, availableUpdate, handleOperationLogOpenChange, handleUpdateLogOpenChange]);

  useEffect(() => {
    let cancelled = false;
    const today = localDateKey(new Date());
    invoke<boolean>("should_check_updates_today", { today })
      .then((shouldCheck) => {
        if (!shouldCheck || cancelled) return;
        return checkForUpdates(false).finally(() => {
          if (!cancelled) {
            void invoke("mark_update_checked_today", { date: today });
          }
        });
      })
      .catch((err) => {
        console.error("daily update check failed", err);
      });

    return () => { cancelled = true; };
  }, [checkForUpdates]);

  return {
    checkForUpdates,
    restartDialogProps: restartVersion
      ? { version: restartVersion, open: restartDialogOpen, onOpenChange: setRestartDialogOpen }
      : null,
    updateProps: {
      availableUpdate, updateInstallError, updateChecking, updateInstalling, updateProgressText,
      onInstallUpdate: handleInstallUpdate,
      onShowUpdateRestart: restartVersion ? () => setRestartDialogOpen(true) : undefined,
    },
  };
}
