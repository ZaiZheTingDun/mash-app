import { describe, expect, it } from "vitest";
import type { MysticCode, MysticCodeSkill } from "../../../types/mysticCode";
import { mysticCodeSkillOptions } from "../autoBattleModel";

function skill(overrides: Partial<MysticCodeSkill> & Pick<MysticCodeSkill, "slot" | "iconKey">): MysticCodeSkill {
  return {
    id: overrides.slot,
    slot: overrides.slot,
    name: overrides.name ?? `技能 ${overrides.slot}`,
    iconKey: overrides.iconKey,
    iconPath: null,
    targetingMode: overrides.targetingMode ?? "noTarget",
  };
}

function code(id: number, name: string, skills: MysticCodeSkill[]): MysticCode {
  return {
    id,
    name,
    itemMalePath: null,
    itemFemalePath: null,
    masterFigureMalePath: null,
    masterFigureFemalePath: null,
    masterFaceMalePath: null,
    masterFaceFemalePath: null,
    skills,
  };
}

describe("mystic code skill options", () => {
  it("merges skills that share an icon and names Order Change explicitly", () => {
    const options = mysticCodeSkillOptions([
      code(20, "魔术礼装·迦勒底战斗服", [
        skill({ slot: 1, iconKey: "skill_00300", name: "全体强化" }),
        skill({ slot: 3, iconKey: "skill_00704", name: "Order Change", targetingMode: "orderChange" }),
      ]),
      code(210, "决战用迦勒底制服", [
        skill({ slot: 1, iconKey: "skill_00300", name: "决战强化" }),
        skill({ slot: 3, iconKey: "skill_00704", name: "Order Change", targetingMode: "orderChange" }),
      ]),
    ]);

    expect(options).toHaveLength(2);
    expect(options[0]).toMatchObject({
      iconKey: "skill_00300",
      label: "全体强化 / 决战强化",
      codeNames: ["魔术礼装·迦勒底战斗服", "决战用迦勒底制服"],
    });
    expect(options[1]).toMatchObject({
      iconKey: "skill_00704",
      label: "换人 / Order Change",
      codeNames: ["魔术礼装·迦勒底战斗服", "决战用迦勒底制服"],
    });
  });
});
