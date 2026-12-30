import { describe, expect, it } from "vitest";
import { invokeDevMock } from "../devMock";
import type { GrandClassDefinition, Project, ProjectCatalog } from "../types/project";
import type { CaptureHistoryState, PacketCaptureWorkspace } from "../types/packetCapture";
import type { Servant } from "../types/servant";

it("returns the browser preview's servant variant keys for search examples", async () => {
  for (const [query, key] of [["284", "284:1"], ["C呆", "284:1"], ["ml", "150:1"], ["maarin", "150:1"]]) {
    expect(await invokeDevMock("search_servants", { query })).toEqual([key]);
  }
});

it("uses the same catalog identities for searches and the preview's initial formation", async () => {
  const servants = await invokeDevMock<Servant[]>("get_servants");
  const [project] = await invokeDevMock<Project[]>("list_projects");
  for (const [id, name, query] of [
    [37, "诸葛孔明", "kongming"],
    [215, "斯卡哈·斯卡蒂", "sikasaha"],
    [16, "阿拉什", "大雄"],
    [258, "陈宫", "陈宫"],
  ] as const) {
    const key = `${id}:1`;
    const entry = servants.find(s => s.variantKey === key);
    expect(entry).toMatchObject({ id, name_cn: expect.stringContaining(name) });
    expect(await invokeDevMock("search_servants", { query })).toEqual([key]);
    expect(await invokeDevMock("search_servants", { query: String(id) })).toEqual([key]);
    if (id === 215) {
      expect(project).toMatchObject({ supportServantId: id, supportServantVariantKey: key });
    } else {
      expect(project.slots).toContainEqual(expect.objectContaining({ servantId: id, servantVariantKey: key }));
    }
  }
});

it.each(["lottery_draw", "friend_point_summon_automation"])(
  "restores the preview state of %s without repeating its start command", async task => {
    const read = () => invokeDevMock(`get_${task}_status`);
    expect(await read()).toEqual({ status: "idle" });
    await invokeDevMock(`start_${task}`);
    expect(await read()).toEqual({ status: "running" });
    await invokeDevMock(`stop_${task}`);
    expect(await read()).toEqual({ status: "idle" });
  },
);

it("reports the selected strategy when returning to CE enhancement in preview", async () => {
  const read = () => invokeDevMock("get_craft_essence_enhancement_automation_status");
  expect(await read()).toMatchObject({ status: "idle" });
  for (const mode of ["fast", "qpEfficient"]) {
    await invokeDevMock("start_craft_essence_enhancement_automation", { mode });
    expect(await read()).toEqual({ status: "running", mode });
    await invokeDevMock("stop_craft_essence_enhancement_automation");
    expect(await read()).toMatchObject({ status: "idle" });
  }
});

it("requires the desktop runtime for packet capture device operations", async () => {
  for (const command of ["install_capture_certificate", "configure_packet_capture", "setup_packet_capture", "start_packet_capture", "stop_packet_capture"]) {
    await expect(invokeDevMock(command)).rejects.toThrow("请在 Mash 桌面端连接设备后执行此操作");
  }
});

it("returns an empty packet capture index without a default record and rejects missing records", async () => {
  const workspace = await invokeDevMock<PacketCaptureWorkspace>("get_packet_capture_workspace");
  expect(workspace.history).toEqual({ revision: 0, records: [], defaultRecordId: null });
  expect(await invokeDevMock<CaptureHistoryState>("delete_packet_capture_record", { recordId: null })).toEqual(workspace.history);
  await expect(invokeDevMock("select_packet_capture_record", { recordId: "missing" })).rejects.toThrow("抓包记录不存在");
});

describe("invokeDevMock manual ADB connections", () => {
  it.each(["1e3", "0x15b3", "0", "65536"])("rejects invalid port %s", async (port) => {
    await expect(invokeDevMock("connect_adb_device", { host: "android.local", port }))
      .rejects.toThrow("请输入 1-65535 之间的端口号");
  });

  it.each(["http://android.local", "android.local:5555", "[android.local]", "2001:db8:::42"])(
    "rejects invalid host %s",
    async (host) => {
      await expect(invokeDevMock("connect_adb_device", { host, port: "5555" }))
        .rejects.toThrow("请输入设备的 IP 地址或主机名，端口号请单独填写");
    },
  );

  it.each([
    [" android.local ", " +05555 ", "android.local:5555"],
    ["2001:db8::42", "5555", "[2001:db8::42]:5555"],
    ["[fe80::1%en0]", "65535", "[fe80::1%en0]:65535"],
  ])("formats supported endpoint %s", async (host, port, serial) => {
    await expect(invokeDevMock("connect_adb_device", { host, port })).resolves.toBe(serial);
  });
});

describe("invokeDevMock project catalog", () => {
  it("only swaps active CE positions and preserves hidden equipment after a rejected drop", async () => {
    const { id: projectId, slots } = await invokeDevMock<Project>("create_project", { name: "冠位礼装交换" });
    const slotId = slots[0].id;
    const mutate = (change: unknown) => invokeDevMock<Project>("mutate_formation", { projectId, change });
    const grand = (change: unknown) => invokeDevMock<Project>("update_owned_grand_slot", { projectId, slotId, servantId: 2, change });
    const from = { slotId, position: "first" };
    const swap = (to: typeof from) => mutate({ type: "swapCraftEssences", from, to });
    try {
      await mutate({ type: "setServant", slotId, servantId: 2, servantVariantKey: "2:1" });
      await mutate({ type: "setCraftEssences", slotId, craftEssenceIds: [34] });
      await grand({ type: "mode", enabled: true });
      await grand({ type: "bondCraftEssence", craftEssenceId: 191 });
      await grand({ type: "grandCraftEssence", craftEssenceId: 2509 });
      await expect(swap({ slotId: slots[2].id, position: "first" })).rejects.toThrow("礼装位置");
      await expect(swap({ slotId, position: "second" })).rejects.toThrow("礼装位置");
      const swapped = await swap({ slotId, position: "third" });
      expect(swapped.slots[0]).toMatchObject({
        craftEssenceId: 2509, craftEssenceIds: [2509], craftEssenceMultiSelect: false,
        ownedGrandBondCraftEssenceId: 191, ownedGrandCraftEssenceId: 34,
      });
      await grand({ type: "mode", enabled: false });
      await expect(swap({ slotId, position: "third" })).rejects.toThrow("礼装位置");
      const restored = await grand({ type: "mode", enabled: true });
      expect(restored.slots).toEqual(swapped.slots);
    } finally {
      await invokeDevMock("delete_project", { id: projectId });
    }
  });

  it("saves equipment by slot through reorders and project patches", async () => {
    const project = await invokeDevMock<Project>("create_project", { name: "换位测试" });
    const projectId = project.id;
    const slotId = project.slots[0].id;
    const slotIds = project.slots.map((slot) => slot.id).reverse();
    await invokeDevMock("mutate_formation", { projectId, change: { type: "setCraftEssences", slotId, craftEssenceIds: [2509] } });
    await invokeDevMock("mutate_formation", { projectId, change: { type: "reorder", slotIds } });
    const saved = await invokeDevMock<Project>("patch_project", { projectId, patch: { name: "改名" } });
    expect(saved.slots[5]).toMatchObject({ id: slotId, craftEssenceId: 2509 });
    await invokeDevMock("delete_project", { id: projectId });
  });

  it("keeps the lantern choice on its member and drops it with the servant", async () => {
    const { id: projectId, slots } = await invokeDevMock<Project>("create_project", { name: "梦火" });
    const slotId = slots[0].id;
    const change = (change: unknown) => invokeDevMock<Project>("mutate_formation", { projectId, change });
    try {
      await change({ type: "setServant", slotId, servantId: 2, servantVariantKey: "2:1" });
      const saved = await change({ type: "setBondLimitTarget", slotId, servantId: 2, target: 14 });
      expect(saved.slots[0].bondLimitTarget).toBe(14);
      await expect(change({ type: "setBondLimitTarget", slotId, servantId: 37, target: 14 })).rejects.toThrow();
      const replaced = await change({ type: "setServant", slotId, servantId: 37, servantVariantKey: "37:1" });
      expect(replaced.slots[0].bondLimitTarget).toBeNull();
    } finally {
      await invokeDevMock("delete_project", { id: projectId });
    }
  });

  it("consumes an empty owned slot preset on manual selection", async () => {
    const { id: projectId, slots } = await invokeDevMock<Project>("create_project", { name: "预设" });
    const change = (change: unknown) => invokeDevMock<Project>("mutate_formation", { projectId, change });
    const slotId = slots[0].id;
    const preset = { type: "setEmptyGrandMode", slotId, mode: "grand" };
    try {
      await expect(change({ ...preset, slotId: slots[2].id })).rejects.toThrow();
      expect((await change(preset)).slots[0].emptyGrandMode).toBe("grand");
      const selected = await change({ type: "setServant", slotId, servantId: 2, servantVariantKey: null });
      expect(selected.slots[0].ownedGrandMode).toBe(true);
      expect(selected.slots[0].emptyGrandMode).toBeUndefined();
      await expect(change(preset)).rejects.toThrow();
    } finally {
      await invokeDevMock("delete_project", { id: projectId });
    }
  });

  it("moves same-name owned and borrowed members with their commands and clears only the deleted member", async () => {
    const { id: projectId, slots } = await invokeDevMock<Project>("create_project", { name: "同名助战" });
    const owned = slots[0].id;
    const support = slots[2].id;
    const change = (change: unknown) => invokeDevMock<Project>("mutate_formation", { projectId, change });
    const remove = (slotId: string) => invokeDevMock<{ project: Project }>("delete_slot_servant", { projectId, slotId });
    try {
      for (const slotId of [owned, support]) {
        await change({ type: "setServant", slotId, servantId: 2, servantVariantKey: "2:1" });
        await change({ type: "setCraftEssences", slotId, craftEssenceIds: slotId === support ? [2509, 34] : [1001] });
      }
      await change({ type: "setMlbRequired", slotId: support, required: false });
      await invokeDevMock("update_owned_grand_slot", {
        projectId, slotId: owned, servantId: 2, change: { type: "mode", enabled: true },
      });
      await invokeDevMock("patch_project", {
        projectId, patch: {
          grandServants: [{ slotIndex: 0 }],
          supportGrandMode: true, supportServantLevelMin: 100,
          supportGrandCraftEssenceIds: [null, 191, null],
          supportGrandCraftEssenceIdLists: [[], [191], []], supportGrandBondCeMode: "bond",
        },
      });
      await invokeDevMock("save_battle_scenes", {
        projectId, scenes: [{ id: "wave", turns: [{ id: "turn", attackPriority: [], preparationActions: [
          { type: "servant", id: "skill", servant: "servant_1", skill: "skill_1", target: "servant_3" },
        ] }] }],
      });
      await invokeDevMock("save_advanced_battle_scenes", {
        projectId, scenes: [{ id: "grand", rules: [], turns: [{ id: "turn", actions: [],
          grandCardStrategy: { customRules: [{ id: "rule", slots: [
            { memberId: support, servantId: 2, slotIndex: 2, isSupport: true, kind: "command", color: "arts" },
          ] }] },
        }] }],
      });
      const ids = slots.map(slot => slot.id);
      [ids[2], ids[0]] = [ids[0], ids[2]];
      const moved = await change({ type: "reorder", slotIds: ids });
      expect(moved.grandServants).toMatchObject([{ memberId: owned, slotIndex: 2, isSupport: false }]);
      expect(await invokeDevMock("load_battle_scenes", { projectId })).toMatchObject([{ turns: [{
        preparationActions: [{ servant: "servant_3", servantMemberId: owned, target: "servant_1", targetMemberId: support }],
      }] }]);
      expect(await invokeDevMock("load_advanced_battle_scenes", { projectId })).toMatchObject([{ turns: [{
        grandCardStrategy: { customRules: [{ slots: [{ memberId: support, slotIndex: 0, isSupport: true }] }] },
      }] }]);

      const { project } = await remove(support);
      expect(project).toMatchObject({
        supportServantId: null, supportServantLevelMin: null, supportGrandMode: false,
        supportGrandCraftEssenceIdLists: [[], [], []], supportGrandBondCeMode: "any",
      });
      expect(project.slots[0]).toMatchObject({
        craftEssenceId: null, craftEssenceIds: [], craftEssenceMultiSelect: false, craftEssenceMlbRequired: true,
      });
      expect(await invokeDevMock("load_battle_scenes", { projectId })).toMatchObject([{ turns: [{
        preparationActions: [{ servantId: 2, targetMemberId: support, targetServantId: null }],
      }] }]);
      expect(await invokeDevMock("load_advanced_battle_scenes", { projectId })).toMatchObject([{ turns: [{
        grandCardStrategy: { customRules: [{ slots: [{ memberId: support, slotIndex: 0, servantId: null }] }] },
      }] }]);
      expect(project.slots[2]).toMatchObject({ servantId: 2, craftEssenceId: 1001, ownedGrandMode: true });
      expect((await remove(owned)).project.slots[2]).toMatchObject({
        servantId: null, craftEssenceId: null, craftEssenceIds: [], ownedGrandMode: false,
      });
    } finally {
      await invokeDevMock("delete_project", { id: projectId });
    }
  });

  it("keeps all recovery positions across selection changes and duplication", async () => {
    const { id } = await invokeDevMock<Project>("create_project", { name: "道具排序" });
    const apRecoveryOrder = ["bronze", "gold", "copper", "rainbow", "silver"];
    await invokeDevMock("patch_project", { projectId: id, patch: { apRecoveryOrder } });
    await invokeDevMock("patch_project", { projectId: id, patch: { apRecoveryItems: ["gold"] } });
    const copy = await invokeDevMock<Project>("duplicate_project", { sourceId: id, name: "副本" });
    try {
      expect(copy).toMatchObject({ apRecoveryOrder, apRecoveryItems: ["gold"] });
      const saved = await invokeDevMock<Project[]>("list_projects");
      expect(saved.find(item => item.id === id)?.apRecoveryOrder).toEqual(apRecoveryOrder);
    } finally {
      await invokeDevMock("delete_project", { id: copy.id });
      await invokeDevMock("delete_project", { id });
    }
  });

  it("keeps recent battle history while hidden and removes deleted teams", async () => {
    const { id } = await invokeDevMock<Project>("create_project", { name: "最近出战" });
    const copy = await invokeDevMock<Project>("duplicate_project", { sourceId: id, name: "副本" });
    await invokeDevMock("patch_project", { projectId: copy.id, patch: { name: "改名" } });
    await invokeDevMock("set_active_project_id", { activeProjectId: copy.id });
    await invokeDevMock("ensure_default_project");
    const read = () => invokeDevMock("get_recent_battle_projects", { availableProjectIds: [id, copy.id] });
    expect(await read()).toEqual({ limit: 5, projectIds: [] });
    await invokeDevMock("set_recent_battle_project_limit", { limit: 0 });
    const runId = await invokeDevMock<string>("start_automation", { projectId: id, overrides: {} });
    expect(await read()).toEqual({ limit: 0, projectIds: [] });
    await invokeDevMock("set_recent_battle_project_limit", { limit: 5 });
    expect(await read()).toEqual({ limit: 5, projectIds: [id] });
    await invokeDevMock("set_automation_run_paused", { kind: "battle", runId, paused: true });
    const paused = await invokeDevMock("get_automation_status");
    await expect(invokeDevMock("start_interlude_automation", { projectId: copy.id, workflow: { mode: "all" } }))
      .rejects.toBe("战斗自动化正在运行中，请先停止");
    expect(await invokeDevMock("get_automation_status")).toEqual(paused);
    expect(await read()).toEqual({ limit: 5, projectIds: [id] });
    await invokeDevMock("stop_automation");
    await invokeDevMock("delete_project", { id });
    await invokeDevMock("delete_project", { id: copy.id });
    expect(await read()).toEqual({ limit: 5, projectIds: [] });
  });

  it("supports the complete project grouping workflow", async () => {
    const initialProjects = await invokeDevMock<Project[]>("list_projects");
    const initialProjectId = initialProjects[0].id;
    let catalog = await invokeDevMock<ProjectCatalog>("get_project_catalog");
    expect(catalog.ungroupedProjectIds).toContain(initialProjectId);

    catalog = await invokeDevMock<ProjectCatalog>("create_project_group", { name: "周回" });
    const groupId = catalog.groups[0].id;
    catalog = await invokeDevMock<ProjectCatalog>("create_project_group", { name: "高难" });
    const challengeGroupId = catalog.groups.find((group) => group.name === "高难")!.id;
    catalog = await invokeDevMock<ProjectCatalog>("reorder_project_groups", {
      groupIds: [challengeGroupId, groupId],
    });
    expect(catalog.groups.map((group) => group.id)).toEqual([challengeGroupId, groupId]);

    catalog = await invokeDevMock<ProjectCatalog>("move_project_to_group", {
      projectId: initialProjectId,
      groupId,
    });
    expect(catalog.groups.find((group) => group.id === groupId)?.projectIds).toEqual([
      initialProjectId,
    ]);

    const created = await invokeDevMock<Project>("create_project", {
      name: "模拟周回队伍",
      groupId,
    });
    const duplicated = await invokeDevMock<Project>("duplicate_project", {
      sourceId: created.id,
      name: "模拟周回队伍副本",
    });
    catalog = await invokeDevMock<ProjectCatalog>("get_project_catalog");
    expect(catalog.groups.find((group) => group.id === groupId)?.projectIds).toEqual([
      initialProjectId,
      created.id,
      duplicated.id,
    ]);

    catalog = await invokeDevMock<ProjectCatalog>("reorder_projects_in_group", {
      groupId,
      projectIds: [duplicated.id, created.id, initialProjectId],
    });
    expect(catalog.groups.find((group) => group.id === groupId)?.projectIds).toEqual([
      duplicated.id,
      created.id,
      initialProjectId,
    ]);

    catalog = await invokeDevMock<ProjectCatalog>("rename_project_group", {
      groupId,
      name: "活动周回",
    });
    expect(catalog.groups.find((group) => group.id === groupId)?.name).toBe("活动周回");

    await invokeDevMock<ProjectCatalog>("delete_project_group", {
      groupId: challengeGroupId,
    });
    catalog = await invokeDevMock<ProjectCatalog>("delete_project_group", { groupId });
    expect(catalog.groups).toEqual([]);
    expect(catalog.ungroupedProjectIds).toEqual(
      expect.arrayContaining([initialProjectId, created.id, duplicated.id]),
    );

    await invokeDevMock("delete_project", { id: created.id });
    await invokeDevMock("delete_project", { id: duplicated.id });
    catalog = await invokeDevMock<ProjectCatalog>("get_project_catalog");
    expect(catalog.ungroupedProjectIds).not.toContain(created.id);
    expect(catalog.ungroupedProjectIds).not.toContain(duplicated.id);
  });

  it.each([
    { id: "archer", label: "弓阶冠位", servantClass: "Archer" },
    { id: "caster", label: "术阶冠位", servantClass: "Caster" },
  ])("offers $servantClass and keeps the selected class when creating and listing a project", async (definition) => {
    const definitions = await invokeDevMock<GrandClassDefinition[]>("get_grand_class_definitions");
    expect(definitions).toContainEqual(expect.objectContaining(definition));

    const grandProject = { name: definition.label, advancedMode: true, grandClass: definition.id };
    const created = await invokeDevMock<Project>("create_project", grandProject);
    try {
      expect(created).toMatchObject(grandProject);
      const projects = await invokeDevMock<Project[]>("list_projects");
      expect(projects.find(({ id }) => id === created.id)).toMatchObject(grandProject);
    } finally {
      await invokeDevMock("delete_project", { id: created.id });
    }
  });
});
