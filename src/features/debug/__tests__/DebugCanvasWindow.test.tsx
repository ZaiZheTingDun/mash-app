import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { invoke } from "@tauri-apps/api/core";
import { currentWindowLabel, emitToWindow, listen } from "../../../tauri";
import { AppThemeRoot } from "../../../AppThemeRoot";
import { createFeatureToggles, featureToggles } from "../../../featureToggles";
import { invokeDevMock } from "../../../devMock";

const popout = vi.hoisted(() => ({ getByLabel: vi.fn(), once: vi.fn() }));

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  WebviewWindow: { getByLabel: popout.getByLabel },
}));
vi.mock("../../../tauri", async (importOriginal) => ({
  ...await importOriginal<typeof import("../../../tauri")>(),
  currentWindowLabel: vi.fn(),
  listen: vi.fn(),
  emitToWindow: vi.fn(async () => {}),
}));

const labels = [
  ["main", "debug-canvas", "development"],
  ["profile-123", "debug-canvas-profile-123", "beta"],
] as const;
const defaults = { ...featureToggles };

function desktopCommands(command: string, args?: unknown) {
  if (command === "get_runtime_status" || command === "get_asset_bundle_status") return { installed: true };
  if (command === "should_check_updates_today") return false;
  if (command === "get_battle_daily_statistics") return null;
  return invokeDevMock(command, args as Record<string, unknown>);
}

describe("debug canvas window", () => {
  const handlers = new Map<string, (payload: unknown) => void>();

  beforeEach(() => {
    vi.clearAllMocks();
    handlers.clear();
    vi.mocked(listen).mockImplementation(async (name, callback) => {
      handlers.set(name, (payload) => callback({ event: name, id: 1, payload }));
      return () => { handlers.delete(name); };
    });
  });

  afterEach(() => {
    Object.assign(featureToggles, defaults);
  });

  it("keeps the debugger off the stable status bar", async () => {
    Object.assign(featureToggles, createFeatureToggles({ DEV: false }, "0.37.0"));
    vi.mocked(currentWindowLabel).mockReturnValue("main");
    vi.mocked(invoke).mockImplementation(async (cmd, args) => desktopCommands(cmd, args));
    renderWithTheme(<AppThemeRoot isDebugCanvas={false} />);
    await screen.findByRole("button", { name: "主页" });
    expect(screen.queryByRole("button", { name: "CV 调试" })).toBeNull();
    expect(invoke).not.toHaveBeenCalledWith("load_debug_page_preferences");
  });

  it.each(labels)("opens from %s into %s in %s and mirrors captures", async (host, canvas, channel) => {
    const user = userEvent.setup();
    Object.assign(featureToggles, createFeatureToggles(
      { DEV: channel === "development" }, channel === "beta" ? "0.37.0-beta.1" : "0.37.0",
    ));
    vi.mocked(currentWindowLabel).mockReturnValue(host);
    let opened = false;
    const unlisten = vi.fn();
    popout.once.mockResolvedValue(unlisten);
    popout.getByLabel.mockImplementation(async (label) =>
      opened && label === canvas ? { once: popout.once } : null);
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "debug_get_cv_config") return { screens: {} };
      if (command === "debug_list_templates" || command === "debug_list_servant_assets") return [];
      if (command === "debug_get_runner_coordinates") return { groups: [] };
      if (command === "get_command_codes") return { status: "ready", entries: [] };
      if (command === "open_debug_canvas") {
        opened = true;
        return null;
      }
      if (command === "debug_capture") {
        return { imagePath: "/sample.png", screen: "Battle", score: 1, screenSize: null };
      }
      return desktopCommands(command, args);
    });
    const page = renderWithTheme(<AppThemeRoot isDebugCanvas={false} />);
    await screen.findByRole("button", { name: "主页" });
    await user.click(await screen.findByRole("button", { name: "CV 调试" }));
    await user.click(await screen.findByRole("button", { name: "弹出画面" }));
    expect(invoke).toHaveBeenCalledWith("open_debug_canvas");
    expect(await screen.findByRole("button", { name: "聚焦画面窗口" })).toBeEnabled();
    expect(popout.once).toHaveBeenCalledWith("tauri://destroyed", expect.any(Function));
    vi.mocked(emitToWindow).mockClear();
    act(() => handlers.get("debug-canvas:request")?.(null));
    expect(emitToWindow).toHaveBeenCalledWith(canvas, "debug-canvas:state", expect.objectContaining({ imageSrc: null }));
    await user.click(screen.getByRole("button", { name: "截取画面" }));
    await waitFor(() => expect(emitToWindow).toHaveBeenLastCalledWith(canvas, "debug-canvas:state",
      expect.objectContaining({ imageSrc: expect.stringContaining("/sample.png") })));
    page.unmount();
    expect(handlers.has("debug-canvas:request")).toBe(false);
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it.each(labels)("subscribes before requesting a fresh snapshot from %s", async (host, canvas) => {
    vi.mocked(currentWindowLabel).mockReturnValue(canvas);
    vi.mocked(invoke).mockImplementation(async (cmd, args) => desktopCommands(cmd, args));
    const page = renderWithTheme(<AppThemeRoot isDebugCanvas />);
    await waitFor(() => expect(emitToWindow).toHaveBeenCalledWith(host, "debug-canvas:request", null));
    expect(listen).toHaveBeenCalledBefore(vi.mocked(emitToWindow));
    expect(screen.getByText("等待主窗口截取画面…")).toBeInTheDocument();
    act(() => handlers.get("debug-canvas:state")?.({
      imageSrc: "asset:///sample.png", probes: [], commandCards: [], npGaugeSlots: [],
      battleScene: null, attackButton: null, enhancementServantResult: null, supportResult: null,
      coordinates: null, showDigitRecognitionRegions: false, showCoordOverlay: false, visibleCoordGroups: [],
    }));
    expect(await screen.findByRole("img", { name: "screenshot" })).toHaveAttribute("src", "asset:///sample.png");
    page.unmount();
    expect(handlers.has("debug-canvas:state")).toBe(false);
  });
});
