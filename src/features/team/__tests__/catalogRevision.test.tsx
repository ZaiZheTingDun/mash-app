import { invoke } from "@tauri-apps/api/core";
import { render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { CatalogRevision } from "../../catalogRevision";
import { useServantSkillSelections } from "../../battle/useServantSkillSelections";
import { useServantSkillTargeting } from "../../battle/useServantSkillTargeting";
import { useCraftEssencePickerData } from "../useCraftEssencePickerData";
import { useServantSkillIcons } from "../useServantSkillIcons";

const servant = {
  id: 1, variantKey: "1:1", name_cn: "玛修", name_jp: "マシュ",
  name_en: "Mash", class: "shielder", rarity: 4,
};

function CatalogProbe() {
  const icons = useServantSkillIcons([servant]);
  const targeting = useServantSkillTargeting([servant]);
  const selection = useServantSkillSelections([servant]);
  const picker = useCraftEssencePickerData([], false, null);
  return <output>{[
    icons[servant.variantKey]?.[0].name,
    targeting(servant, "skill_1"),
    selection(servant, "skill_1")?.options[0].label,
    picker.craftEssences[0]?.name,
  ].join("/")}</output>;
}

it("refreshes skill and CE data for the same variant on server switches and asset updates", async () => {
  let revision = "JP/1";
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (revision === "TW/1") {
      if (command === "get_skill_icon_paths") return Array(3).fill({ name: "", path: null });
      if (command === "get_servant_skill_targeting" || command === "get_servant_skill_selection") {
        throw new Error("未找到从者技能配置");
      }
    }
    switch (command) {
      case "get_skill_icon_paths":
        return Array(3).fill({ name: revision, path: null });
      case "get_servant_skill_targeting":
        return [{ skillNum: 1, targetingMode: revision === "JP/1" ? "noTarget" : "needsTarget" }];
      case "get_servant_skill_selection":
        return [{ skillNum: 1, options: [{ label: revision }] }];
      case "get_craft_essence_picker_data":
        return { craftEssences: [{ name: revision }] };
      default:
        throw new Error(command);
    }
  });
  const probe = () => <CatalogRevision.Provider value={revision}><CatalogProbe /></CatalogRevision.Provider>;
  const view = render(probe());
  expect(await screen.findByText("JP/1/noTarget/JP/1/JP/1")).toBeVisible();
  for (revision of ["CN/1", "TW/1", "TW/2"]) {
    view.rerender(probe());
    const expected = revision === "TW/1" ? "/unknown//TW/1" : `${revision}/needsTarget/${revision}/${revision}`;
    expect(await screen.findByText(expected)).toBeVisible();
  }
});
