import { useState } from "react";
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { invoke } from "../../../tauri";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { SettingsAdvancedPage } from "../SettingsAdvancedPage";
import { SettingsPage } from "../SettingsPage";
import type { RecognitionSettings } from "../../../types/recognition";

import { nativeConnection } from "../../../test/deviceConnection";

vi.mock("../../../tauri", () => ({ invoke: vi.fn(), listen: async () => () => {} }));

const SETTINGS: RecognitionSettings = {
  autoFriendRequest: false,
  commandCodeMode: "strict",
  noblePhantasmDetectionMode: "card",
  supportCeThreshold: 0.7,
  supportCeFullGateThreshold: 0.6,
  supportMlbIconThreshold: 0.7,
  supportBondIconThreshold: 0.7,
  stopOnBondLevelUp: false,
  stopOnBondMaxLevel: false,
  autoCaptureBondLevelUp: false,
  verifySkillActivation: false,
  enableExtraClassFilter: true,
  supportFullListOcrFallback: false,
  unknownScreenTimeoutCount: 100,
  networkRetryLimit: 30,
  apRecoveryConfirmWaitMs: 1000,
};

function EscapeSettingsHarness() {
  const [open, setOpen] = useState(true);
  return <>
    <button onClick={() => setOpen(true)}>打开设置</button>
    <SettingsPage open={open} section="advanced" onOpenChange={setOpen} onSectionChange={vi.fn()} />
  </>;
}

describe("SettingsAdvancedPage", () => {
  it("saves a network retry limit and reloads unlimited retries as disabled", async () => {
    let limit: number | null | undefined;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_device_connection") return nativeConnection;
      if (command === "set_network_retry_limit") limit = (args as { value: number | null }).value;
      return { ...SETTINGS, networkRetryLimit: limit };
    });
    const user = userEvent.setup();
    const first = renderWithTheme(<SettingsAdvancedPage active />);
    const input = screen.getByRole("spinbutton", { name: "网络重试次数" });
    const toggle = screen.getByRole("switch", { name: "网络重试上限" });
    await waitFor(() => expect(toggle).toBeChecked());
    expect(input).toHaveValue(30);
    await user.clear(input);
    await user.type(input, "12");
    await waitFor(() => expect(limit).toBe(12));
    await user.click(toggle);
    expect(input).toBeDisabled();
    expect(limit).toBeNull();
    await user.click(toggle);
    expect(limit).toBe(12);
    await user.click(toggle);
    first.unmount();
    renderWithTheme(<SettingsAdvancedPage active />);
    const reloaded = screen.getByRole("switch", { name: "网络重试上限" });
    await waitFor(() => expect(reloaded).toBeEnabled());
    expect(reloaded).not.toBeChecked();
    expect(screen.getByRole("spinbutton", { name: "网络重试次数" })).toBeDisabled();
  });

  it("rejects invalid retry counts and restores the last saved limit on failure", async () => {
    const save = vi.fn(() => { throw new Error("网络重试上限保存失败"); });
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === "get_device_connection") return nativeConnection;
      if (command === "set_network_retry_limit") return save();
      return { ...SETTINGS, networkRetryLimit: 7 };
    });
    renderWithTheme(<SettingsAdvancedPage active />);
    const input = screen.getByRole("spinbutton", { name: "网络重试次数" });
    await waitFor(() => expect(input).toHaveValue(7));
    for (const value of ["", "0", "1.5", "4294967296"]) {
      fireEvent.change(input, { target: { value } });
      fireEvent.blur(input);
      expect(input).toHaveValue(7);
    }
    expect(save).not.toHaveBeenCalled();
    fireEvent.change(input, { target: { value: "1" } });
    expect(await screen.findByRole("alert")).toHaveTextContent("网络重试上限保存失败");
    expect(input).toHaveValue(7);
    expect(screen.getByRole("switch", { name: "网络重试上限" })).toBeChecked();
  });

  it("uses the saved MuMu capture preference and preserves it when a save fails", async () => {
    let connection = nativeConnection;
    let reject = false;
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "get_device_connection") return connection;
      if (cmd === "set_mumu_window_fallback") {
        if (reject) throw new Error("设备连接设置保存失败");
        connection = {
          ...connection, revision: connection.revision + 1,
          mumuWindowFallback: (args as { value: boolean }).value,
        };
        return connection;
      }
      return SETTINGS;
    });
    const user = userEvent.setup();
    const toggle = () => screen.findByRole("switch", { name: "MuMu 无稳定画面时使用窗口截图" });
    const first = renderWithTheme(<SettingsAdvancedPage active />);
    expect(await toggle()).not.toBeChecked();
    await user.click(await toggle());
    expect(invoke).toHaveBeenCalledWith("set_mumu_window_fallback", { value: true });
    expect(await toggle()).toBeChecked();
    first.unmount();
    renderWithTheme(<SettingsAdvancedPage active />);
    expect(await toggle()).toBeChecked();
    reject = true;
    await user.click(await toggle());
    expect(await screen.findByText(/设备连接设置保存失败/)).toBeInTheDocument();
    expect(await toggle()).toBeChecked();
    reject = false;
    await user.click(await toggle());
    expect(await toggle()).not.toBeChecked();
  });

  it("hides window capture on hosts without MuMu support", async () => {
    vi.mocked(invoke).mockImplementation(async cmd => cmd === "get_device_connection"
      ? { ...nativeConnection, backend: "adb", choices: ["adb"] } : SETTINGS);
    renderWithTheme(<SettingsAdvancedPage active />);
    await waitFor(() => expect(screen.getByRole("spinbutton", { name: "回复道具等待时长" })).toHaveValue(1000));
    expect(screen.queryByRole("switch", { name: "MuMu 无稳定画面时使用窗口截图" })).toBeNull();
  });

  it("saves the recovery delay while typing and retains it after Escape closes settings", async () => {
    let waitMs = 1000;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_recognition_settings") {
        return { ...SETTINGS, apRecoveryConfirmWaitMs: waitMs };
      }
      if (command === "set_ap_recovery_confirm_wait_ms") {
        waitMs = (args as { value: number }).value;
        return { ...SETTINGS, apRecoveryConfirmWaitMs: waitMs };
      }
      return null;
    });
    const user = userEvent.setup();
    renderWithTheme(<EscapeSettingsHarness />);
    const input = await screen.findByRole("spinbutton", { name: "回复道具等待时长" });
    await waitFor(() => expect(input).toHaveValue(1000));
    await user.clear(input);
    await user.type(input, "1750");
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_ap_recovery_confirm_wait_ms", { value: 1750 });
      expect(input).not.toBeDisabled();
    });
    expect(input).toHaveFocus();
    expect(await screen.findByText("已自动保存")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("spinbutton", { name: "回复道具等待时长" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "打开设置" }));
    await waitFor(() => expect(screen.getByRole("spinbutton", {
      name: "回复道具等待时长",
    })).toHaveValue(1750));
  });

  it("reports a failed delay save and allows retrying with the 500 ms minimum", async () => {
    let rejectSave = true;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_recognition_settings") return SETTINGS;
      if (command === "set_ap_recovery_confirm_wait_ms") {
        if (rejectSave) throw new Error("无法保存设置");
        return { ...SETTINGS, apRecoveryConfirmWaitMs: (args as { value: number }).value };
      }
      return null;
    });
    const user = userEvent.setup();
    renderWithTheme(<SettingsAdvancedPage active />);
    const input = await screen.findByRole("spinbutton", { name: "回复道具等待时长" });
    await waitFor(() => expect(input).toHaveValue(1000));
    await user.clear(input);
    await user.type(input, "2000");
    expect(await screen.findByText("Error: 无法保存设置")).toBeInTheDocument();
    expect(input).not.toBeDisabled();
    rejectSave = false;
    await user.clear(input);
    await user.type(input, "500");
    expect(await screen.findByText("已自动保存")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith("set_ap_recovery_confirm_wait_ms", { value: 500 });
    expect(input).toHaveValue(500);
  });

  it("keeps incomplete or invalid delay drafts out of persisted settings", async () => {
    vi.mocked(invoke).mockImplementation(async (command) =>
      command === "get_recognition_settings" ? SETTINGS : null
    );
    const user = userEvent.setup();
    renderWithTheme(<SettingsAdvancedPage active />);
    const input = await screen.findByRole("spinbutton", { name: "回复道具等待时长" });
    await waitFor(() => expect(input).toHaveValue(1000));
    expect(input).toHaveAttribute("min", "500");
    for (const value of ["", "0", "499", "60001", "500.5"]) {
      fireEvent.change(input, { target: { value } });
    }
    await user.tab();
    expect(vi.mocked(invoke).mock.calls.filter(([command]) =>
      command === "set_ap_recovery_confirm_wait_ms"
    )).toEqual([]);
  });

  it("serializes saves without disabling typing or overwriting a newer draft", async () => {
    const saves: Array<{ value: number; resolve: (settings: RecognitionSettings) => void }> = [];
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_recognition_settings") return SETTINGS;
      if (command === "set_ap_recovery_confirm_wait_ms") {
        return new Promise<RecognitionSettings>((resolve) => {
          saves.push({ value: (args as { value: number }).value, resolve });
        });
      }
      return null;
    });
    renderWithTheme(<SettingsAdvancedPage active />);
    const input = await screen.findByRole("spinbutton", { name: "回复道具等待时长" });
    await waitFor(() => expect(input).toHaveValue(1000));
    fireEvent.change(input, { target: { value: "1500" } });
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(input).not.toBeDisabled();
    fireEvent.change(input, { target: { value: "1750" } });
    fireEvent.change(input, { target: { value: "2000" } });
    expect(saves).toHaveLength(1);
    await act(async () => saves[0].resolve({ ...SETTINGS, apRecoveryConfirmWaitMs: 1500 }));
    expect(input).toHaveValue(2000);
    expect(saves[1].value).toBe(1750);
    await act(async () => saves[1].resolve({ ...SETTINGS, apRecoveryConfirmWaitMs: 1750 }));
    expect(input).toHaveValue(2000);
    expect(saves[2].value).toBe(2000);
    await act(async () => saves[2].resolve({ ...SETTINGS, apRecoveryConfirmWaitMs: 2000 }));
    expect(await screen.findByText("已自动保存")).toBeInTheDocument();
  });

  it("persists the full-list support OCR fallback toggle", async () => {
    const user = userEvent.setup();
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_recognition_settings") return SETTINGS;
      if (command === "set_support_full_list_ocr_fallback") {
        expect(args).toEqual({ value: true });
        return { ...SETTINGS, supportFullListOcrFallback: true };
      }
      return SETTINGS;
    });

    renderWithTheme(<SettingsAdvancedPage active />);

    const fallback = await screen.findByRole("switch", {
      name: "使用全列表 OCR",
    });
    expect(fallback).not.toBeChecked();

    await user.click(fallback);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("set_support_full_list_ocr_fallback", {
        value: true,
      });
    });
    expect(fallback).toBeChecked();
  });

});

it("shows strict by default and saves the preferred command code action", async () => {
  vi.mocked(invoke).mockImplementation(async (command, args) =>
    command === "set_command_code_mode"
      ? { ...SETTINGS, commandCodeMode: (args as { value: string }).value }
      : SETTINGS);
  const user = userEvent.setup();
  renderWithTheme(<SettingsAdvancedPage active />);
  expect(await screen.findByText("严格模式")).toBeInTheDocument();
  await user.click(screen.getByRole("combobox", { name: "纹章行动" }));
  await user.click(screen.getByRole("option", { name: "优先模式" }));
  expect(invoke).toHaveBeenCalledWith("set_command_code_mode", { value: "prefer" });
  expect(await screen.findByText("该指令卡优先匹配指令卡颜色+纹章，纹章识别失败时会继续按颜色选择")).toBeInTheDocument();
});
