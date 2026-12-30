import type { BattleApRecoveryItem } from "./project";
import type { RankUpQuestMode } from "./rankUpQuest";
import type { ActionLogMeta, AttackLogMeta, OperationLogEvent } from "../operationLog";

export type BattleRunPhase =
  | "starting"
  | "running"
  | "paused"
  | "finished"
  | "stopped"
  | "error";

export type BattleRunApRecoveryUsage = Record<BattleApRecoveryItem, number>;

interface BattleRunProgress {
  completedRuns: number;
  maxRuns: number | null;
  apRecoveryUsage: BattleRunApRecoveryUsage;
}

export interface BattleRunStatus extends BattleRunProgress {
  phase: BattleRunPhase;
  startedAtMs: number;
  endedAtMs: number | null;
  lastCompletedAtMs: number | null;
  errorMessage?: string | null;
}

// Only quest workflows have a selectable mode. A stopped run still has its ID.
export type BattleRunSnapshot = Omit<BattleRunStatus, "phase"> & {
  runId: string;
  battleRevision: number;
  status: Exclude<BattleRunPhase, "stopped"> | "idle";
  currentScreen: string;
  errorMessage: string | null;
} & (
  | { source: "battle" | "mcp"; mode?: never }
  | { source: "rankUpQuest" | "interlude"; mode: RankUpQuestMode }
);

export type BattleRunQuery =
  | { runId: null; battleRevision: 0; status: "idle" }
  | (BattleRunSnapshot & { message?: string });

export type BattleStatusEvent = BattleRunSnapshot & OperationLogEvent & {
  state: string;
  attack?: AttackLogMeta;
  action?: ActionLogMeta;
};

export interface BattleDailyStatistics {
  dayStartMs: number;
  calculatedAtMs: number;
  completedRuns: number;
  durationMs: number;
  apRecoveryUsage: BattleRunApRecoveryUsage;
}

export const EMPTY_AP_RECOVERY_USAGE: BattleRunApRecoveryUsage = {
  gold: 0,
  silver: 0,
  bronze: 0,
  copper: 0,
  rainbow: 0,
};

export function formatBattleRunDuration(
  durationMs: number,
  alwaysShowSeconds = true,
): string {
  const totalSeconds = Math.max(0, Math.floor(durationMs / 1000));
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const parts: string[] = [];
  if (hours > 0) parts.push(`${hours} 小时`);
  if (minutes > 0) parts.push(`${minutes} 分钟`);
  if (alwaysShowSeconds || parts.length === 0 || seconds > 0) {
    parts.push(`${seconds} 秒`);
  }
  return parts.join(" ");
}

export function battleRunAverageMs(
  status: BattleRunStatus,
  lastCompletedAtMs = status.lastCompletedAtMs,
): number | null {
  if (status.completedRuns === 0 || lastCompletedAtMs == null) return null;
  return Math.max(0, lastCompletedAtMs - status.startedAtMs) / status.completedRuns;
}

export function battleRunRemainingMs(
  status: BattleRunStatus,
  nowMs: number,
): number | null {
  if (status.maxRuns == null) return null;
  const lastCompletedAtMs = status.lastCompletedAtMs ?? nowMs;
  const averageRunMs = battleRunAverageMs(status, lastCompletedAtMs);
  if (averageRunMs == null) return null;
  if (status.completedRuns >= status.maxRuns) return 0;
  if (status.phase !== "starting" && status.phase !== "running") return null;

  const elapsedSinceLastCompletion = Math.max(0, nowMs - lastCompletedAtMs);
  return Math.max(
    0,
    averageRunMs * (status.maxRuns - status.completedRuns) - elapsedSinceLastCompletion,
  );
}

export function localBattleDayBounds(nowMs = Date.now()): {
  dayStartMs: number;
  dayEndMs: number;
} {
  const now = new Date(nowMs);
  const dayStartMs = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate(),
  ).getTime();
  const dayEndMs = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate() + 1,
  ).getTime();
  return { dayStartMs, dayEndMs };
}

export function isBattleRunActive(status: BattleRunStatus | null): boolean {
  return status?.phase === "starting" || status?.phase === "running" || status?.phase === "paused";
}

export function displayedDailyBattleDurationMs(
  statistics: BattleDailyStatistics,
  status: BattleRunStatus | null,
  nowMs: number,
): number {
  if (!isBattleRunActive(status) || nowMs <= statistics.calculatedAtMs) {
    return statistics.durationMs;
  }
  return statistics.durationMs + nowMs - statistics.calculatedAtMs;
}
