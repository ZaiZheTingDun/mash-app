import type { ActiveAutomationControl, AutomationKind } from "../../types/automationControl";
import { isAutomationRunning } from "../../types/automation";
import type { BattleRunSnapshot } from "../../types/battleRunStatus";

export type BattlePageSource = Exclude<BattleRunSnapshot["source"], "mcp">;

export function ownsBattlePage(snapshot: BattleRunSnapshot | null, source: BattlePageSource) {
  return !!snapshot && isAutomationRunning(snapshot)
    && (snapshot.source === "mcp" ? source === "battle" : snapshot.source === source);
}

export function battleControlMatches(active: ActiveAutomationControl | null | undefined, snapshot: BattleRunSnapshot | null) {
  return active?.kind === "battle" && active.runId === snapshot?.runId;
}

export const taskNames: Record<AutomationKind, string> = {
  battle: "战斗",
  lotteryDraw: "奖池抽取",
  servantEnhancement: "从者强化",
  craftEssenceEnhancement: "概念礼装强化",
  friendPointSummon: "友情点召唤",
};

const phases = {
  starting: "启动中", running: "运行中", pausing: "正在暂停", paused: "已暂停",
  awaitingDecision: "等待处理", stopping: "正在停止", finishing: "正在收尾",
};

type ControlAction = { label: "暂停任务"; paused: true } | { label: "继续任务"; paused: false };

export function automationControlAction({ phase, device }: ActiveAutomationControl): ControlAction | undefined {
  if (phase === "paused" && device !== "unavailable") return { label: "继续任务", paused: false };
  if ((phase === "starting" || phase === "running") && device === "available") {
    return { label: "暂停任务", paused: true };
  }
}

export function automationControlView(active: ActiveAutomationControl, decision: boolean, stopping = false) {
  const { device, manualPause } = active;
  const phase = stopping ? "stopping" : active.phase;
  const ending = phase === "stopping" || phase === "finishing";
  const waiting = !ending && (phase === "awaitingDecision" || decision);
  const state = waiting ? phases.awaitingDecision : phases[phase];
  const holding = phase === "pausing" || phase === "paused";
  const action = waiting || ending ? undefined : automationControlAction(active);
  let deviceHint: string | undefined;
  if (holding && !waiting) {
    if (device === "unavailable") deviceHint = "设备不可用，等待恢复";
    if (device === "awaitingResume") {
      deviceHint = phase === "paused" ? "设备已恢复，等待继续" : "设备已恢复，等待暂停完成";
    }
  }
  const detail = manualPause && deviceHint ? `${state} · 手动暂停` : state;

  return { action, state, detail, deviceHint, holding, pausing: !waiting && phase === "pausing", waiting, ending };
}
