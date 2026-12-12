import { describe, expect, it } from "vitest";
import { invokeDevMock } from "../devMock";
import type { GrandClassDefinition, Project, ProjectCatalog } from "../types/project";
import type { CaptureHistoryState, PacketCaptureWorkspace } from "../types/packetCapture";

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
  it("keeps recent battle history while hidden and removes deleted teams", async () => {
    const { id } = await invokeDevMock<Project>("create_project", { name: "最近出战" });
    const copy = await invokeDevMock<Project>("duplicate_project", { sourceId: id, name: "副本" });
    await invokeDevMock("update_project", { project: { ...copy, name: "改名" } });
    await invokeDevMock("set_active_project_id", { activeProjectId: copy.id });
    await invokeDevMock("ensure_default_project");
    const read = () => invokeDevMock("get_recent_battle_projects", { availableProjectIds: [id, copy.id] });
    expect(await read()).toEqual({ limit: 5, projectIds: [] });
    await invokeDevMock("set_recent_battle_project_limit", { limit: 0 });
    await invokeDevMock("start_automation", { config: { projectId: id } });
    expect(await read()).toEqual({ limit: 0, projectIds: [] });
    await invokeDevMock("set_recent_battle_project_limit", { limit: 5 });
    expect(await read()).toEqual({ limit: 5, projectIds: [id] });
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
