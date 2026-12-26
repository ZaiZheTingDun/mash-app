import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithTheme } from "../../../test/renderWithTheme";
import type { PinnedSupport, SupportCapture } from "../../../types/pinnedSupport";
import type { Project } from "../../../types/project";
import { ContentGrid } from "../ContentGrid";
import { createInitialProjectSlots } from "../projectSlots";

const project: Project = {
  id: "p1", name: "周回", slots: createInitialProjectSlots(), repeatMission: false,
  apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
};
const servants = [
  { id: 316, variantKey: "316:1", name_cn: "奥伯龙", name_jp: "", name_en: "", class: "Pretender", rarity: 5 },
  { id: 150, variantKey: "150:1", name_cn: "梅林", name_jp: "", name_en: "", class: "Caster", rarity: 5 },
];
const pinned: PinnedSupport = {
  masterName: "星星", servantName: "梅林", avatarPng: "YXZhdGFy", servantId: 150, variantKey: "150:1", warning: null,
};
const frame: SupportCapture = {
  captureId: "frame",
  rows: [
    { candidateId: "partial", masterName: "", servantName: "边缘", previewPng: "MA==", selectable: false },
    { candidateId: "first", masterName: "星空", servantName: "梅林", previewPng: "MQ==", selectable: true },
    { candidateId: "second", masterName: "星星", servantName: "梅林", previewPng: "Mg==", selectable: true },
    { candidateId: "unknown", masterName: "", servantName: "奥伯龙", previewPng: "Mw==", selectable: true },
  ],
};
const onFormationChange = vi.fn(async () => {});
const onUpdateActiveProject = vi.fn(async () => {});

function grid(active: Project = project, enabled = true) {
  const slots = active.slots.map(slot => ({
    ...slot, servant: slot.id === "slot-0" ? servants[1] : null, craftEssence: null,
  }));
  return <ContentGrid
    slots={slots} servants={servants} activeProject={active} pinSupportEnabled={enabled}
    craftEssences={[{ id: 1, name: "万华镜", category: "normal", rarity: 5 }]}
    onFormationChange={onFormationChange} onUpdateActiveProject={onUpdateActiveProject}
    onUpdateOwnedGrandSlot={vi.fn()} />;
}

const support = () => document.querySelector<HTMLElement>(".slot-card.is-support")!;
async function menu(name: string) {
  fireEvent.contextMenu(support());
  await userEvent.click(await screen.findByRole("menuitem", { name }));
}

const get = vi.fn<() => Promise<PinnedSupport | null>>();
const capture = vi.fn<() => Promise<SupportCapture>>();
const pin = vi.fn<() => Promise<PinnedSupport>>();
const preview = vi.fn<() => Promise<string>>();

beforeEach(() => {
  get.mockReset().mockResolvedValue(null);
  capture.mockReset().mockResolvedValue(frame);
  pin.mockReset().mockResolvedValue(pinned);
  preview.mockReset().mockResolvedValue(frame.rows[2].previewPng);
  onFormationChange.mockClear();
  onUpdateActiveProject.mockClear();
  vi.mocked(invoke).mockReset().mockImplementation(async cmd => {
    switch (cmd) {
      case "get_pinned_support": return get();
      case "get_pinned_support_preview": return preview();
      case "capture_support_candidates": return capture();
      case "pin_support_candidate": return pin();
      case "get_servant_portrait_path": return "art";
      default: return null;
    }
  });
});

describe("固定助战", () => {
  it("captures visible rows once from an empty slot and commits only the chosen row without editing the team", async () => {
    renderWithTheme(grid());
    await menu("固定助战");
    const dialog = within(await screen.findByRole("dialog", { name: "固定助战" }));
    const row = await dialog.findByRole("button", { name: /星星.*梅林/ });
    expect(row.querySelector("img")).toHaveAttribute("src", "data:image/png;base64,Mg==");
    expect(dialog.getByRole("button", { name: /完整滚入游戏画面/ })).toBeDisabled();
    expect(dialog.getByRole("button", { name: /未识别.*奥伯龙/ })).toBeEnabled();
    expect(capture).toHaveBeenCalledOnce();
    expect(vi.mocked(invoke).mock.calls.map(([cmd]) => cmd)).toEqual(expect.arrayContaining(["get_pinned_support", "capture_support_candidates"]));
    expect(vi.mocked(invoke).mock.calls.map(([cmd]) => cmd).filter(cmd => !cmd.startsWith("get_"))).toEqual(["capture_support_candidates"]);
    await userEvent.click(row);
    expect(invoke).toHaveBeenCalledWith("pin_support_candidate", { projectId: "p1", captureId: "frame", candidateId: "second" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(support()).toHaveTextContent("星星");
    expect(within(support()).getByRole("img", { name: "梅林" })).toHaveAttribute("src", "asset://art");
    expect(screen.queryByLabelText("编辑助战筛选设置")).toBeNull();
    expect(within(support()).queryByText("冠位")).toBeNull();
    expect(support().querySelector(".formation-card-details")).toBeNull();
    await userEvent.click(within(support()).getByRole("img"));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(preview).not.toHaveBeenCalled();
    await userEvent.click(within(support()).getByRole("button", { name: "查看原始截图" }));
    expect(invoke).toHaveBeenCalledWith("get_pinned_support_preview", { projectId: "p1" });
    expect(await screen.findByAltText("固定时选中的助战行")).toHaveAttribute("src", "data:image/png;base64,Mg==");
    expect(capture).toHaveBeenCalledOnce();
    await userEvent.click(screen.getByRole("button", { name: "关闭" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    await menu("解除固定");
    expect(invoke).toHaveBeenCalledWith("unpin_support", { projectId: "p1" });
    expect(await screen.findByText("助战")).toBeVisible();
    expect(screen.queryByRole("button", { name: "查看原始截图" })).toBeNull();
    expect(onFormationChange).not.toHaveBeenCalled();
    expect(onUpdateActiveProject).not.toHaveBeenCalled();
  });

  it("retains configured menu items while hiding pin actions from owned slots and other servers", async () => {
    const active = { ...project, supportServantId: 316 };
    const { rerender } = renderWithTheme(grid(active, false));
    fireEvent.contextMenu(screen.getByText("奥伯龙"));
    expect(await screen.findByRole("menuitem", { name: "删除" })).toBeVisible();
    expect(screen.queryByRole("menuitem", { name: "固定助战" })).toBeNull();
    expect(get).not.toHaveBeenCalled();
    await userEvent.keyboard("{Escape}");
    rerender(grid(active));
    fireEvent.contextMenu(screen.getByText("梅林"));
    expect(await screen.findByRole("menuitem", { name: "立绘设置" })).toBeVisible();
    expect(screen.queryByRole("menuitem", { name: "固定助战" })).toBeNull();
    await userEvent.keyboard("{Escape}");
    fireEvent.contextMenu(screen.getByText("奥伯龙"));
    for (const name of ["固定助战", "立绘设置", "删除"]) {
      expect(await screen.findByRole("menuitem", { name })).toBeVisible();
    }
  });

  it.each([true, false])("restores every ordinary or grand control after an unpin (grand %s)", async grand => {
    const active = {
      ...project, supportServantId: 316, supportGrandMode: grand, supportServantLevelMin: 90,
      supportNoblePhantasmLevelMin: 5, supportSkillLevelMins: [10, 8, 6],
      supportGrandCraftEssenceIdLists: [[1], [], []],
      slots: project.slots.map(s => s.type === "support" ? { ...s, craftEssenceIds: [1] } : s),
    } satisfies Project;
    pin.mockResolvedValue({ ...pinned, warning: "固定的是梅林，战斗仍按奥伯龙的指令执行，请检查技能和出卡。" });
    renderWithTheme(grid(active));
    await screen.findByRole("button", { name: "编辑助战筛选设置" });
    const details = support().querySelector(".formation-card-details")!.textContent;
    await menu("固定助战");
    await userEvent.click(await screen.findByRole("button", { name: /星星.*梅林/ }));
    const warning = await within(support()).findByRole("note", { name: "固定助战配置提醒" });
    expect(screen.queryByText(/仍按奥伯龙/)).toBeNull();
    expect(within(support()).getByRole("img", { name: "梅林" })).toBeVisible();
    act(() => warning.focus());
    expect(await screen.findByRole("tooltip")).toHaveTextContent("固定的是梅林，战斗仍按奥伯龙的指令执行，请检查技能和出卡。");
    expect(support().querySelector(".formation-card-details")).toBeNull();
    expect(within(support()).queryByText("奥伯龙")).toBeNull();
    await menu("解除固定");
    await waitFor(() => expect(support().querySelector(".formation-card-details")?.textContent).toEqual(details));
    expect(within(support()).getByText("奥伯龙")).toBeVisible();
    expect(screen.getByLabelText("持有技能 2 至少 8 级")).toBeVisible();
    expect(within(support()).getByLabelText(grand ? "关闭冠位模式" : "开启冠位模式")).toBeVisible();
    expect(onFormationChange).not.toHaveBeenCalled();
    expect(onUpdateActiveProject).not.toHaveBeenCalled();
  });

  it("keeps the previous pin until replacement succeeds and shows an unknown identity only inside the portrait", async () => {
    get.mockResolvedValue(pinned);
    capture.mockRejectedValueOnce("请进入助战选择页");
    pin.mockRejectedValueOnce("截图已失效").mockResolvedValueOnce({
      ...pinned, avatarPng: "Ymx1ZQ==", servantId: null, variantKey: null, masterName: "", servantName: "奥伯龙",
      warning: "无法确认是否与配置一致，请检查技能和出卡",
    });
    renderWithTheme(grid({ ...project, supportServantId: 316 }));
    await screen.findByText("固定助战");
    await menu("重新选择助战");
    expect(await screen.findByRole("alert")).toHaveTextContent("请进入助战选择页");
    await userEvent.click(screen.getByRole("button", { name: "重新截图" }));
    await userEvent.click(await screen.findByRole("button", { name: /未识别.*奥伯龙/ }));
    expect(await screen.findByRole("alert")).toHaveTextContent("截图已失效");
    expect(support()).toHaveTextContent("星星");
    await userEvent.click(screen.getByRole("button", { name: "重新截图" }));
    await userEvent.click(await screen.findByRole("button", { name: /未识别.*奥伯龙/ }));
    const unknown = await screen.findByText("从者身份未确认");
    expect(unknown.closest(".servant-portrait")).not.toBeNull();
    expect(support().querySelector(".pinned-support-names")?.children).toHaveLength(2);
    expect(support()).toHaveTextContent("未识别");
    expect(within(support()).queryByRole("img")).toBeNull();
    expect(screen.queryByText(/无法确认是否与配置一致/)).toBeNull();
    await userEvent.hover(unknown);
    expect((await screen.findByRole("tooltip")).textContent).toBe("无法确认是否与配置一致，请检查技能和出卡");
  });

  it("shows a keyboard hint for an unknown servant without configuration and retries only the saved image read", async () => {
    get.mockResolvedValue({ ...pinned, servantId: null, variantKey: null, warning: "无法确认是否与配置一致，请检查技能和出卡" });
    preview.mockRejectedValueOnce("原始截图读取失败");
    renderWithTheme(grid());
    const unknown = await screen.findByText("从者身份未确认");
    act(() => unknown.focus());
    expect((await screen.findByRole("tooltip")).textContent).toBe("无法确认是否与配置一致，请检查技能和出卡");
    await userEvent.click(within(support()).getByRole("button", { name: "查看原始截图" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("原始截图读取失败");
    await userEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(await screen.findByAltText("固定时选中的助战行")).toHaveAttribute("src", "data:image/png;base64,Mg==");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(preview).toHaveBeenCalledTimes(2);
    expect(capture).not.toHaveBeenCalled();
    expect(pin).not.toHaveBeenCalled();
    expect(unknown).toBeVisible();
  });

  it("releases the original request when closing before its screenshot arrives", async () => {
    get.mockResolvedValue(pinned);
    let finish!: (value: SupportCapture) => void;
    capture.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    renderWithTheme(grid());
    await screen.findByText("固定助战");
    await menu("重新选择助战");
    const request = vi.mocked(invoke).mock.calls.find(([cmd]) => cmd === "capture_support_candidates")![1];
    await userEvent.keyboard("{Escape}");
    expect(invoke).toHaveBeenCalledWith("discard_support_capture", request);
    await act(async () => finish(frame));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(support()).toHaveTextContent("星星");
    expect(pin).not.toHaveBeenCalled();
  });

  it("keeps pinning and owned slots available while waiting for the ordinary support configuration", async () => {
    let finish!: () => void;
    get.mockImplementationOnce(() => new Promise(resolve => { finish = () => resolve(null); }));
    renderWithTheme(grid({ ...project, supportServantId: 316, supportGrandMode: true }));
    const loading = within(support()).getByText("正在读取助战…");
    await userEvent.click(loading);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(within(support()).queryByText("奥伯龙")).toBeNull();
    expect(within(support()).queryByLabelText("关闭冠位模式")).toBeNull();
    expect(within(support()).queryByLabelText("冠位礼装设置")).toBeNull();
    fireEvent.contextMenu(support());
    expect(await screen.findByRole("menuitem", { name: "固定助战" })).toBeVisible();
    expect(screen.queryByRole("menuitem", { name: "删除" })).toBeNull();
    await userEvent.keyboard("{Escape}");
    fireEvent.contextMenu(screen.getByText("梅林"));
    expect(await screen.findByRole("menuitem", { name: "删除" })).toBeVisible();
    await userEvent.keyboard("{Escape}");
    await act(async () => finish());
    expect(within(support()).getByText("奥伯龙")).toBeVisible();
    expect(within(support()).getByLabelText("关闭冠位模式")).toBeEnabled();
    expect(within(support()).getAllByRole("button", { name: /选择冠位礼装/ })).toHaveLength(3);
    await userEvent.click(within(support()).getByRole("button", { name: "助战筛选设置" }));
    expect(await screen.findByRole("dialog", { name: "助战筛选设置" })).toBeVisible();
  });

  it("recovers a failed read, uses the screenshot for broken artwork and rechecks the configured identity", async () => {
    get.mockRejectedValueOnce("读取失败").mockResolvedValueOnce(pinned)
      .mockResolvedValueOnce({ ...pinned, warning: "战斗仍按奥伯龙的指令执行" });
    const { rerender } = renderWithTheme(grid());
    expect(await screen.findByText("固定状态未知")).toBeVisible();
    expect(within(support()).queryByRole("button", { name: "助战筛选设置" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "重新读取" }));
    await screen.findByText("固定助战");
    const image = within(support()).getByRole("img");
    await waitFor(() => expect(image).toHaveAttribute("src", "asset://art"));
    fireEvent.error(image);
    expect(image).toHaveAttribute("src", "data:image/png;base64,YXZhdGFy");
    rerender(grid({ ...project, supportServantId: 316, supportServantVariantKey: "316:1" }));
    const hint = await within(support()).findByRole("note", { name: "固定助战配置提醒" });
    act(() => hint.focus());
    expect(await screen.findByRole("tooltip")).toHaveTextContent("战斗仍按奥伯龙的指令执行");
    expect(support()).toHaveTextContent("星星");
    expect(onFormationChange).not.toHaveBeenCalled();
    expect(onUpdateActiveProject).not.toHaveBeenCalled();
  });

  it("ignores late project reads, follows the support slot when reordered, and restores after returning to CN", async () => {
    let finish!: (value: PinnedSupport | null) => void;
    get.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; })).mockResolvedValue(pinned);
    const { rerender } = renderWithTheme(grid());
    const next = { ...project, id: "p2", slots: [...project.slots] };
    rerender(grid(next));
    await screen.findByText("固定助战");
    await act(async () => finish({ ...pinned, masterName: "旧目标" }));
    expect(support()).toHaveTextContent("星星");
    [next.slots[2], next.slots[4]] = [next.slots[4], next.slots[2]];
    rerender(grid(next));
    expect(support()).toHaveTextContent("05固定助战");
    expect(document.querySelector(".slot-card:not(.is-support)")).toHaveTextContent("梅林");
    rerender(grid(next, false));
    expect(screen.queryByText("固定助战")).toBeNull();
    rerender(grid(next));
    await waitFor(() => expect(get).toHaveBeenCalledTimes(3));
    expect(support()).toHaveTextContent("星星");
  });
});
