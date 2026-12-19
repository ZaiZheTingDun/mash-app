import type { ResourceDownloadProgress } from "../../types/resourceDownload";

export function formatBytes(value: number): string {
  if (value >= 1024 * 1024) return `${(value / 1024 / 1024).toFixed(1)} MB`;
  if (value >= 1024) return `${(value / 1024).toFixed(1)} KB`;
  return `${value} B`;
}

function duration(seconds: number) {
  if (seconds < 60) return `${seconds} 秒`;
  return `${Math.floor(seconds / 60)} 分 ${seconds % 60} 秒`;
}

function packageName(kind: string) {
  switch (kind) {
    case "runtime": return "CV 运行时";
    case "base": return "基础素材包";
    case "assets-json": return "素材数据";
    case "servant-images": return "从者图片";
    case "ce-images":
    case "craft-essence-images": return "礼装图片";
    default: {
      const match = /^patch-v(\d+)-to-v(\d+)$/.exec(kind);
      return match ? `素材补丁 v${match[1]} → v${match[2]}` : kind;
    }
  }
}

const stages = {
  connecting: "正在连接下载源",
  downloading: "正在下载",
  downloaded: "下载完成",
  verifying: "正在校验",
  installing: "正在安装",
  installed: "安装完成",
} satisfies Record<ResourceDownloadProgress["phase"], string>;

export function formatProgress(progress: ResourceDownloadProgress | null) {
  if (!progress) return { title: "正在准备下载…", value: null };
  const { phase, kind, downloadedBytes, totalBytes, bytesPerSecond, etaSeconds } = progress;
  const title = `${stages[phase]} · ${packageName(kind)}`;
  if (phase !== "downloading") return { title, value: phase === "downloaded" ? 100 : null };

  const total = totalBytes && totalBytes > 0 ? totalBytes : null;
  const value = total ? Math.max(0, Math.min(100, Math.floor(downloadedBytes * 1000 / total) / 10)) : null;
  const speed = bytesPerSecond && bytesPerSecond > 0 ? `${formatBytes(bytesPerSecond)}/s` : null;
  return {
    title,
    value,
    amount: formatBytes(downloadedBytes) + (total ? ` / ${formatBytes(total)}` : ""),
    speed,
    eta: total && speed && etaSeconds != null && etaSeconds > 0 ? `剩余约 ${duration(etaSeconds)}` : null,
  };
}
