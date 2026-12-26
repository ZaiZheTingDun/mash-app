import { invoke } from "@tauri-apps/api/core";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { renderWithTheme } from "../../../test/renderWithTheme";
import type { AutofillExclusion, AutofillPreview, AutofillSlot, PriorityMember } from "../../../types/bondAutofill";
import type { Project } from "../../../types/project";
import { createInitialProjectSlots } from "../../team/projectSlots";
import { BondAutofillDialog } from "../BondAutofillDialog";

const servants = ["甲", "乙", "丙", "丁"].map((name_cn, index) => ({
  id: index + 2, variantKey: `${index + 2}:1`, name_cn, name_en: "", name_jp: "",
  class: ["Saber", "Shielder", "Archer", "Caster"][index], rarity: 5,
}));
const project: Project = {
  id: "p1", name: "队伍", repeatMission: false, advancedMode: false, supportServantId: 2,
  apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
  slots: createInitialProjectSlots().map((slot, i) => ({ ...slot, servantId: [2, 3, 2][i] ?? null })),
};
const earning = { captured: 8, rank: 8, cap: 10, manual: false, state: "earning" } as const;
const excludedCaster = { servantId: 5, cost: 16 };
const first = { slotId: "slot-0", servantId: 2 };
const second = { slotId: "slot-1", servantId: 3 };
const base: AutofillPreview = {
  previewId: "initial", beforeCost: 32, afterCost: 60, cap: 100, before: 1_000_000, after: 2_100_000,
  priorityCount: 0, priorityBefore: 0, priorityAfter: 0,
  warnings: [], blockers: [], forms: [], tiers: [], rewardTiers: [],
  slots: project.slots.map(({ id, type }, i) => ({
    id, support: type === "support", servantId: [2, 3, 2, 4][i] ?? null, variant: null,
    priority: false, addedCe: i === 0, addedMember: i === 3, ceId: i === 0 ? 330 : null, mlb: i === 0,
    addedGrand: false, grandNotice: null,
    before: i === 0 ? 1_000_000 : 0, after: i === 0 ? 1_100_000 : i === 3 ? 1_000_000 : 0,
    bonuses: i === 0 ? [{ kind: "equipment", slot: 0, rate: 1000 }] : [], note: null,
    bond: i === 1 ? { ...earning, cap: null, state: "unknown" } : i === 0 || i === 3 ? earning : null,
  })),
};
function preview(changes: Partial<AutofillPreview>, slots: Record<number, Partial<AutofillSlot>> = {}): AutofillPreview {
  return { ...base, ...changes, slots: base.slots.map((slot, i) => ({ ...slot, ...slots[i] })) };
}
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const rows = () => within(screen.getByRole("table", { name: "补全预览" })).getAllByRole("row").slice(1);
const ready = () => waitFor(() => expect(button("应用补全")).toBeEnabled());

function setup(initial = base, entries: AutofillExclusion[] = [], records = ["latest", "older"]) {
  const user = userEvent.setup();
  const close = vi.fn();
  type Request = { captureId: string; confirmations: { priorityMembers?: PriorityMember[] } };
  const read = vi.fn<(args: Request) => Promise<AutofillPreview>>().mockResolvedValue(initial);
  const save = vi.fn(async () => {});
  const list = vi.fn(async () => entries);
  const sources = vi.fn(async () => records.map((id, i) => ({
    id, server: "CN", capturedAt: 1700000000000 - i * 86400000,
  })));
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === "list_team_autofill_sources") return sources();
    if (cmd === "list_team_autofill_exclusions") return list();
    if (cmd === "preview_team_autofill") return read(args as Request);
    if (cmd === "set_team_autofill_bond_rank") return save();
    if (cmd === "set_team_autofill_excluded") {
      await save();
      const { servantId, excluded } = args as { servantId: number; excluded: boolean };
      entries = entries.filter(row => row.servantId !== servantId);
      if (excluded) entries.push({ servantId, cost: 16 });
      return entries;
    }
    if (cmd === "apply_team_autofill") return project;
    return null;
  });
  const mount = () => renderWithTheme(<BondAutofillDialog project={project} server="CN" assetRevision={0}
    servants={servants} craftEssences={[{ id: 330, name: "午餐时光", rarity: 5, category: "manaExchange" }]}
    openCapture={vi.fn()} applied={vi.fn()} close={close} />);
  const { unmount } = mount();
  return { user, close, read, save, list, sources, reopen: async () => {
    await user.click(button("取消"));
    expect(close).toHaveBeenCalledOnce();
    unmount();
    mount();
    await ready();
  } };
}

describe("自动补全偏好", () => {
  it("only stars original owned members, retains them across captures, and clears them on close", async () => {
    const { user, read, reopen } = setup();
    await ready();
    const [own, unknown, support, added, empty] = rows();
    expect(within(own).getByText("新")).toBeVisible();
    expect(within(unknown).getByText("上限待定")).toBeVisible();
    expect(within(support).queryByRole("button")).toBeNull();
    expect(within(empty).queryByRole("button")).toBeNull();
    expect(within(added).queryByRole("button", { name: /优先/ })).toBeNull();
    expect(within(added).getByRole("button", { name: /牵绊加成 0%/ })).toBeVisible();
    const prioritized = { priorityCount: 1, priorityBefore: 1_000_000, priorityAfter: 1_100_000 };
    read.mockResolvedValueOnce(preview(prioritized, { 0: { priority: true } }));
    await user.click(button("甲优先"));
    expect(await screen.findByText("优先收益 · 1 人")).toBeVisible();
    expect(screen.getByText("1 → 1.1")).toBeVisible();
    expect(button("甲优先")).toHaveAttribute("aria-pressed", "true");
    expect(read).toHaveBeenLastCalledWith(expect.objectContaining({ confirmations: expect.objectContaining({ priorityMembers: [first] }) }));
    await user.click(button(/甲的牵绊加成/));
    const details = screen.getByRole("dialog", { name: "甲的牵绊加成" });
    expect(within(details).getByText("午餐时光").closest("li")).toHaveTextContent("+10%");
    await user.keyboard("{Escape}");
    const both = preview({ ...prioritized, priorityCount: 2 }, { 0: { priority: true }, 1: { priority: true } });
    read.mockResolvedValueOnce(both).mockResolvedValueOnce(both);
    await user.click(button("乙优先"));
    expect(await screen.findByText(/乙上限待定，个人收益暂计 0/)).toBeVisible();
    await user.click(screen.getByRole("combobox", { name: "游戏数据" }));
    await user.click(screen.getAllByRole("option")[1]);
    expect(await screen.findByText("优先收益 · 2 人")).toBeVisible();
    expect(read).toHaveBeenLastCalledWith(expect.objectContaining({
      captureId: "older", confirmations: expect.objectContaining({ priorityMembers: [first, second] }),
    }));
    await reopen();
    expect(button("甲优先")).toHaveAttribute("aria-pressed", "false");
    expect(read.mock.lastCall?.[0].confirmations.priorityMembers).toBeUndefined();
  });

  it("ignores a late result while toggling priority twice and applies only the latest plan", async () => {
    const { user, read } = setup();
    await ready();
    let finish!: (value: AutofillPreview) => void;
    read.mockReturnValueOnce(new Promise(resolve => { finish = resolve; })).mockResolvedValueOnce({ ...base, previewId: "latest" });
    await user.click(button("甲优先"));
    expect(button("应用补全")).toBeDisabled();
    expect(button("甲优先")).toHaveAttribute("aria-pressed", "true");
    await user.click(button("甲优先"));
    await ready();
    await act(async () => finish(preview({ previewId: "stale", priorityCount: 1 }, { 0: { priority: true } })));
    expect(screen.queryByText(/优先收益/)).toBeNull();
    await user.click(button("应用补全"));
    expect(invoke).toHaveBeenCalledWith("apply_team_autofill", { previewId: "latest" });
  });

  it("persists exclusions on cancel, supports undo, and recovers after a failed recalculation", async () => {
    const { user, read, save, reopen } = setup();
    await ready();
    const excluded = preview({}, { 3: { servantId: 5 } });
    save.mockRejectedValueOnce("写入失败");
    await user.click(button("排除丙"));
    expect(await screen.findByRole("alert")).toHaveTextContent("写入失败");
    expect(button("排除名单 0")).toBeEnabled();
    expect(read).toHaveBeenCalledOnce();
    read.mockRejectedValueOnce("重算失败").mockResolvedValueOnce(excluded);
    await user.click(button("排除丙"));
    expect(invoke).toHaveBeenCalledWith("set_team_autofill_excluded", { server: "CN", servantId: 4, excluded: true });
    expect(await screen.findByRole("alert")).toHaveTextContent("重算失败");
    expect(button("排除名单 1")).toBeEnabled();
    expect(button("应用补全")).toBeDisabled();
    expect(screen.getByText("已排除 · 丙")).toBeVisible();
    await user.click(button("重新计算"));
    await ready();
    expect(button("排除丁")).toBeVisible();
    expect(button("排除名单 1")).toBeEnabled();
    await user.click(button("撤销"));
    expect(invoke).toHaveBeenCalledWith("set_team_autofill_excluded", { server: "CN", servantId: 4, excluded: false });
    await ready();
    expect(button("排除丙")).toBeVisible();
    read.mockResolvedValue(excluded);
    await user.click(button("排除丙"));
    await reopen();
    expect(button("排除名单 1")).toBeVisible();
    expect(button("排除丁")).toBeVisible();
  });

  it("lists only exclusions without a search box and removes unavailable entries", async () => {
    const historical = { servantId: 999, cost: null };
    const { user, close, save } = setup(base, [historical, excludedCaster]);
    await ready();
    const trigger = button("排除名单 2");
    await user.click(trigger);
    expect(screen.getByText(/当前账号 · 国服/)).toBeVisible();
    const list = within(screen.getByRole("dialog", { name: "排除名单" }));
    expect(list.queryByText(/可排除/)).toBeNull();
    expect(list.queryByRole("button", { name: /^排除/ })).toBeNull();
    expect(list.queryByRole("searchbox")).toBeNull();
    expect(list.getByText(/术阶 · Cost 16/)).toBeVisible();
    expect(button("从排除名单移除丁")).toBeVisible();
    expect(list.getByText("从者 #999")).toBeVisible();
    save.mockRejectedValueOnce("保存失败");
    await user.click(button("从排除名单移除丁"));
    expect(await screen.findByRole("alert")).toHaveTextContent("保存失败");
    await user.click(button("从排除名单移除丁"));
    expect(list.queryByText("丁")).toBeNull();
    await user.click(button("从排除名单移除从者 #999"));
    expect(invoke).toHaveBeenCalledWith("set_team_autofill_excluded", { server: "CN", servantId: 999, excluded: false });
    expect(await list.findByText("暂无已排除的从者")).toBeVisible();
    await user.keyboard("{Escape}");
    expect(close).not.toHaveBeenCalled();
    await waitFor(() => expect(trigger).toHaveFocus());
    await user.keyboard("{Escape}");
    expect(close).toHaveBeenCalledOnce();
  });

  it("shows the last confirmed list on read errors and allows retry from the nested dialog", async () => {
    const { user, list, read } = setup(base, [excludedCaster]);
    await ready();
    list.mockRejectedValueOnce("名单读取失败");
    await user.click(button("重新计算"));
    await ready();
    await user.click(button("排除名单 1"));
    expect(screen.getByRole("alert")).toHaveTextContent("名单读取失败");
    expect(screen.getByRole("alert")).toHaveTextContent("上次读取的名单");
    expect(button("从排除名单移除丁")).toBeVisible();
    await user.click(button("重新读取"));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(list).toHaveBeenCalledTimes(3);
    expect(read).toHaveBeenCalledTimes(2);
    await user.click(button("完成"));
    await ready();
  });

  it("can undo after the sources refresh fails and retry without reopening the preview", async () => {
    const { user, sources, read } = setup();
    await ready();
    read.mockResolvedValueOnce(preview({}, { 3: { servantId: 5 } }));
    await user.click(button("排除丙"));
    await ready();
    sources.mockRejectedValueOnce("正在迁移抓包记录");
    await user.click(button("重新计算"));
    expect(await screen.findByRole("alert")).toHaveTextContent("正在迁移抓包记录");
    await user.click(button("撤销"));
    expect(await screen.findByText("已解除排除 · 丙")).toBeVisible();
    expect(button("排除名单 0")).toBeEnabled();
    expect(screen.queryByText("正在计算补全方案…")).toBeNull();
    expect(read).toHaveBeenCalledTimes(2);
    await user.click(button("重新计算"));
    await ready();
    expect(button("排除丙")).toBeEnabled();
    expect(read).toHaveBeenCalledTimes(3);
  });

  it("can read and remove exclusions even when there are no captures", async () => {
    const { user, read } = setup(base, [excludedCaster], []);
    await screen.findByText(/没有可用的国服/);
    expect(invoke).toHaveBeenCalledWith("list_team_autofill_exclusions", { server: "CN" });
    await user.click(button("排除名单 1"));
    expect(screen.getByText(/术阶 · Cost 16/)).toBeVisible();
    await user.click(button("从排除名单移除丁"));
    expect(await screen.findByText("暂无已排除的从者")).toBeVisible();
    await user.click(button("完成"));
    expect(button("排除名单 0")).toBeEnabled();
    expect(button("前往数据抓包")).toBeEnabled();
    expect(read).not.toHaveBeenCalled();
  });

  it("keeps the saved list available when the selected login has no cache", async () => {
    const { user, read } = setup(base, [excludedCaster]);
    read.mockRejectedValue("登录抓包缺少 cache");
    await screen.findByRole("alert");
    await user.click(button("排除名单 1"));
    expect(screen.queryByRole("alert")).toBeNull();
    await user.click(button("从排除名单移除丁"));
    expect(await screen.findByText("暂无已排除的从者")).toBeVisible();
    await user.click(button("完成"));
    expect(await screen.findByRole("alert")).toHaveTextContent("登录抓包缺少 cache");
    expect(button("排除名单 0")).toBeEnabled();
    expect(button("重新计算")).toBeEnabled();
  });

  it("ignores a stale exclusion list that returns after a successful write", async () => {
    const { user, list } = setup(base, [excludedCaster]);
    await ready();
    let finish!: (entries: AutofillExclusion[]) => void;
    list.mockReturnValueOnce(new Promise(resolve => { finish = resolve; }));
    await user.click(button("重新计算"));
    await ready();
    await user.click(button("排除名单 1"));
    await user.click(button("从排除名单移除丁"));
    await act(async () => finish([excludedCaster]));
    expect(await screen.findByText("暂无已排除的从者")).toBeVisible();
    expect(screen.queryByRole("button", { name: "从排除名单移除丁" })).toBeNull();
  });

  it("cancels drafts, retries and restores a saved rank after reopening, and handles a replaced recommendation", async () => {
    const { user, read, save, reopen } = setup();
    await ready();
    const trigger = button(/修改甲的牵绊等级/);
    await user.click(trigger);
    expect(screen.getByText("抓包等级 8 · 已开放至 10 级")).toBeVisible();
    await user.click(button("增加一级"));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(trigger).toHaveFocus());
    expect(save).not.toHaveBeenCalled();
    await user.click(trigger);
    const input = screen.getByRole("spinbutton", { name: "当前牵绊等级" });
    expect(input).toHaveValue(8);
    await user.clear(input);
    expect(button("保存并重算")).toBeDisabled();
    await user.type(input, "11");
    expect(screen.getByText(/高于抓包中的开放上限/)).toBeVisible();
    await user.click(button("减少一级"));
    save.mockRejectedValueOnce("无法保存修正");
    await user.click(button("保存并重算"));
    expect(await screen.findByRole("alert")).toHaveTextContent("无法保存修正");
    expect(input).toHaveValue(10);
    const capped = preview({}, { 0: { bond: { ...earning, rank: 10, manual: true, state: "capped" }, after: 0 } });
    read.mockResolvedValueOnce(capped).mockResolvedValueOnce(capped);
    await user.click(button("保存并重算"));
    expect(invoke).toHaveBeenCalledWith("set_team_autofill_bond_rank", { server: "CN", captureId: "latest", servantId: 2, rank: 10 });
    expect(await screen.findByText("已满")).toBeVisible();
    await waitFor(() => expect(trigger).toHaveFocus());
    await reopen();
    expect(button(/修改甲的牵绊等级/)).toHaveTextContent(/^牵绊 10\/10$/);
    expect(button(/修改甲的牵绊等级/)).toHaveAccessibleDescription("等级已修改");
    await user.click(button(/修改甲的牵绊等级/));
    await user.click(button("恢复抓包值"));
    expect(invoke).toHaveBeenCalledWith("set_team_autofill_bond_rank", { server: "CN", captureId: "latest", servantId: 2, rank: null });
    await ready();
    expect(button(/修改甲的牵绊等级/)).toHaveTextContent("牵绊 8/10");
    expect(button(/修改甲的牵绊等级/)).not.toHaveAccessibleDescription();
    await user.click(button(/修改丙的牵绊等级/));
    await user.click(button("增加一级"));
    read.mockResolvedValueOnce(preview({}, { 3: { servantId: 5 } }));
    await user.click(button("保存并重算"));
    expect(await screen.findByRole("button", { name: /修改丁的牵绊等级/ })).toBeVisible();
    expect(screen.queryByRole("button", { name: /修改丙的牵绊等级/ })).toBeNull();
    await waitFor(() => expect(button("排除名单 0")).toHaveFocus());
  });

  it("keeps form and equipment answers through a priority change and a preference save", async () => {
    const { user, read } = setup({
      ...base, forms: [{ member: 2, options: [{ variant: "2:1", cost: 12 }] }], tiers: ["slot-0"], rewardTiers: ["slot-1"],
    });
    await ready();
    for (const [label, option] of [["甲出战形态", "甲 · Cost 12"], ["第 1 位已有礼装档位", "满破"], ["第 2 位已有报酬提升礼装档位", "普通"]]) {
      await user.click(screen.getByRole("combobox", { name: label }));
      await user.click(screen.getByRole("option", { name: option }));
    }
    await user.click(button("甲优先"));
    await user.click(button("排除丙"));
    expect(read.mock.lastCall?.[0].confirmations).toEqual({
      forms: { 2: "2:1" }, tiers: { "slot-0": true }, rewardTiers: { "slot-1": false }, priorityMembers: [first],
    });
  });
});
