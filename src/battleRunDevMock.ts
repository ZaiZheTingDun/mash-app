import { isAutomationRunning } from "./types/automation";
import {
  EMPTY_AP_RECOVERY_USAGE, type BattleRunQuery, type BattleRunSnapshot, type BattleStatusEvent,
} from "./types/battleRunStatus";
import type { Project, RunSettingsPatch } from "./types/project";
import type { RankUpQuestMode } from "./types/rankUpQuest";

type StartCommand = "start_automation" | "start_rank_up_quest_automation" | "start_interlude_automation";

export interface BattlePreviewArgs {
  workflow?: { mode: RankUpQuestMode };
  overrides?: RunSettingsPatch;
}

// Each browser window or Story owns its own battle history and revision sequence.
export function createBattleRunPreview(initial?: BattleRunSnapshot) {
  let run = initial;

  function report(status: "running" | "paused" | "idle", message: string) {
    if (!run || !isAutomationRunning(run) || run.status === status) return;
    run = { ...run, status, battleRevision: run.battleRevision + 1, endedAtMs: status === "idle" ? Date.now() : null };
    const detail: BattleStatusEvent = {
      ...run, message, level: "info", state: status[0].toUpperCase() + status.slice(1),
    };
    window.dispatchEvent(new CustomEvent("automation-status", { detail }));
  }

  return {
    read(): BattleRunQuery {
      if (!run) return { battleRevision: 0, runId: null, status: "idle" };
      return run.errorMessage == null ? run : { ...run, message: run.errorMessage };
    },
    start(command: StartCommand, args: BattlePreviewArgs, project?: Project) {
      if (run && isAutomationRunning(run)) throw new Error("战斗自动化正在运行中，请先停止");
      const { repeatMode, repeatCount } = { repeatMode: project?.repeatMode, repeatCount: project?.repeatCount, ...args.overrides };
      const runId = crypto.randomUUID();
      run = {
        runId, battleRevision: (run?.battleRevision ?? 0) + 1, status: "starting",
        startedAtMs: Date.now(), lastCompletedAtMs: null, endedAtMs: null,
        completedRuns: 0, apRecoveryUsage: { ...EMPTY_AP_RECOVERY_USAGE }, currentScreen: "", errorMessage: null,
        ...(command === "start_automation"
          ? { source: "battle", maxRuns: repeatMode === "count" && repeatCount != null && repeatCount > 0 ? repeatCount : null }
          : {
              source: command === "start_interlude_automation" ? "interlude" : "rankUpQuest",
              mode: args.workflow?.mode ?? "single", maxRuns: null,
            }),
      };
      window.dispatchEvent(new CustomEvent("battle-run-started", { detail: run }));
      run = { ...run, status: "running", battleRevision: run.battleRevision + 1 };
      window.dispatchEvent(new CustomEvent("battle-run-progress", { detail: run }));
      return runId;
    },
    pause(paused: boolean) {
      report(paused ? "paused" : "running", paused ? "自动化已暂停" : "自动化已继续");
    },
    stop() {
      report("idle", "自动化已停止");
    },
  };
}
