import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppThemeRoot } from "../AppThemeRoot";

vi.mock("../App", async () => {
  const { SettingsBasicPage } = await import("../features/settings/SettingsBasicPage");
  return { default: () => <SettingsBasicPage active={false} /> };
});

vi.mock("../features/debug/DebugCanvasWindow", () => ({
  DebugCanvasWindow: () => <div>调试画布</div>,
}));

const originalInvoke = vi.mocked(invoke).getMockImplementation()!;
const rootScale = () => document.documentElement.style.getPropertyValue("--mash-font-scale");
const selector = () => screen.getByRole("combobox", { name: "字号" });

afterEach(() => {
  vi.mocked(invoke).mockImplementation(originalInvoke);
});

describe("application font size", () => {
  it("uses the saved percentage on startup and only applies a change after Rust confirms it", async () => {
    const user = userEvent.setup();
    let saved = 110;
    let confirm!: (value: number) => void;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_app_font_scale") return saved;
      if (command === "set_app_font_scale") {
        saved = await new Promise<number>(resolve => { confirm = resolve; });
        return saved;
      }
      return originalInvoke(command, args);
    });
    const first = render(<AppThemeRoot isDebugCanvas={false} />);
    await waitFor(() => expect(selector()).toHaveTextContent("110%"));
    expect(rootScale()).toBe("1.1");
    await user.click(selector());
    expect(screen.getAllByRole("option").map(option => option.textContent))
      .toEqual(["100%", "110%", "125%", "150%"]);
    await user.click(screen.getByRole("option", { name: "150%" }));
    expect(invoke).toHaveBeenCalledWith("set_app_font_scale", { value: 150 });
    expect(rootScale()).toBe("1.1");
    await act(async () => confirm(150));
    expect(selector()).toHaveTextContent("150%");
    expect(rootScale()).toBe("1.5");
    first.unmount();
    render(<AppThemeRoot isDebugCanvas={false} />);
    await waitFor(() => expect(selector()).toHaveTextContent("150%"));
    expect(rootScale()).toBe("1.5");
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "set_app_font_scale")).toHaveLength(1);
  });

  it("allows retry after a failed read and keeps the previous size after a failed write", async () => {
    const user = userEvent.setup();
    let fail = true;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_app_font_scale") {
        if (fail) throw new Error("读取失败");
        return 125;
      }
      if (command === "set_app_font_scale" && fail) throw new Error("写入失败");
      return originalInvoke(command, args);
    });
    render(<AppThemeRoot isDebugCanvas={false} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("字号读取失败");
    fail = false;
    await user.click(screen.getByRole("button", { name: "重试读取" }));
    await waitFor(() => expect(selector()).toHaveTextContent("125%"));
    fail = true;
    await user.click(selector());
    await user.click(screen.getByRole("option", { name: "100%" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("字号保存失败");
    expect(selector()).toHaveTextContent("125%");
    expect(rootScale()).toBe("1.25");
    fail = false;
    await user.click(selector());
    await user.click(screen.getByRole("option", { name: "100%" }));
    await waitFor(() => expect(rootScale()).toBe("1"));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("keeps a live canvas update when the older startup read finishes later", async () => {
    let finish!: (value: number) => void;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_app_font_scale") return new Promise<number>(resolve => { finish = resolve; });
      return originalInvoke(command, args);
    });
    const { unmount } = render(<AppThemeRoot isDebugCanvas />);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("get_app_font_scale"));
    const event = "app-font-scale-changed";
    const handler = vi.mocked(listen).mock.calls.find(([name]) => name === event)?.[1];
    expect(handler).toBeDefined();
    act(() => handler!({ event, id: 1, payload: 125 }));
    expect(rootScale()).toBe("1.25");
    await act(async () => finish(100));
    expect(rootScale()).toBe("1.25");
    unmount();
    expect(rootScale()).toBe("");
  });

  it("still loads the saved size if the debug canvas cannot subscribe to changes", async () => {
    vi.mocked(listen).mockRejectedValueOnce(new Error("listener unavailable"));
    vi.mocked(invoke).mockImplementation(async (command, args) =>
      command === "get_app_font_scale" ? 150 : originalInvoke(command, args));
    render(<AppThemeRoot isDebugCanvas />);
    await waitFor(() => expect(rootScale()).toBe("1.5"));
  });
});
