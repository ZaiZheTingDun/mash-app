import { describe, it, expect, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { ComponentProps } from "react";
import { act, fireEvent, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { ProjectBar } from "../ProjectBar";
import {
  projectCatalogDropAction,
  projectDragId,
  projectGroupDragId,
  reorderProjectCatalogIds,
} from "../projectCatalogOrder";
import type { Project } from "../../../types/project";
import type { GrandClassDefinition } from "../../../types/project";
import { createInitialProjectSlots } from "../../team/projectSlots";

function makeProject(id: string, name: string): Project {
  return {
    apRecoveryOrder: ["gold", "silver", "bronze", "copper", "rainbow"],
    id,
    name,
    advancedMode: false,
    supportServantId: null,
    slots: createInitialProjectSlots(),
    repeatMission: false,
  };
}

describe("ProjectBar", () => {
  const definitions: GrandClassDefinition[] = [
    { id: "saber", label: "剑阶冠位", servantClass: "Saber", roles: [], cardPriorityEnabled: true, autoOrderChangeRoles: [], validationMessage: "" },
    { id: "lancer", label: "枪阶冠位", servantClass: "Lancer", roles: [], cardPriorityEnabled: false, autoOrderChangeRoles: [], validationMessage: "" },
    { id: "rider", label: "骑阶冠位", servantClass: "Rider", roles: [], cardPriorityEnabled: false, autoOrderChangeRoles: [], validationMessage: "" },
    { id: "caster", label: "术阶冠位", servantClass: "Caster", roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }], cardPriorityEnabled: false, autoOrderChangeRoles: ["main"], validationMessage: "术阶戴冠战需要选择主冠位，副冠位可选" },
    { id: "assassin", label: "杀阶冠位", servantClass: "Assassin", roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }], cardPriorityEnabled: false, autoOrderChangeRoles: ["main"], validationMessage: "杀阶戴冠战需要选择主冠位，副冠位可选" },
    { id: "archer", label: "弓阶冠位", servantClass: "Archer", roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }], cardPriorityEnabled: false, autoOrderChangeRoles: ["main"], validationMessage: "弓阶戴冠战需要选择主冠位，副冠位可选" },
    { id: "berserker", label: "狂阶冠位", servantClass: "Berserker", roles: [], cardPriorityEnabled: true, autoOrderChangeRoles: [], validationMessage: "" },
    { id: "extra1Fire", label: "Extra1 · 火", servantClass: "Extra1", selectionGroup: "extra1", selectionGroupLabel: "额外职阶 Ⅰ 冠位", selectionOptionLabel: "火", roles: [], cardPriorityEnabled: false, autoOrderChangeRoles: [], validationMessage: "" },
    { id: "extra1Earth", label: "Extra1 · 地", servantClass: "Extra1", selectionGroup: "extra1", selectionGroupLabel: "额外职阶 Ⅰ 冠位", selectionOptionLabel: "地", roles: [], cardPriorityEnabled: false, autoOrderChangeRoles: [], validationMessage: "" },
    { id: "extra2Wind", label: "Extra2 · 风", servantClass: "Extra2", selectionGroup: "extra2", selectionGroupLabel: "额外职阶 Ⅱ 冠位", selectionOptionLabel: "风", roles: [], cardPriorityEnabled: false, autoOrderChangeRoles: [], validationMessage: "" },
    { id: "extra2Water", label: "Extra2 · 水", servantClass: "Extra2", selectionGroup: "extra2", selectionGroupLabel: "额外职阶 Ⅱ 冠位", selectionOptionLabel: "水", roles: [], cardPriorityEnabled: false, autoOrderChangeRoles: [], validationMessage: "" },
  ];
  function renderProjectBar(overrides?: Partial<ComponentProps<typeof ProjectBar>>) {
    const props: ComponentProps<typeof ProjectBar> = {
      projects: [makeProject("p1", "项目甲")],
      projectCatalog: {
        schemaVersion: 1,
        groups: [],
        ungroupedProjectIds: ["p1"],
      },
      grandClassDefinitions: definitions,
      activeProjectId: "p1",
      onProjectSelect: vi.fn(),
      onCreateProject: vi.fn(),
      onRenameProject: vi.fn(),
      onDuplicateProject: vi.fn(),
      onDeleteProject: vi.fn(),
      onCreateProjectGroup: vi.fn(async () => {}),
      onRenameProjectGroup: vi.fn(async () => {}),
      onDeleteProjectGroup: vi.fn(async () => {}),
      onMoveProjectToGroup: vi.fn(async () => {}),
      onReorderProjectGroups: vi.fn(async () => {}),
      onReorderProjectsInGroup: vi.fn(async () => {}),
      onOpenProjectSettings: vi.fn(),
      ...overrides,
    };
    return {
      ...renderWithTheme(<ProjectBar {...props} />),
      props,
    };
  }

  it("refreshes recent shortcuts on open, with the current name and selection", async () => {
    const user = userEvent.setup();
    const projects = [makeProject("p1", "项目甲"), makeProject("p2", "项目乙")];
    const { props, rerender } = renderProjectBar({ projects });
    vi.mocked(invoke).mockResolvedValueOnce({ limit: 5, projectIds: ["p2", "p1"] });
    await user.click(screen.getByRole("button", { name: /项目甲/ }));
    const recent = await screen.findByRole("group", { name: "最近使用" });
    expect(screen.getAllByRole("group")[0]).toBe(recent);
    expect(within(recent).getByRole("button", { name: /项目甲/ })).toHaveAttribute("aria-current", "true");
    const toggle = within(recent).getByRole("button", { name: /最近使用/ });
    await user.click(toggle);
    expect(within(recent).queryByText("项目乙")).toBeNull();
    await user.click(toggle);
    await user.click(within(recent).getByText("项目乙"));
    expect(props.onProjectSelect).toHaveBeenCalledWith("p2");
    expect(screen.queryByRole("textbox", { name: "搜索队伍" })).toBeNull();

    rerender(<ProjectBar {...props} activeProjectId="p2" projects={[projects[0], makeProject("p2", "改名乙")]} />);
    vi.mocked(invoke).mockResolvedValueOnce({ limit: 1, projectIds: ["p2"] });
    await user.click(screen.getByRole("button", { name: /改名乙/ }));
    const refreshed = await screen.findByRole("group", { name: "最近使用" });
    expect(within(refreshed).queryByText("项目甲")).toBeNull();
    expect(within(refreshed).getByRole("button", { name: /改名乙/ })).toHaveAttribute("aria-current", "true");
  });

  it("keeps recent shortcuts out of search, manual order and group management", async () => {
    const user = userEvent.setup();
    renderProjectBar({
      projects: [makeProject("p1", "项目甲"), makeProject("p2", "项目乙")],
      projectCatalog: { schemaVersion: 1, groups: [], ungroupedProjectIds: ["p2", "p1"] },
    });
    vi.mocked(invoke).mockResolvedValueOnce({ limit: 5, projectIds: ["p1", "p2"] });
    await user.click(screen.getByRole("button", { name: /项目甲/ }));
    const recent = await screen.findByRole("group", { name: "最近使用" });
    const names = (group: HTMLElement) => within(group).getAllByText(/项目[甲乙]/).map((el) => el.textContent);
    expect(names(recent)).toEqual(["项目甲", "项目乙"]);
    expect(names(screen.getByRole("group", { name: "未分组" }))).toEqual(["项目乙", "项目甲"]);
    const search = screen.getByRole("textbox", { name: "搜索队伍" });
    await user.type(search, "乙");
    expect(screen.queryByText("最近使用")).toBeNull();
    expect(screen.getAllByText("项目乙")).toHaveLength(1);
    await user.clear(search);
    expect(screen.getByText("最近使用")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /管理所有队伍/ }));
    const dialog = await screen.findByRole("dialog", { name: "管理所有队伍" });
    expect(within(dialog).queryByText("最近使用")).toBeNull();
    expect(names(dialog)).toEqual(["项目乙", "项目甲"]);
  });

  it("ignores the previous opening's late history after reopening the same picker", async () => {
    const user = userEvent.setup();
    renderProjectBar({ projects: [makeProject("p1", "项目甲"), makeProject("p2", "项目乙")] });
    const trigger = screen.getByRole("button", { name: /项目甲/ });
    let resolve!: (value: unknown) => void;
    vi.mocked(invoke).mockReturnValueOnce(new Promise((done) => { resolve = done; }));
    await user.click(trigger);
    await user.keyboard("{Escape}");
    vi.mocked(invoke).mockResolvedValueOnce({ limit: 1, projectIds: ["p2"] });
    await user.click(trigger);
    expect(await screen.findByRole("group", { name: "最近使用" })).toHaveTextContent("项目乙");
    await act(async () => resolve({ limit: 1, projectIds: ["p1"] }));
    const recent = screen.getByRole("group", { name: "最近使用" });
    expect(recent).toHaveTextContent("项目乙");
    expect(recent).not.toHaveTextContent("项目甲");
  });

  it("ignores a delayed response from a closed profile and keeps the picker usable on read failure", async () => {
    const user = userEvent.setup();
    const first = renderProjectBar();
    let resolve!: (value: unknown) => void;
    vi.mocked(invoke).mockReturnValueOnce(new Promise((done) => { resolve = done; }));
    await user.click(screen.getByRole("button", { name: /项目甲/ }));
    first.unmount();
    const { props } = renderProjectBar({ projects: [makeProject("p1", "账号乙")] });
    vi.mocked(invoke).mockResolvedValueOnce({ limit: 5, projectIds: [] });
    await user.click(screen.getByRole("button", { name: /账号乙/ }));
    await act(async () => resolve({ limit: 5, projectIds: ["p1"] }));
    expect(screen.queryByText("最近使用")).toBeNull();
    await user.keyboard("{Escape}");
    vi.mocked(invoke).mockRejectedValueOnce(new Error("读取失败"));
    await user.click(screen.getByRole("button", { name: /账号乙/ }));
    expect(screen.queryByText("最近使用")).toBeNull();
    await user.click(screen.getByText("账号乙"));
    expect(props.onProjectSelect).toHaveBeenCalledWith("p1");
  });

  it("renders the active project name in the trigger pill", () => {
    const projects = [makeProject("p1", "项目甲"), makeProject("p2", "项目乙")];
    renderProjectBar({ projects, activeProjectId: "p2" });

    // Trigger label wraps the active project name with the ribbon
    // chrome (`～ … ～`); a substring match is enough.
    expect(screen.getByRole("button", { name: /项目乙/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /项目甲/ })).not.toBeInTheDocument();
  });

  it("falls back to '选择队伍' when no project is active", () => {
    renderProjectBar({ projects: [], activeProjectId: null });

    expect(screen.getByRole("button", { name: /选择队伍/ })).toBeInTheDocument();
  });

  it("lists projects inside the ungrouped section when the selector opens", async () => {
    const user = userEvent.setup();
    const projects = [makeProject("p1", "项目甲"), makeProject("p2", "项目乙")];
    renderProjectBar({ projects, activeProjectId: "p1" });

    await user.click(screen.getByRole("button", { name: /项目甲/ }));

    expect(await screen.findByRole("button", { name: /未分组 2/ })).toBeInTheDocument();
    expect(screen.getByText("项目甲")).toBeInTheDocument();
    expect(screen.getByText("项目乙")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /新建队伍/ })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: /删除当前队伍/ })).not.toBeInTheDocument();
  });

  it("invokes onProjectSelect when a non-active project is chosen", async () => {
    const user = userEvent.setup();
    const onProjectSelect = vi.fn();
    const projects = [makeProject("p1", "项目甲"), makeProject("p2", "项目乙")];
    renderProjectBar({ projects, activeProjectId: "p1", onProjectSelect });

    await user.click(screen.getByRole("button", { name: /项目甲/ }));
    await user.click(await screen.findByText("项目乙"));

    expect(onProjectSelect).toHaveBeenCalledWith("p2");
  });

  it("expands the active project group and searches across collapsed groups", async () => {
    const user = userEvent.setup();
    const projects = [makeProject("p1", "周回队伍"), makeProject("p2", "高难队伍")];
    renderProjectBar({
      projects,
      activeProjectId: "p1",
      projectCatalog: {
        schemaVersion: 1,
        groups: [{ id: "weekly", name: "90++ 周回", projectIds: ["p1"] }],
        ungroupedProjectIds: ["p2"],
      },
    });

    await user.click(screen.getByRole("button", { name: /周回队伍/ }));
    expect(await screen.findByText("90++ 周回")).toBeInTheDocument();
    expect(screen.getByText("周回队伍")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /90\+\+ 周回 1/ }));
    expect(screen.queryByText("周回队伍")).not.toBeInTheDocument();

    await user.type(screen.getByRole("textbox", { name: "搜索队伍" }), "周回");
    expect(screen.getByText("周回队伍")).toBeInTheDocument();
    expect(screen.getByText("位于：90++ 周回")).toBeInTheDocument();
  });

  it("creates a project group from the management dialog", async () => {
    const user = userEvent.setup();
    const onCreateProjectGroup = vi.fn(async () => {});
    renderProjectBar({ onCreateProjectGroup });

    await user.click(screen.getByRole("button", { name: /项目甲/ }));
    await user.click(await screen.findByRole("button", { name: /管理所有队伍/ }));
    await user.click(await screen.findByRole("button", { name: "新建分组" }));
    await user.type(screen.getByRole("textbox", { name: "分组名称" }), "活动周回");
    await user.click(screen.getByRole("button", { name: "新建" }));

    expect(onCreateProjectGroup).toHaveBeenCalledWith("活动周回");
  });

  it("removes the project group dropdown from the management dialog", async () => {
    const user = userEvent.setup();
    renderProjectBar({
      projectCatalog: {
        schemaVersion: 1,
        groups: [{ id: "weekly", name: "周回", projectIds: ["p1"] }],
        ungroupedProjectIds: [],
      },
    });

    await user.click(screen.getByRole("button", { name: /项目甲/ }));
    await user.click(await screen.findByRole("button", { name: /管理所有队伍/ }));
    expect(screen.queryByRole("combobox", { name: "项目甲所属分组" })).not.toBeInTheDocument();
  });

  it("makes each project group row draggable", async () => {
    const user = userEvent.setup();
    renderProjectBar({
      projectCatalog: {
        schemaVersion: 1,
        groups: [
          { id: "weekly", name: "周回", projectIds: ["p1"] },
          { id: "challenge", name: "高难", projectIds: [] },
        ],
        ungroupedProjectIds: [],
      },
    });

    await user.click(screen.getByRole("button", { name: /项目甲/ }));
    await user.click(await screen.findByRole("button", { name: /管理所有队伍/ }));
    expect(await screen.findByRole("button", { name: /^周回/ })).toHaveAttribute("tabindex", "0");
    expect(screen.getByRole("button", { name: /^高难/ })).toHaveAttribute("tabindex", "0");
  });

  it("makes each project row draggable", async () => {
    const user = userEvent.setup();
    const projects = [makeProject("p1", "队伍甲"), makeProject("p2", "队伍乙")];
    renderProjectBar({
      projects,
      projectCatalog: {
        schemaVersion: 1,
        groups: [{ id: "weekly", name: "周回", projectIds: ["p1", "p2"] }],
        ungroupedProjectIds: [],
      },
    });

    await user.click(screen.getByRole("button", { name: /队伍甲/ }));
    await user.click(await screen.findByRole("button", { name: /管理所有队伍/ }));
    expect(await screen.findByRole("button", { name: /队伍甲 普通/ })).toHaveAttribute(
      "tabindex",
      "0",
    );
    expect(screen.getByRole("button", { name: /队伍乙 普通/ })).toHaveAttribute("tabindex", "0");
  });

  it("renames a non-active project from its management row context menu", async () => {
    const user = userEvent.setup();
    const onRenameProject = vi.fn();
    const projects = [makeProject("p1", "队伍甲"), makeProject("p2", "队伍乙")];
    renderProjectBar({ projects, activeProjectId: "p1", onRenameProject });

    await user.click(screen.getByRole("button", { name: /队伍甲/ }));
    await user.click(await screen.findByRole("button", { name: /管理所有队伍/ }));
    fireEvent.contextMenu(await screen.findByRole("button", { name: /队伍乙 普通/ }));
    await user.click(await screen.findByRole("menuitem", { name: "重命名队伍" }));

    const input = await screen.findByRole("textbox", { name: "队伍名称" });
    expect(input).toHaveValue("队伍乙");
    await user.clear(input);
    await user.type(input, "高难队伍");
    await user.click(screen.getByRole("button", { name: "保存" }));

    expect(onRenameProject).toHaveBeenCalledWith("p2", "高难队伍");
  });

  it("deletes a non-active project from its management row context menu after confirmation", async () => {
    const user = userEvent.setup();
    const onDeleteProject = vi.fn();
    const projects = [makeProject("p1", "队伍甲"), makeProject("p2", "队伍乙")];
    renderProjectBar({ projects, activeProjectId: "p1", onDeleteProject });

    await user.click(screen.getByRole("button", { name: /队伍甲/ }));
    await user.click(await screen.findByRole("button", { name: /管理所有队伍/ }));
    fireEvent.contextMenu(await screen.findByRole("button", { name: /队伍乙 普通/ }));
    await user.click(await screen.findByRole("menuitem", { name: "删除队伍" }));

    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("确定删除队伍「队伍乙」吗？此操作无法撤销。");
    expect(onDeleteProject).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "删除" }));

    expect(onDeleteProject).toHaveBeenCalledWith("p2");
  });

  it("computes persisted catalog order from drag ids", () => {
    expect(reorderProjectCatalogIds(["a", "b", "c"], "a", "c")).toEqual(["b", "c", "a"]);
    const current = ["a", "b"];
    expect(reorderProjectCatalogIds(current, "missing", "b")).toBe(current);
  });

  it("treats dropping a project on a group as a cross-group move", () => {
    expect(
      projectCatalogDropAction(
        projectDragId("p1"),
        projectGroupDragId("challenge"),
        "weekly",
        ["weekly", "challenge"],
        ["p1", "p2"],
      ),
    ).toEqual({ type: "moveProject", projectId: "p1", groupId: "challenge" });
    expect(
      projectCatalogDropAction(
        projectDragId("p1"),
        projectGroupDragId(null),
        "weekly",
        ["weekly"],
        ["p1", "p2"],
      ),
    ).toEqual({ type: "moveProject", projectId: "p1", groupId: null });
  });

  it("keeps project-on-project drops as in-group reordering", () => {
    expect(
      projectCatalogDropAction(
        projectDragId("p1"),
        projectDragId("p2"),
        "weekly",
        ["weekly"],
        ["p1", "p2"],
      ),
    ).toEqual({ type: "reorderProjects", groupId: "weekly", projectIds: ["p2", "p1"] });
  });

  it("opens a name dialog before creating a project", async () => {
    const user = userEvent.setup();
    const onCreateProject = vi.fn();
    renderProjectBar({ onCreateProject });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /新建队伍/ }));
    const input = await screen.findByRole("textbox", { name: /队伍名称/ });
    await user.clear(input);
    await user.type(input, "周回队伍");
    await user.click(screen.getByRole("button", { name: "新建" }));

    expect(onCreateProject).toHaveBeenCalledWith("周回队伍", false, "saber", null);
  });

  it("creates an advanced project when grand mode is selected", async () => {
    const user = userEvent.setup();
    const onCreateProject = vi.fn();
    renderProjectBar({ onCreateProject });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /新建队伍/ }));
    await user.click(await screen.findByRole("combobox", { name: "队伍模式" }));
    await user.click(await screen.findByRole("option", { name: "戴冠战模式" }));
    await user.click(screen.getByRole("button", { name: "新建" }));

    expect(onCreateProject).toHaveBeenCalledWith("队伍 2", true, "saber", null);
  });

  it("creates a berserker grand project from the create dialog", async () => {
    const user = userEvent.setup();
    const onCreateProject = vi.fn();
    renderProjectBar({ onCreateProject });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /新建队伍/ }));
    await user.click(await screen.findByRole("combobox", { name: "队伍模式" }));
    await user.click(await screen.findByRole("option", { name: "戴冠战模式" }));
    await user.click(screen.getByRole("combobox", { name: "冠位职阶" }));
    await user.click(await screen.findByRole("option", { name: "狂阶冠位" }));
    await user.click(screen.getByRole("button", { name: "新建" }));

    expect(onCreateProject).toHaveBeenCalledWith("队伍 2", true, "berserker", null);
  });

  it("creates a lancer grand project from the create dialog", async () => {
    const user = userEvent.setup();
    const onCreateProject = vi.fn();
    renderProjectBar({ onCreateProject });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /新建队伍/ }));
    await user.click(await screen.findByRole("combobox", { name: "队伍模式" }));
    await user.click(await screen.findByRole("option", { name: "戴冠战模式" }));
    await user.click(screen.getByRole("combobox", { name: "冠位职阶" }));
    await user.click(await screen.findByRole("option", { name: "枪阶冠位" }));
    await user.click(screen.getByRole("button", { name: "新建" }));

    expect(onCreateProject).toHaveBeenCalledWith("队伍 2", true, "lancer", null);
  });

  it("creates a rider grand project from the create dialog", async () => {
    const user = userEvent.setup();
    const onCreateProject = vi.fn();
    renderProjectBar({ onCreateProject });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /新建队伍/ }));
    await user.click(await screen.findByRole("combobox", { name: "队伍模式" }));
    await user.click(await screen.findByRole("option", { name: "戴冠战模式" }));
    await user.click(screen.getByRole("combobox", { name: "冠位职阶" }));
    await user.click(await screen.findByRole("option", { name: "骑阶冠位" }));
    await user.click(screen.getByRole("button", { name: "新建" }));

    expect(onCreateProject).toHaveBeenCalledWith("队伍 2", true, "rider", null);
  });

  it("creates an assassin grand project from the create dialog", async () => {
    const user = userEvent.setup();
    const onCreateProject = vi.fn();
    renderProjectBar({ onCreateProject });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /新建队伍/ }));
    await user.click(await screen.findByRole("combobox", { name: "队伍模式" }));
    await user.click(await screen.findByRole("option", { name: "戴冠战模式" }));
    await user.click(screen.getByRole("combobox", { name: "冠位职阶" }));
    await user.click(await screen.findByRole("option", { name: "杀阶冠位" }));
    await user.click(screen.getByRole("button", { name: "新建" }));

    expect(onCreateProject).toHaveBeenCalledWith("队伍 2", true, "assassin", null);
  });

  it.each([
    { id: "archer", label: "弓阶冠位" },
    { id: "caster", label: "术阶冠位" },
  ])("creates a $id grand project from the create dialog", async ({ id, label }) => {
    const user = userEvent.setup();
    const onCreateProject = vi.fn();
    renderProjectBar({ onCreateProject });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /新建队伍/ }));
    await user.click(await screen.findByRole("combobox", { name: "队伍模式" }));
    await user.click(await screen.findByRole("option", { name: "戴冠战模式" }));
    await user.click(screen.getByRole("combobox", { name: "冠位职阶" }));
    await user.click(await screen.findByRole("option", { name: label }));
    await user.click(screen.getByRole("button", { name: "新建" }));

    expect(onCreateProject).toHaveBeenCalledWith("队伍 2", true, id, null);
  });

  it("selects Extra group first and then its stage attribute", async () => {
    const user = userEvent.setup();
    const onCreateProject = vi.fn();
    renderProjectBar({ onCreateProject });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /新建队伍/ }));
    await user.click(await screen.findByRole("combobox", { name: "队伍模式" }));
    await user.click(await screen.findByRole("option", { name: "戴冠战模式" }));
    await user.click(screen.getByRole("combobox", { name: "冠位职阶" }));
    expect(screen.queryByRole("option", { name: "Extra1 · 火" })).not.toBeInTheDocument();
    await user.click(await screen.findByRole("option", { name: "额外职阶 Ⅰ 冠位" }));
    expect(screen.queryByText("副本属性")).not.toBeInTheDocument();
    await user.click(screen.getByRole("combobox", { name: "副本属性" }));
    await user.click(await screen.findByRole("option", { name: "地" }));
    await user.click(screen.getByRole("button", { name: "新建" }));

    expect(onCreateProject).toHaveBeenCalledWith("队伍 2", true, "extra1Earth", null);
  });

  it("resets the stage attribute when switching from Extra1 to Extra2", async () => {
    const user = userEvent.setup();
    renderProjectBar();

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /新建队伍/ }));
    await user.click(await screen.findByRole("combobox", { name: "队伍模式" }));
    await user.click(await screen.findByRole("option", { name: "戴冠战模式" }));

    const classSelect = screen.getByRole("combobox", { name: "冠位职阶" });
    await user.click(classSelect);
    await user.click(await screen.findByRole("option", { name: "额外职阶 Ⅰ 冠位" }));
    expect(screen.getByRole("combobox", { name: "副本属性" })).toHaveTextContent("火");

    await user.click(classSelect);
    await user.click(await screen.findByRole("option", { name: "额外职阶 Ⅱ 冠位" }));
    expect(screen.getByRole("combobox", { name: "副本属性" })).toHaveTextContent("风");
  });

  it("renames the active project from the action menu", async () => {
    const user = userEvent.setup();
    const onRenameProject = vi.fn();
    renderProjectBar({ onRenameProject });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /重命名当前队伍/ }));
    const input = await screen.findByRole("textbox", { name: /队伍名称/ });
    await user.clear(input);
    await user.type(input, "新名字");
    await user.click(screen.getByRole("button", { name: "保存" }));

    expect(onRenameProject).toHaveBeenCalledWith("p1", "新名字");
  });

  it("opens team settings from the action menu", async () => {
    const user = userEvent.setup();
    const onOpenProjectSettings = vi.fn();
    renderProjectBar({ onOpenProjectSettings });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /队伍设置/ }));

    expect(onOpenProjectSettings).toHaveBeenCalledOnce();
  });

  it("opens autofill under settings, changes records, confirms Mash Cost and applies only on request", async () => {
    const user = userEvent.setup();
    const saved: Project = {
      ...makeProject("p1", "项目甲"),
      supportGrandMode: true,
      supportGrandCraftEssenceIdLists: [[], [286], [2052]],
      supportGrandCraftEssenceMlbRequired: [false, false, true],
    };
    const applied = vi.fn();
    const slots = saved.slots.map((s, i) => ({
      id: s.id, support: s.type === "support", servantId: i === 0 ? 2 : i === 2 || i === 3 ? 1 : i === 4 ? 3 : null, variant: i === 3 ? "1:1" : null,
      ceId: i < 2 ? 330 : null, mlb: i < 2 ? i === 0 : null, addedMember: i === 3 || i === 4, addedCe: false,
      addedGrand: i === 4, grandNotice: i === 5 ? "抓包中的戴冠资料不完整" : null,
      priority: false, bond: i === 0 ? { captured: 8, rank: 8, cap: 10, manual: false, state: "earning" }
        : i === 3 || i === 4 ? { captured: 10, rank: 10, cap: 10, manual: false, state: "capped" } : null,
      reward: i === 0 ? { ceId: 910, mlb: true, added: true } : i === 4 ? { ceId: null, mlb: null, added: false } : undefined,
      before: 0, after: i === 0 ? 1674000 : 0, note: null,
      bonuses: i === 0 ? [{ kind: "equipment", slot: 0, rate: 1000 }, { kind: "rewardEquipment", slot: 0, id: 910, rate: 500 }, { kind: "borrowed", ids: [2052], rate: 2000, traitLabels: ["秩序", "善"] }, { kind: "frontline", rate: 2000 }, { kind: "startingSupport", rate: 400 }] : [],
    }));
    const preview = { previewId: "new", before: 0, after: 1674000, beforeCost: 0, afterCost: 12, cap: 112,
      priorityCount: 0, priorityBefore: 0, priorityAfter: 0,
      slots, blockers: [], warnings: ["库存提示样例"], tiers: [], rewardTiers: [], forms: [] };
    let finish!: (value: typeof preview) => void;
    const slow = new Promise<typeof preview>((resolve) => { finish = resolve; });
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "list_team_autofill_exclusions") return [];
      if (cmd === "list_team_autofill_sources") return ["latest","older"].map((id, i) => ({ id, server: "CN", capturedAt: 1700000000000 - i * 86400000 }));
      if (cmd === "preview_team_autofill") {
        const { captureId, confirmations } = args as { captureId: string; confirmations: { forms: Record<string, string> } };
        if (captureId === "latest") return slow;
        if (confirmations.forms[1] === "1:3") return {
          ...preview, previewId: "paladin", afterCost: 28,
          slots: slots.map((slot) => slot.addedMember && slot.servantId === 1 ? { ...slot, variant: "1:3" } : slot),
        };
        return preview;
      }
      if (cmd === "apply_team_autofill") return saved;
      return null;
    });
    renderProjectBar({
      projects: [saved],
      autofill: {
        server: "CN", assetRevision: 0, servants: [],
        craftEssences: [
          { id: 330, name: "迦勒底午餐时光", rarity: 5, category: "manaExchange" },
          { id: 910, name: "迦勒底午茶时光", rarity: 5, category: "manaExchange" },
          { id: 2052, name: "检查报告", rarity: 5, category: "manaExchange" },
          { id: 286, name: "高卢战记", rarity: 4, category: "bond" },
        ],
        openCapture: vi.fn(),
        applied,
      },
    });
    await user.click(screen.getByRole("button", { name: "队伍操作" }));
    const settings = await screen.findByRole("menuitem", { name: "队伍设置" });
    expect(settings.nextElementSibling).toHaveTextContent("自动补全");
    await user.click(screen.getByRole("menuitem", { name: "自动补全" }));
    const selectOlder = async () => {
      const source = await screen.findByRole("combobox", { name: "游戏数据" });
      expect(source).toHaveTextContent(new Date(1700000000000).toLocaleString("zh-CN", { hour12: false }));
      await user.click(source);
      await user.click(screen.getAllByRole("option")[1]);
    };
    await selectOlder();
    const grid = await screen.findByLabelText("补全预览");
    expect(within(grid).getAllByRole("columnheader").map((header) => header.textContent)).toEqual([
      "从者", "普通礼装", "报酬提升礼装", "牵绊加成",
    ]);
    const rows = within(grid).getAllByRole("row").slice(1);
    expect(rows).toHaveLength(6);
    await user.click(within(rows[0]).getByRole("button", { name: /牵绊加成 \+67.4%/ }));
    const bonusDialog = screen.getByRole("dialog", { name: "从者 #2的牵绊加成" });
    expect(within(bonusDialog).getByText("迦勒底午餐时光").closest("li")).toHaveTextContent(/^迦勒底午餐时光\+10%$/);
    expect(within(bonusDialog).getByText("迦勒底午茶时光").closest("li")).toHaveTextContent(/^迦勒底午茶时光\+5%$/);
    const conditional = within(bonusDialog).getByText("检查报告").closest("li")!;
    expect(within(conditional).getByText("秩序")).toBeVisible();
    expect(within(conditional).getByText("善")).toBeVisible();
    expect(within(bonusDialog).queryByText(/助战礼装|第 1 位/)).toBeNull();
    expect(within(bonusDialog).getByText("+10%")).toBeVisible();
    expect(within(bonusDialog).getByText("从者位于前排")).toBeVisible();
    expect(within(bonusDialog).getByText("助战位于前排")).toBeVisible();
    await user.keyboard("{Escape}");
    expect(screen.queryByText("库存提示样例")).toBeNull();
    expect(screen.queryByText("收益明细")).toBeNull();
    const existingMember = within(rows[0]).getByRole("rowheader");
    const [normal, reward] = within(rows[0]).getAllByRole("cell");
    expect(within(existingMember).queryByText("新")).toBeNull();
    expect(within(normal).getByText("迦勒底午餐时光")).toBeVisible();
    expect(within(normal).queryByText("新")).toBeNull();
    expect(within(reward).getByText("迦勒底午茶时光")).toBeVisible();
    expect(within(reward).getByText("新")).toBeVisible();
    expect(within(reward).getByRole("img", { name: "满破" })).toBeVisible();
    expect(within(rows[1]).getAllByRole("cell")[1]).toBeEmptyDOMElement();
    expect(within(rows[1]).queryByRole("img", { name: "满破" })).toBeNull();
    expect(within(rows[2]).getByLabelText("助战")).toBeVisible();
    expect(within(rows[2]).getByText("—")).toBeVisible();
    const [supportNormal, supportReward] = within(rows[2]).getAllByRole("cell");
    expect(within(supportNormal).getByText("未指定礼装")).toBeVisible();
    expect(within(supportReward).getByText("检查报告")).toBeVisible();
    expect(within(supportReward).getByRole("img", { name: "要求满破" })).toBeVisible();
    expect(within(rows[2]).queryByText("高卢战记")).toBeNull();
    expect(within(rows[3]).getByText("普通")).toBeVisible();
    expect(within(rows[4]).getByText("冠位")).toBeVisible();
    for (const added of rows.slice(3, 5)) {
      expect(within(added).getByRole("button", { name: /^排除/ })).toBeVisible();
      expect(within(added).getByRole("button", { name: /修改.*牵绊等级/ })).toBeVisible();
      expect(within(added).queryByRole("button", { name: /优先/ })).toBeNull();
    }
    expect(within(rows[4]).getAllByText("无礼装")).toHaveLength(2);
    expect(within(rows[5]).getByText("无礼装")).toBeVisible();
    expect(within(grid).getByText("抓包中的戴冠资料不完整").closest("tr")).toBe(rows[5]);
    await act(async () => { finish({ ...preview, previewId: "stale" }); });
    const costButton = within(rows[3]).getByRole("button", { name: "更改 Cost" });
    expect(within(rows[0]).queryByRole("button", { name: "更改 Cost" })).toBeNull();
    expect(within(rows[2]).queryByRole("button")).toBeNull();
    await user.click(costButton);
    const dialog = screen.getByRole("alertdialog", { name: "更改玛修 Cost" });
    expect(within(dialog).getByText(/圣骑士形态（16 Cost）/)).toBeVisible();
    await user.click(within(dialog).getByRole("button", { name: "取消" }));
    expect(screen.getByText("0 → 12")).toBeVisible();
    await user.click(costButton);
    await user.click(screen.getByRole("button", { name: "更改并重新计算" }));
    expect(invoke).toHaveBeenCalledWith("preview_team_autofill", { projectId: "p1", captureId: "older", confirmations: { forms: { 1: "1:3" }, tiers: {}, rewardTiers: {} } });
    expect(await screen.findByText("0 → 28")).toBeInTheDocument();
    expect(screen.getByText("圣骑士 · 16 Cost")).toBeVisible();
    expect(applied).not.toHaveBeenCalled();
    expect(screen.getByText("0 → 1.674")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "取消" }));
    expect(applied).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "队伍操作" }));
    await user.click(await screen.findByRole("menuitem", { name: "自动补全" }));
    await selectOlder();
    await user.click(await screen.findByRole("button", { name: "更改 Cost" }));
    await user.click(screen.getByRole("button", { name: "更改并重新计算" }));
    await screen.findByText("0 → 28");
    await user.click(screen.getByRole("button", { name: "应用补全" }));
    expect(invoke).toHaveBeenCalledWith("apply_team_autofill", { previewId: "paladin" });
    expect(applied).toHaveBeenCalledWith(saved);
  });

  it("opens data capture when the current account has no compatible history", async () => {
    const user = userEvent.setup();
    const openCapture = vi.fn();
    vi.mocked(invoke).mockResolvedValue([]);
    renderProjectBar({ autofill: { server: "JP", assetRevision: 0, servants: [], craftEssences: [], openCapture, applied: vi.fn() } });
    await user.click(screen.getByRole("button", { name: "队伍操作" }));
    await user.click(await screen.findByRole("menuitem", { name: "自动补全" }));
    expect(await screen.findByText(/没有可用的日服/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "前往数据抓包" }));
    expect(openCapture).toHaveBeenCalledOnce();
  });

  it("disables team settings when no project is active", async () => {
    const user = userEvent.setup();
    renderProjectBar({ projects: [], activeProjectId: null });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));

    expect(await screen.findByRole("menuitem", { name: /队伍设置/ })).toHaveAttribute(
      "aria-disabled",
      "true"
    );
  });

  it("duplicates the active project from the action menu", async () => {
    const user = userEvent.setup();
    const onDuplicateProject = vi.fn();
    renderProjectBar({ onDuplicateProject });

    await user.click(screen.getByRole("button", { name: /队伍操作/ }));
    await user.click(await screen.findByRole("menuitem", { name: /复制当前队伍/ }));
    const input = await screen.findByRole("textbox", { name: /队伍名称/ });
    expect(input).toHaveValue("项目甲 副本");
    await user.click(screen.getByRole("button", { name: "复制" }));

    expect(onDuplicateProject).toHaveBeenCalledWith("p1", "项目甲 副本");
  });

  describe("delete action", () => {
    it("calls onDeleteProject only after the user confirms the dialog", async () => {
      const user = userEvent.setup();
      const onDeleteProject = vi.fn();
      renderProjectBar({ onDeleteProject });

      await user.click(screen.getByRole("button", { name: /队伍操作/ }));
      await user.click(
        await screen.findByRole("menuitem", { name: /删除当前队伍/ })
      );

      expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
      expect(onDeleteProject).not.toHaveBeenCalled();

      await user.click(screen.getByRole("button", { name: "删除" }));
      expect(onDeleteProject).toHaveBeenCalledWith("p1");
    });

    it("skips onDeleteProject when the user cancels the dialog", async () => {
      const user = userEvent.setup();
      const onDeleteProject = vi.fn();
      renderProjectBar({ onDeleteProject });

      await user.click(screen.getByRole("button", { name: /队伍操作/ }));
      await user.click(
        await screen.findByRole("menuitem", { name: /删除当前队伍/ })
      );
      await user.click(await screen.findByRole("button", { name: "取消" }));

      expect(onDeleteProject).not.toHaveBeenCalled();
    });
  });
});
