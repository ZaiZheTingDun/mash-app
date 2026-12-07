import type { Server } from "./server";

export interface CertificateInstallation {
  serial: string;
  alreadyInstalled: boolean;
  fingerprint: string;
  message: string;
}

export interface CaptureConfiguration {
  serial: string;
  packageName: string;
  reqableVersion: string;
  message: string;
  warnings: string[];
}

export interface CaptureStarted {
  serial: string;
  alreadyActive: boolean;
  message: string;
  warnings: string[];
}

export interface CapturedItem {
  itemId: number;
  name: string;
  quantity: number;
}

export interface AutofillSource {
  id: string;
  capturedAt: number;
  server: Server;
}

export interface CaptureHistoryEntry {
  id: string;
  capturedAt: number;
  serial: string | null;
  imported?: { server: Server; importedAt: number; loginAt: number | null };
}

export interface CaptureRecord {
  entry: CaptureHistoryEntry;
  response: {
    captureId: string;
    capturedAt: number;
    recordId?: number;
    url?: string;
    statusCode?: number;
    byteLength: number;
    format: string;
    body: string;
    items: CapturedItem[];
  };
}

export interface CaptureHistoryState {
  revision: number;
  records: CaptureHistoryEntry[];
  defaultRecordId: string | null;
}

export type CaptureImportSource = "clipboard" | "file";

export interface CaptureImportPreview {
  id: string;
  profileName: string;
  server: Server | null;
  loginAt: number | null;
  items: CapturedItem[];
}

export interface CaptureImportResult {
  recordId: string;
  history: CaptureHistoryState;
}

export interface PacketCaptureWorkspace {
  capture: {
    phase: "idle" | "waiting" | "found" | "error";
    serial: string | null;
    message: string;
    warnings: string[];
    retryAfterMs: number;
  };
  history: CaptureHistoryState;
}

export interface CaptureClientContext {
  serial: string;
  server: Server;
  selectedPackage: string | null;
}

export interface CaptureAppList extends CaptureClientContext {
  apps: { packageName: string; name: string }[];
}

export interface CaptureAuthorizationPrompt {
  requestId: string;
  serial: string;
  message: string;
  acceptingInput: boolean;
}
