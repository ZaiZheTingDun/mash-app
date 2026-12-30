import { describe, expect, it, vi } from "vitest";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { renderTaskWindow } from "../../../test/renderTaskWindow";
import { mockServantSearch } from "../../../test/mockServantSearch";
import { EnhancementPage } from "../EnhancementPage";
import type { Servant } from "../../../types/servant";

const SERVANTS: Servant[] = [
  {
    id: 100100,
    variantKey: "100100:1",
    faceId: 1,
    name_cn: "阿尔托莉雅·Caster",
    name_jp: "アルトリア・キャスター",
    name_en: "Altria Caster",
    class: "caster",
    rarity: 5,
    noblePhantasmName: "きみをいだく希望の星",
  },
];

function emitProgress(status: "running" | "error" | "idle", currentScreen: string, message?: string) {
  for (const [event, handler] of vi.mocked(listen).mock.calls) {
    if (event === "enhancement-automation-status") {
      handler({ event, id: 1, payload: { status, currentScreen, message } });
    }
  }
}

describe("EnhancementPage", () => {
  it("does not add an empty log row for a phase-only preview event", async () => {
    renderTaskWindow(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);
    await act(async () => emitProgress("running", "Enhancement"));
    expect(screen.getByText("等待进度…")).toBeVisible();
    act(() => emitProgress("idle", ""));
    expect(screen.getByText("等待启动…")).toBeVisible();
  });

  it("starts enhancement automation with the selected servant", async () => {
    const user = userEvent.setup();
    renderTaskWindow(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    await user.click(screen.getByRole("button", { name: "开始" }));

    expect(invoke).toHaveBeenCalledWith("start_enhancement_automation", {
      config: {
        targetServantId: 100100,
        targetServantVariantKey: "100100:1",
      },
    });
  });

  it("recovers the start button when startup fails through the status event", async () => {
    const user = userEvent.setup();
    renderTaskWindow(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    await user.click(screen.getByRole("button", { name: "开始" }));
    expect(screen.getByRole("button", { name: "停止" })).toBeEnabled();

    act(() => emitProgress("error", "", "启动失败: no device found"));
    expect(screen.getByText("启动失败: no device found")).toBeVisible();

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "开始" })).toBeEnabled();
    });
  });

  it("keeps the selected variant and progress while pausing without repeating its log", async () => {
    const user = userEvent.setup();
    mockServantSearch(() => ["200200:1"]);
    const otherServant: Servant = {
      id: 200200,
      variantKey: "200200:1",
      faceId: 2,
      name_cn: "梅林",
      name_jp: "マーリン",
      name_en: "Merlin",
      class: "Caster",
      rarity: 5,
      noblePhantasmName: "永久关闭的理想乡",
    };
    const onLogEntry = vi.fn();
    const page = <EnhancementPage servants={[SERVANTS[0], otherServant]} onBack={vi.fn()} onLogEntry={onLogEntry} />;
    const view = renderTaskWindow(page);

    await user.click(screen.getByRole("button", { name: /阿尔托莉雅·Caster/ }));
    await user.type(screen.getByRole("textbox", { name: "搜索从者" }), "ml");
    expect(screen.getByRole("option")).toHaveTextContent("梅林");
    await user.click(await screen.findByText("梅林"));
    const target = { kind: "servantEnhancement", runId: "enhance-1" };
    const active = { ...target, phase: "running", manualPause: false, device: "available" };
    const paused = { revision: 2, active: { ...active, phase: "paused", manualPause: true } };
    let control = { revision: 1, active };
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === "get_enhancement_automation_status") return { status: "running" };
      if (command === "set_automation_run_paused") control = paused;
      if (command === "get_automation_control" || command === "set_automation_run_paused") return control;
      return null;
    });
    await user.click(screen.getByRole("button", { name: "开始" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("start_enhancement_automation", {
        config: {
          targetServantId: 200200,
          targetServantVariantKey: "200200:1",
        },
      });
    });
    act(() => emitProgress("running", "Enhancement", "已选定梅林"));
    await user.click(await screen.findByRole("button", { name: "暂停任务" }));
    expect(invoke).toHaveBeenCalledWith("set_automation_run_paused", { ...target, paused: true });
    expect(await screen.findByRole("button", { name: "继续任务" })).toBeEnabled();
    expect(screen.getByText("已选定梅林")).toBeVisible();
    expect(onLogEntry).not.toHaveBeenCalled();
    view.rerender(<div />);
    view.rerender(page);
    expect(await screen.findByRole("button", { name: /梅林/ })).toBeDisabled();
    expect(screen.getByText("当前页面：Enhancement")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "停止" }));
    expect(invoke).toHaveBeenCalledWith("stop_enhancement_automation");
    expect(invoke).not.toHaveBeenCalledWith("set_automation_run_paused", { ...target, paused: false });
  });

  it("stops enhancement automation when stop is clicked", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "start_enhancement_automation") return null;
      return null;
    });
    const user = userEvent.setup();
    renderTaskWindow(<EnhancementPage servants={SERVANTS} onBack={() => {}} />);

    await user.click(screen.getByRole("button", { name: "开始" }));
    await user.click(screen.getByRole("button", { name: "停止" }));

    expect(invoke).toHaveBeenCalledWith("stop_enhancement_automation");
  });
});
