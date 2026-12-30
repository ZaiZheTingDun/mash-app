import { createBattleRunPreview, type BattlePreviewArgs } from "./battleRunDevMock";
import { isAutomationRunning, type CraftEssenceEnhancementMode } from "./types/automation";
import type { BattleRunSnapshot } from "./types/battleRunStatus";
import type { Project } from "./types/project";
import type {
  ActiveAutomationControl, AutomationControlError, AutomationControlSnapshot, AutomationKind,
} from "./types/automationControl";

const tasks: [Exclude<AutomationKind, "battle">, string][] = [
  ["lotteryDraw", "lottery_draw"],
  ["servantEnhancement", "enhancement_automation"],
  ["craftEssenceEnhancement", "craft_essence_enhancement_automation"],
  ["friendPointSummon", "friend_point_summon_automation"],
];

// Start commands return the current device owner's busy message as a string.
const operationLabels: Record<AutomationKind, string> = {
  battle: "战斗自动化",
  lotteryDraw: "奖池抽取",
  servantEnhancement: "从者强化自动化",
  craftEssenceEnhancement: "概念礼装强化自动化",
  friendPointSummon: "友情点抽取自动化",
};

function reject(code: AutomationControlError["code"], message: string): never {
  throw { code, message } satisfies AutomationControlError;
}

// Each browser window or Story gets its own runtime and revision sequence.
export function createAutomationPreview(initial?: BattleRunSnapshot) {
  let snapshot: AutomationControlSnapshot = { revision: 0, active: null };
  let mode: CraftEssenceEnhancementMode = "qpEfficient";
  const battle = createBattleRunPreview(runId => {
    publish({ kind: "battle", runId, phase: "running", manualPause: false, device: "available" });
  }, initial);
  if (initial && isAutomationRunning(initial)) {
    publish({
      kind: "battle", runId: initial.runId, manualPause: initial.status === "paused", device: "available",
      phase: initial.status === "paused" || initial.status === "starting" ? initial.status : "running",
    });
  }

  function status(kind: AutomationKind, current = snapshot.active) {
    const active = current?.kind === kind ? current : null;
    if (kind === "lotteryDraw" && active?.phase === "stopping") return { status: "stopping" };
    const status = !active ? "idle" : active.phase === "starting" ? "starting" : "running";
    return kind === "craftEssenceEnhancement" ? { status, mode } : { status };
  }

  function publish(active: ActiveAutomationControl | null) {
    const previous = snapshot.active;
    snapshot = { revision: snapshot.revision + 1, active };
    window.dispatchEvent(new CustomEvent("automation-control-changed", { detail: snapshot }));
    // Pause changes do not replace business progress with a phase-only payload.
    for (const [kind, task] of tasks) {
      if (kind !== previous?.kind && kind !== active?.kind) continue;
      const detail = status(kind);
      if (previous?.runId === active?.runId && status(kind, previous).status === detail.status) continue;
      const event = task.replace(/_/g, "-") + "-status";
      window.dispatchEvent(new CustomEvent(event, { detail }));
    }
    return snapshot;
  }

  function invoke(
    command: string,
    args: BattlePreviewArgs & { kind?: unknown; runId?: unknown; paused?: unknown; mode?: unknown } = {},
    project?: Project,
  ) {
    const { active, revision } = snapshot;
    if (command === "get_automation_control") return snapshot;
    if (command === "set_automation_run_paused") {
      if (!active) reject("noActiveRun", "当前没有正在执行的自动化任务");
      if (active.kind !== args.kind || active.runId !== args.runId) reject("runMismatch", "当前任务已更换，请刷新运行状态");
      if (active.phase === "stopping") reject("stopping", "任务正在停止");
      if (active.phase === "finishing") reject("finishing", "任务正在收尾");
      if (active.phase === "awaitingDecision") reject("decisionRequired", "请先处理编队检查弹窗或「运行状态」中的固定助战提示");
      const paused = args.paused === true;
      if (!paused && active.device === "unavailable") reject("deviceUnavailable", "设备不可用，暂时无法继续");
      if (active.manualPause === paused && (paused || active.device === "available")) return snapshot;
      if (active.kind === "battle") battle.pause(paused);
      return publish({
        ...active, manualPause: paused, phase: paused ? "paused" : "running",
        device: paused ? active.device : "available",
      });
    }

    if (command === "get_automation_status") return battle.read();
    if (command === "start_automation" || command === "start_rank_up_quest_automation" || command === "start_interlude_automation") {
      if (active) throw `${operationLabels[active.kind]}正在运行中，请先停止`;
      return battle.start(command, args, project);
    }
    if (command === "stop_automation") {
      if (active?.kind === "battle") {
        battle.stop();
        publish(null);
      }
      return null;
    }
    for (const [kind, task] of tasks) {
      if (command === `get_${task}_status`) return status(kind);
      if (command === `start_${task}`) {
        if (active) throw `${operationLabels[active.kind]}正在运行中，请先停止`;
        if (kind === "craftEssenceEnhancement") mode = args.mode === "fast" ? "fast" : "qpEfficient";
        publish({ kind, runId: `preview-${revision + 1}`, phase: "running", manualPause: false, device: "available" });
        return null;
      }
      if (command === `stop_${task}`) {
        if (active?.kind === kind) publish(null);
        return null;
      }
    }
  }

  function retryBattle() {
    const { active } = snapshot;
    if (active?.kind !== "battle" || active.phase !== "awaitingDecision") return;
    const paused = active.manualPause || active.device !== "available";
    battle.pause(paused);
    publish({ ...active, phase: paused ? "paused" : "running" });
  }

  return { invoke, publish, retryBattle, get active() { return snapshot.active; } };
}
