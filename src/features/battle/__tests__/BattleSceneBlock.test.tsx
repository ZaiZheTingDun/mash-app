import { afterEach, describe, it, expect, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { renderWithTheme } from "../../../test/renderWithTheme";
import { BattleSceneBlock } from "../BattleSceneBlock";
import type { BattleTurn } from "../../../types/command";
import type { Servant } from "../../../types/servant";
import type { PartyMember } from "../../team/partyServants";

function makeServant(id: number, name_cn: string): Servant {
  return {
    id,
    variantKey: String(id),
    name_cn,
    name_jp: name_cn,
    name_en: name_cn,
    class: "saber",
    rarity: 5,
  };
}

function makeScene(overrides: Partial<BattleTurn> = {}): BattleTurn {
  return {
    id: "scene_1",
    preparationActions: [],
    servantActions: [],
    equipmentActions: [],
    commandSpellActions: [],
    attackPriority: [],
    ...overrides,
  };
}

const PARTY: (Servant | null)[] = [
  makeServant(1, "甲"),
  makeServant(2, "乙"),
  makeServant(3, "丙"),
  makeServant(4, "丁"),
  makeServant(5, "戊"),
  makeServant(6, "己"),
];
const ARASH = makeServant(16, "阿拉什");
const HABETROT = makeServant(315, "哈贝特洛特");
const TYPHON = makeServant(441, "堤丰·厄斐墨洛斯");
const MERLIN = makeServant(150, "梅林");
const PHANTASMOON = makeServant(431, "Phantasmoon");
const WAVER = makeServant(37, "诸葛孔明〔埃尔梅罗Ⅱ世〕");

const TYPHON_WAVER_MEMBERS: PartyMember[] = [
  { memberId: "slot-typhon", servant: TYPHON, isSupport: true },
  { memberId: "slot-merlin", servant: MERLIN, isSupport: false },
  { memberId: "slot-phantasmoon", servant: PHANTASMOON, isSupport: false },
  { memberId: "slot-waver", servant: WAVER, isSupport: false },
];

describe("BattleSceneBlock staged action editor", () => {
  afterEach(() => {
    vi.mocked(invoke).mockClear();
  });

  it("shows enemy target selection as unset by default", () => {
    renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={vi.fn()} />
    );

    expect(screen.getByText("敌方目标选择")).toBeInTheDocument();
    expect(
      screen.getByRole("group", { name: "敌方目标选择" })
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "未选择" })).toBeNull();
    expect(screen.getAllByRole("button", { name: /敌人/ })).toHaveLength(6);
  });

  it("distinguishes the last preparation target from an optional attack override", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    const scene = makeScene({ preparationActions: [
      { id: "first", type: "enemyTarget", target: "enemy_1" },
      { id: "second", type: "enemyTarget", target: "enemy_2" },
      { id: "skill", type: "servant", servant: "servant_1", skill: "skill_1", target: null },
    ] });
    const renderStep = (turn: BattleTurn) =>
      <BattleSceneBlock step="enemy" scene={turn} partyServants={PARTY} onChange={onChange} />;
    const { rerender } = renderWithTheme(renderStep(scene));
    expect(screen.getByText("准备阶段最后选中敌人 2，攻击前不再选敌")).toBeVisible();
    expect(screen.getByRole("button", { name: "清除目标" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "敌人 3" }));
    rerender(renderStep(onChange.mock.calls[0][0]));
    expect(screen.getByText("准备阶段最后选中敌人 2，攻击前选择敌人 3")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "清除目标" }));
    expect(onChange.mock.calls[1][0]).toMatchObject({ enemyTarget: null, preparationActions: scene.preparationActions });
  });

  it("edits an existing skill without appending it or changing its identity", async () => {
    const user = userEvent.setup(); const onChange = vi.fn();
    const original = {type:"servant" as const,id:"existing",servant:"servant_1",skill:"skill_1",target:null};
    renderWithTheme(<BattleSceneBlock scene={makeScene({preparationActions:[original]})} partyServants={PARTY} onChange={onChange} />);
    expect(screen.queryByText("技能指令")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button",{name:"编辑行动 1"}));
    await user.click(screen.getByRole("button",{name:"乙"}));
    await user.click(screen.getByRole("button",{name:"技能 2"}));
    await user.click(screen.getByRole("button",{name:"无目标"}));
    expect(onChange.mock.calls[0][0].preparationActions).toEqual([expect.objectContaining({id:"existing",servant:"servant_2",skill:"skill_2"})]);
  });

  it("cancels skill editing and disables invalid reorder directions", async () => {
    const user = userEvent.setup(); const onChange = vi.fn();
    renderWithTheme(<BattleSceneBlock scene={makeScene({preparationActions:[{type:"equipment",id:"original",skill:"skill_1",target:null}]})} partyServants={PARTY} onChange={onChange} />);
    expect(screen.getByRole("button",{name:"上移行动 1"})).toBeDisabled();
    expect(screen.getByRole("button",{name:"下移行动 1"})).toBeDisabled();
    await user.click(screen.getByRole("button",{name:"编辑行动 1"}));
    expect(screen.getByRole("button",{name:"删除行动"})).toBeDisabled();
    await user.click(screen.getByRole("button",{name:"撤销添加行动"}));
    expect(onChange).not.toHaveBeenCalled();
  });

  it("uses the shared mystic code fallback in saved equipment actions", async () => {
    renderWithTheme(<BattleSceneBlock
      scene={makeScene({ preparationActions: [{ type: "equipment", id: "equipment", skill: "skill_1", target: null }] })}
      partyServants={PARTY}
      onChange={vi.fn()}
    />);
    const summary = screen.getByLabelText("御主礼装 释放 技能 1");
    const icon = summary.querySelector(".battle-mystic-code-icon") as HTMLElement;
    expect(await within(icon).findByText("礼", { exact: true })).toBeInTheDocument();
    expect(within(summary).queryByText("御主", { exact: true })).not.toBeInTheDocument();
  });

  it("cancels an inline edit with Escape without changing the saved action", async () => {
    const user = userEvent.setup(); const onChange = vi.fn();
    renderWithTheme(<BattleSceneBlock scene={makeScene({preparationActions:[{type:"equipment",id:"original",skill:"skill_1",target:null}]})} partyServants={PARTY} onChange={onChange} />);
    await user.click(screen.getByRole("button",{name:"编辑行动 1"}));
    await user.click(screen.getByRole("button",{name:"甲"}));
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("button",{name:"撤销添加行动"})).not.toBeInTheDocument();
    expect(screen.getByRole("button",{name:"删除行动"})).toBeEnabled();
    expect(onChange).not.toHaveBeenCalled();
  });

  it("adds an advanced rule without opening its strategy editor", async () => {
    const onChange = vi.fn(); const user = userEvent.setup();
    renderWithTheme(<BattleSceneBlock scene={makeScene({attackMode:"advanced"})} partyServants={PARTY} turnAttackModesEnabled onChange={onChange} />);
    await user.click(screen.getByRole("button", { name: "添加规则" }));
    expect(onChange).toHaveBeenCalledOnce();
    expect(onChange.mock.calls[0][0].advancedCardStrategy.customRules).toHaveLength(1);
    expect(screen.queryByRole("region", { name: "设置策略" })).not.toBeInTheDocument();
  });

  it("allows all six configured servants in advanced card rules and pads unavailable slots", async () => {
    const user = userEvent.setup(); const onChange = vi.fn();
    const rules = [{id:"rule",name:"自定义规则",slots:[0,1,2].map(()=>({memberId:null,slotIndex:null,servantId:null,isSupport:false,grandServant:false,kind:"any" as const,color:"any" as const}))}];
    renderWithTheme(<BattleSceneBlock scene={makeScene({attackMode:"advanced",advancedCardStrategy:{customRules:rules}})} partyServants={PARTY.slice(0,5)} turnAttackModesEnabled onChange={onChange} />);
    await user.click(screen.getByRole("button",{name:/第 1 张，任意从者/}));
    expect(screen.getByRole("button",{name:"位置 6 未配置从者"})).toBeDisabled();
    await user.click(screen.getByRole("button",{name:"戊"}));
    expect(onChange).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button",{name:"撤销添加行动"}));
    expect(onChange).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button",{name:/第 1 张，任意从者/}));
    await user.click(screen.getByRole("button",{name:"戊"}));
    await user.click(screen.getByRole("button",{name:"宝具"}));
    expect(onChange.mock.calls[0][0].advancedCardStrategy.customRules[0].slots[0]).toMatchObject({slotIndex:4,servantId:5});
  });

  it("updates and toggles off the enemy target", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    const { rerender } = renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={onChange} />
    );

    await user.click(screen.getByRole("button", { name: "敌人 5" }));

    expect(onChange).toHaveBeenCalledTimes(1);
    expect((onChange.mock.calls[0][0] as BattleTurn).enemyTarget).toBe(
      "enemy_5"
    );

    rerender(
      <BattleSceneBlock
        scene={makeScene({ enemyTarget: "enemy_5" })}
        partyServants={PARTY}
        onChange={onChange}
      />
    );
    await user.click(screen.getByRole("button", { name: "敌人 5" }));

    expect((onChange.mock.calls[1][0] as BattleTurn).enemyTarget).toBeNull();
  });

  it("shows the preparation source picker when the add row is clicked", async () => {
    const user = userEvent.setup();
    renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={vi.fn()} />
    );

    await user.click(screen.getByRole("button", { name: "添加技能指令" }));

    expect(screen.getByRole("button", { name: "甲" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "乙" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "丙" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /御主/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "令咒" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /敌方/ })).not.toBeInTheDocument();
  });

  it("appends an enemy target preparation action", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={onChange} />
    );

    await user.click(screen.getByRole("button", { name: "选择敌方目标" }));
    await user.click(within(screen.getByRole("group", { name: "选择敌方目标" })).getByRole("button", { name: "敌人 3" }));

    expect(onChange).toHaveBeenCalledTimes(1);
    expect((onChange.mock.calls[0][0] as BattleTurn).preparationActions[0]).toMatchObject({
      type: "enemyTarget",
      target: "enemy_3",
    });
  });

  it("appends an ordered servant preparation action after source, skill, and target are selected", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={onChange} />
    );

    await user.click(screen.getByRole("button", { name: "添加技能指令" }));
    await user.click(screen.getByRole("button", { name: "甲" }));
    await user.click(screen.getByRole("button", { name: "技能 3" }));
    await user.click(screen.getByRole("button", { name: "乙" }));

    expect(onChange).toHaveBeenCalledTimes(1);
    const next = onChange.mock.calls[0][0] as BattleTurn;
    expect(next.preparationActions).toHaveLength(1);
    expect(next.preparationActions[0]).toMatchObject({
      type: "servant",
      servant: "servant_1",
      skill: "skill_3",
      target: "servant_2",
    });
    expect(next.servantActions).toEqual([]);
  });

  it("offers both a servant target and no target for a mixed-targeting skill", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "get_servant_skill_targeting") {
        const invokeArgs = args as { servantId?: number } | undefined;
        if (invokeArgs?.servantId !== 1) return [];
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
      if (cmd === "get_skill_icon_paths") {
        return [
          { path: null, name: "技能 1" },
          { path: null, name: "技能 2" },
          { path: null, name: "技能 3" },
        ];
      }
      if (cmd === "get_servant_skill_selection") return [];
      return null;
    });
    renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={onChange} />
    );

    await waitFor(() =>
      expect(vi.mocked(invoke)).toHaveBeenCalledWith("get_servant_skill_targeting", {
        servantId: 1,
        variantKey: "1",
      })
    );
    await user.click(screen.getByRole("button", { name: "添加技能指令" }));
    await user.click(screen.getByRole("button", { name: "甲" }));
    await user.click(screen.getByRole("button", { name: "技能 2" }));

    expect(screen.getByRole("button", { name: "无目标" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "乙" })).toBeInTheDocument();
    expect(screen.getByText("该技能存在可选择目标与无需选择目标两种形态")).toHaveClass(
      "battle-targeting-mode-hint"
    );

    await user.click(screen.getByRole("button", { name: "无目标" }));
    expect((onChange.mock.calls[0][0] as BattleTurn).preparationActions[0]).toMatchObject({
      servant: "servant_1",
      skill: "skill_2",
      target: null,
    });
  });

  it("asks for a servant skill selection before saving the action", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "get_servant_skill_selection") {
        const invokeArgs = args as { servantId?: number } | undefined;
        if (invokeArgs?.servantId !== 1) return [];
        return [
          {
            servantCollectionNo: 1,
            skillId: 101,
            skillNum: 1,
            selectionType: "selectTreasureDeviceInfo",
            supplementaryTypes: ["commandTypeSelfTreasureDevice"],
            options: [
              { index: 0, label: "攻击" },
              { index: 1, label: "防御" },
            ],
          },
        ];
      }
      if (cmd === "get_servant_skill_targeting") return [];
      if (cmd === "get_skill_icon_paths") {
        return [
          { path: null, name: "技能 1" },
          { path: null, name: "技能 2" },
          { path: null, name: "技能 3" },
        ];
      }
      return null;
    });
    renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={onChange} />
    );

    await waitFor(() =>
      expect(vi.mocked(invoke)).toHaveBeenCalledWith("get_servant_skill_selection", {
        servantId: 1,
        variantKey: "1",
      })
    );
    await user.click(screen.getByRole("button", { name: "添加技能指令" }));
    await user.click(screen.getByRole("button", { name: "甲" }));
    await user.click(screen.getByRole("button", { name: "技能 1" }));

    expect(screen.getByRole("button", { name: "攻击" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "防御" }));

    await waitFor(() => expect(onChange).toHaveBeenCalledTimes(1));
    const next = onChange.mock.calls[0][0] as BattleTurn;
    expect(next.preparationActions[0]).toMatchObject({
      type: "servant",
      skill: "skill_1",
      skillSelection: {
        type: "selectTreasureDeviceInfo",
        index: 1,
        optionCount: 2,
        label: "防御",
      },
      target: null,
    });
  });

  it("adds an equipment Order Change action from one front slot and one back slot", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={onChange} />
    );

    await user.click(screen.getByRole("button", { name: "添加技能指令" }));
    await user.click(screen.getByRole("button", { name: /御主/ }));
    await user.click(screen.getByRole("button", { name: "技能 2" }));
    await user.click(screen.getByRole("button", { name: "换人技能" }));

    expect(screen.getByRole("button", { name: "丁" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "乙" }));
    await user.click(screen.getByRole("button", { name: "戊" }));

    expect(onChange).toHaveBeenCalledTimes(1);
    const next = onChange.mock.calls[0][0] as BattleTurn;
    expect(next.preparationActions[0]).toMatchObject({
      type: "equipment",
      skill: "skill_2",
      target: null,
      orderChange: {
        front: "servant_2",
        back: "servant_5",
      },
    });
  });

  it("marks the support servant avatar in the Order Change picker", async () => {
    const user = userEvent.setup();
    const lineupWithSupportInBackline = [
      PARTY[0],
      PARTY[1],
      PARTY[2],
      PARTY[0],
      PARTY[3],
      PARTY[4],
    ];
    const { container } = renderWithTheme(
      <BattleSceneBlock
        scene={makeScene()}
        partyServants={lineupWithSupportInBackline}
        partyMembers={lineupWithSupportInBackline.map((servant, index) => ({
          servant,
          isSupport: index === 3,
        }))}
        onChange={vi.fn()}
      />
    );

    await user.click(screen.getByRole("button", { name: "添加技能指令" }));
    await user.click(screen.getByRole("button", { name: /御主/ }));
    await user.click(screen.getByRole("button", { name: "技能 2" }));
    await user.click(screen.getByRole("button", { name: "换人技能" }));

    const altriaButtons = screen.getAllByRole("button", { name: "甲" });
    expect(altriaButtons).toHaveLength(2);
    expect(altriaButtons[0].querySelector(".battle-support-badge")).toBeNull();
    expect(altriaButtons[1].querySelector(".battle-support-badge")).not.toBeNull();
    expect(container.querySelectorAll(".battle-support-badge")).toHaveLength(1);
  });

  it("does not allow empty Order Change back slots to be selected", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithTheme(
      <BattleSceneBlock
        scene={makeScene()}
        partyServants={[PARTY[0], PARTY[1], PARTY[2], PARTY[3], null, null]}
        onChange={onChange}
      />
    );

    await user.click(screen.getByRole("button", { name: "添加技能指令" }));
    await user.click(screen.getByRole("button", { name: /御主/ }));
    await user.click(screen.getByRole("button", { name: "技能 2" }));
    await user.click(screen.getByRole("button", { name: "换人技能" }));
    await user.click(screen.getByRole("button", { name: "甲" }));

    expect(screen.getByRole("button", { name: "位置 5 未配置从者" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "位置 5 未配置从者" }));

    expect(onChange).not.toHaveBeenCalled();
  });

  it("uses the post-Order Change front line when adding later actions in the same scene", async () => {
    const user = userEvent.setup();
    renderWithTheme(
      <BattleSceneBlock
        preview={{ start: [0, 1, 2, 3, 4, 5], controlCount: 0,
          actions: [[0, 1, 2, 3, 4, 5], [3, 1, 2, 0, 4, 5]], attack: [3, 1, 2, 0, 4, 5] }}
        scene={makeScene({
          preparationActions: [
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
        })}
        partyServants={PARTY}
        onChange={vi.fn()}
      />
    );

    await user.click(screen.getByRole("button", { name: "添加技能指令" }));

    expect(screen.getByRole("button", { name: "丁" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "乙" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "丙" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "甲" })).not.toBeInTheDocument();
  });

  it("uses the post-Order Change front line for attacks in the same scene", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithTheme(
      <BattleSceneBlock
        preview={{ start: [0, 1, 2, 3, 4, 5], controlCount: 0,
          actions: [[0, 1, 2, 3, 4, 5], [3, 1, 2, 0, 4, 5]], attack: [3, 1, 2, 0, 4, 5] }}
        scene={makeScene({
          preparationActions: [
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
        })}
        partyServants={PARTY}
        onChange={onChange}
      />
    );

    await user.click(screen.getAllByRole("button", { name: "未设置攻击" })[0]);
    await user.click(screen.getByRole("button", { name: "丁" }));
    await user.click(screen.getByRole("button", { name: "红卡" }));

    const next = onChange.mock.calls[0][0] as BattleTurn;
    expect(next.attackPriority).toHaveLength(3);
    expect(next.attackPriority[0]).toMatchObject({
      card: "servant_1_buster",
    });
  });

  it("keeps end-of-turn skill exits available for attacks in the same scene", async () => {
    const user = userEvent.setup();
    renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({
          preparationActions: [
            {
              type: "servant",
              id: "sa_1",
              servant: "servant_1",
              skill: "skill_3",
              target: null,
            },
          ],
        })}
        partyServants={[HABETROT, PARTY[1], PARTY[2], PARTY[3], PARTY[4], PARTY[5]]}
        onChange={vi.fn()}
      />
    );

    await user.click(screen.getAllByRole("button", { name: "未设置攻击" })[0]);

    expect(screen.getByRole("button", { name: "哈贝特洛特" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "乙" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "丙" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "丁" })).not.toBeInTheDocument();
  });

  it("shows three fixed attack chain rows for an empty scene", () => {
    renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={vi.fn()} />
    );

    expect(screen.getByText("指令卡一")).toBeInTheDocument();
    expect(screen.getByText("指令卡二")).toBeInTheDocument();
    expect(screen.getByText("指令卡三")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "未设置攻击" })).toHaveLength(3);
    expect(screen.getAllByRole("button", { name: "请选择从者" })).toHaveLength(3);
    expect(screen.queryAllByRole("button", { name: "清除指令卡" })).toHaveLength(0);
    expect(screen.queryByRole("combobox", { name: "攻击模式" })).not.toBeInTheDocument();
  });

  it("preserves hidden strategies when switching attack modes", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    const scene = makeScene({
      attackMode: "critical",
      criticalStrategy: {
        memberPriority: [{ memberId: "slot-1", slotIndex: 0, servantId: 1, isSupport: false }],
        chainPriority: ["quick", "mighty", "buster", "arts"],
      },
      advancedCardStrategy: { customRules: [] },
    });
    renderWithTheme(
      <BattleSceneBlock
        scene={scene}
        partyServants={PARTY}
        turnAttackModesEnabled
        onChange={onChange}
      />
    );

    await user.click(screen.getByRole("button", { name: "普通模式" }));

    expect(onChange).toHaveBeenCalledWith(expect.objectContaining({
      attackMode: "normal",
      criticalStrategy: scene.criticalStrategy,
      advancedCardStrategy: scene.advancedCardStrategy,
    }));
  });

  it("shows configured owned and support frontline members plus chain priorities", () => {
    const duplicate = makeServant(10, "同名从者");
    const members: PartyMember[] = [
      { memberId: "owned", servant: duplicate, isSupport: false },
      { memberId: "support", servant: duplicate, isSupport: true },
      { memberId: "empty", servant: null, isSupport: false },
      { memberId: "backline", servant: makeServant(11, "后排从者"), isSupport: false },
    ];
    renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({ attackMode: "critical" })}
        partyServants={members.map((member) => member.servant)}
        partyMembers={members}
        turnAttackModesEnabled
        onChange={vi.fn()}
      />
    );

    expect(screen.getAllByRole("button", { name: /同名从者，拖动调整优先级/ })).toHaveLength(2);
    expect(screen.getByLabelText("助战")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /从者 3，拖动调整优先级/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /后排从者，拖动调整优先级/ })).not.toBeInTheDocument();
    expect(screen.getByText("连携优先级")).toBeInTheDocument();
    for (const label of ["精湛连携", "力击连携", "技击连携", "迅击连携"]) {
      expect(screen.getByRole("button", { name: `${label}，拖动调整优先级` })).toBeInTheDocument();
    }
  });

  it("embeds the advanced card-rule editor without the Grand servant option", async () => {
    const user = userEvent.setup();
    renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({
          attackMode: "advanced",
          advancedCardStrategy: {
            customRules: [{
              id: "rule-1",
              name: "普通高级规则",
              slots: [0, 1, 2].map(() => ({
                memberId: null,
                slotIndex: null,
                servantId: null,
                isSupport: false,
                grandServant: false,
                kind: "any" as const,
                color: "any" as const,
              })),
            }],
          },
        })}
        partyServants={PARTY}
        turnAttackModesEnabled
        onChange={vi.fn()}
      />
    );

    expect(screen.queryByRole("button", { name: "指令卡策略" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "添加规则" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /第 1 张，任意从者/ }));

    expect(await screen.findByText("设置策略")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "任意从者" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "冠位从者" })).not.toBeInTheDocument();
  });

  it("updates a fixed attack chain row from servant and card choice", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={onChange} />
    );

    await user.click(screen.getAllByRole("button", { name: "未设置攻击" })[0]);
    await user.click(screen.getByRole("button", { name: "甲" }));
    await user.click(screen.getByRole("button", { name: "红卡" }));

    expect(onChange).toHaveBeenCalledTimes(1);
    const next = onChange.mock.calls[0][0] as BattleTurn;
    expect(next.attackPriority).toHaveLength(3);
    expect(next.attackPriority[0]).toMatchObject({
      card: "servant_1_buster",
    });
    expect(next.attackPriority[1].card).toBeNull();
    expect(next.attackPriority[2].card).toBeNull();
  });

  it("supports setting a fixed attack chain row to any command card", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={onChange} />
    );

    await user.click(screen.getAllByRole("button", { name: "未设置攻击" })[1]);

    expect(screen.getByRole("button", { name: "甲" })).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /添加一项新的行动/ })).toHaveLength(1);

    await user.click(screen.getByRole("button", { name: "甲" }));
    await user.click(screen.getByRole("button", { name: "任意" }));

    const next = onChange.mock.calls[0][0] as BattleTurn;
    expect(next.attackPriority[1]).toMatchObject({
      card: "servant_1_all",
    });
  });

  it("reselects a completed attack's servant in place and cancels without changing the saved attack", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    const attackPriority = [
      { id: "attack-first", card: "servant_1_buster" },
      { id: "attack-second", card: "servant_2_arts" },
      { id: "attack-third", card: null },
    ];
    renderWithTheme(<BattleSceneBlock step="attack" scene={makeScene({ attackPriority })} partyServants={PARTY} onChange={onChange} />);
    await user.click(screen.getByRole("button", { name: "重新选择甲" }));
    expect(screen.getByText("选择前排从者")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "乙" }));
    expect(screen.getByRole("group", { name: "攻击类型" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "撤销添加行动" }));
    expect(onChange).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "重新选择甲" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "重新选择甲" }));
    await user.click(screen.getByRole("button", { name: "乙" }));
    await user.click(screen.getByRole("button", { name: "绿卡" }));
    expect(onChange).toHaveBeenCalledOnce();
    const next = onChange.mock.calls[0][0] as BattleTurn;
    expect(next.attackPriority).toEqual([
      expect.objectContaining({ id: "attack-first", card: "servant_2_quick", servantId: 2 }),
      attackPriority[1], attackPriority[2],
    ]);
  });

  it("keeps the original NP owner for later fixed and fallback cards", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    const lineup = [ARASH, ...PARTY.slice(1)];
    const members = lineup.map((servant, index) => ({ memberId: `slot-${index}`, servant, isSupport: index === 0 }));
    const scene = makeScene({ attackPriority: [{ id: "np", card: "servant_1_np" }] });
    renderWithTheme(<BattleSceneBlock step="attack" scene={scene} partyServants={lineup} partyMembers={members} onChange={onChange} />);

    for (const [index, button] of [[1, "未设置攻击"], [3, "添加一项新的行动"]] as const) {
      await user.click(screen.getAllByRole("button", { name: button })[0]);
      expect(screen.queryByRole("button", { name: "丁" })).not.toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: "阿拉什" }));
      await user.click(screen.getByRole("button", { name: "红卡" }));
      const saved = onChange.mock.lastCall![0] as BattleTurn;
      expect(saved.attackPriority[index]).toMatchObject({
        card: "servant_1_buster", memberId: "slot-0", servantId: 16, isSupport: true,
      });
    }
  });

  it.each(["暴击模式", "高级模式"])("preserves the hidden NP without replaying it in %s", async mode => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    const lineup = [makeServant(478, "泳装莉莉丝"), PARTY[1], PARTY[2], ARASH, PARTY[4], PARTY[5]];
    const members = lineup.map((servant, index) => ({ memberId: `slot-${index}`, servant, isSupport: index === 2 }));
    const first = makeScene({
      attackMode: "normal",
      preparationActions: [{
        type: "servant", id: "lilith-s3", servant: "servant_1", skill: "skill_3", target: null,
        skillSelection: { type: "SelectAddInfo", index: 1, optionCount: 2 },
      }],
      attackPriority: [{ id: "np", card: "servant_1_np" }],
    });
    const renderTurn = (scene: BattleTurn) => <BattleSceneBlock step="attack" scene={scene}
      partyServants={lineup} partyMembers={members} turnAttackModesEnabled onChange={onChange} />;
    const nextTurn = (order: (number | null)[]) => <BattleSceneBlock step="attack"
      scene={makeScene({ attackPriority: [{ id: "np2", card: "servant_1_np" }] })}
      preview={{ start: order, actions: [order], attack: order, controlCount: 0 }}
      partyServants={lineup} partyMembers={members} turnAttackModesEnabled onChange={onChange} />;
    const { rerender } = renderWithTheme(renderTurn(first));

    await user.click(screen.getByRole("button", { name: mode }));
    const switched = onChange.mock.lastCall![0] as BattleTurn;
    expect(switched.attackPriority).toEqual(first.attackPriority);
    rerender(nextTurn([0, 1, 2, 3, 4, 5]));
    expect(screen.getByRole("button", { name: "重新选择泳装莉莉丝" })).toBeInTheDocument();

    rerender(renderTurn(switched));
    await user.click(screen.getByRole("button", { name: "普通模式" }));
    const restored = onChange.mock.lastCall![0] as BattleTurn;
    expect(restored.attackMode).toBe("normal");
    rerender(nextTurn([3, 1, 2, 4, 5, null]));
    expect(screen.getByRole("button", { name: "重新选择阿拉什" })).toBeInTheDocument();
    rerender(renderTurn(restored));
    await user.click(screen.getAllByRole("button", { name: "未设置攻击" })[0]);
    expect(screen.getByRole("button", { name: "泳装莉莉丝" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "阿拉什" })).not.toBeInTheDocument();
  });

  it("clears a fixed attack chain row without removing it", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({
          attackPriority: [
            { id: "atk_1", card: "servant_1_buster", memberId: "slot-1", servantId: 444, isSupport: true },
            { id: "atk_2", card: null },
            { id: "atk_3", card: null },
          ],
        })}
        partyServants={PARTY}
        onChange={onChange}
      />
    );

    await user.click(screen.getAllByRole("button", { name: "清除指令卡" })[0]);

    const next = onChange.mock.calls[0][0] as BattleTurn;
    expect(next.attackPriority).toHaveLength(3);
    expect(next.attackPriority[0]).toEqual({
      id: "atk_1", card: null, memberId: null, servantId: null, isSupport: false,
    });
  });

  it("appends and removes fallback attack priority rows after the fixed chain", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({
          attackPriority: [
            { id: "atk_1", card: null },
            { id: "atk_2", card: null },
            { id: "atk_3", card: null },
          ],
        })}
        partyServants={PARTY}
        onChange={onChange}
      />
    );

    await user.click(screen.getByRole("button", { name: /添加一项新的行动/ }));
    await user.click(screen.getByRole("button", { name: "甲" }));
    await user.click(screen.getByRole("button", { name: "红卡" }));

    const appended = onChange.mock.calls[0][0] as BattleTurn;
    expect(appended.attackPriority).toHaveLength(4);
    expect(appended.attackPriority[3]).toMatchObject({
      card: "servant_1_buster",
    });

    onChange.mockClear();
    cleanup();
    renderWithTheme(
      <BattleSceneBlock scene={appended} partyServants={PARTY} onChange={onChange} />
    );
    await user.click(screen.getByRole("button", { name: "删除行动" }));

    const removed = onChange.mock.calls[0][0] as BattleTurn;
    expect(removed.attackPriority).toHaveLength(3);
  });

  it("pads legacy attack priority while preserving fallback rows", () => {
    renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({
          attackPriority: [
            { id: "atk_1", card: "servant_1_np" },
            { id: "atk_2", card: "servant_2_buster" },
            { id: "atk_3", card: "servant_3_arts" },
            { id: "atk_4", card: "servant_1_quick" },
          ],
        })}
        partyServants={PARTY}
        onChange={vi.fn()}
      />
    );

    expect(screen.getByText("指令卡一")).toBeInTheDocument();
    expect(screen.getByText("指令卡二")).toBeInTheDocument();
    expect(screen.getByText("指令卡三")).toBeInTheDocument();
    expect(screen.queryByText("备用 1")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "甲 绿卡攻击" })).toBeInTheDocument();
  });

  it("removes an existing preparation row through its hover delete button", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({
          preparationActions: [
            {
              type: "equipment",
              id: "eq_1",
              skill: "skill_2",
              target: null,
            },
          ],
        })}
        partyServants={PARTY}
        onChange={onChange}
      />
    );

    await user.click(screen.getByRole("button", { name: "删除行动" }));

    expect(onChange).toHaveBeenCalledTimes(1);
    const next = onChange.mock.calls[0][0] as BattleTurn;
    expect(next.preparationActions).toEqual([]);
  });

  it("renders targeted servant actions with separate source, skill and target columns", () => {
    const { container } = renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({
          preparationActions: [
            {
              type: "servant",
              id: "sa_1",
              servant: "servant_1",
              skill: "skill_1",
              target: "servant_2",
            },
          ],
        })}
        partyServants={PARTY}
        onChange={vi.fn()}
      />
    );

    const summary = container.querySelector(".battle-action-summary");
    const children = Array.from(summary?.querySelectorAll(".command-row-source > *, .command-row-skill > *, .command-row-outcome > *") ?? []);
    expect(children[0]).toHaveClass("battle-inline-face");
    expect(summary).toHaveAccessibleName("甲 释放 技能 1 to 乙");
    expect(children[2]).toHaveTextContent("释放");
    expect(children[3]).toHaveClass("battle-inline-skill-icon");
    expect(children[4]).toHaveTextContent("技能 1");
    expect(children[5]).toHaveClass("battle-inline-face");
    expect(children[6]).toHaveTextContent("乙");
    expect(summary?.querySelector(".command-row-outcome .battle-action-to")).toBeNull();
  });

  it("shows localized skill names on servant action summary icons", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_skill_icon_paths") {
        return [
          { path: "/tmp/skill-1.png", name: "缓冲技能 A" },
          { path: null, name: "" },
          { path: null, name: "" },
        ];
      }
      return null;
    });

    const { container } = renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({
          preparationActions: [
            {
              type: "servant",
              id: "sa_1",
              servant: "servant_1",
              skill: "skill_1",
              target: "servant_2",
            },
          ],
        })}
        partyServants={PARTY}
        onChange={vi.fn()}
      />
    );

    const summary = container.querySelector(".battle-action-summary");
    const skillIcon = summary?.querySelector(".battle-inline-skill-icon");
    expect(summary).toHaveAccessibleName("甲 释放 技能 1 to 乙");
    await waitFor(() => {
      expect(skillIcon).toHaveAttribute("title", "缓冲技能 A");
      expect(summary?.querySelector(".command-row-skill-name")).toHaveTextContent("缓冲技能 A");
    });
  });

  it("does not display a back-line member action as the front support fallback", () => {
    const { container } = renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({
          preparationActions: [
            {
              type: "servant",
              id: "sa_waver_backline",
              servant: "servant_1",
              servantMemberId: "slot-waver",
              servantId: WAVER.id,
              servantIsSupport: false,
              skill: "skill_1",
              target: null,
            },
          ],
        })}
        partyServants={TYPHON_WAVER_MEMBERS.map((member) => member.servant)}
        partyMembers={TYPHON_WAVER_MEMBERS}
        onChange={vi.fn()}
      />
    );

    const summary = container.querySelector(".battle-action-summary");
    expect(summary).toHaveAccessibleName("从者 释放 技能 1");
    expect(summary).not.toHaveTextContent("堤丰·厄斐墨洛斯");
    expect(summary).not.toHaveTextContent("诸葛孔明〔埃尔梅罗Ⅱ世〕");
  });

  it("displays Waver member actions after Order Change brings him forward", () => {
    const { container } = renderWithTheme(
      <BattleSceneBlock
        preview={{ start: [0, 1, 2, 3, 4, 5], controlCount: 0,
          actions: [[0, 1, 2, 3, 4, 5], [0, 3, 2, 1, 4, 5], [0, 3, 2, 1, 4, 5], [0, 3, 2, 1, 4, 5], [0, 3, 2, 1, 4, 5]], attack: [0, 3, 2, 1, 4, 5] }}
        scene={makeScene({
          preparationActions: [
            {
              type: "equipment",
              id: "eq_order_change",
              skill: "skill_3",
              target: null,
              orderChange: {
                front: "servant_2",
                frontMemberId: "slot-merlin",
                frontServantId: MERLIN.id,
                frontIsSupport: false,
                back: "servant_4",
                backMemberId: "slot-waver",
                backServantId: WAVER.id,
                backIsSupport: false,
              },
            },
            {
              type: "servant",
              id: "sa_waver_1",
              servant: "servant_1",
              servantMemberId: "slot-waver",
              servantId: WAVER.id,
              servantIsSupport: false,
              skill: "skill_1",
              target: "servant_1",
              targetMemberId: "slot-typhon",
              targetServantId: TYPHON.id,
              targetIsSupport: true,
            },
            {
              type: "servant",
              id: "sa_waver_2",
              servant: "servant_1",
              servantMemberId: "slot-waver",
              servantId: WAVER.id,
              servantIsSupport: false,
              skill: "skill_2",
              target: null,
            },
            {
              type: "servant",
              id: "sa_waver_3",
              servant: "servant_1",
              servantMemberId: "slot-waver",
              servantId: WAVER.id,
              servantIsSupport: false,
              skill: "skill_3",
              target: null,
            },
          ],
        })}
        partyServants={TYPHON_WAVER_MEMBERS.map((member) => member.servant)}
        partyMembers={TYPHON_WAVER_MEMBERS}
        onChange={vi.fn()}
      />
    );

    const summaries = Array.from(container.querySelectorAll(".battle-action-summary"));
    expect(summaries[1]).toHaveTextContent("堤丰·厄斐墨洛斯");
    expect(summaries[1]).toHaveAccessibleName(
      "诸葛孔明〔埃尔梅罗Ⅱ世〕 释放 技能 1 to 堤丰·厄斐墨洛斯"
    );
    expect(summaries[2]).toHaveAccessibleName("诸葛孔明〔埃尔梅罗Ⅱ世〕 释放 技能 2");
    expect(summaries[3]).toHaveAccessibleName("诸葛孔明〔埃尔梅罗Ⅱ世〕 释放 技能 3");
  });

  it("renders Order Change actions with both servant faces", () => {
    const { container } = renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({
          preparationActions: [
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
        })}
        partyServants={PARTY}
        onChange={vi.fn()}
      />
    );

    const summary = container.querySelector(".battle-action-summary");
    const children = Array.from(summary?.querySelectorAll(".command-row-source > *, .command-row-skill > *, .command-row-outcome > *") ?? []);
    expect(children[0]).toHaveClass("battle-inline-square");
    expect(children[1]).toHaveTextContent("御主礼装");
    expect(summary).toHaveAccessibleName("御主礼装 释放 技能 3 Order Change 甲 ↔ 丁");
    expect(summary?.querySelector(".battle-inline-skill-icon")).not.toBeNull();
    expect(screen.queryByText("Order Change")).not.toBeInTheDocument();
    expect(children[4]).toHaveTextContent("技能 3");
    expect(children[5]).toHaveClass("battle-inline-face");
    expect(children[6]).toHaveTextContent("↔");
    expect(children[7]).toHaveClass("battle-inline-face");
    const outcome = summary?.querySelector(".command-row-outcome") as HTMLElement;
    expect(outcome.querySelectorAll(".battle-inline-face")).toHaveLength(2);
    expect(within(outcome).queryByText("甲", { exact: true })).not.toBeInTheDocument();
    expect(within(outcome).queryByText("丁", { exact: true })).not.toBeInTheDocument();
  });

  it("renders command spell actions with a square actor icon", () => {
    const { container } = renderWithTheme(
      <BattleSceneBlock
        scene={makeScene({
          preparationActions: [
            {
              type: "commandSpell",
              id: "cs_1",
              spell: "restore",
              target: null,
            },
          ],
        })}
        partyServants={PARTY}
        onChange={vi.fn()}
      />
    );

    const summary = container.querySelector(".battle-action-summary");
    const children = Array.from(summary?.querySelectorAll(".command-row-source > *, .command-row-skill > *, .command-row-outcome > *") ?? []);
    expect(children[0]).toHaveClass("battle-inline-square");
    expect(children[0]).toHaveAccessibleName("令咒");
    expect(children[0].querySelector(".battle-support-badge")).toBeNull();
    expect(children[1]).toHaveTextContent("令咒");
    expect(children[2]).toHaveTextContent("释放");
    expect(children[3]).toHaveClass("battle-inline-skill-icon");
    expect(children[4]).toHaveTextContent("灵基修复");
  });

  it("cancels an in-progress preparation action from the left-side delete control", async () => {
    const user = userEvent.setup();
    renderWithTheme(
      <BattleSceneBlock scene={makeScene()} partyServants={PARTY} onChange={vi.fn()} />
    );

    await user.click(screen.getByRole("button", { name: "添加技能指令" }));
    await user.click(screen.getByRole("button", { name: "撤销添加行动" }));

    expect(screen.queryByRole("button", { name: "甲" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "添加技能指令" })).toBeInTheDocument();
  });
});

it("sets the command code on the saved card row without editing its color or NP neighbor", async () => {
  vi.mocked(invoke).mockImplementation(async cmd => cmd === "get_command_codes"
    ? { status: "ready", entries: [{ id: 101, collectionNo: 12, name: "纹章一" }] } : []);
  const user = userEvent.setup();
  const onChange = vi.fn();
  const red = { id: "red", card: "servant_1_buster" };
  const np = { id: "np", card: "servant_2_np" };
  renderWithTheme(<BattleSceneBlock step="attack" scene={makeScene({ attackPriority: [red, np] })}
    partyServants={PARTY} onChange={onChange} />);
  await user.click(screen.getByRole("button", { name: "选择纹章" }));
  await user.click(await screen.findByRole("button", { name: /No.12.*纹章一/ }));
  expect(onChange.mock.lastCall?.[0].attackPriority.slice(0, 2)).toEqual([
    expect.objectContaining({ ...red, commandCodeId: 101 }), expect.objectContaining(np),
  ]);
});
