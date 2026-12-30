import { afterEach, expect, it, vi } from "vitest";
import * as story from "../../.storybook/tauri";
import { invoke, listen } from "../tauri";
import type { ActiveAutomationControl, AutomationControlSnapshot } from "../types/automationControl";
import type { BattleRunSnapshot } from "../types/battleRunStatus";
import { battleSnapshot } from "../test/battleRun";

// The report needs the selected names, not the browser-only canvas preview.
vi.mock("../pinnedSupportDevMock", () => ({
  createPinPreview: () => ({ select: async () => ({ masterName: "御主", servantName: "玛修" }) }),
}));

afterEach(() => {
  vi.unstubAllEnvs();
  story.resetPreviewSettings();
});

it.each([
  ["lottery_draw", "lotteryDraw"],
  ["enhancement_automation", "servantEnhancement"],
  ["craft_essence_enhancement_automation", "craftEssenceEnhancement"],
  ["friend_point_summon_automation", "friendPointSummon"],
])("browser preview keeps %s control events and queries in sync", async (task, kind) => {
  vi.stubEnv("MODE", "development");
  const controls: AutomationControlSnapshot[] = [];
  const phases: string[] = [];
  const unlisten = await listen<AutomationControlSnapshot>("automation-control-changed", ({ payload }) => controls.push(payload));
  const unlistenStatus = await listen<{ status: string }>(task.replace(/_/g, "-") + "-status", ({ payload }) => phases.push(payload.status));
  const read = () => invoke<AutomationControlSnapshot>("get_automation_control");
  const { revision } = await read();
  try {
    await invoke(`start_${task}`);
    const running = await read();
    expect(running.active).toMatchObject({ kind, phase: "running" });
    const setPaused = (paused: boolean) => invoke("set_automation_run_paused", { kind, runId: running.active!.runId, paused });
    const paused = await setPaused(true);
    expect(paused).toMatchObject({ active: { phase: "paused", manualPause: true } });
    expect(await setPaused(true)).toEqual(paused);
    expect(await invoke(`get_${task}_status`)).toMatchObject({ status: "running" });
    const resumed = await setPaused(false);
    expect(resumed).toMatchObject({ active: running.active });
    await invoke(`stop_${task}`);
    await expect(setPaused(true)).rejects.toMatchObject({ code: "noActiveRun" });
    expect(await read()).toEqual({ revision: revision + 4, active: null });
    expect(controls).toEqual([running, paused, resumed, await read()]);
    expect(phases).toEqual(["running", "idle"]);
  } finally {
    unlisten();
    unlistenStatus();
  }
});

it.each([
  ["start_automation", "battle", undefined],
  ["start_rank_up_quest_automation", "rankUpQuest", "single"],
  ["start_interlude_automation", "interlude", "all"],
] as const)("%s shares one ID between both preview channels", async (command, source, mode) => {
  vi.stubEnv("MODE", "development");
  const controls: AutomationControlSnapshot[] = [];
  const events: BattleRunSnapshot[] = [];
  const read = () => invoke<AutomationControlSnapshot>("get_automation_control");
  const unlisten = await Promise.all([
    listen<AutomationControlSnapshot>("automation-control-changed", ({ payload }) => controls.push(payload)),
    ...["battle-run-started", "battle-run-progress", "automation-status"]
      .map(event => listen<BattleRunSnapshot>(event, ({ payload }) => events.push(payload))),
  ]);
  try {
    const runId = await invoke<string>(command, { workflow: mode ? { mode } : undefined });
    expect(runId).toBeTruthy();
    const running = await read();
    expect(running.active).toMatchObject({ kind: "battle", runId, phase: "running" });
    expect(events[1]).toEqual(await invoke("get_automation_status"));
    const target = { kind: "battle", runId };
    const paused = await invoke("set_automation_run_paused", { ...target, paused: true });
    expect(paused).toEqual(await read());
    await expect(invoke("start_friend_point_summon_automation")).rejects.toBe("战斗自动化正在运行中，请先停止");
    expect(await read()).toEqual(paused);
    expect(await invoke("get_automation_status")).toMatchObject({ runId, status: "paused", source });
    const resumed = await invoke("set_automation_run_paused", { ...target, paused: false });
    await invoke("stop_automation");
    const idle = await read();
    expect(idle.active).toBeNull();
    expect(controls).toEqual([running, paused, resumed, idle]);
    expect(events.map(e => e.status)).toEqual(["starting", "running", "paused", "running", "idle"]);
    for (const [i, event] of events.entries()) {
      expect(event).toMatchObject({ runId, source, startedAtMs: events[0].startedAtMs, completedRuns: 0 });
      expect(event.mode).toBe(mode);
      expect(event.battleRevision).toBeGreaterThan(events[i - 1]?.battleRevision ?? 0);
    }
    expect(await invoke("get_automation_status")).toMatchObject({ runId, status: "idle", endedAtMs: expect.any(Number) });
  } finally {
    unlisten.forEach(dispose => dispose());
    await invoke("stop_automation");
  }
});

it("browser preview preserves a paused lottery until it stops and rejects competing starts without side effects", async () => {
  vi.stubEnv("MODE", "development");
  const { id: projectId } = await invoke<{ id: string }>("create_project", { name: "强化任务" });
  const startQuest = () => invoke("start_rank_up_quest_automation", {
    projectId, overrides: {}, workflow: { mode: "all", captureId: null, candidateId: null },
  });
  const recent = () => invoke("get_recent_battle_projects", { availableProjectIds: [projectId] });
  const read = () => invoke<AutomationControlSnapshot>("get_automation_control");
  const previous = await invoke("get_automation_status");
  await invoke("start_lottery_draw");
  const { active } = await read();
  const paused = await invoke<AutomationControlSnapshot>("set_automation_run_paused", {
    kind: "lotteryDraw", runId: active!.runId, paused: true,
  });
  const changed = vi.fn();
  const unlisten = await Promise.all([
    "automation-control-changed", "lottery-draw-status", "automation-status", "craft-essence-enhancement-automation-status",
  ].map(event => listen(event, changed)));
  try {
    const busy = "奖池抽取正在运行中，请先停止";
    await expect(startQuest()).rejects.toBe(busy);
    await expect(invoke("start_craft_essence_enhancement_automation", { mode: "fast" })).rejects.toBe(busy);
    expect(await read()).toEqual(paused);
    expect(await invoke("get_lottery_draw_status")).toEqual({ status: "running" });
    expect(await invoke("get_automation_status")).toEqual(previous);
    expect(await invoke("get_craft_essence_enhancement_automation_status")).toEqual({ status: "idle", mode: "qpEfficient" });
    expect(await recent()).toMatchObject({ projectIds: [] });
    expect(changed).not.toHaveBeenCalled();

    await invoke("stop_lottery_draw");
    await startQuest();
    expect(await read()).toMatchObject({ revision: paused.revision + 2, active: { kind: "battle", phase: "running" } });
    expect(await recent()).toMatchObject({ projectIds: [projectId] });
  } finally {
    unlisten.forEach(dispose => dispose());
    await invoke("stop_automation");
    await invoke("stop_lottery_draw");
    await invoke("stop_craft_essence_enhancement_automation");
    await invoke("delete_project", { id: projectId });
  }
});

it.each([
  ["start_automation", "battle", undefined],
  ["start_rank_up_quest_automation", "rankUpQuest", "all"],
  ["start_interlude_automation", "interlude", "single"],
] as const)("Storybook forwards %s and resets both snapshots", async (command, source, mode) => {
  const started = vi.fn();
  const unlisten = await story.listen("battle-run-started", started);
  try {
    const runId = await story.invoke(command, mode ? { workflow: { mode } } : {});
    expect(typeof runId).toBe("string");
    expect(started).toHaveBeenCalledWith({ payload: expect.objectContaining({ runId, source, status: "starting" }) });
    expect(await story.invoke("get_automation_control")).toMatchObject({ active: { kind: "battle", runId } });
    await story.invoke("set_automation_run_paused", { kind: "battle", runId: String(runId), paused: true });
    const paused = await story.invoke("get_automation_status");
    expect(paused).toMatchObject({ runId, source, status: "paused", ...(mode && { mode }) });
    await expect(story.invoke("start_lottery_draw")).rejects.toBe("战斗自动化正在运行中，请先停止");
    expect(await story.invoke("get_automation_status")).toEqual(paused);
    await story.invoke("stop_automation");
    expect(await story.invoke("get_automation_status")).toMatchObject({ runId, status: "idle", endedAtMs: expect.any(Number) });
    expect(await story.invoke("get_automation_control")).toMatchObject({ active: null });
    story.resetPreviewSettings();
    expect(await story.invoke("get_automation_status")).toEqual({ runId: null, status: "idle", battleRevision: 0 });
    expect(await story.invoke("get_automation_control")).toEqual({ revision: 0, active: null });
  } finally {
    unlisten();
  }
});

it("Storybook checks both pinned report IDs and keeps the device hold after retry", async () => {
  const runId = "review";
  story.previewBattleRun(battleSnapshot({ runId, status: "paused" }));
  await story.previewPinnedSupportPause();
  story.previewAutomationControl({ kind: "battle", runId, phase: "awaitingDecision", manualPause: false, device: "awaitingResume" });
  const changed = vi.fn();
  const unlisten = await story.listen("pinned-support-pause-updated", changed);
  try {
    const retry = (id: string, checkId: number) => story.invoke("resolve_pinned_support_pause", { runId: id, checkId, decision: "retry" });
    await expect(retry("old", 1)).rejects.toThrow("状态已变化");
    await expect(retry(runId, 2)).rejects.toThrow("状态已变化");
    expect(changed).not.toHaveBeenCalled();
    await retry(runId, 1);
    expect(changed).toHaveBeenCalledWith({ payload: null });
    expect(await story.invoke("get_automation_control")).toMatchObject({ active: { runId, phase: "paused", device: "awaitingResume" } });
    expect(await story.invoke("get_automation_status")).toMatchObject({ runId, status: "paused" });
    await story.invoke("set_automation_run_paused", { kind: "battle", runId, paused: false });
    expect(await story.invoke("get_automation_status")).toMatchObject({ runId, status: "running" });
  } finally {
    unlisten();
  }
});

it("Storybook rejects stale controls, supports manual resume and resets between stories", async () => {
  const active: ActiveAutomationControl = {
    kind: "lotteryDraw", runId: "new", manualPause: false, phase: "paused", device: "unavailable",
  };
  const resume = (runId: string) => story.invoke("set_automation_run_paused", { kind: active.kind, runId, paused: false });
  const events: unknown[] = [];
  const unlisten = await story.listen("automation-control-changed", ({ payload }) => events.push(payload));
  try {
    story.previewAutomationControl(active);
    await expect(resume("old")).rejects.toMatchObject({ code: "runMismatch" });
    await expect(resume("new")).rejects.toMatchObject({ code: "deviceUnavailable" });
    story.previewAutomationControl({ ...active, device: "awaitingResume" });
    const resumed = await resume("new");
    expect(resumed).toMatchObject({ revision: 3, active: { phase: "running", device: "available" } });
    expect(events[2]).toEqual(resumed);
  } finally {
    unlisten();
  }
  story.resetPreviewSettings();
  expect(await story.invoke("get_automation_control")).toEqual({ revision: 0, active: null });
  expect(await story.invoke("get_lottery_draw_status")).toEqual({ status: "idle" });
});

it("Storybook keeps the current enhancement strategy only for the current story", async () => {
  const read = () => story.invoke("get_craft_essence_enhancement_automation_status");
  await story.invoke("start_craft_essence_enhancement_automation", { mode: "fast" });
  expect(await read()).toEqual({ status: "running", mode: "fast" });
  story.resetPreviewSettings();
  expect(await read()).toEqual({ status: "idle", mode: "qpEfficient" });
});
