export type AutomationKind =
  | "battle"
  | "lotteryDraw"
  | "servantEnhancement"
  | "craftEssenceEnhancement"
  | "friendPointSummon";

export type AutomationControlPhase =
  | "starting"
  | "running"
  | "pausing"
  | "paused"
  | "awaitingDecision"
  | "stopping"
  | "finishing";

export type AutomationDeviceState = "available" | "unavailable" | "awaitingResume";

export interface ActiveAutomationControl {
  kind: AutomationKind;
  runId: string;
  phase: AutomationControlPhase;
  manualPause: boolean;
  device: AutomationDeviceState;
}

/** Shared by get_automation_control, set_automation_run_paused and automation-control-changed. */
export interface AutomationControlSnapshot {
  revision: number;
  active: ActiveAutomationControl | null;
}

export type SetAutomationRunPausedRequest = {
  kind: AutomationKind;
  runId: string;
  paused: boolean;
};

export type AutomationControlErrorCode =
  | "noActiveRun"
  | "runMismatch"
  | "decisionRequired"
  | "deviceUnavailable"
  | "stopping"
  | "finishing";

export interface AutomationControlError {
  code: AutomationControlErrorCode;
  message: string;
}
