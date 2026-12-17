export type StorageKind = "assets" | "captures";

export interface StorageDirectory {
  path: string | null;
  usedBytes: number | null;
  unavailable: string | null;
}

export type StorageDirectories = Record<StorageKind, StorageDirectory>;

export interface StorageMigrationProgress {
  migrationId: string;
  phase: "preparing" | "copying" | "verifying" | "switching";
  percent: number | null;
  etaSeconds: number | null;
}

export type CleanupCategory =
  | "assetDownloads"
  | "runtimeDownloads"
  | "oldRuntimes"
  | "assetBackups"
  | "captureBackups"
  | "screenshots";

export interface CleanupEstimate {
  files: number;
  bytes: number;
  fingerprint: string;
}

export type CleanupScope =
  | { kind: "category"; category: CleanupCategory }
  | { kind: "legacy"; id: number };

export interface LegacyCleanupDirectory {
  id: number;
  path: string;
}

export interface CleanupTargets {
  groups: { category: CleanupCategory; recommended: boolean }[];
  legacyDirectories: LegacyCleanupDirectory[];
}

export interface CleanupResult {
  files: number;
  bytes: number;
  warnings: string[];
}
