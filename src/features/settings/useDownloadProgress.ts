import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "../../tauri";
import type { ResourceDownloadProgress } from "../../types/resourceDownload";

export function useDownloadProgress(
  channel: "asset-download-progress" | "runtime-download-progress",
  report: (message: string) => void,
) {
  const active = useRef(false);
  const [progress, setProgress] = useState<ResourceDownloadProgress | null>(null);
  const setDownloading = useCallback((downloading: boolean) => {
    active.current = downloading;
    setProgress(null);
  }, []);

  useEffect(() => {
    let disposed = false;
    const subscription = listen<ResourceDownloadProgress>(channel, ({ payload }) => {
      if (!disposed && active.current) setProgress(payload);
    }).catch((error) => {
      if (!disposed) report(`监听下载进度失败：${String(error)}`);
    });
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten?.());
    };
  }, [channel, report]);

  return { progress, setDownloading };
}
