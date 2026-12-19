export interface ResourceDownloadProgress<Kind extends string = string> {
  kind: Kind;
  phase: "connecting" | "downloading" | "downloaded" | "verifying" | "installing" | "installed";
  downloadedBytes: number;
  totalBytes: number | null;
  bytesPerSecond: number | null;
  etaSeconds: number | null;
}
