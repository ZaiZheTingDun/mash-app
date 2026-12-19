import { describe, expect, it } from "vitest";
import type { ResourceDownloadProgress } from "../../../types/resourceDownload";
import { formatProgress } from "../resourceDownload";

const mb = 1024 * 1024;
const sample: ResourceDownloadProgress = {
  kind: "servant-images", phase: "downloading",
  downloadedBytes: 286.5 * mb, totalBytes: 386 * mb, bytesPerSecond: 5 * mb, etaSeconds: 20,
};

describe("resource download formatting", () => {
  it("reports the current file only and never rounds an unfinished transfer up to 100%", () => {
    expect(formatProgress(sample)).toEqual({
      title: "正在下载 · 从者图片", value: 74.2,
      amount: "286.5 MB / 386.0 MB", speed: "5.0 MB/s", eta: "剩余约 20 秒",
    });
    expect(formatProgress({ ...sample, downloadedBytes: 386 * mb - 1 }).value).toBe(99.9);
  });

  it.each([null, 0])("keeps measured speed without a usable total (%s)", (totalBytes) => {
    expect(formatProgress({ ...sample, totalBytes })).toMatchObject({
      amount: "286.5 MB", speed: "5.0 MB/s", eta: null, value: null,
    });
    expect(formatProgress({ ...sample, bytesPerSecond: 0 })).toMatchObject({ speed: null, eta: null });
  });

  it.each([
    ["patch-v24-to-v25", "素材补丁 v24 → v25"], ["runtime", "CV 运行时"],
    ["assets-json", "素材数据"], ["base", "基础素材包"], ["new-pack", "new-pack"],
  ])("labels %s and clears stale metrics at transitions", (kind, name) => {
    for (const phase of ["connecting", "verifying", "installing", "installed"] as const) {
      const result = formatProgress({ ...sample, kind, phase });
      expect(result.title).toContain(name);
      expect(result.value).toBeNull();
      expect(result.amount).toBeUndefined();
      expect(result.speed).toBeUndefined();
    }
    expect(formatProgress({ ...sample, kind, phase: "downloaded", totalBytes: null }).value).toBe(100);
  });
});
