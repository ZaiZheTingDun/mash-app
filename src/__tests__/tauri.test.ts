import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { emitTo, listen as tauriListen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { emit, emitToWindow, listen, listenWindowResize, openExternalUrl } from "../tauri";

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
