import type { ResourceDownloadProgress } from "./resourceDownload";

export interface RuntimeStatus {
  requiredRuntimeVersion: string;
  installedRuntimeVersion: string | null;
  runtimeInstalled: boolean;
  installed: boolean;
  platform: string;
  runtimeDownloadUrl: string | null;
  runtimeExpectedSha256: string | null;
  runtimeInstallDir: string;
  executablePath: string;
}

export interface RuntimeInstallResult {
  installedKind: "runtime";
  installedVersion: string;
  platform: string;
  installDir: string;
  executablePath: string | null;
}

export type RuntimeDownloadProgress = ResourceDownloadProgress<"runtime">;

export interface RuntimeDownloadInstallResult {
  installed: RuntimeInstallResult[];
}
