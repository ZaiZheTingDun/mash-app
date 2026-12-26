import { act, renderHook, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { expect, it, vi } from "vitest";
import { editPreviewProject } from "../../../projectDevMock";
import type { Project } from "../../../types/project";
import { createInitialProjectSlots } from "../../team/projectSlots";
import { useProjects } from "../useProjects";

const ownedSwap = {
  type: "swapCraftEssences",
  from: { slotId: "slot-0", position: "first" },
  to: { slotId: "slot-1", position: "third" },
} as const;
const supportSwap = {
  type: "swapCraftEssences",
  from: { slotId: "slot-2", position: "first" },
  to: { slotId: "slot-2", position: "third" },
} as const;

async function setup() {
  const slots = createInitialProjectSlots();
  Object.assign(slots[0], { servantId: 1, craftEssenceId: 34, craftEssenceIds: [34], ownedCraftEssenceMlb: true });
  Object.assign(slots[1], { servantId: 2, ownedGrandMode: true, ownedGrandCraftEssenceId: 191, ownedGrandCraftEssenceMlb: false });
  const projects: Project[] = [
    { id: "a", name: "甲", slots, supportGrandMode: true,
      apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
      supportGrandCraftEssenceIds: [34, null, 191],
      supportGrandCraftEssenceIdLists: [[34, 2509], [], [191]],
      supportGrandCraftEssenceMlbRequired: [false, true, true] },
    { id: "b", name: "乙", slots: createInitialProjectSlots(),
      apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"] },
  ];
  const store = { projects, battleScenesByProject: new Map(), advancedBattleScenesByProject: new Map(), bondCeId: () => undefined };
  const mutate = vi.fn(async (args: Record<string, unknown>) => editPreviewProject("mutate_formation", args, store));
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === "list_projects") return structuredClone(projects);
    if (command === "get_active_project_id") return "a";
    if (command === "mutate_formation") return mutate(args as Record<string, unknown>);
    return null;
  });
  const { result } = renderHook(() => useProjects(true));
  await waitFor(() => expect(result.current.activeProject?.id).toBe("a"));
  return { result, mutate };
}

it("queues a second edit behind a delayed swap and applies both to the original team", async () => {
  const { result, mutate } = await setup();
  let release!: () => void;
  const delayed = new Promise<void>(resolve => { release = resolve; });
  const save = mutate.getMockImplementation()!;
  mutate.mockImplementationOnce(async args => {
    const saved = await save(args);
    await delayed;
    return saved;
  });
  const swap = result.current.handleFormationChange(ownedSwap);
  const clear = result.current.handleFormationChange({ type: "setCraftEssences", slotId: "slot-0", craftEssenceIds: [] });
  act(() => result.current.projectProps.onProjectSelect("b"));
  await result.current.projectProps.beforeShare("b");
  expect(mutate).toHaveBeenCalledExactlyOnceWith({ projectId: "a", change: ownedSwap });
  await act(async () => {
    release();
    await Promise.all([swap, clear, result.current.projectProps.beforeShare("a")]);
  });
  expect(result.current.activeProject).toMatchObject({ id: "b", slots: createInitialProjectSlots() });
  act(() => result.current.projectProps.onProjectSelect("a"));
  expect(result.current.activeProject?.slots[0].craftEssenceIds).toEqual([]);
  expect(result.current.activeProject?.slots[1]).toMatchObject({ ownedGrandCraftEssenceId: 34, ownedGrandCraftEssenceMlb: true });
});

it.each([
  { swap: ownedSwap, fields: ["setCraftEssences:slot-0", "owned-grand:slot-1:grandCraftEssence"] },
  { swap: supportSwap, fields: ["supportGrandCraftEssenceIds", "supportGrandCraftEssenceIdLists", "supportGrandCraftEssenceMlbRequired"] },
])("retries every affected field and allows sharing after a failed $swap.from.slotId swap", async ({ swap, fields }) => {
  const { result, mutate } = await setup();
  const initial = structuredClone(result.current.activeProject);
  mutate.mockRejectedValueOnce(new Error("保存失败"));
  await expect(result.current.handleFormationChange(swap)).rejects.toThrow("保存失败");
  await expect(result.current.projectProps.beforeShare("a")).rejects.toThrow("保存失败");
  for (const field of fields) expect(result.current.needsProjectFieldRetry("a", field)).toBe(true);
  expect(result.current.activeProject).toEqual(initial);
  await act(async () => {
    await result.current.handleFormationChange({ type: "swapCraftEssences", from: swap.to, to: swap.from });
  });
  await expect(result.current.projectProps.beforeShare("a")).resolves.toBeUndefined();
  for (const field of fields) expect(result.current.needsProjectFieldRetry("a", field)).toBe(false);
  if (swap === supportSwap) {
    expect(result.current.activeProject).toMatchObject({
      supportGrandCraftEssenceIds: [191, null, 34],
      supportGrandCraftEssenceIdLists: [[191], [], [34, 2509]],
      supportGrandCraftEssenceMlbRequired: [true, true, false],
    });
  } else {
    expect(result.current.activeProject?.slots[0]).toMatchObject({ craftEssenceId: 191, craftEssenceIds: [191], ownedCraftEssenceMlb: false });
    expect(result.current.activeProject?.slots[1]).toMatchObject({ ownedGrandCraftEssenceId: 34, ownedGrandCraftEssenceMlb: true });
  }
});
