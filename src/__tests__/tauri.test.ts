import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { emitTo, listen as tauriListen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { emit, emitToWindow, invoke, listen, listenWindowResize, openExternalUrl } from "../tauri";
import type { BattleRunQuery, BattleRunSnapshot } from "../types/battleRunStatus";

const onResized = vi.hoisted(() => vi.fn());

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

vi.mock("@tauri-apps/api/event", () => ({
  emit: vi.fn(async () => {}),
  emitTo: vi.fn(async () => {}),
  listen: vi.fn(async () => () => {}),
}));

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ label: "profile-account-two", onResized }),
}));

const url = "https://docs.mash.xiaotongx.com/guides/package-capture/#api-%E6%9C%8D%E5%8A%A1";
const runtimeDescriptor = Object.getOwnPropertyDescriptor(window, "__TAURI_INTERNALS__");

beforeEach(() => {
  vi.mocked(openUrl).mockReset().mockResolvedValue(undefined);
});

afterEach(() => {
  vi.unstubAllEnvs();
  vi.restoreAllMocks();
  if (runtimeDescriptor) Object.defineProperty(window, "__TAURI_INTERNALS__", runtimeDescriptor);
  else delete window.__TAURI_INTERNALS__;
});

describe("openExternalUrl", () => {
  it("uses the native opener in Tauri even when running the development frontend", async () => {
    vi.stubEnv("DEV", true);
    vi.stubEnv("MODE", "development");
    Object.defineProperty(window, "__TAURI_INTERNALS__", { configurable: true, value: {} });
    const browserOpen = vi.spyOn(window, "open").mockReturnValue(null);
    await openExternalUrl(url);
    expect(openUrl).toHaveBeenCalledExactlyOnceWith(url);
    expect(browserOpen).not.toHaveBeenCalled();
  });

  it("opens a browser tab in the development preview without a Tauri runtime", async () => {
    vi.stubEnv("DEV", true);
    vi.stubEnv("MODE", "development");
    delete window.__TAURI_INTERNALS__;
    const browserOpen = vi.spyOn(window, "open").mockReturnValue(null);
    await openExternalUrl(url);
    expect(browserOpen).toHaveBeenCalledExactlyOnceWith(url, "_blank", "noopener,noreferrer");
    expect(openUrl).not.toHaveBeenCalled();
  });

  it("propagates native failures so the link can show an actionable error", async () => {
    vi.mocked(openUrl).mockRejectedValueOnce(new Error("native open failed"));
    await expect(openExternalUrl(url)).rejects.toThrow("native open failed");
  });
});

describe("account window events", () => {
  it("keeps device connection events available to the browser preview", async () => {
    vi.stubEnv("DEV", true);
    vi.stubEnv("MODE", "development");
    delete window.__TAURI_INTERNALS__;
    const changed = vi.fn();
    const unlisten = await listen("device-connection-changed", changed);
    try {
      const payload = await invoke("set_device_backend", { backend: "mumu" });
      expect(changed).toHaveBeenCalledWith(expect.objectContaining({ payload }));
    } finally {
      unlisten();
    }
  });

  it("uses the same battle identity for browser preview events, command responses and rereads", async () => {
    vi.stubEnv("DEV", true);
    vi.stubEnv("MODE", "development");
    delete window.__TAURI_INTERNALS__;
    const read = () => invoke<BattleRunQuery>("get_automation_status");
    const events: BattleRunSnapshot[] = [];
    const unlisten = await Promise.all(["battle-run-started", "battle-run-progress", "automation-status"]
      .map(name => listen<BattleRunSnapshot>(name, ({ payload }) => events.push(payload))));
    try {
      expect(await read()).toEqual({ runId: null, status: "idle", battleRevision: 0 });
      const first = await invoke<string>("start_automation", { overrides: { repeatMode: "count", repeatCount: 3 } });
      expect(events[0]).toMatchObject({ runId: first, source: "battle", status: "starting", maxRuns: 3 });
      expect(events[0]).not.toHaveProperty("mode");
      expect(events[1]).toEqual(await read());
      await invoke("set_automation_run_paused", { kind: "battle", runId: first, paused: true });
      expect(await read()).toMatchObject({ runId: first, status: "paused" });
      await expect(invoke("start_interlude_automation", { workflow: { mode: "all" } })).rejects.toBe("战斗自动化正在运行中，请先停止");
      await invoke("set_automation_run_paused", { kind: "battle", runId: first, paused: false });
      await invoke("stop_automation");
      const stopped = await read();
      expect(stopped).toMatchObject({ runId: first, status: "idle", endedAtMs: expect.any(Number) });
      expect(events.map(e => e.status)).toEqual(["starting", "running", "paused", "running", "idle"]);
      expect(events.every((e, i) => e.runId === first && e.battleRevision > (events[i - 1]?.battleRevision ?? 0))).toBe(true);
      const next = await invoke<string>("start_interlude_automation", { workflow: { mode: "all" } });
      expect(next).not.toEqual(first);
      expect(events[5].battleRevision).toBeGreaterThan(stopped.battleRevision);
      expect(await read()).toMatchObject({ runId: next, source: "interlude", mode: "all", status: "running", maxRuns: null });
      await invoke("stop_automation");
    } finally {
      unlisten.forEach(dispose => dispose());
    }
    const before = events.length;
    await invoke("start_rank_up_quest_automation", { workflow: { mode: "single" } });
    expect(await read()).toMatchObject({ source: "rankUpQuest", mode: "single" });
    await invoke("stop_automation");
    expect(events).toHaveLength(before);
  });

  it("subscribes to native resize on the current webview window", async () => {
    Object.defineProperty(window, "__TAURI_INTERNALS__", { configurable: true, value: {} });
    const handler = vi.fn();
    const unlisten = vi.fn();
    onResized.mockResolvedValueOnce(unlisten);

    expect(await listenWindowResize(handler)).toBe(unlisten);
    expect(onResized).toHaveBeenCalledWith(handler);
  });

  it("routes each event to its current window or explicitly named popout", async () => {
    Object.defineProperty(window, "__TAURI_INTERNALS__", { configurable: true, value: {} });
    const handler = vi.fn();
    await listen("automation-status", handler);
    await emit("packet-capture-requested");
    await emitToWindow("debug-canvas-profile-account-two", "debug-canvas:state", null);

    expect(tauriListen).toHaveBeenCalledWith("automation-status", handler, { target: "profile-account-two" });
    expect(emitTo).toHaveBeenCalledWith("profile-account-two", "packet-capture-requested", undefined);
    expect(emitTo).toHaveBeenCalledWith("debug-canvas-profile-account-two", "debug-canvas:state", null);
  });
});
