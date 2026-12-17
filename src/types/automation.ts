import type { LotteryDrawStatus } from "./lotteryDraw";

export type AutomationStatus = "idle" | "starting" | "running" | "paused" | "finished" | "error";

export interface AutomationStatusPayload {
  status: AutomationStatus;
}

export type CraftEssenceEnhancementMode = "qpEfficient" | "fast";

export interface CraftEssenceEnhancementStatus extends AutomationStatusPayload {
  mode: CraftEssenceEnhancementMode;
  message?: string;
}

export function isAutomationRunning(payload: AutomationStatusPayload | LotteryDrawStatus): boolean {
  return payload.status === "starting" || payload.status === "running"
    || payload.status === "paused" || payload.status === "stopping";
}

export function isAutomationTerminal(payload: AutomationStatusPayload): boolean {
  return payload.status === "idle" || payload.status === "finished" || payload.status === "error";
}
