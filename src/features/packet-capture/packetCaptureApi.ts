import { invoke } from "../../tauri";
import type { CaptureAuthorizationPrompt, CaptureAppList, CaptureClientContext, CaptureConfiguration, CaptureStarted, CertificateInstallation, CaptureHistoryState, CaptureImportPreview, CaptureImportResult, CaptureImportSource, CaptureRecord, PacketCaptureWorkspace } from "../../types/packetCapture";
import type { Server } from "../../types/server";

export function installCaptureCertificate(): Promise<CertificateInstallation> {
  return invoke<CertificateInstallation>("install_capture_certificate");
}

export function configurePacketCapture(): Promise<CaptureConfiguration> {
  return invoke<CaptureConfiguration>("configure_packet_capture");
}

export function startPacketCapture(clientContext?: CaptureClientContext): Promise<CaptureStarted> {
  return invoke<CaptureStarted>("start_packet_capture", clientContext ? { clientContext } : undefined);
}

export function setupPacketCapture(clientContext?: CaptureClientContext): Promise<CaptureConfiguration> {
  return invoke<CaptureConfiguration>("setup_packet_capture", clientContext ? { clientContext } : undefined);
}

export function getPacketCaptureWorkspace(): Promise<PacketCaptureWorkspace> {
  return invoke<PacketCaptureWorkspace>("get_packet_capture_workspace");
}

export function selectPacketCaptureRecord(recordId: string): Promise<CaptureRecord> {
  return invoke<CaptureRecord>("select_packet_capture_record", { recordId });
}

export function deletePacketCaptureRecord(recordId: string | null): Promise<CaptureHistoryState> {
  return invoke<CaptureHistoryState>("delete_packet_capture_record", { recordId });
}

export function copyPacketCaptureResponse(recordId: string): Promise<void> {
  return invoke<void>("copy_packet_capture_response", { recordId });
}

export function exportPacketCaptureResponse(recordId: string): Promise<string | null> {
  return invoke<string | null>("export_packet_capture_response", { recordId });
}

// A reopened dialog may request another ID while the cancelled dialog is still
// receiving its ID. Order the reservations without waiting for any file read.
let lastImportReservation = Promise.resolve();
export function beginPacketCaptureImport(): Promise<string> {
  const reservation = lastImportReservation.then(() => invoke<string>("begin_packet_capture_import"));
  lastImportReservation = reservation.then(() => {}, () => {});
  return reservation;
}

export function previewPacketCaptureImport(source: CaptureImportSource, previewId: string): Promise<CaptureImportPreview | null> {
  return invoke<CaptureImportPreview | null>("preview_packet_capture_import", { source, previewId });
}

export function cancelPacketCaptureImport(previewId: string): Promise<void> {
  return invoke<void>("cancel_packet_capture_import", { previewId });
}

export function confirmPacketCaptureImport(previewId: string, server: Server | null): Promise<CaptureImportResult> {
  return invoke<CaptureImportResult>("confirm_packet_capture_import", { previewId, server });
}

export function stopPacketCapture(): Promise<void> {
  return invoke<void>("stop_packet_capture");
}

export function getPacketCaptureApps(): Promise<CaptureAppList> {
  return invoke<CaptureAppList>("get_packet_capture_apps");
}

export function selectPacketCaptureApp(list: CaptureAppList, packageName: string): Promise<CaptureAppList> {
  return invoke<CaptureAppList>("select_packet_capture_app", { serial: list.serial, server: list.server, packageName });
}

export function getPacketCaptureAuthorization(): Promise<CaptureAuthorizationPrompt | null> {
  return invoke<CaptureAuthorizationPrompt | null>("get_packet_capture_authorization");
}

export function submitPacketCaptureApiKey(requestId: string, key: string): Promise<void> {
  return invoke<void>("submit_packet_capture_api_key", { requestId, key });
}
