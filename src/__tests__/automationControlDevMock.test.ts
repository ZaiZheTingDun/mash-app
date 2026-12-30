import { afterEach, expect, it, vi } from "vitest";
import * as story from "../../.storybook/tauri";
import { invoke, listen } from "../tauri";
import type { ActiveAutomationControl, AutomationControlSnapshot } from "../types/automationControl";

afterEach(() => {
  vi.unstubAllEnvs();
  story.resetPreviewSettings();
});

it.each([
  ["automation", "battle"],
  ["rank_up_quest_automation", "battle"],
  ["interlude_automation", "battle"],
  ["lottery_draw", "lotteryDraw"],
  ["enhancement_automation", "servantEnhancement"],
  ["craft_essence_enhancement_automation", "craftEssenceEnhancement"],
  ["friend_point_summon_automation", "friendPointSummon"],
])("browser preview keeps %s control events and queries in sync", async (task, kind) => {
  vi.stubEnv("MODE", "development");
  const channel = kind === "battle" ? "automation" : task;
  const controls: AutomationControlSnapshot[] = [];
  const phases: string[] = [];
  const unlisten = await listen<AutomationControlSnapshot>("automation-control-changed", ({ payload }) => controls.push(payload));
  const unlistenStatus = await listen<{ status: string }>(channel.replace(/_/g, "-") + "-status", ({ payload }) => phases.push(payload.status));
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
    expect(await invoke(`get_${channel}_status`)).toMatchObject({ status: "running" });
    const resumed = await setPaused(false);
    expect(resumed).toMatchObject({ active: running.active });
    await invoke(`stop_${channel}`);
    await expect(setPaused(true)).rejects.toMatchObject({ code: "noActiveRun" });
    expect(await read()).toEqual({ revision: revision + 4, active: null });
    expect(controls).toEqual([running, paused, resumed, await read()]);
    expect(phases).toEqual(["running", "idle"]);
  } finally {
    unlisten();
    unlistenStatus();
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
    expect(await invoke("get_automation_status")).toEqual({ status: "idle" });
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
