import { EMPTY_AP_RECOVERY_USAGE, type BattleRunSnapshot } from "../types/battleRunStatus";

export function battleSnapshot(overrides: Partial<BattleRunSnapshot> = {}): BattleRunSnapshot {
  const { source = "battle", mode, ...rest } = overrides;
  return {
    runId: "battle-1",
    battleRevision: 1,
    status: "starting",
    startedAtMs: Date.now(),
    lastCompletedAtMs: null,
    endedAtMs: null,
    completedRuns: 0,
    maxRuns: null,
    apRecoveryUsage: { ...EMPTY_AP_RECOVERY_USAGE },
    currentScreen: "",
    errorMessage: null,
    ...rest,
    ...(source === "rankUpQuest" || source === "interlude" ? { source, mode: mode ?? "all" } : { source }),
  };
}
