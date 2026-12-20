import { commandEditorDevBridge } from "../../../commandEditorDevMock";
import { useState, type ComponentProps } from "react";
import { describe, it, expect, vi } from "vitest";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { CatalogRevision } from "../../catalogRevision";
import { CommandEditor as ActualCommandEditor } from "../CommandEditor";
import type { AdvancedBattleScene, BattleScene, PreparationAction, ScenePartyPreview } from "../../../types/command";
import type { MysticCode } from "../../../types/mysticCode";
import type { GrandCardStrategy, GrandClassDefinition, GrandServantConfig } from "../../../types/project";
import type { Servant } from "../../../types/servant";
import maleCommandSpellIcon from "../../../../src-tauri/resources/images/commandspell/commandspell_male.png";
import femaleCommandSpellIcon from "../../../../src-tauri/resources/images/commandspell/commandspell_female.png";

const initialOrder = [0, 1, 2, 3, 4, 5];
const initialPreview = {
  controls: [initialOrder],
  turns: [{ start: initialOrder, actions: [initialOrder, initialOrder], attack: initialOrder, controlCount: 0 }],
};

function mockInvoke(handler: Parameters<typeof commandEditorDevBridge>[0], preview?: ScenePartyPreview[]) {
  const adapted = commandEditorDevBridge((command, args) => invoke(command, args));
  vi.mocked(invoke).mockImplementation((async (command: string, args: Record<string, unknown>) => {
    if (command !== "load_command_editor" && command !== "mutate_command_editor") return handler(command, args);
    const result = await adapted(command, args);
    return preview ? { ...result as object, partyPreview: preview } : result;
  }) as typeof invoke);
}

const GRAND_CLASS_DEFINITIONS: GrandClassDefinition[] = [
  { id: "saber", label: "剑阶冠位", servantClass: "Saber", roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }], cardPriorityEnabled: true, autoOrderChangeRoles: ["main"], validationMessage: "" },
  { id: "lancer", label: "枪阶冠位", servantClass: "Lancer", roles: [{ role: "single", label: "单体", required: true }, { role: "aoe", label: "光炮", required: true }], cardPriorityEnabled: false, autoOrderChangeRoles: ["single", "aoe"], validationMessage: "" },
  { id: "berserker", label: "狂阶冠位", servantClass: "Berserker", roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }], cardPriorityEnabled: true, autoOrderChangeRoles: ["main"], validationMessage: "" },
];

function CommandEditor(props: ComponentProps<typeof ActualCommandEditor>) {
  const definition = GRAND_CLASS_DEFINITIONS.find(
    (candidate) => candidate.id === (props.grandClass ?? "saber"),
  );
  return <ActualCommandEditor {...props} grandClassDefinition={definition} />;
}

async function selectPreparation() {
  await userEvent.setup().click(await screen.findByRole("button", { name: /^\d+ 准备阶段/ }));
}

function makeServant(
  id: number,
  name_cn: string,
  noblePhantasmCard?: Servant["noblePhantasmCard"],
  cls = "saber",
): Servant {
  return {
    id,
    variantKey: String(id),
    name_cn,
    name_jp: name_cn,
    name_en: name_cn,
    class: cls,
    rarity: 5,
    noblePhantasmCard,
  };
}

function makeScene(id: string, skill: string): BattleScene {
  return {
    id,
    turns: [
      {
        id: `${id}_turn_1`,
        preparationActions: [
          {
            type: "equipment",
            id: `${id}_eq`,
            skill,
            target: null,
          },
        ],
        servantActions: [],
        equipmentActions: [],
        commandSpellActions: [],
        attackPriority: [],
      },
    ],
  };
}

describe("CommandEditor pagination", () => {
  it.each([false, true])("does not lock navigation without a project (advanced=%s)", async advancedMode => {
    const onBusyChange = vi.fn();
    renderWithTheme(<CommandEditor projectId={null} advancedMode={advancedMode} partyLineup={[]} onBusyChange={onBusyChange} />);
    expect(await screen.findByText("请先选择队伍")).toBeInTheDocument();
    expect(onBusyChange).toHaveBeenLastCalledWith(false);
    expect(invoke).not.toHaveBeenCalledWith("load_command_editor", expect.anything());
  });

  it.each([false, true])("unlocks navigation after document loading fails (advanced=%s)", async advancedMode => {
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === "load_command_editor") throw new Error("读取指令失败");
      return [];
    });
    const onBusyChange = vi.fn();
    renderWithTheme(<CommandEditor projectId="broken-project" advancedMode={advancedMode} partyLineup={[]} onBusyChange={onBusyChange} />);
    expect(await screen.findByText("Error: 读取指令失败")).toBeInTheDocument();
    await waitFor(() => expect(onBusyChange).toHaveBeenLastCalledWith(false));
    mockInvoke(async () => []);
    await userEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(await screen.findByRole("button", { name: "添加 Turn" })).toBeEnabled();
  });

  it("ignores delayed project and formation loads and refreshes the current turn after Grand changes", async () => {
    const user = userEvent.setup();
    const pending: Array<(order: number[]) => void> = [];
    vi.mocked(invoke).mockImplementation(async command => {
      if (command !== "load_command_editor") return [];
      return new Promise(resolve => pending.push(order => resolve({
        scenes: [{
          id: "scene", rules: [],
          turns: [{ id: "1", actions: [] }, { id: "2", actions: [] }],
        }],
        partyPreview: [{
          controls: [initialOrder],
          turns: [initialPreview.turns[0], { start: order, actions: [order], attack: order, controlCount: 0 }],
        }],
        wave: 0, turn: 0,
      })));
    });
    const first = [makeServant(478, "泳装莉莉丝"), makeServant(2, "乙"), makeServant(3, "丙"), makeServant(65, "德雷克")];
    const reordered = [first[0], first[2], first[1], first[3]];
    const editor = (id: string, partyLineup: Servant[], slotIndex = 0) => (
      <CommandEditor projectId={id} advancedMode partyLineup={partyLineup} skillEditorLayout="simple"
        grandServants={[{ slotIndex, role: "main" }]} />
    );
    const { rerender } = renderWithTheme(editor("a", first));
    rerender(editor("b", first));
    rerender(editor("b", reordered));
    expect(pending).toHaveLength(3);
    await act(async () => pending[2]([3, 1, 2, 0, 4, 5]));
    await user.click(await screen.findByRole("button", { name: "下一回合" }));
    const column = () => within(screen.getByRole("group", { name: "前排 1 技能" }));
    expect(column().getByRole("button", { name: "德雷克" })).toBeVisible();
    await act(async () => {
      pending[1](initialOrder);
      pending[0](initialOrder);
    });
    expect(column().getByRole("button", { name: "德雷克" })).toBeVisible();
    rerender(editor("b", reordered, 3));
    expect(pending).toHaveLength(4);
    await act(async () => pending[3](initialOrder));
    expect(screen.getByRole("group", { name: "第 2/2 回合" })).toBeVisible();
    expect(column().getByRole("button", { name: "泳装莉莉丝" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "上一回合" }));
    await user.click(screen.getByRole("button", { name: "下一回合" }));
    expect(pending).toHaveLength(4);
  });

  it("does not restore the previous project's party when a late save finishes", async () => {
    const user = userEvent.setup();
    const lineup = [makeServant(478, "泳装莉莉丝"), makeServant(2, "乙"), makeServant(3, "丙"), makeServant(65, "德雷克")];
    const document = (order: number[]) => ({
      scenes: [makeScene("wave", "skill_1")], wave: 0, turn: 0,
      partyPreview: [{ controls: [], turns: [{ start: order, actions: [order, order], attack: order, controlCount: 0 }] }],
    });
    let finish!: () => void;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "load_command_editor") return document((args as { projectId: string }).projectId === "a"
        ? initialOrder : [3, 1, 2, 0, 4, 5]);
      if (command === "mutate_command_editor") return new Promise(resolve => { finish = () => resolve(document(initialOrder)); });
      return [];
    });
    const editor = (id: string) => <CommandEditor projectId={id} partyLineup={lineup} skillEditorLayout="simple" />;
    const { rerender } = renderWithTheme(editor("a"));
    await user.click(await screen.findByRole("button", { name: "添加 Turn" }));
    rerender(editor("b"));
    expect(await screen.findByRole("button", { name: "德雷克" })).toBeVisible();
    await act(async () => finish());
    expect(screen.getByRole("button", { name: "德雷克" })).toBeVisible();
    expect(screen.getByRole("button", { name: "添加 Turn" })).toBeEnabled();
  });

  it("opens and cancels a control-action editor beside its own row", async () => {
    const user = userEvent.setup();
    mockInvoke(async command => command === "load_advanced_battle_scenes" ? [{
      id: "advanced", turns: [{ id: "turn", actions: [] }], rules: [],
      controlActions: [
        { type: "equipment", id: "first", skill: "skill_1", target: null },
        { type: "equipment", id: "last", skill: "skill_2", target: null },
      ],
    }] : []);
    renderWithTheme(<CommandEditor projectId="control-position" advancedMode partyLineup={[makeServant(1, "甲")]} />);
    await user.click(await screen.findByRole("button", { name: /^\d+ 控制行动/ }));
    const row = screen.getByRole("button", { name: "编辑行动 1" }).closest(".battle-action-row")!;
    const next = screen.getByRole("button", { name: "编辑行动 2" }).closest(".battle-action-row")!;
    await user.click(within(row as HTMLElement).getByRole("button", { name: "编辑行动 1" }));
    const draft = screen.getByRole("button", { name: "撤销添加行动" }).closest(".command-inline-draft");
    expect(row.nextElementSibling).toBe(draft);
    expect(draft?.nextElementSibling).toBe(next);
    await user.keyboard("{Escape}");
    expect(row.nextElementSibling).toBe(next);
    expect(screen.queryByRole("button", { name: "撤销添加行动" })).not.toBeInTheDocument();
    expect(vi.mocked(invoke).mock.calls.some(([command]) => command === "mutate_command_editor")).toBe(false);
  });

  describe.each([false, true])("inline edit placement (advanced=%s)", advancedMode => {
    it.each(["guided", "simple"] as const)("keeps the editor beside the selected row throughout the %s edit flow", async skillEditorLayout => {
      const user = userEvent.setup();
      const actions: PreparationAction[] = [
        { type: "equipment", id: "first", skill: "skill_1", target: null },
        { type: "servant", id: "middle", servant: "servant_1", skill: "skill_1", target: null },
        { type: "equipment", id: "last", skill: "skill_3", target: null },
      ];
      mockInvoke(async command => {
        if (command === "load_battle_scenes") {
          const scene = makeScene("normal", "skill_1"); scene.turns[0].preparationActions = actions; return [scene];
        }
        if (command === "load_advanced_battle_scenes") return [{ id: "advanced", turns: [{ id: "turn", actions }], rules: [] }];
        if (command === "get_servant_skill_targeting") return [{ servantCollectionNo: 1, skillNum: 2, skillId: 2000, targetingMode: "needsTarget", funcTargetTypes: ["ptOne"] }];
        return [];
      });
      const scroll = vi.spyOn(Element.prototype, "scrollIntoView");
      renderWithTheme(<CommandEditor projectId="edit-position" advancedMode={advancedMode} partyLineup={[makeServant(1, "甲"), makeServant(2, "乙"), makeServant(3, "丙")]} skillEditorLayout={skillEditorLayout} />);
      if (advancedMode) await selectPreparation();
      const edit = await screen.findByRole("button", { name: "编辑行动 2" });
      const row = edit.closest(".battle-action-row")!;
      const lastRow = screen.getByRole("button", { name: "编辑行动 3" }).closest(".battle-action-row")!;
      const list = skillEditorLayout === "simple" ? screen.getByRole("region", { name: "已配置行动" }) : row.parentElement!;
      list.scrollTop = 120;
      await user.click(edit);
      const draft = screen.getByRole("button", { name: "撤销添加行动" }).closest(".command-inline-draft")!;
      const expectPosition = () => {
        expect(row.nextElementSibling).toBe(draft);
        expect(draft.nextElementSibling).toBe(lastRow);
        expect(list.scrollTop).toBe(120);
      };
      expectPosition();
      expect(scroll.mock.contexts).toContain(draft);
      await user.click(within(draft as HTMLElement).getByRole("button", { name: "甲" }));
      expectPosition();
      await user.click(within(draft as HTMLElement).getByRole("button", { name: "技能 2" }));
      expectPosition();
      await user.click(within(draft as HTMLElement).getByRole("button", { name: "乙" }));
      await waitFor(() => expect(screen.getByRole("button", { name: "编辑行动 2" })).toBeEnabled());
      expect(screen.queryByRole("button", { name: "撤销添加行动" })).not.toBeInTheDocument();
      expect(row.nextElementSibling).toBe(lastRow);
      expect(list.scrollTop).toBe(120);
      const save = advancedMode ? "save_advanced_battle_scenes" : "save_battle_scenes";
      const args = vi.mocked(invoke).mock.calls.find(([command]) => command === save)![1] as { scenes: (BattleScene | AdvancedBattleScene)[] };
      const turn = args.scenes[0].turns![0]; const saved = "actions" in turn ? turn.actions : turn.preparationActions;
      expect(saved.map(action => action.id)).toEqual(["first", "middle", "last"]);
      expect(saved[1]).toEqual(expect.objectContaining({ skill: "skill_2", target: "servant_2" }));
      scroll.mockRestore();
    });
  });

  it.each([false, true])("restores the selected Mash skill icons and names after saving (advanced=%s)", async advancedMode => {
    const user = userEvent.setup();
    const mash = { ...makeServant(1, "玛修"), variantKey: "1:3" };
    const normal = makeScene("normal", "skill_1"); normal.turns[0].preparationActions = [];
    let saved: (BattleScene | AdvancedBattleScene)[] = advancedMode
      ? [{ id: "grand", turns: [{ id: "turn", actions: [] }], rules: [] }] : [normal];
    mockInvoke(async (command, args) => {
      if (command === "load_battle_scenes" || command === "load_advanced_battle_scenes") return saved;
      if (command === "save_battle_scenes" || command === "save_advanced_battle_scenes") { saved = (args as { scenes: typeof saved }).scenes; return null; }
      if (command === "get_skill_icon_paths") return [
        { path: null, name: "技能一" }, { path: "/assets/icons/skill_00419.png", name: "时为朦胧的白垩之壁 A" }, { path: null, name: "技能三" },
      ];
      return [];
    });
    const editor = () => <CommandEditor projectId="mash-forms" advancedMode={advancedMode} partyLineup={[mash]} skillEditorLayout="simple" disableAutoSkillTargetRecognition />;
    const { unmount } = renderWithTheme(editor());
    if (advancedMode) await selectPreparation();
    for (const name of ["测定时间的紫弹之薪 B", "时为朦胧的白垩之壁 A"]) {
      const column = await screen.findByRole("group", { name: "前排 1 技能" });
      const skill = await within(column).findByRole("button", { name: "时为朦胧的白垩之壁 A" });
      await waitFor(() => expect(skill).toBeEnabled());
      await user.hover(skill);
      await user.click(within(screen.getByRole("dialog", { name: "选择玛修二技能形态" })).getByRole("button", { name }));
      await within(screen.getByRole("region", { name: "已配置行动" })).findByText(name);
    }
    const turn = saved[0].turns![0];
    const actions = "actions" in turn ? turn.actions : turn.preparationActions;
    expect(actions.map(action => action.type === "servant" ? [action.skillFormId, action.target] : null)).toEqual([[2477450, null], [2550, null]]);
    unmount();
    renderWithTheme(editor());
    if (advancedMode) await selectPreparation();
    const list = await screen.findByRole("region", { name: "已配置行动" });
    expect(await within(list).findByText("测定时间的紫弹之薪 B")).toBeInTheDocument();
    expect(await within(list).findByText("时为朦胧的白垩之壁 A")).toBeInTheDocument();
  });

  it.each([false, true])("persists a quick-entry action through the existing document mutation (advanced=%s)", async advancedMode => {
    const user = userEvent.setup();
    const added = { type: "servant", servant: "servant_1", servantMemberId: null, servantId: 1, servantIsSupport: false, skill: "skill_2", skillSelection: null, target: null, targetMemberId: null, targetServantId: null, targetIsSupport: false };
    mockInvoke(async command => {
      if (command === "load_battle_scenes") return [makeScene("normal", "skill_1")];
      if (command === "load_advanced_battle_scenes") return [{ id: "grand", turns: [{id:"turn",actions:[]}], rules:[] }];
      return [];
    });
    renderWithTheme(<CommandEditor projectId="quick-team" advancedMode={advancedMode} partyLineup={[makeServant(1,"甲"),makeServant(2,"乙"),makeServant(3,"丙")]} skillEditorLayout="simple" />);
    if (advancedMode) await selectPreparation();
    const column = await screen.findByRole("group", { name: "前排 1 技能" });
    const list = screen.getByRole("region", { name: "已配置行动" });
    Object.defineProperty(list, "scrollHeight", { configurable: true, value: 600 });
    list.scrollTop = 40;
    await waitFor(() => expect(within(column).getByRole("button", { name: "技能 2" })).toBeEnabled());
    await user.click(within(column).getByRole("button", { name: "技能 2" }));
    const save = advancedMode ? "save_advanced_battle_scenes" : "save_battle_scenes";
    await waitFor(() => expect(vi.mocked(invoke).mock.calls.some(([command]) => command === save)).toBe(true));
    const args = [...vi.mocked(invoke).mock.calls].reverse().find(([command]) => command === save)![1] as { scenes: (BattleScene | AdvancedBattleScene)[] };
    const turn = args.scenes[0].turns![0];
    const actions = "actions" in turn ? turn.actions : turn.preparationActions;
    expect(actions[actions.length - 1]).toEqual(expect.objectContaining(added));
    await waitFor(() => expect(list.scrollTop).toBe(600));
    expect(vi.mocked(invoke).mock.calls.some(([command]) => command === "prepare_simple_skill")).toBe(false);
    if (!advancedMode) expect(actions[0]).toEqual(expect.objectContaining({id:"normal_eq",skill:"skill_1"}));
    const usedSkill = () => within(screen.getByRole("group", { name: "前排 1 技能" })).getByRole("button", { name: "技能 2" });
    await waitFor(() => expect(usedSkill()).toHaveClass("is-used"));
    expect(usedSkill()).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "添加 Turn" }));
    await waitFor(() => expect(screen.getByRole("group", { name: "第 2/2 回合" })).toBeInTheDocument());
    expect(usedSkill()).toHaveClass("is-used");
    if (!advancedMode) {
      await user.click(screen.getByRole("button", { name: "添加 Battle" }));
      await waitFor(() => expect(screen.getByRole("group", { name: "第 2/2 面" })).toBeInTheDocument());
      expect(usedSkill()).toHaveClass("is-used");
    }
    await waitFor(() => expect(usedSkill()).toBeEnabled());
    await user.click(usedSkill());
    await screen.findByRole("button", { name: "编辑行动 1" });
    expect(usedSkill()).toHaveClass("is-used");
  });

  it("shows saved skill usage separately for owned and support copies of the same servant", async () => {
    mockInvoke(async command => {
      if (command === "load_battle_scenes") {
        const scene = makeScene("normal", "skill_1");
        scene.turns[0].preparationActions = [{ type: "servant", id: "used", servant: "servant_1", servantMemberId: "owned", servantId: 1, servantIsSupport: false, skill: "skill_2", target: null }];
        return [scene];
      }
      return [];
    });
    const owned = makeServant(1, "自有"); const support = makeServant(1, "助战");
    renderWithTheme(<CommandEditor projectId="usage-team" skillEditorLayout="simple" partyLineup={[owned, null, support]} partyMembers={[
      { memberId: "owned", servant: owned, isSupport: false }, { servant: null, isSupport: false }, { memberId: "support", servant: support, isSupport: true },
    ]} />);
    const ownedColumn = await screen.findByRole("group", { name: "前排 1 技能" });
    expect(within(ownedColumn).getByRole("button", { name: "技能 2" })).toHaveClass("is-used");
    expect(within(screen.getByRole("group", { name: "前排 3 技能" })).getByRole("button", { name: "技能 2" })).not.toHaveClass("is-used");
  });

  it.each([false, true])("shares saved commands when switching skill layout (advanced=%s)", async advancedMode => {
    const user = userEvent.setup();
    const action: PreparationAction = { type: "equipment", id: "same-action", skill: "skill_1", target: null };
    mockInvoke(async command => {
      if (command === "load_battle_scenes") return [{ ...makeScene("scene", "skill_1"), turns: [{ ...makeScene("scene", "skill_1").turns[0], preparationActions: [action] }] }];
      if (command === "load_advanced_battle_scenes") return [{ id: "advanced", turns: [{id:"turn",actions:[action]}], rules:[] }];
      return [];
    });
    const { rerender } = renderWithTheme(<CommandEditor projectId="layout-team" advancedMode={advancedMode} partyLineup={[]} skillEditorLayout="guided" />);
    if (advancedMode) await selectPreparation();
    await screen.findByRole("button", { name: "添加技能指令" });
    rerender(<CommandEditor projectId="layout-team" advancedMode={advancedMode} partyLineup={[]} skillEditorLayout="simple" />);
    expect(screen.getByRole("group", { name: "简易技能设置" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "添加技能指令" })).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "编辑行动 1" })).toHaveLength(1);
    expect(screen.getByRole("button", { name: "令咒 / 敌方目标" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "编辑行动 1" }));
    await user.click(screen.getByRole("button", { name: "撤销添加行动" }));
    rerender(<CommandEditor projectId="layout-team" advancedMode={advancedMode} partyLineup={[]} skillEditorLayout="guided" />);
    expect(screen.getByRole("button", { name: "添加技能指令" })).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "编辑行动 1" })).toHaveLength(1);
    expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "save_battle_scenes" || command === "save_advanced_battle_scenes")).toHaveLength(0);
  });

  it.each(["basic", "control"])("separates Grand settings and returns to preparation when leaving first-turn %s", async firstTurnStep => {
    const user = userEvent.setup();
    mockInvoke(async command => {
      if (command === "load_advanced_battle_scenes") return [{
        id: "advanced_scene",
        commandConditions: Array.from({ length: 5 }, (_, slot) => ({
          slot, servant: "any", suit: slot === 0 ? "buster" : "any", minCritChance: null,
        })),
        controlActions: [{ id: "control", type: "equipment", skill: "skill_3", target: null }],
        turns: [
          { id: "turn_1", actions: [{ id: "prep_1", type: "equipment", skill: "skill_1", target: null }] },
          { id: "turn_2", actions: [{ id: "prep_2", type: "equipment", skill: "skill_2", target: null }] },
        ],
        startupActions: [], rules: [],
      } satisfies AdvancedBattleScene];
      return [];
    });
    renderWithTheme(<CommandEditor projectId="project_1" advancedMode partyLineup={[]} />);

    expect(await screen.findByText("冠位配置")).toBeInTheDocument();
    expect(screen.getByText("启动条件")).toBeInTheDocument();
    for (const name of ["添加技能指令", "使用令咒", "选择敌方目标"]) {
      expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    }
    await selectPreparation();
    expect(screen.queryByText("冠位配置")).not.toBeInTheDocument();
    expect(screen.queryByText("启动条件")).not.toBeInTheDocument();
    for (const name of ["添加技能指令", "使用令咒", "选择敌方目标"]) {
      expect(screen.getByRole("button", { name })).toBeInTheDocument();
    }
    expect(screen.getByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: firstTurnStep === "basic" ? /基础配置/ : /控制行动/ }));
    vi.mocked(invoke).mockClear();
    await user.click(screen.getByRole("button", { name: "下一回合" }));
    expect(screen.getByRole("button", { name: /^01 准备阶段/ })).toHaveAttribute("aria-pressed", "true");
    expect(screen.queryByRole("button", { name: /基础配置|控制行动/ })).not.toBeInTheDocument();
    expect(screen.queryByText("冠位配置")).not.toBeInTheDocument();
    expect(screen.queryByText("启动条件")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "添加控制指令" })).not.toBeInTheDocument();
    expect(screen.getByLabelText(/^御主礼装 (?:释放 )?技能 2(?: |$)/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "上一回合" }));
    expect(screen.getByRole("button", { name: /基础配置/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^04 控制行动/ })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /基础配置/ }));
    expect(screen.getByRole("button", { name: "设置指令卡 1，ANYB" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /^04 控制行动/ }));
    expect(screen.getByLabelText(/^御主礼装 (?:释放 )?技能 3(?: |$)/)).toBeInTheDocument();
    expect(vi.mocked(invoke).mock.calls.some(([command]) => command === "mutate_command_editor")).toBe(false);
  });

  it("uses the inline control picker with only servants and mystic code, preserving saved actions on cancel", async () => {
    const user = userEvent.setup();
    mockInvoke(async () => []);
    const mysticCode: MysticCode = {
      id: 20, name: "御主礼装", itemMalePath: null, itemFemalePath: null,
      masterFigureMalePath: null, masterFigureFemalePath: null,
      masterFaceMalePath: null, masterFaceFemalePath: null,
      skills: [
        { id: 1, slot: 1, name: "强化技能", iconPath: null, targetingMode: "noTarget" },
        { id: 2, slot: 2, name: "恢复技能", iconPath: null, targetingMode: "noTarget" },
      ],
    };
    const { container } = renderWithTheme(<CommandEditor projectId="project_1" advancedMode mysticCode={mysticCode}
      partyLineup={[makeServant(1, "甲"), makeServant(2, "乙"), makeServant(3, "丙"), makeServant(4, "丁")]} />);
    await user.click(await screen.findByRole("button", { name: /^04 控制行动/ }));
    const content = within(container.querySelector(".advanced-strategy-editor")!);
    expect(content.getAllByRole("button")).toHaveLength(1);
    await user.click(content.getByRole("button", { name: "添加控制指令" }));
    for (const name of ["甲", "乙", "丙", "御主礼装"]) expect(content.getByRole("button", { name })).toBeInTheDocument();
    for (const name of ["丁", "令咒", "使用令咒", "敌方目标", "选择敌方目标"]) expect(content.queryByRole("button", { name })).not.toBeInTheDocument();
    await user.click(content.getByRole("button", { name: "甲" }));
    expect(content.getByRole("button", { name: "甲" })).toHaveAttribute("aria-pressed", "true");
    await user.click(content.getByRole("button", { name: "甲" }));
    expect(content.queryByRole("button", { name: "技能 1" })).not.toBeInTheDocument();
    await user.click(content.getByRole("button", { name: "御主礼装" }));
    await user.click(content.getByRole("button", { name: "强化技能" }));
    await waitFor(() => expect(vi.mocked(invoke)).toHaveBeenCalledWith("save_advanced_battle_scenes", expect.objectContaining({
      scenes: [expect.objectContaining({ controlActions: [expect.objectContaining({ type: "equipment", skill: "skill_1" })],
        turns: [expect.objectContaining({ actions: [] })] })],
    })));
    expect(content.getByRole("button", { name: "添加控制指令" })).toBeInTheDocument();
    await user.click(content.getByRole("button", { name: "编辑行动 1" }));
    await user.click(content.getByRole("button", { name: "乙" }));
    expect(content.getByRole("button", { name: "乙" })).toHaveAttribute("aria-pressed", "true");
    vi.mocked(invoke).mockClear();
    await user.click(content.getByRole("button", { name: "撤销添加行动" }));
    expect(content.queryByRole("button", { name: "技能 1" })).not.toBeInTheDocument();
    expect(content.getByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).toBeInTheDocument();
    expect(vi.mocked(invoke).mock.calls.some(([command]) => command === "mutate_command_editor" || command === "save_advanced_battle_scenes")).toBe(false);
  });

  it.each([false, true])("renders skill names, spell skills and the correct master face in aligned action columns in advanced mode %s", async advancedMode => {
    const imageSpy = vi.spyOn(window, "Image").mockImplementation(function () {
      const image = document.createElement("img");
      Object.defineProperties(image, { complete: { value: true }, naturalWidth: { value: 100 } });
      return image;
    });
    try {
      const code = (id: number): MysticCode => ({
        id, name: `礼装 ${id}`, itemMalePath: null, itemFemalePath: null,
        masterFigureMalePath: null, masterFigureFemalePath: null,
        masterFaceMalePath: `/codes/${id}/master-face-male.png`,
        masterFaceFemalePath: `/codes/${id}/master-face-female.png`,
        skills: [{ id: 1, slot: 1, name: "御主礼装技能", iconPath: "/icons/master.png", targetingMode: "needsTarget" }],
      });
      const actions: PreparationAction[] = [
        { id: "servant", type: "servant", servant: "servant_1", skill: "skill_1", target: "servant_1" },
        { id: "equipment", type: "equipment", skill: "skill_1", target: "servant_1" },
        { id: "enemy", type: "enemyTarget", target: "enemy_3" },
        { id: "np", type: "commandSpell", spell: "np_release", target: "servant_1" },
        { id: "restore", type: "commandSpell", spell: "restore", target: "servant_1" },
      ];
      const scene = makeScene("scene", "skill_1");
      scene.turns[0].preparationActions = actions;
      const longSkillName = "这是一个需要固定宽度并截断的非常长的技能名称 A+++";
      mockInvoke(async command => {
        if (command === "load_battle_scenes") return [scene];
        if (command === "load_advanced_battle_scenes") return [{ id: "advanced_scene", startupActions: [], turns: [{ id: "advanced_turn", actions }], rules: [] }];
        if (command === "get_skill_icon_paths") return [{ path: "/icons/servant.png", name: longSkillName }, { path: null, name: "" }, { path: null, name: "" }];
        if (command === "get_command_spell_icon_paths") return [{ path: "/icons/skill_00601.png", name: "宝具解放" }, { path: "/icons/skill_00600.png", name: "灵基修复" }];
        return [];
      });
      const props = { projectId: "project_1", advancedMode, partyLineup: [makeServant(1, "甲")], homeMasterCode: code(470) };
      const view = renderWithTheme(<CommandEditor {...props} mysticCode={code(20)} mysticCodeGender="female" />);
    if (advancedMode) await selectPreparation();
      await waitFor(() => expect(view.container.querySelector(".command-row-skill-name")).toHaveTextContent(longSkillName));
      const rows = view.container.querySelectorAll(".battle-action-row.committed");
      expect(rows).toHaveLength(5);
      for (const row of rows) {
        expect(Array.from(row.querySelector(".battle-action-summary")!.children).map(child => child.className)).toEqual(["command-row-source", "command-row-skill", "command-row-outcome"]);
      }
      expect(rows[1].querySelector(".command-row-skill-name")).toHaveTextContent("御主礼装技能");
      expect(rows[2].querySelector(".command-row-source")).toHaveTextContent("御主");
      expect(rows[2].querySelector(".command-row-skill")).toHaveTextContent("选择敌方目标");
      expect(rows[2].querySelector(".command-row-outcome")).toHaveTextContent("03");
      expect(rows[2].querySelector(".command-row-outcome > :first-child")).toHaveClass("enemy-target-icon");
      for (const [index, name, filename] of [[3, "宝具解放", "skill_00601"], [4, "灵基修复", "skill_00600"]] as const) {
        expect(rows[index].querySelector(".command-row-skill")).toHaveTextContent(`释放${name}`);
        expect(rows[index].querySelector(".battle-inline-skill-icon img")).toHaveAttribute("src", `asset:///icons/${filename}.png`);
        expect(rows[index].querySelector(".command-row-outcome")).toHaveTextContent("甲");
        expect(rows[index].querySelector(".command-row-outcome .battle-action-to")).toBeNull();
      }
      for (const gender of ["female", "male"] as const) {
        for (const selected of [true, false]) {
          view.rerender(<CommandEditor {...props} mysticCode={selected ? code(20) : null} mysticCodeGender={gender} />);
          await waitFor(() => expect(rows[2].querySelector(".command-row-source img")).toHaveAttribute("src", `asset:///codes/${selected ? 20 : 470}/master-face-${gender}.png`));
        }
      }
    } finally {
      imageSpy.mockRestore();
    }
  });

  it.each([false, true])("keeps a diamond entry and uses the configured master gender for command-spell source and summary in advanced mode %s", async advancedMode => {
    const action = { id: "spell", type: "commandSpell" as const, spell: "np_release" as const, target: null };
    const scene = makeScene("scene", "skill_1");
    scene.turns[0].preparationActions = [action];
    const advancedScene: AdvancedBattleScene = {
      id: "advanced_scene", startupActions: [],
      turns: [{ id: "advanced_turn", actions: [action] }], rules: [],
    };
    mockInvoke(async command => {
      if (command === "load_battle_scenes") return [scene];
      if (command === "load_advanced_battle_scenes") return [advancedScene];
      return [];
    });
    const props = { projectId: "project_1", advancedMode, partyLineup: [] };
    const view = renderWithTheme(<CommandEditor {...props} mysticCodeGender="female" />);
    if (advancedMode) await selectPreparation();
    const entry = await screen.findByRole("button", { name: "使用令咒" });
    expect(entry.querySelector(".command-diamond")).toBeInTheDocument();
    expect(entry.querySelector("img")).not.toBeInTheDocument();
    expect(document.querySelector(".command-row-source .command-spell-icon")).toHaveAttribute("src", femaleCommandSpellIcon);
    view.rerender(<CommandEditor {...props} mysticCodeGender="male" />);
    expect(entry.querySelector(".command-diamond")).toBeInTheDocument();
    expect(entry.querySelector("img")).not.toBeInTheDocument();
    expect(document.querySelector(".command-row-source .command-spell-icon")).toHaveAttribute("src", maleCommandSpellIcon);
    await userEvent.setup().click(entry);
    const source = screen.getByRole("button", { name: "令咒" });
    expect(source).toHaveAttribute("aria-pressed", "true");
    expect(within(source).getByRole("img", { name: "令咒" })).toHaveAttribute("src", maleCommandSpellIcon);
  });

  it.each([false, true])("inserts an enemy target action in preparation without changing steps in advanced mode %s", async advancedMode => {
    const user = userEvent.setup();
    const scene = makeScene("scene", "skill_1");
    const initialAction = scene.turns[0].preparationActions![0];
    scene.turns[0].enemyTarget = "enemy_5";
    const advancedScene: AdvancedBattleScene = {
      id: "advanced_scene",
      enemyTarget: "enemy_5",
      startupActions: [],
      turns: [{ id: "advanced_turn", actions: [initialAction] }],
      rules: [],
    };
    mockInvoke(async command => {
      if (command === "load_battle_scenes") return [scene];
      if (command === "load_advanced_battle_scenes") return [advancedScene];
      return [];
    });
    renderWithTheme(<CommandEditor projectId="project_1" advancedMode={advancedMode} partyLineup={[]} />);
    if (advancedMode) await selectPreparation();
    await user.click(await screen.findByRole("button", { name: "选择敌方目标" }));
    const preparation = screen.getByRole("button", { name: /^\d+ 准备阶段/ });
    expect(preparation).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: /^\d+ 敌方目标/ })).toHaveAttribute("aria-pressed", "false");
    await user.click(within(screen.getByRole("group", { name: "选择敌方目标" })).getByRole("button", { name: "敌人 3" }));
    const actions = [initialAction, expect.objectContaining({ type: "enemyTarget", target: "enemy_3" })];
    await waitFor(() => expect(vi.mocked(invoke)).toHaveBeenCalledWith(
      advancedMode ? "save_advanced_battle_scenes" : "save_battle_scenes",
      expect.objectContaining({
        scenes: [expect.objectContaining(advancedMode
          ? { enemyTarget: "enemy_5", turns: [expect.objectContaining({ actions })] }
          : { turns: [expect.objectContaining({ enemyTarget: "enemy_5", preparationActions: actions })] })],
      })
    ));
    expect(preparation).toHaveAttribute("aria-pressed", "true");
  });

  describe.each([false, true])("preparation editing in advanced mode %s", advancedMode => {
    const cases = [
      { type: "commandSpell" as const, spell: "np_release" as const, nextSpell: "restore", option: "灵基修复" },
      { type: "commandSpell" as const, spell: "restore" as const, nextSpell: "np_release", option: "宝具解放" },
      { type: "enemyTarget" as const },
    ];

    function renderAction(action: PreparationAction) {
      const untouched: PreparationAction = { id: "untouched", type: "equipment", skill: "skill_1", target: null };
      const scene = makeScene("scene", "skill_1");
      scene.turns[0].preparationActions = [action, untouched];
      const advancedScene: AdvancedBattleScene = {
        id: "advanced_scene", startupActions: [],
        turns: [{ id: "advanced_turn", actions: [action, untouched] }], rules: [],
      };
      mockInvoke(async command => {
        if (command === "load_battle_scenes") return [scene];
        if (command === "load_advanced_battle_scenes") return [advancedScene];
        return [];
      });
      renderWithTheme(<CommandEditor projectId="project_1" advancedMode={advancedMode}
        partyLineup={[makeServant(1, "甲"), makeServant(2, "乙"), makeServant(3, "丙")]} />);
      return untouched;
    }

    it.each(cases)("edits $type $spell without converting or appending the action", async testCase => {
      const user = userEvent.setup();
      const action: PreparationAction = testCase.type === "enemyTarget"
        ? { id: "original", type: "enemyTarget", target: "enemy_3" }
        : { id: "original", type: "commandSpell", spell: testCase.spell, target: "servant_1" };
      const untouched = renderAction(action);
      if (advancedMode) await selectPreparation();
      await user.click(await screen.findByRole("button", { name: "编辑行动 1" }));
      expect(screen.getByText(testCase.type === "enemyTarget" ? "编辑敌方目标" : "编辑令咒")).toBeInTheDocument();
      expect(screen.queryByText("选择前排从者或御主礼装")).not.toBeInTheDocument();
      expect(screen.queryByText("编辑技能指令")).not.toBeInTheDocument();
      if (testCase.type === "enemyTarget") {
        await user.click(within(screen.getByRole("group", { name: "选择敌方目标" })).getByRole("button", { name: "敌人 6" }));
      } else {
        // Clicking the selected spell source must keep the editor in the spell flow.
        await user.click(screen.getByRole("button", { name: "令咒" }));
        expect(screen.getByText("编辑令咒")).toBeInTheDocument();
        await user.click(screen.getByRole("button", { name: testCase.option }));
        expect(screen.getByText("编辑令咒")).toBeInTheDocument();
        await user.click(screen.getByRole("button", { name: "乙" }));
      }
      const updated = testCase.type === "enemyTarget"
        ? { id: "original", type: "enemyTarget", target: "enemy_6" }
        : expect.objectContaining({ id: "original", type: "commandSpell", spell: testCase.nextSpell, target: "servant_2", targetServantId: 2 });
      await waitFor(() => expect(vi.mocked(invoke)).toHaveBeenCalledWith(
        advancedMode ? "save_advanced_battle_scenes" : "save_battle_scenes",
        expect.objectContaining({ scenes: [expect.objectContaining({ turns: [expect.objectContaining(
          advancedMode ? { actions: [updated, untouched] } : { preparationActions: [updated, untouched] }
        )] })] })
      ));
    });

    it.each(["commandSpell", "enemyTarget"] as const)("cancels editing %s without saving", async type => {
      const user = userEvent.setup();
      renderAction(type === "enemyTarget"
        ? { id: "original", type, target: "enemy_3" }
        : { id: "original", type, spell: "np_release", target: "servant_1" });
      if (advancedMode) await selectPreparation();
      await user.click(await screen.findByRole("button", { name: "编辑行动 1" }));
      if (type === "commandSpell") await user.click(screen.getByRole("button", { name: "灵基修复" }));
      await user.click(screen.getByRole("button", { name: "撤销添加行动" }));
      expect(screen.queryByRole("button", { name: "撤销添加行动" })).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "编辑行动 1" })).toBeEnabled();
      expect(vi.mocked(invoke).mock.calls.some(([command]) =>
        command === "mutate_command_editor" || command === "save_battle_scenes" || command === "save_advanced_battle_scenes"
      )).toBe(false);
    });
  });

  it.each([false, true])("keeps the selected skill source visible and allows reselecting it in advanced mode %s", async advancedMode => {
    const user = userEvent.setup();
    mockInvoke(async () => []);
    renderWithTheme(<CommandEditor projectId="project_1" advancedMode={advancedMode}
      partyLineup={[makeServant(1, "甲"), makeServant(2, "乙"), makeServant(3, "丙")]} />);
    if (advancedMode) await selectPreparation();
    await user.click(await screen.findByRole("button", { name: "添加技能指令" }));
    await user.click(screen.getByRole("button", { name: "甲" }));
    expect(screen.getByRole("button", { name: "甲" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "技能 2" })).toHaveTextContent("技能 2");
    await user.click(screen.getByRole("button", { name: "重选" }));
    expect(screen.queryByRole("button", { name: "技能 2" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "乙" }));
    expect(screen.getByRole("button", { name: "乙" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "技能 2" })).toHaveTextContent("技能 2");
  });

  it("keeps the saved document visible when a backend mutation fails", async () => {
    vi.mocked(invoke).mockImplementation(async command => {
      if(command === "load_command_editor") return {scenes:[makeScene("stable","skill_1")],wave:0,turn:0,partyPreview:[initialPreview]};
      if(command === "mutate_command_editor") throw new Error("无法写入配置");
      return [];
    });
    renderWithTheme(<CommandEditor projectId="project_1" partyLineup={[]} />);
    await userEvent.click(await screen.findByRole("button",{name:"添加 Turn"}));
    expect(await screen.findByRole("alert")).toHaveTextContent("无法写入配置");
    expect(screen.getByRole("group", { name: "第 1/1 回合" })).toHaveTextContent("01/ 01");
    expect(screen.getByRole("button",{name:"添加 Turn"})).toBeEnabled();
  });

  describe("deleting a Grand turn with an open draft", () => {
    const target: PreparationAction = { id: "target", type: "enemyTarget", target: "enemy_1" };
    const equipment: PreparationAction = { id: "equipment", type: "equipment", skill: "skill_2", target: null };
    const strategy: GrandCardStrategy = {
      customRules: [{
        id: "rule", name: "第二回合规则",
        slots: Array.from({ length: 3 }, () => ({ servantId: null, kind: "any", color: "any" })),
      }],
    };

    async function setup(actions: PreparationAction[], skillEditorLayout: "guided" | "simple" = "guided") {
      let saved: AdvancedBattleScene[] = [{
        id: "scene",
        turns: [
          { id: "first", actions: [target] },
          { id: "second", actions, grandCardStrategy: strategy },
        ],
        rules: [],
      }];
      mockInvoke(async (command, args) => {
        if (command === "load_advanced_battle_scenes") return saved;
        if (command === "save_advanced_battle_scenes") {
          saved = (args as { scenes: AdvancedBattleScene[] }).scenes;
        }
        return [];
      });
      const user = userEvent.setup();
      const open = () => renderWithTheme(<CommandEditor projectId="delete-turn" advancedMode partyLineup={[]} skillEditorLayout={skillEditorLayout} />);
      const { unmount } = open();
      await selectPreparation();
      await user.click(screen.getByRole("button", { name: "编辑行动 1" }));
      expect(screen.getByRole("group", { name: "选择敌方目标" })).toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: "删除当前 Turn" }));
      return { user, open, unmount, turns: () => saved[0].turns };
    }

    it.each(["guided", "simple"] as const)("keeps the surviving equipment action and strategy after reopening in %s mode", async layout => {
      const { user, turns, unmount, open } = await setup([equipment], layout);
      await user.click(screen.getByRole("button", { name: "确认删除" }));
      await screen.findByRole("group", { name: "第 1/1 回合" });
      expect(screen.queryByRole("group", { name: "选择敌方目标" })).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "编辑行动 1" })).toBeEnabled();
      expect(turns()).toEqual([{ id: "second", actions: [equipment], grandCardStrategy: strategy }]);
      unmount();
      open();
      await selectPreparation();
      expect(screen.getByLabelText(/^御主礼装 (?:释放 )?技能 2(?: |$)/)).toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: "编辑行动 1" }));
      expect(screen.getByText("编辑技能指令")).toBeInTheDocument();
      await user.keyboard("{Escape}");
      await user.click(screen.getByRole("button", { name: /攻击阶段/ }));
      expect(screen.getByRole("button", { name: "删除第二回合规则" })).toBeInTheDocument();
    });

    it("can add directly to an empty successor", async () => {
      const { user, turns } = await setup([]);
      await user.click(screen.getByRole("button", { name: "确认删除" }));
      await screen.findByRole("group", { name: "第 1/1 回合" });
      expect(screen.queryByRole("group", { name: "选择敌方目标" })).not.toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: "选择敌方目标" }));
      await user.click(screen.getByRole("button", { name: "敌人 6" }));
      await waitFor(() => expect(turns()).toEqual([{
        id: "second", actions: [expect.objectContaining({ type: "enemyTarget", target: "enemy_6" })],
        grandCardStrategy: strategy,
      }]));
    });

    it.each(["button", "Escape"])("keeps editing the original action after cancelling deletion with %s", async method => {
      const { user, turns } = await setup([equipment]);
      if (method === "Escape") await user.keyboard("{Escape}");
      else await user.click(screen.getByRole("button", { name: "取消" }));
      expect(turns()?.[0].actions).toEqual([target]);
      expect(invoke).not.toHaveBeenCalledWith("mutate_command_editor", expect.anything());
      await user.click(screen.getByRole("button", { name: "敌人 6" }));
      await waitFor(() => expect(turns()?.[0]).toMatchObject({
        id: "first", actions: [{ ...target, target: "enemy_6" }],
      }));
      expect(turns()?.[1].actions).toEqual([equipment]);
    });
  });

  it("confirms deleting a configured turn without offering undo", async () => {
    const scene=makeScene("scene","skill_1");scene.turns.push({...scene.turns[0],id:"second",preparationActions:[]});
    mockInvoke(async command => command === "load_battle_scenes" ? [scene] : []);
    renderWithTheme(<CommandEditor projectId="project_1" partyLineup={[]} />);
    await userEvent.click(await screen.findByRole("button",{name:"删除当前 Turn"}));
    await userEvent.click(screen.getByRole("button",{name:"取消"}));
    expect(screen.getByRole("group", { name: "第 1/2 回合" })).toHaveTextContent("01/ 02");
    await userEvent.click(screen.getByRole("button",{name:"删除当前 Turn"}));
    await userEvent.click(screen.getByRole("button",{name:"确认删除"}));
    expect(await screen.findByRole("group", { name: "第 1/1 回合" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "撤销上次修改" })).not.toBeInTheDocument();
    expect(screen.queryByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).not.toBeInTheDocument();
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("save_battle_scenes", expect.objectContaining({
      scenes: [expect.objectContaining({ turns: [expect.objectContaining({ id: "second" })] })],
    }));
  });

  it.each([false, true])("does not offer undo after adding a turn in advanced mode %s", async advancedMode => {
    mockInvoke(async () => []);
    renderWithTheme(<CommandEditor projectId="project_1" advancedMode={advancedMode} partyLineup={[]} />);
    await userEvent.click(await screen.findByRole("button", { name: "添加 Turn" }));
    expect(await screen.findByRole("group", { name: "第 2/2 回合" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "撤销上次修改" })).not.toBeInTheDocument();
    expect(vi.mocked(invoke).mock.calls.some(([command, args]) => command === "mutate_command_editor" &&
      (args as { mutation: { type: string } }).mutation.type === "undo")).toBe(false);
  });

  it("reports a failed Grand save without replacing the saved role", async () => {
    const onGrandServantsChange=vi.fn().mockRejectedValue(new Error("保存冠位失败"));
    mockInvoke(async()=>[]);
    renderWithTheme(<CommandEditor projectId="project_1" advancedMode partyLineup={[makeServant(1,"甲")]} onGrandServantsChange={onGrandServantsChange} />);
    await userEvent.click(await screen.findByRole("button",{name:"选择主冠位"}));
    await userEvent.click(screen.getByRole("button",{name:"甲"}));
    await userEvent.click(screen.getByRole("button",{name:"确认更换"}));
    expect(await screen.findByRole("alert")).toHaveTextContent("保存冠位失败");
    expect(screen.getByRole("button",{name:"选择主冠位"})).toBeEnabled();
  });

  it("cancels Grand replacement without writing and disables unconfigured candidates", async () => {
    const onGrandServantsChange=vi.fn();
    mockInvoke(async()=>[]);
    renderWithTheme(<CommandEditor projectId="project_1" advancedMode partyLineup={[makeServant(1,"甲")]} onGrandServantsChange={onGrandServantsChange} />);
    await userEvent.click(await screen.findByRole("button",{name:"选择主冠位"}));
    expect(screen.getByRole("button",{name:"位置 6 未配置从者"})).toBeDisabled();
    expect(screen.getByRole("button",{name:"确认更换"})).toBeDisabled();
    await userEvent.click(screen.getByRole("button",{name:"甲"}));
    await userEvent.click(screen.getByRole("button",{name:"取消"}));
    expect(onGrandServantsChange).not.toHaveBeenCalled();
  });

  it("shows one Battle at a time and keeps the editor body in a scroll region", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_battle_scenes") {
        return [makeScene("scene_1", "skill_1"), makeScene("scene_2", "skill_3")];
      }
      return [];
    });

    const { container } = renderWithTheme(
      <CommandEditor
        projectId="project_1"
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );

    expect(await screen.findByLabelText("第 1/2 面")).toBeInTheDocument();
    expect(screen.getByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).toBeInTheDocument();
    expect(screen.queryByLabelText(/^御主礼装 (?:释放 )?技能 3(?: |$)/)).not.toBeInTheDocument();
    expect(container.querySelector(".command-scroll-region")).not.toBeNull();

    await user.click(screen.getByRole("button", { name: "下一场战斗" }));

    expect(screen.getByLabelText("第 2/2 面")).toBeInTheDocument();
    expect(screen.getByLabelText(/^御主礼装 (?:释放 )?技能 3(?: |$)/)).toBeInTheDocument();
    expect(screen.queryByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).not.toBeInTheDocument();
  });

  it("adds, switches, and protects battle turns", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_battle_scenes") {
        return [makeScene("scene_1", "skill_1")];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );

    expect(await screen.findByRole("group", { name: "第 1/1 回合" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Turn 帮助" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "删除当前 Turn" })).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "添加 Turn" }));

    expect(screen.getByRole("group", { name: "第 2/2 回合" })).toHaveTextContent("02/ 02");
    expect(screen.getByRole("button", { name: "删除当前 Turn" })).toBeEnabled();
    expect(screen.queryByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).not.toBeInTheDocument();
    await waitFor(() => {
      expect(vi.mocked(invoke)).toHaveBeenCalledWith(
        "save_battle_scenes",
        expect.objectContaining({
          scenes: [
            expect.objectContaining({
              turns: expect.arrayContaining([
                expect.objectContaining({ id: "scene_1_turn_1" }),
                expect.objectContaining({ preparationActions: [] }),
              ]),
            }),
          ],
        })
      );
    });

    await user.click(screen.getByRole("button", { name: "上一回合" }));
    expect(screen.getByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).toBeInTheDocument();
  });

  it("uses the advanced scene commands in advanced mode", async () => {
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );

    expect(await screen.findByText("冠位配置")).toBeInTheDocument();
    expect(screen.getByText("启动条件")).toBeInTheDocument();
    expect(screen.getByRole("button", {name:/控制行动/})).toBeInTheDocument();
    expect(screen.queryByRole("button", {name: "添加技能指令"})).not.toBeInTheDocument();
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("load_advanced_battle_scenes", {
      projectId: "project_1",
    });
    expect(vi.mocked(invoke)).not.toHaveBeenCalledWith("load_battle_scenes", {
      projectId: "project_1",
    });
  });

  it("adds and switches Grand Battle turns beside the action control", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [{
          id: "advanced_scene_1",
          startupActions: [{
            type: "equipment",
            id: "legacy_action",
            skill: "skill_1",
            target: null,
          }],
          rules: [],
        } satisfies AdvancedBattleScene];
      }
      if (cmd === "get_servant_face_path") return null;
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );
    await selectPreparation();

    expect(await screen.findByRole("button", {name: "添加技能指令"})).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "添加技能指令" })).toBeInTheDocument();
    const firstTurn = screen.getByRole("group", { name: "第 1/1 回合" });
    expect(firstTurn).toBeInTheDocument();
    expect(
      firstTurn.compareDocumentPosition(screen.getByRole("button", { name: "添加技能指令" }))
    ).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(screen.getByRole("button", { name: "删除当前 Turn" })).toBeDisabled();
    expect(screen.getByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "添加 Turn" }));

    expect(screen.getByRole("group", { name: "第 2/2 回合" })).toHaveTextContent("02/ 02");
    expect(screen.getByRole("button", { name: "删除当前 Turn" })).toBeEnabled();
    expect(screen.queryByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).not.toBeInTheDocument();
    await waitFor(() => {
      expect(vi.mocked(invoke)).toHaveBeenCalledWith(
        "save_advanced_battle_scenes",
        expect.objectContaining({
          scenes: [
            expect.objectContaining({
              startupActions: [],
              turns: [
                expect.objectContaining({
                  actions: [expect.objectContaining({ id: "legacy_action" })],
                }),
                expect.objectContaining({ actions: [] }),
              ],
            }),
          ],
        })
      );
    });

    await user.click(screen.getByRole("button", { name: "上一回合" }));
    expect(screen.getByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).toBeInTheDocument();
  });

  it("saves and clears one enemy target for the advanced battle", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") return [];
      if (cmd === "get_servant_face_path") return null;
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );

    await user.click(await screen.findByRole("button", {name:/^\d+ 敌方目标/}));
    expect(screen.getByText("敌方目标选择")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /敌人/ })).toHaveLength(6);

    await user.click(screen.getByRole("button", { name: "敌人 5" }));
    await waitFor(() => {
      expect(vi.mocked(invoke)).toHaveBeenCalledWith(
        "save_advanced_battle_scenes",
        expect.objectContaining({
          projectId: "project_1",
          scenes: [expect.objectContaining({ enemyTarget: "enemy_5" })],
        })
      );
    });

    await user.click(screen.getByRole("button", { name: "敌人 5" }));
    await waitFor(() => {
      expect(vi.mocked(invoke)).toHaveBeenLastCalledWith(
        "save_advanced_battle_scenes",
        expect.objectContaining({
          projectId: "project_1",
          scenes: [expect.objectContaining({ enemyTarget: null })],
        })
      );
    });
  });

  it("shows the Grand turn's preparation target without adding a scene-wide target", async () => {
    mockInvoke(async (cmd: string) => cmd === "load_advanced_battle_scenes" ? [{
      id: "grand",
      turns: [{ id: "first", actions: [{ id: "target", type: "enemyTarget", target: "enemy_2" }] }],
      rules: [],
    } satisfies AdvancedBattleScene] : []);
    renderWithTheme(<CommandEditor projectId="grand" advancedMode partyLineup={[]} />);
    await userEvent.click(await screen.findByRole("button", { name: /^\d+ 敌方目标/ }));
    expect(screen.getByText("准备阶段最后选中敌人 2，攻击前不再选敌")).toBeVisible();
    expect(screen.getByRole("button", { name: "清除目标" })).toBeDisabled();
  });

  it("restores the saved advanced enemy target", async () => {
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [{
          id: "advanced_scene_1",
          enemyTarget: "enemy_3",
          rules: [],
        } satisfies AdvancedBattleScene];
      }
      if (cmd === "get_servant_face_path") return null;
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );

    await userEvent.click(await screen.findByRole("button", {name:/^\d+ 敌方目标/}));
    expect(screen.getByRole("button", { name: "敌人 3" })).toHaveClass("selected");
  });

  it("cancels the advanced preparation picker without saving a partial skill", async () => {
    const user = userEvent.setup();
    mockInvoke(async () => []);
    renderWithTheme(<CommandEditor projectId="project_1" advancedMode partyLineup={[makeServant(1, "甲"), makeServant(2, "乙"), makeServant(3, "丙")]} />);
    await selectPreparation();
    await user.click(await screen.findByRole("button", { name: "添加技能指令" }));
    await user.click(screen.getByRole("button", { name: "御主礼装" }));
    expect(screen.getByRole("button", { name: "技能 1" })).toBeInTheDocument();
    vi.mocked(invoke).mockClear();
    const cancel = screen.getByRole("button", { name: "撤销添加行动" });
    expect(cancel).toHaveTextContent("取消");
    await user.click(cancel);
    expect(screen.getByRole("button", { name: "添加技能指令" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "技能 1" })).not.toBeInTheDocument();
    expect(vi.mocked(invoke).mock.calls.some(([command]) => command === "mutate_command_editor" || command === "save_advanced_battle_scenes")).toBe(false);
  });

  it("shows advanced startup targets when the selected servant skill targets one ally", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string, args) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      const servantId =
        args && !Array.isArray(args) && typeof args === "object" && "servantId" in args
          ? args.servantId
          : null;
      if (cmd === "get_servant_skill_targeting" && servantId === 1) {
        return [
          {
            servantCollectionNo: 1,
            skillId: 101,
            skillNum: 1,
            funcTargetTypes: ["ptOne"],
          },
        ];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );
    await selectPreparation();

    await screen.findByRole("button", { name: "添加技能指令" });
    await waitFor(() => {
      expect(vi.mocked(invoke)).toHaveBeenCalledWith("get_servant_skill_targeting", {
        servantId: 1,
        variantKey: "1",
      });
    });
    await user.click(screen.getByRole("button", { name: "添加技能指令" }));
    const sourceButtons = screen.getAllByRole("button", { name: "甲" });
    await user.click(sourceButtons[sourceButtons.length - 1]);
    await user.click(screen.getByRole("button", { name: "技能 1" }));

    await waitFor(() => {
      expect(screen.queryByRole("button", { name: "无目标" })).not.toBeInTheDocument();
    });
    expect(screen.getAllByRole("button", { name: "甲" }).length).toBeGreaterThan(0);
    expect(screen.getAllByRole("button", { name: "乙" }).length).toBeGreaterThan(0);
    expect(screen.getAllByRole("button", { name: "丙" }).length).toBeGreaterThan(0);
  });

  it("shows both target choices and a hint for an advanced mixed-targeting skill", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string, args) => {
      if (cmd === "load_advanced_battle_scenes") return [];
      const servantId =
        args && !Array.isArray(args) && typeof args === "object" && "servantId" in args
          ? args.servantId
          : null;
      if (cmd === "get_servant_skill_targeting" && servantId === 1) {
        return [
          {
            servantCollectionNo: 1,
            skillId: 2477450,
            skillNum: 2,
            funcTargetTypes: ["ptOne", "ptOneOther"],
            targetingMode: "mixed",
          },
        ];
      }
      if (cmd === "get_servant_face_path") return null;
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );
    await selectPreparation();

    await waitFor(() => {
      expect(vi.mocked(invoke)).toHaveBeenCalledWith("get_servant_skill_targeting", {
        servantId: 1,
        variantKey: "1",
      });
    });
    await user.click(screen.getByRole("button", { name: "添加技能指令" }));
    const sourceButtons = screen.getAllByRole("button", { name: "甲" });
    await user.click(sourceButtons[sourceButtons.length - 1]);
    await user.click(screen.getByRole("button", { name: "技能 2" }));

    expect(screen.getByRole("button", { name: "无目标" })).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "乙" }).length).toBeGreaterThan(0);
    expect(screen.getByText("该技能存在可选择目标与无需选择目标两种形态")).toHaveClass(
      "battle-targeting-mode-hint"
    );
  });

  it("saves advanced startup servant skills without targets when targeting is not required", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_skill_targeting") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );
    await selectPreparation();

    await screen.findByRole("button", { name: "添加技能指令" });
    await waitFor(() => {
      expect(vi.mocked(invoke)).toHaveBeenCalledWith("get_servant_skill_targeting", {
        servantId: 1,
        variantKey: "1",
      });
    });
    await user.click(screen.getByRole("button", { name: "添加技能指令" }));
    const sourceButtons = screen.getAllByRole("button", { name: "甲" });
    await user.click(sourceButtons[sourceButtons.length - 1]);
    await user.click(screen.getByRole("button", { name: "技能 1" }));

    await waitFor(() => {
      expect(vi.mocked(invoke)).toHaveBeenCalledWith(
        "save_advanced_battle_scenes",
        expect.objectContaining({
          projectId: "project_1",
          scenes: [
            expect.objectContaining({
              turns: [
                expect.objectContaining({
                  actions: [
                    expect.objectContaining({
                      type: "servant",
                      servant: "servant_1",
                      skill: "skill_1",
                      target: null,
                    }),
                  ],
                }),
              ],
            }),
          ],
        })
      );
    });
    expect(screen.queryByRole("button", { name: "无目标" })).not.toBeInTheDocument();
  });

  it("keeps showing advanced startup targets when automatic skill target recognition is disabled", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_skill_targeting") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        disableAutoSkillTargetRecognition
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );
    await selectPreparation();

    await user.click(await screen.findByRole("button", { name: "添加技能指令" }));
    const sourceButtons = screen.getAllByRole("button", { name: "甲" });
    await user.click(sourceButtons[sourceButtons.length - 1]);
    await user.click(screen.getByRole("button", { name: "技能 1" }));

    expect(await screen.findByRole("button", { name: "无目标" })).toBeInTheDocument();
  });

  it.each(["normal", "advanced", "control"])("orders manual skill targets and preserves actions in %s", async mode => {
    const user = userEvent.setup();
    mockInvoke(async () => []);
    const mysticCode: MysticCode = {
      id: 20, name: "御主礼装", itemMalePath: null, itemFemalePath: null,
      masterFigureMalePath: null, masterFigureFemalePath: null,
      masterFaceMalePath: null, masterFaceFemalePath: null,
      skills: [{ id: 1, slot: 1, name: "强化技能", iconPath: null, targetingMode: "noTarget" }],
    };
    renderWithTheme(<CommandEditor projectId="project_1" advancedMode={mode !== "normal"}
      disableAutoSkillTargetRecognition mysticCode={mysticCode}
      partyLineup={[makeServant(1, "甲"), makeServant(2, "乙"), makeServant(3, "丙"), makeServant(4, "丁")]} />);
    if (mode === "control") {
      await user.click(await screen.findByRole("button", { name: /控制行动/ }));
    } else {
      await selectPreparation();
    }
    const trigger = mode === "control" ? "添加控制指令" : "添加技能指令";
    await user.click(await screen.findByRole("button", { name: trigger }));
    await user.click(screen.getByRole("button", { name: "甲" }));
    await user.click(screen.getByRole("button", { name: "技能 1" }));
    const targets = within(screen.getByRole("group", { name: "技能目标" }));
    expect(targets.getAllByRole("button").map(button => button.getAttribute("aria-label")))
      .toEqual(["无目标", "甲", "乙", "丙"]);
    expect(targets.getByText("不指定技能目标")).toBeInTheDocument();
    await user.click(targets.getByRole("button", { name: "无目标" }));
    expect(await screen.findByLabelText(/^甲 (?:释放 )?技能 1$/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: trigger }));
    await user.click(screen.getByRole("button", { name: "御主礼装" }));
    await user.click(screen.getByRole("button", { name: "强化技能" }));
    const equipmentTargets = within(screen.getByRole("group", { name: "技能目标" }));
    expect(equipmentTargets.getAllByRole("button").map(button => button.getAttribute("aria-label")))
      .toEqual(["无目标", "甲", "乙", "丙", "换人技能"]);
    expect(equipmentTargets.getByRole("button", { name: "换人技能" }).querySelector("img"))
      .toHaveAttribute("src", expect.stringContaining("icon_order_change"));
    await user.click(equipmentTargets.getByRole("button", { name: "换人技能" }));
    await user.click(screen.getByRole("button", { name: "乙" }));
    await user.click(screen.getByRole("button", { name: "丁" }));
    const summary = await screen.findByLabelText(/御主礼装 (?:释放 )?技能 1 Order Change 乙 ↔ 丁/);
    const outcome = summary.querySelector(".command-row-outcome") as HTMLElement;
    expect(outcome.querySelectorAll(".battle-inline-face")).toHaveLength(2);
    expect(within(outcome).getByText("↔")).toBeInTheDocument();
    expect(within(outcome).queryByText("乙", { exact: true })).not.toBeInTheDocument();
    expect(within(outcome).queryByText("丁", { exact: true })).not.toBeInTheDocument();
  });

  it("renders advanced equipment actions with the shared mystic code fallback", async () => {
    const scene: AdvancedBattleScene = {
      id: "advanced_1",
      startupActions: [
        {
          type: "equipment",
          id: "eq_1",
          skill: "skill_1",
          target: null,
        },
      ],
      rules: [],
    };
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [scene];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    const { container } = renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );
    await selectPreparation();

    expect(await screen.findByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).toBeInTheDocument();
    const summary = container.querySelector(".battle-action-summary");
    const icon = summary?.querySelector(".command-row-source > .battle-inline-square");
    expect(icon).toHaveClass("battle-inline-square");
    expect(icon).toHaveAccessibleName("御主礼装");
    expect(await within(icon as HTMLElement).findByText("礼", { exact: true })).toBeInTheDocument();
    expect(icon).toHaveClass("battle-mystic-code-icon");
    expect(icon?.querySelector(".battle-support-badge")).toBeNull();
  });

  it("configures grand servants from the advanced main output section", async () => {
    const user = userEvent.setup();
    const onGrandServantsChange = vi.fn();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        onGrandServantsChange={onGrandServantsChange}
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );

    await screen.findByText("冠位配置");
    await user.click(screen.getByRole("button", {name:"选择主冠位"}));
    await user.click(screen.getByRole("button", { name: "甲" }));
    await user.click(screen.getByRole("button", {name:"确认更换"}));

    expect(onGrandServantsChange).toHaveBeenCalledWith([
      { memberId: null, slotIndex: 0, servantId: 1, isSupport: false, npCard: "auto", priority: "damage", role: "main" },
    ]);
  });

  it("allows any class in the advanced grand output picker", async () => {
    const user = userEvent.setup();
    const onGrandServantsChange = vi.fn();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        grandClass="berserker"
        onGrandServantsChange={onGrandServantsChange}
        partyLineup={[
          makeServant(1, "剑阶甲", undefined, "saber"),
          makeServant(2, "狂阶乙", undefined, "berserker"),
          makeServant(3, "术阶丙", undefined, "caster"),
        ]}
      />
    );

    await screen.findByText("冠位配置");
    await user.click(screen.getByRole("button", {name:"选择主冠位"}));
    expect(screen.getByRole("button", { name: "剑阶甲" })).not.toBeDisabled();
    expect(screen.getByRole("button", { name: "术阶丙" })).not.toBeDisabled();

    await user.click(screen.getByRole("button", { name: "剑阶甲" }));
    await user.click(screen.getByRole("button", {name:"确认更换"}));

    expect(onGrandServantsChange).toHaveBeenCalledWith([
      { memberId: null, slotIndex: 0, servantId: 1, isSupport: false, npCard: "auto", priority: "damage", role: "main" },
    ]);
  });

  it("keeps persisted grand servants that do not match the selected grand class", async () => {
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        grandClass="berserker"
        grandServants={[{ slotIndex: 0, npCard: "auto", priority: "damage" }]}
        partyLineup={[
          makeServant(1, "剑阶甲", undefined, "saber"),
          makeServant(2, "狂阶乙", undefined, "berserker"),
          makeServant(3, "术阶丙", undefined, "caster"),
        ]}
      />
    );

    await screen.findByText("冠位配置");

    expect(screen.getByRole("button", { name: "主冠位：剑阶甲" })).toBeInTheDocument();
  });

  it("adds a second grand output servant without class restriction", async () => {
    const user = userEvent.setup();
    const onGrandServantsChange = vi.fn();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        grandClass="berserker"
        grandServants={[{ slotIndex: 0, npCard: "auto", priority: "damage" }]}
        onGrandServantsChange={onGrandServantsChange}
        partyLineup={[
          makeServant(1, "剑阶甲", undefined, "saber"),
          makeServant(2, "狂阶乙", undefined, "berserker"),
          makeServant(3, "术阶丙", undefined, "caster"),
        ]}
      />
    );

    await screen.findByText("冠位配置");
    expect(screen.getByRole("button", { name: "主冠位：剑阶甲" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", {name:"选择副冠位"}));
    expect(screen.getByRole("button", { name: "狂阶乙" })).not.toBeDisabled();

    await user.click(screen.getByRole("button", { name: "狂阶乙" }));
    await user.click(screen.getByRole("button", {name:"确认更换"}));

    expect(onGrandServantsChange).toHaveBeenCalledWith([
      { memberId: null, slotIndex: 0, servantId: null, isSupport: false, npCard: "auto", priority: "damage", role: "main" },
      { memberId: null, slotIndex: 1, servantId: 2, isSupport: false, npCard: "auto", priority: "damage", role: "deputy" },
    ]);
  });

  it("assigns explicit single and aoe roles for lancer grand servants", async () => {
    const user = userEvent.setup();
    const onGrandServantsChange = vi.fn();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") return [];
      if (cmd === "get_servant_face_path") return null;
      return [];
    });

    function LancerHarness() {
      const [grandServants, setGrandServants] = useState<GrandServantConfig[]>([]);
      return (
        <CommandEditor
          projectId="project_1"
          advancedMode
          grandClass="lancer"
          grandServants={grandServants}
          onGrandServantsChange={(next) => {
            onGrandServantsChange(next);
            setGrandServants(next);
          }}
          partyLineup={[
            makeServant(1, "单体甲", "buster", "lancer"),
            makeServant(2, "光炮乙", "arts", "lancer"),
            makeServant(3, "丙"),
          ]}
        />
      );
    }

    renderWithTheme(<LancerHarness />);
    expect(await screen.findByRole("button", { name: "选择单体冠位" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "选择光炮冠位" })).toBeInTheDocument();
    expect(screen.queryByText("主")).not.toBeInTheDocument();
    expect(screen.queryByText("副")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", {name:"选择单体冠位"}));
    await user.click(screen.getByRole("button", { name: "单体甲" }));
    await user.click(screen.getByRole("button", {name:"确认更换"}));
    expect(screen.getByRole("button", { name: "单体冠位：单体甲" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", {name:"选择光炮冠位"}));
    await user.click(screen.getByRole("button", { name: "光炮乙" }));
    await user.click(screen.getByRole("button", {name:"确认更换"}));
    expect(screen.getByRole("button", { name: "光炮冠位：光炮乙" })).toBeInTheDocument();
    expect(onGrandServantsChange).toHaveBeenLastCalledWith([
      expect.objectContaining({ slotIndex: 0, role: "single" }),
      expect.objectContaining({ slotIndex: 1, role: "aoe" }),
    ]);

    await user.click(screen.getByRole("button", { name: "单体冠位：单体甲" }));
    expect(screen.queryByRole("combobox", { name: "出卡策略" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "设为主" })).not.toBeInTheDocument();
  });

  it("marks the support servant avatar in advanced command settings", async () => {
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    const altria = makeServant(2, "乙");
    const partyLineup = [
      makeServant(1, "甲"),
      altria,
      makeServant(3, "丙"),
      altria,
      makeServant(5, "戊"),
      makeServant(6, "己"),
    ];
    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={partyLineup}
        partyMembers={partyLineup.map((servant, index) => ({
          servant,
          isSupport: index === 3,
        }))}
      />
    );

    await screen.findByText("冠位配置");
    await userEvent.click(screen.getByRole("button", {name:"选择主冠位"}));

    const altriaButtons = screen.getAllByRole("button", { name: "乙" });
    expect(altriaButtons).toHaveLength(2);
    expect(altriaButtons[0].querySelector(".battle-support-badge")).toBeNull();
    expect(altriaButtons[1].querySelector(".battle-support-badge")).not.toBeNull();
    expect(screen.getByRole("dialog", {name:"更换冠位从者"}).querySelectorAll(".battle-support-badge")).toHaveLength(1);
  });

  it("keeps grand servant settings open across saved color and priority changes", async () => {
    const user = userEvent.setup();
    mockInvoke(async cmd => cmd === "get_servant_face_path" ? null : []);
    function Editor() {
      const [grand, setGrand] = useState<GrandServantConfig[]>([{ slotIndex: 0 }]);
      return <CommandEditor projectId="project_1" advancedMode partyLineup={[makeServant(1, "甲")]}
        grandServants={grand} onGrandServantsChange={setGrand} />;
    }
    const loads = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "load_command_editor").length;
    const before = loads();
    renderWithTheme(<Editor />);
    await user.click(await screen.findByRole("button", { name: "主冠位：甲" }));
    await user.click(screen.getByRole("combobox", { name: "宝具颜色" }));
    await user.click(await screen.findByRole("option", { name: "蓝卡" }));
    expect(screen.getByRole("combobox", { name: "宝具颜色" })).toHaveTextContent("蓝卡");
    await user.click(screen.getByRole("combobox", { name: "出卡策略" }));
    await user.click(await screen.findByRole("option", { name: "NP 优先" }));
    await user.click(screen.getByRole("button", { name: "完成" }));
    expect(screen.getByRole("combobox", { name: "主冠位宝具颜色" })).toHaveTextContent("蓝卡");
    expect(screen.getByRole("combobox", { name: "主冠位出卡策略" })).toHaveTextContent("NP 优先");
    expect(loads() - before).toBe(1);
  });

  it("shows inferred NP color for automatic grand servant settings", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        grandServants={[{ slotIndex: 0, npCard: "auto", priority: "damage" }]}
        partyLineup={[
          makeServant(1, "甲", "buster"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );

    expect(await screen.findByRole("combobox", { name: "主冠位宝具颜色" })).toHaveTextContent("自动读取（红）");

    await user.click(screen.getByRole("button", { name: "主冠位：甲" }));
    await user.click(screen.getByRole("combobox", { name: "宝具颜色" }));

    expect(await screen.findByRole("option", { name: "自动读取（红）" })).toBeInTheDocument();
  });

  it("shows grand card rules in the attack step without redundant ordering controls", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        grandServants={[{ slotIndex: 0, npCard: "auto", priority: "damage" }]}
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );

    await user.click(await screen.findByRole("button", {name:/攻击阶段/}));
    expect(screen.getByRole("button", {name:"添加规则"})).toBeInTheDocument();
    expect(screen.queryByText("技能指令")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /上移/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /下移/ })).not.toBeInTheDocument();
    expect(screen.queryByText("连携")).not.toBeInTheDocument();
    expect(screen.queryByText("必须包含")).not.toBeInTheDocument();
    expect(screen.queryByText("排除")).not.toBeInTheDocument();
  });

  it("saves grand card rules to the selected turn and restores them when reopening", async () => {
    const user = userEvent.setup();
    const legacyStrategy: GrandCardStrategy = {
      customRules: [{
        id: "legacy",
        name: "旧规则",
        slots: Array.from({ length: 3 }, () => ({ servantId: null, kind: "any", color: "any" })),
      }],
    };
    let saved: AdvancedBattleScene[] = [{
      id: "grand",
      rules: [],
      turns: [{ id: "first", actions: [] }],
    }];
    mockInvoke(async (command, args) => {
      if (command === "load_advanced_battle_scenes") return saved;
      if (command === "save_advanced_battle_scenes") {
        saved = (args as { scenes: AdvancedBattleScene[] }).scenes;
        return null;
      }
      return [];
    });
    const editor = () => (
      <CommandEditor
        projectId="grand-turn-rules"
        advancedMode
        grandCardStrategy={legacyStrategy}
        partyLineup={[makeServant(1, "甲", "buster"), makeServant(2, "乙"), makeServant(3, "丙")]}
      />
    );
    const { unmount } = renderWithTheme(editor());

    await user.click(await screen.findByRole("button", { name: /攻击阶段/ }));
    expect(screen.getByText("TURN 01")).toBeInTheDocument();
    expect(screen.queryByText(/WAVE/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "下一场战斗" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "删除旧规则" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "添加 Turn" }));
    expect(await screen.findByText("TURN 02")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "删除旧规则" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "添加规则" }));

    expect(screen.queryByRole("region", { name: "设置策略" })).not.toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: /第 1 张，任意从者/ }));
    expect(await screen.findByRole("region", { name: "设置策略" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "设置策略" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "冠位从者" }));
    expect(screen.getByRole("group", { name: "指令卡类型" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "重选" }));
    await user.click(screen.getByRole("button", { name: "甲" }));
    await user.click(screen.getByRole("button", { name: "宝具" }));
    expect(screen.queryByRole("region", { name: "设置策略" })).not.toBeInTheDocument();

    const secondTurn = saved[0].turns?.[1];
    expect(saved[0].turns?.[0].grandCardStrategy).toBeUndefined();
    expect(secondTurn?.grandCardStrategy?.customRules).toHaveLength(1);
    expect(secondTurn?.grandCardStrategy?.customRules?.[0]).toMatchObject({
      slots: [
        expect.objectContaining({
          servantId: 1,
          grandServant: false,
          kind: "np",
          color: "buster",
        }),
        expect.objectContaining({ servantId: null }),
        expect.objectContaining({ servantId: null }),
      ],
    });

    expect(screen.getAllByRole("button", { name: /任意从者/ })).toHaveLength(2);
    unmount();
    renderWithTheme(editor());
    await user.click(await screen.findByRole("button", { name: /攻击阶段/ }));
    expect(screen.getByRole("button", { name: /第 1 张，任意从者/ })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "下一回合" }));
    expect(screen.getByRole("button", { name: /第 1 张，甲，宝具/ })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "删除自定义规则" }));
    expect(saved[0].turns?.[1].grandCardStrategy).toMatchObject({ customRules: [] });
    await user.click(screen.getByRole("button", { name: "上一回合" }));
    expect(screen.getByRole("button", { name: /第 1 张，任意从者/ })).toBeInTheDocument();
  });

  it("keeps normal cards and the independent Grand strategy through mode changes and reopening", async () => {
    const user = userEvent.setup();
    const strategy: GrandCardStrategy = {
      customRules: [{
        id: "original", name: "Chaldea 出卡",
        slots: Array.from({ length: 3 }, () => ({ servantId: null, kind: "any", color: "any" })),
      }],
    };
    const second = { id: "second", actions: [] };
    let saved: AdvancedBattleScene[] = [{
      id: "grand", rules: [], grandAutoOrderChange: true,
      turns: [{ id: "first", actions: [], grandCardStrategy: strategy }, second],
    }];
    mockInvoke(async (command, args) => {
      if (command === "load_advanced_battle_scenes") return saved;
      if (command === "save_advanced_battle_scenes") saved = args.scenes as AdvancedBattleScene[];
      if (command === "get_command_codes") return { status: "ready", entries: [{ id: 17, collectionNo: 1, name: "人类" }] };
      return [];
    });
    const lineup = [makeServant(65, "德雷克"), makeServant(2, "乙"), makeServant(3, "丙")];
    const editor = () => renderWithTheme(
      <CommandEditor projectId="modes" advancedMode partyLineup={lineup}
        partyMembers={lineup.map((servant, i) => ({ servant, memberId: "slot-" + i, isSupport: i === 0 }))} />
    );
    const { unmount } = editor();
    const button = (name: string) => screen.getByRole("button", { name });
    const first = () => saved[0].turns![0];
    await user.click(await screen.findByRole("button", { name: /攻击阶段/ }));
    expect(button("戴冠战策略")).toHaveAttribute("aria-pressed", "true");
    expect(within(screen.getByRole("group", { name: "攻击模式" })).getAllByRole("button")).toHaveLength(2);
    await user.click(button("普通出卡"));
    expect(first().attackPriority).toHaveLength(3);
    expect(screen.getAllByRole("button", { name: "未设置攻击" })).toHaveLength(3);
    const choose = async (label: string, fallback = false) => {
      await user.click(fallback ? button("添加一项新的行动") : screen.getAllByRole("button", { name: "未设置攻击" })[0]);
      await user.click(button("德雷克"));
      await user.click(button(label));
    };
    await choose("宝具");
    await choose("蓝卡");
    await user.click(button("选择纹章"));
    await user.click(await screen.findByRole("button", { name: /No\.1.*人类/ }));
    await choose("任意", true);
    expect(first().attackPriority).toMatchObject([
      { card: "servant_1_np", memberId: "slot-0", isSupport: true, servantId: 65 },
      { card: "servant_1_arts", commandCodeId: 17 },
      { card: null },
      { card: "servant_1_all", memberId: "slot-0" },
    ]);
    await user.click(button("未设置攻击"));
    await user.click(button("戴冠战策略"));
    expect(first()).toMatchObject({ attackMode: "grand", grandCardStrategy: strategy });
    expect(saved[0].turns![1]).toEqual(second);
    expect(saved[0].grandAutoOrderChange).toBe(true);
    expect(saved[0]).not.toHaveProperty("partyPreview");
    unmount();
    editor();
    await user.click(await screen.findByRole("button", { name: /攻击阶段/ }));
    expect(screen.getByRole("button", { name: /第 1 张，任意从者/ })).toBeVisible();
    await user.click(button("普通出卡"));
    expect(button("德雷克 宝具")).toBeVisible();
    expect(await screen.findByRole("button", { name: "更换纹章，人类" })).toBeVisible();
    expect(button("未设置攻击")).toBeVisible();
    await user.click(button("删除行动"));
    expect(first().attackPriority).toHaveLength(3);
    await user.click(screen.getAllByRole("button", { name: "清除指令卡" })[1]);
    expect(first().attackPriority![1]).toMatchObject({ card: null, memberId: null, servantId: null });
    expect(first().attackPriority![1].commandCodeId).toBeUndefined();
    await user.click(button("添加一项新的行动"));
    await user.click(button("戴冠战策略"));
    await user.click(button("普通出卡"));
    expect(screen.queryByText("选择前排从者")).not.toBeInTheDocument();
    await user.click(button("添加 Turn"));
    expect(button("戴冠战策略")).toHaveAttribute("aria-pressed", "true");
  });

  it("offers only the incoming Grand for normal attacks while automatic order change is enabled", async () => {
    const user = userEvent.setup();
    const lineup = ["甲", "乙", "丙", "丁", "戊", "己"].map((name, i) => makeServant(i + 1, name));
    const members = lineup.map((servant, i) => ({ servant, memberId: "slot-" + i, isSupport: i === 4 }));
    let saved: AdvancedBattleScene[] = [{
      id: "scene", rules: [], turns: [{ id: "one", actions: [], attackMode: "normal" }],
    }];
    mockInvoke(async (command, args) => {
      if (command === "load_advanced_battle_scenes") return saved;
      if (command === "save_advanced_battle_scenes") saved = args.scenes as AdvancedBattleScene[];
      return [];
    });
    renderWithTheme(<CommandEditor projectId="swap" advancedMode partyLineup={lineup} partyMembers={members}
      grandServants={[{ slotIndex: 4, role: "main" }, { slotIndex: 3, role: "deputy" }]} />);
    const click = async (name: string | RegExp) => user.click(await screen.findByRole("button", { name }));
    const open = async () => {
      await click(/攻击阶段/);
      await user.click(screen.getAllByRole("button", { name: "未设置攻击" })[0]);
    };
    await open();
    expect(screen.queryByRole("button", { name: "戊" })).not.toBeInTheDocument();
    await click(/基础配置/);
    await click("是");
    await open();
    for (const name of ["甲", "乙", "丙", "戊"]) expect(screen.getByRole("button", { name })).toBeVisible();
    for (const name of ["丁", "己"]) expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    await click("戊");
    expect(screen.getByRole("button", { name: "戊" })).toHaveAttribute("aria-pressed", "true");
    await click("宝具");
    await click("添加一项新的行动");
    await click("戊");
    await click("蓝卡");
    const bound = { memberId: "slot-4", servantId: 5, isSupport: true };
    const priority = saved[0].turns![0].attackPriority!;
    expect(priority[0]).toMatchObject({ ...bound, card: "servant_5_np" });
    expect(priority[3]).toMatchObject({ ...bound, card: "servant_5_arts" });
    await click(/基础配置/);
    await click("改为配置指令卡");
    await open();
    expect(screen.queryByRole("button", { name: "戊" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "从者不在场 宝具" })).toBeVisible();
    await click(/基础配置/);
    await click("改为自动换位");
    await click(/攻击阶段/);
    expect(screen.getByRole("button", { name: "戊 宝具" })).toBeVisible();
    expect(screen.getByRole("button", { name: "戊 蓝卡攻击" })).toBeVisible();
    expect(saved[0].turns![0].attackPriority).toEqual(priority);
  });

  it("does not duplicate the automatic swap target once the preview puts them in front", async () => {
    const user = userEvent.setup();
    const lineup = ["甲", "乙", "丙", "丁"].map((name, i) => makeServant(i + 1, name));
    mockInvoke(async command => command === "load_advanced_battle_scenes" ? [{
      id: "scene", rules: [], grandAutoOrderChange: true,
      turns: [{ id: "one", actions: [], attackMode: "normal" }],
    }] : [], [{
      controls: [initialOrder],
      turns: [{ ...initialPreview.turns[0], attack: [3, 1, 2, null, null, null] }],
    }]);
    renderWithTheme(<CommandEditor projectId="front" advancedMode partyLineup={lineup}
      grandServants={[{ slotIndex: 3, role: "main" }]} />);
    await user.click(await screen.findByRole("button", { name: /攻击阶段/ }));
    await user.click(screen.getAllByRole("button", { name: "未设置攻击" })[0]);
    expect(screen.getByRole("button", { name: "丁" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "甲" })).not.toBeInTheDocument();
  });

  it("shows a missing bound member instead of the support copy or original position in Grand normal attacks", async () => {
    const user = userEvent.setup();
    const drake = makeServant(65, "德雷克");
    const members = [
      { memberId: "support", servant: drake, isSupport: true },
      { memberId: "ally", servant: makeServant(3, "丙"), isSupport: false },
      { memberId: "third", servant: makeServant(2, "乙"), isSupport: false },
      { memberId: "owned", servant: drake, isSupport: false },
    ];
    mockInvoke(async command => command === "load_advanced_battle_scenes" ? [{
      id: "scene", rules: [], turns: [{ id: "turn", actions: [], attackMode: "normal", attackPriority: [
        { id: "own", memberId: "owned", servantId: 65, card: "servant_1_np" },
        { id: "sup", servantId: 65, isSupport: true, card: "servant_2_arts" },
        { id: "slot", card: "servant_3_quick" },
        { id: "fallback", memberId: "ally", card: "servant_1_buster" },
      ] }],
    }] : []);
    renderWithTheme(
      <CommandEditor projectId="bound" advancedMode partyLineup={members.map(member => member.servant)} partyMembers={members} />
    );
    await user.click(await screen.findByRole("button", { name: /攻击阶段/ }));
    for (const name of ["从者不在场 宝具", "德雷克 蓝卡攻击", "乙 绿卡攻击", "丙 红卡攻击"]) {
      expect(screen.getByRole("button", { name })).toBeVisible();
    }
    expect(screen.getByRole("button", { name: "重新选择德雷克" }).querySelector(".battle-support-badge")).not.toBeNull();
  });

  it("confirms deletion of a Grand turn configured only with normal attacks, preserving drafts on cancel", async () => {
    const user = userEvent.setup();
    const second = { id: "second", actions: [], grandCardStrategy: { customRules: [] } };
    let saved: AdvancedBattleScene[] = [{
      id: "grand", rules: [],
      turns: [{ id: "normal", actions: [], attackMode: "normal", attackPriority: [{ id: "np", card: "servant_1_np" }] }, second],
    }];
    mockInvoke(async (command, args) => {
      if (command === "load_advanced_battle_scenes") return saved;
      if (command === "save_advanced_battle_scenes") saved = args.scenes as AdvancedBattleScene[];
      return [];
    });
    renderWithTheme(<CommandEditor projectId="remove" advancedMode partyLineup={[makeServant(65, "德雷克")]} />);
    await user.click(await screen.findByRole("button", { name: /攻击阶段/ }));
    await user.click(screen.getByRole("button", { name: "添加一项新的行动" }));
    await user.click(screen.getByRole("button", { name: "删除当前 Turn" }));
    await user.click(screen.getByRole("button", { name: "取消" }));
    expect(screen.getByText("选择前排从者")).toBeVisible();
    expect(saved[0].turns).toHaveLength(2);
    await user.click(screen.getByRole("button", { name: "删除当前 Turn" }));
    await user.click(screen.getByRole("button", { name: "确认删除" }));
    expect(saved[0].turns).toEqual([second]);
    expect(screen.queryByText("选择前排从者")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "戴冠战策略" })).toHaveAttribute("aria-pressed", "true");
  });

  describe.each([false, true])("Rust party snapshots (advanced=%s)", advancedMode => {
    it.each(["guided", "simple"] as const)("uses the replacement's skill history, targets and attack hand in %s mode", async skillEditorLayout => {
      const user = userEvent.setup();
      const lineup = [makeServant(478, "泳装莉莉丝"), makeServant(2, "乙"), makeServant(3, "丙"), makeServant(65, "德雷克")];
      const members = lineup.map((servant, i) => ({ servant, memberId: "slot-" + i, isSupport: i === 3 }));
      const replacement = [3, 1, 2, null, null, null];
      const first: PreparationAction[] = [{
        type: "servant", id: "s3", servant: "servant_1", servantMemberId: "slot-0", skill: "skill_3", target: null,
        skillSelection: { type: "SelectAddInfo", index: 1, optionCount: 2 },
      }];
      const second: PreparationAction[] = [{ type: "servant", id: "second", servant: "servant_1", skill: "skill_1", target: null }];
      const normal = makeScene("normal", "skill_3");
      normal.turns = [first, second].map((actions, index) => ({
        ...normal.turns[0], id: String(index), preparationActions: actions, attackMode: "normal",
        attackPriority: [{ id: "np", card: "servant_1_np" }],
      }));
      const grand: AdvancedBattleScene = {
        id: "grand", rules: [],
        turns: normal.turns.map(turn => ({
          id: turn.id, actions: turn.preparationActions, attackMode: "normal", attackPriority: turn.attackPriority,
        })),
      };
      let saved: PreparationAction[] = [];
      mockInvoke(async (command, args) => {
        if (command === "load_battle_scenes") return [normal];
        if (command === "load_advanced_battle_scenes") return [grand];
        if (command === "save_advanced_battle_scenes") saved = (args.scenes as AdvancedBattleScene[])[0].turns![1].actions;
        if (command === "save_battle_scenes") saved = (args.scenes as BattleScene[])[0].turns[1].preparationActions;
        return [];
      }, [{
        controls: [initialOrder],
        turns: [
          initialPreview.turns[0],
          { start: replacement, actions: [replacement, replacement, replacement], attack: replacement, controlCount: 0 },
        ],
      }]);
      renderWithTheme(
        <CommandEditor projectId="preview" advancedMode={advancedMode} partyLineup={lineup} partyMembers={members}
          skillEditorLayout={skillEditorLayout} disableAutoSkillTargetRecognition />
      );
      await user.click(await screen.findByRole("button", { name: "下一回合" }));
      const draft = () => within(screen.getByRole("button", { name: "撤销添加行动" }).closest<HTMLElement>(".command-inline-draft")!);
      await user.click(screen.getByRole("button", { name: "编辑行动 1" }));
      expect(draft().queryByRole("button", { name: "泳装莉莉丝" })).not.toBeInTheDocument();
      await user.click(draft().getByRole("button", { name: "乙" }));
      await user.click(draft().getByRole("button", { name: "技能 1" }));
      await user.click(draft().getByRole("button", { name: "德雷克" }));
      expect(saved[0]).toMatchObject({ id: "second", servantMemberId: "slot-1", targetMemberId: "slot-3", targetIsSupport: true });

      if (skillEditorLayout === "simple") {
        const column = within(screen.getByRole("group", { name: "前排 1 技能" }));
        const third = column.getByRole("button", { name: "技能 3" });
        expect(third).not.toHaveClass("is-used");
        await user.click(screen.getByRole("button", { name: "乙" }));
        await user.click(third);
        expect(third).toHaveClass("is-used");
      } else {
        await user.click(screen.getByRole("button", { name: "添加技能指令" }));
        await user.click(draft().getByRole("button", { name: "德雷克" }));
        await user.click(draft().getByRole("button", { name: "技能 3" }));
        await user.click(draft().getByRole("button", { name: "乙" }));
      }
      expect(saved[1]).toMatchObject({ servantMemberId: "slot-3", servantIsSupport: true, skill: "skill_3", targetMemberId: "slot-1" });
      await user.click(screen.getByRole("button", { name: /攻击阶段/ }));
      expect(screen.getByRole("button", { name: "重新选择德雷克" })).toBeVisible();
      await user.click(screen.getByRole("button", { name: "添加一项新的行动" }));
      expect(screen.getByRole("button", { name: "德雷克" })).toBeVisible();
      expect(screen.queryByRole("button", { name: "泳装莉莉丝" })).not.toBeInTheDocument();
    });
  });

  it("distinguishes preparation, later control actions and the actual Grand attack hand", async () => {
    const user = userEvent.setup();
    const lineup = [makeServant(478, "泳装莉莉丝"), makeServant(2, "乙"), makeServant(3, "丙"), makeServant(65, "德雷克"), makeServant(16, "阿拉什")];
    const replacement = [3, 1, 2, 4, null, null];
    const swapped = [4, 1, 2, 3, null, null];
    const controlActions: PreparationAction[] = [
      { type: "servant", servant: "servant_2", skill: "skill_1", id: "first", target: null },
      { type: "equipment", id: "swap", skill: "skill_3", target: null, orderChange: { front: "servant_1", back: "servant_4" } },
    ];
    const scene: AdvancedBattleScene = {
      id: "scene", rules: [], controlActions,
      turns: [
        { id: "first", actions: [{
          type: "servant", id: "s3", servant: "servant_1", skill: "skill_3", target: null,
          skillSelection: { type: "SelectAddInfo", index: 1, optionCount: 2 },
        }], attackMode: "normal", attackPriority: [{ id: "np", card: "servant_1_np" }] },
        { id: "second", actions: [], attackMode: "normal" },
      ],
    };
    mockInvoke(async command => command === "load_advanced_battle_scenes" ? [scene] : [], [{
      controls: [initialOrder, replacement, swapped],
      turns: [
        { ...initialPreview.turns[0], controlCount: 1 },
        { start: replacement, actions: [replacement], attack: swapped, controlCount: 1 },
      ],
    }]);
    renderWithTheme(<CommandEditor projectId="controls" advancedMode partyLineup={lineup} skillEditorLayout="simple" />);
    await user.click(await screen.findByRole("button", { name: /控制行动/ }));
    await user.click(screen.getByRole("button", { name: "编辑行动 2" }));
    expect(screen.getByRole("button", { name: "德雷克" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "撤销添加行动" }));
    await user.click(screen.getByRole("button", { name: "下一回合" }));
    expect(screen.getByRole("button", { name: "德雷克" })).toBeVisible();
    expect(within(screen.getByRole("group", { name: "御主礼装技能" })).getByRole("button", { name: "技能 3" })).not.toHaveClass("is-used");
    expect(within(screen.getByRole("group", { name: "前排 2 技能" })).getByRole("button", { name: "技能 1" })).toHaveClass("is-used");
    await user.click(screen.getByRole("button", { name: /攻击阶段/ }));
    await user.click(screen.getAllByRole("button", { name: "未设置攻击" })[0]);
    expect(screen.getByRole("button", { name: "阿拉什" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "德雷克" })).not.toBeInTheDocument();
  });

  it("uses post-Order Change lineup in advanced startup actions", async () => {
    const user = userEvent.setup();
    const advancedScene: AdvancedBattleScene = {
      id: "advanced_scene_1",
      mainOutput: { servant: null, outputType: null },
      commandConditions: [
        { slot: 0, servant: "any", suit: "any", minCritChance: null },
        { slot: 1, servant: "any", suit: "any", minCritChance: null },
        { slot: 2, servant: "any", suit: "any", minCritChance: null },
        { slot: 3, servant: "any", suit: "any", minCritChance: null },
        { slot: 4, servant: "any", suit: "any", minCritChance: null },
      ],
      startupActions: [
        {
          type: "equipment",
          id: "eq_1",
          skill: "skill_3",
          target: null,
          orderChange: {
            front: "servant_1",
            back: "servant_4",
          },
        },
      ],
      rules: [],
    };
    const swapped = [3, 1, 2, 0, 4, 5];
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [advancedScene];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    }, [{
      controls: [initialOrder],
      turns: [{ start: initialOrder, actions: [initialOrder, swapped], attack: swapped, controlCount: 0 }],
    }]);

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
          makeServant(4, "丁"),
          makeServant(5, "戊"),
          makeServant(6, "己"),
        ]}
      />
    );
    await selectPreparation();

    await screen.findByRole("button", {name: "添加技能指令"});
    expect(screen.queryByText("Order Change")).not.toBeInTheDocument();
    expect(screen.getByLabelText("甲", { selector: ".battle-inline-face" })).toBeInTheDocument();
    expect(screen.getByLabelText("丁", { selector: ".battle-inline-face" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "添加技能指令" }));

    expect(screen.getAllByRole("button", { name: "丁" }).length).toBeGreaterThan(0);
  });

  it.each([
    { advancedMode: false, step: "selection", nextRevision: "CN/1" },
    { advancedMode: true, step: "target", nextRevision: "JP/2" },
  ])("returns to the same servant when the catalog changes during $step", async ({ advancedMode, step, nextRevision }) => {
    const user = userEvent.setup();
    const servant = { ...makeServant(248, "马嘶"), variantKey: "248:1" };
    const scene = makeScene("normal", "skill_3");
    const actions = scene.turns[0].preparationActions;
    const save = advancedMode ? "save_advanced_battle_scenes" : "save_battle_scenes";
    let saved: PreparationAction[] | undefined;
    let revision = "JP/1";
    mockInvoke(async (command, args) => {
      if (command === "load_battle_scenes") return [scene];
      if (command === "load_advanced_battle_scenes") return [{ id: "advanced", turns: [{ id: "turn", actions }], rules: [] }];
      if (command === save) {
        const turn = (args.scenes as (BattleScene | AdvancedBattleScene)[])[0].turns![0];
        saved = "actions" in turn ? turn.actions : turn.preparationActions;
        return null;
      }
      if (command === "get_skill_icon_paths") return [revision === "JP/1" ? "原技能" : "新技能", "二技能", "三技能"]
        .map(name => ({ path: null, name }));
      if (revision !== "JP/1") return [];
      if (command === "get_servant_skill_selection" && step === "selection") return [{
        servantCollectionNo: 248, skillId: 604550, skillNum: 1, selectionType: "SelectAddInfo",
        supplementaryTypes: [], options: [{ index: 0, label: "無敵" }, { index: 1, label: "ガッツ" }],
      }];
      if (command === "get_servant_skill_targeting" && step === "target") return [
        { skillNum: 1, targetingMode: "needsTarget", funcTargetTypes: ["ptOne"] },
      ];
      return [];
    });
    const editor = () => (
      <CatalogRevision.Provider value={revision}>
        <CommandEditor projectId="switch-skills" advancedMode={advancedMode} partyLineup={[servant]} />
      </CatalogRevision.Provider>
    );
    const view = renderWithTheme(editor());
    if (advancedMode) await selectPreparation();
    await user.click(await screen.findByRole("button", { name: "添加技能指令" }));
    await user.click(screen.getByRole("button", { name: "马嘶" }));
    await user.click(await screen.findByRole("button", { name: "原技能" }));
    expect(screen.getByText(step === "selection" ? "無敵" : "选择目标")).toBeInTheDocument();

    revision = nextRevision;
    view.rerender(editor());
    expect(screen.queryByText(step === "selection" ? "無敵" : "选择目标")).not.toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalledWith("mutate_command_editor", expect.anything());
    await user.click(await screen.findByRole("button", { name: "新技能" }));
    await waitFor(() => expect(saved).toEqual([
      actions[0],
      expect.objectContaining({ servantId: 248, skill: "skill_1", skillSelection: null, target: null }),
    ]));
  });

  it("keeps an unrelated enemy target draft open across server changes", async () => {
    const user = userEvent.setup();
    mockInvoke(async () => []);
    const editor = (revision: string) => (
      <CatalogRevision.Provider value={revision}>
        <CommandEditor projectId="switch-target" partyLineup={[]} />
      </CatalogRevision.Provider>
    );
    const view = renderWithTheme(editor("CN/1"));
    await user.click(await screen.findByRole("button", { name: "选择敌方目标" }));
    view.rerender(editor("TW/1"));
    await user.click(screen.getByRole("button", { name: "敌人 2" }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("mutate_command_editor", expect.anything()));
  });

  it("saves advanced startup servant skills with skill selections", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd, args) => {
      if (cmd === "load_advanced_battle_scenes") return [];
      if (cmd === "get_servant_face_path") return null;
      if (cmd === "get_skill_icon_paths") {
        return [
          { path: null, name: "技能 1" },
          { path: null, name: "技能 2" },
          { path: null, name: "技能 3" },
        ];
      }
      if (cmd === "get_servant_skill_selection") {
        const invokeArgs = args as { servantId?: number } | undefined;
        if (invokeArgs?.servantId !== 1) return [];
        return [
          {
            servantCollectionNo: 1,
            skillId: 101,
            skillNum: 1,
            selectionType: "SelectAddInfo",
            supplementaryTypes: [],
            options: [
              { index: 0, label: "攻击" },
              { index: 1, label: "防御" },
            ],
          },
        ];
      }
      if (cmd === "get_servant_skill_targeting") return [];
      if (cmd === "save_advanced_battle_scenes") return null;
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );
    await selectPreparation();

    await waitFor(() =>
      expect(vi.mocked(invoke)).toHaveBeenCalledWith("get_servant_skill_selection", {
        servantId: 1,
        variantKey: "1",
      })
    );
    await user.click(await screen.findByRole("button", { name: "添加技能指令" }));
    const sourceButtons = screen.getAllByRole("button", { name: "甲" });
    await user.click(sourceButtons[sourceButtons.length - 1]);
    await user.click(screen.getByRole("button", { name: "技能 1" }));
    await user.click(screen.getByRole("button", { name: "防御" }));

    await waitFor(() =>
      expect(vi.mocked(invoke)).toHaveBeenCalledWith(
        "save_advanced_battle_scenes",
        expect.objectContaining({
          projectId: "project_1",
          scenes: [
            expect.objectContaining({
              turns: [
                expect.objectContaining({
                  actions: [
                    expect.objectContaining({
                      type: "servant",
                      skill: "skill_1",
                      skillSelection: {
                        type: "SelectAddInfo",
                        index: 1,
                        optionCount: 2,
                        label: "防御",
                      },
                    }),
                  ],
                }),
              ],
            }),
          ],
        })
      )
    );
    expect(screen.getByLabelText(/并选择 防御/)).toBeInTheDocument();
  });

  it("shows startup action targets for backline grand servants", async () => {
    const advancedScene: AdvancedBattleScene = {
      id: "advanced_scene_1",
      mainOutput: { servant: null, outputType: null },
      grandAutoOrderChange: true,
      commandConditions: [
        { slot: 0, servant: "any", suit: "any", minCritChance: null },
        { slot: 1, servant: "any", suit: "any", minCritChance: null },
        { slot: 2, servant: "any", suit: "any", minCritChance: null },
        { slot: 3, servant: "any", suit: "any", minCritChance: null },
        { slot: 4, servant: "any", suit: "any", minCritChance: null },
      ],
      startupActions: [
        {
          type: "equipment",
          id: "eq_1",
          skill: "skill_1",
          target: "servant_4",
          orderChange: null,
        },
      ],
      rules: [],
    };
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [advancedScene];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        grandServants={[{ slotIndex: 3, npCard: "auto", priority: "damage" }]}
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
          makeServant(4, "丁"),
          makeServant(5, "戊"),
          makeServant(6, "己"),
        ]}
      />
    );
    await selectPreparation();

    expect(await screen.findByLabelText(/^御主礼装 (?:释放 )?技能 1(?: |$)/)).toBeInTheDocument();
    expect(screen.queryByText("给")).not.toBeInTheDocument();
    expect(screen.getAllByText("丁").length).toBeGreaterThan(0);
  });

  it("falls back to numbered skill icons in advanced startup summaries when no icon file exists", async () => {
    const advancedScene: AdvancedBattleScene = {
      id: "advanced_scene_1",
      mainOutput: { servant: null, outputType: null },
      commandConditions: [
        { slot: 0, servant: "any", suit: "any", minCritChance: null },
        { slot: 1, servant: "any", suit: "any", minCritChance: null },
        { slot: 2, servant: "any", suit: "any", minCritChance: null },
        { slot: 3, servant: "any", suit: "any", minCritChance: null },
        { slot: 4, servant: "any", suit: "any", minCritChance: null },
      ],
      startupActions: [
        {
          type: "servant",
          id: "sa_1",
          servant: "servant_1",
          skill: "skill_2",
          target: null,
        },
      ],
      rules: [],
    };
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [advancedScene];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      if (cmd === "get_skill_icon_paths") {
        return [
          { path: null, name: "" },
          { path: null, name: "" },
          { path: null, name: "" },
        ];
      }
      return [];
    });

    const { container } = renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
        ]}
      />
    );
    await selectPreparation();

    await screen.findByRole("button", {name: "添加技能指令"});
    const summary = container.querySelector(".battle-action-summary");
    expect(summary).toHaveAccessibleName("甲 技能 2");
    const skillIcon = summary?.querySelector(".battle-inline-skill-icon");
    expect(skillIcon).toHaveAttribute("title", "技能 2");
    expect(skillIcon).toHaveTextContent("2");
  });

  it("shows grand auto order change choice inside startup conditions", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        grandServants={[{ slotIndex: 4, npCard: "auto", priority: "damage" }]}
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
          makeServant(4, "丁"),
          makeServant(5, "戊"),
          makeServant(6, "己"),
        ]}
      />
    );

    expect(
      await screen.findByText("主冠位从者配置在后排，是否自动换位至前排？")
    ).toBeInTheDocument();
    expect(screen.getByRole("button", {name:/控制行动/})).toBeInTheDocument();
    expect(screen.queryByRole("button", {name: "添加技能指令"})).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "是" }));

    expect(
      screen.getByText(/第一回合会自动将 戊 和前排指令卡最多的从者交换。/)
    ).toBeInTheDocument();
    await waitFor(() => {
      expect(vi.mocked(invoke)).toHaveBeenCalledWith(
        "save_advanced_battle_scenes",
        expect.objectContaining({
          scenes: expect.arrayContaining([
            expect.objectContaining({ grandAutoOrderChange: true }),
          ]),
        })
      );
    });
  });

  it("keeps manual startup card conditions when grand auto order change is declined", async () => {
    const user = userEvent.setup();
    mockInvoke(async (cmd: string) => {
      if (cmd === "load_advanced_battle_scenes") {
        return [];
      }
      if (cmd === "get_servant_face_path") {
        return null;
      }
      return [];
    });

    renderWithTheme(
      <CommandEditor
        projectId="project_1"
        advancedMode
        grandServants={[{ slotIndex: 3, npCard: "auto", priority: "damage" }]}
        partyLineup={[
          makeServant(1, "甲"),
          makeServant(2, "乙"),
          makeServant(3, "丙"),
          makeServant(4, "丁"),
          makeServant(5, "戊"),
          makeServant(6, "己"),
        ]}
      />
    );

    await user.click(await screen.findByRole("button", { name: "否" }));

    expect(screen.getByRole("button", { name: "设置指令卡 1，ANYANY" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "改为自动换位" }).closest(".battle-section-heading")).toHaveTextContent("启动条件");
    expect(screen.getByRole("button", {name:/控制行动/})).toBeInTheDocument();
    expect(screen.queryByRole("button", {name: "添加技能指令"})).not.toBeInTheDocument();
    await waitFor(() => {
      expect(vi.mocked(invoke)).toHaveBeenCalledWith(
        "save_advanced_battle_scenes",
        expect.objectContaining({
          scenes: expect.arrayContaining([
            expect.objectContaining({ grandAutoOrderChange: false }),
          ]),
        })
      );
    });

    await user.click(screen.getByRole("button", { name: "改为自动换位" }));

    expect(screen.getByRole("button", { name: "改为配置指令卡" }).closest(".battle-section-heading")).toHaveTextContent("启动条件");

    expect(
      screen.getByText(/第一回合会自动将 丁 和前排指令卡最多的从者交换。/)
    ).toBeInTheDocument();
    await waitFor(() => {
      expect(vi.mocked(invoke)).toHaveBeenCalledWith(
        "save_advanced_battle_scenes",
        expect.objectContaining({
          scenes: expect.arrayContaining([
            expect.objectContaining({ grandAutoOrderChange: true }),
          ]),
        })
      );
    });
  });
});
