import type { Servant } from "../../types/servant";
import classAllIcon from "../../../src-tauri/resources/images/class/silver_all.png";
import classSaberIcon from "../../../src-tauri/resources/images/class/silver_saber.png";
import classArcherIcon from "../../../src-tauri/resources/images/class/silver_archer.png";
import classLancerIcon from "../../../src-tauri/resources/images/class/silver_lancer.png";
import classRiderIcon from "../../../src-tauri/resources/images/class/silver_rider.png";
import classCasterIcon from "../../../src-tauri/resources/images/class/silver_caster.png";
import classAssassinIcon from "../../../src-tauri/resources/images/class/silver_assassin.png";
import classBerserkerIcon from "../../../src-tauri/resources/images/class/silver_berserker.png";
import classShielderIcon from "../../../src-tauri/resources/images/class/silver_shielder.png";
import classRulerIcon from "../../../src-tauri/resources/images/class/silver_ruler.png";
import classAvengerIcon from "../../../src-tauri/resources/images/class/silver_avenger.png";
import classMoonCancerIcon from "../../../src-tauri/resources/images/class/silver_mooncell.png";
import classAlteregoIcon from "../../../src-tauri/resources/images/class/silver_alterego.png";
import classForeignerIcon from "../../../src-tauri/resources/images/class/silver_foreigner.png";
import classPretenderIcon from "../../../src-tauri/resources/images/class/silver_pretender.png";
import classBeastIcon from "../../../src-tauri/resources/images/class/silver_beast.png";
import classExtra1Icon from "../../../src-tauri/resources/images/class/silver_extra1.png";
import classExtra2Icon from "../../../src-tauri/resources/images/class/silver_extra2.png";
import classAllSelectedIcon from "../../../src-tauri/resources/images/class/gold_all.png";
import classSaberSelectedIcon from "../../../src-tauri/resources/images/class/gold_saber.png";
import classArcherSelectedIcon from "../../../src-tauri/resources/images/class/gold_archer.png";
import classLancerSelectedIcon from "../../../src-tauri/resources/images/class/gold_lancer.png";
import classRiderSelectedIcon from "../../../src-tauri/resources/images/class/gold_rider.png";
import classCasterSelectedIcon from "../../../src-tauri/resources/images/class/gold_caster.png";
import classAssassinSelectedIcon from "../../../src-tauri/resources/images/class/gold_assassin.png";
import classBerserkerSelectedIcon from "../../../src-tauri/resources/images/class/gold_berserker.png";
import classShielderSelectedIcon from "../../../src-tauri/resources/images/class/gold_shielder.png";
import classRulerSelectedIcon from "../../../src-tauri/resources/images/class/gold_ruler.png";
import classAvengerSelectedIcon from "../../../src-tauri/resources/images/class/gold_avenger.png";
import classMoonCancerSelectedIcon from "../../../src-tauri/resources/images/class/gold_mooncell.png";
import classAlteregoSelectedIcon from "../../../src-tauri/resources/images/class/gold_alterego.png";
import classForeignerSelectedIcon from "../../../src-tauri/resources/images/class/gold_forigner.png";
import classPretenderSelectedIcon from "../../../src-tauri/resources/images/class/gold_prentender.png";
import classBeastSelectedIcon from "../../../src-tauri/resources/images/class/gold_beast.png";
import classExtra1SelectedIcon from "../../../src-tauri/resources/images/class/gold_extra1.png";
import classExtra2SelectedIcon from "../../../src-tauri/resources/images/class/gold_extra2.png";
import classUnknownIcon from "../../../src-tauri/resources/images/class/silver_unknown.png";
import classUnknownSelectedIcon from "../../../src-tauri/resources/images/class/gold_unknown.png";

interface ClassFilterOption {
  value: string;
  label: string;
  icon: string;
  selectedIcon: string;
  servantClasses: string[];
}

export const CLASS_FILTER_OPTIONS: ClassFilterOption[] = [
  {
    value: "",
    label: "全部职阶",
    icon: classAllIcon,
    selectedIcon: classAllSelectedIcon,
    servantClasses: [],
  },
  {
    value: "Saber",
    label: "剑阶",
    icon: classSaberIcon,
    selectedIcon: classSaberSelectedIcon,
    servantClasses: ["Saber"],
  },
  {
    value: "Archer",
    label: "弓阶",
    icon: classArcherIcon,
    selectedIcon: classArcherSelectedIcon,
    servantClasses: ["Archer"],
  },
  {
    value: "Lancer",
    label: "枪阶",
    icon: classLancerIcon,
    selectedIcon: classLancerSelectedIcon,
    servantClasses: ["Lancer"],
  },
  {
    value: "Rider",
    label: "骑阶",
    icon: classRiderIcon,
    selectedIcon: classRiderSelectedIcon,
    servantClasses: ["Rider"],
  },
  {
    value: "Caster",
    label: "术阶",
    icon: classCasterIcon,
    selectedIcon: classCasterSelectedIcon,
    servantClasses: ["Caster"],
  },
  {
    value: "Assassin",
    label: "杀阶",
    icon: classAssassinIcon,
    selectedIcon: classAssassinSelectedIcon,
    servantClasses: ["Assassin"],
  },
  {
    value: "Berserker",
    label: "狂阶",
    icon: classBerserkerIcon,
    selectedIcon: classBerserkerSelectedIcon,
    servantClasses: ["Berserker"],
  },
  {
    value: "Extra1",
    label: "Extra1",
    icon: classExtra1Icon,
    selectedIcon: classExtra1SelectedIcon,
    servantClasses: ["Shielder", "Ruler", "Moon Cancer", "Avenger"],
  },
  {
    value: "Shielder",
    label: "盾阶",
    icon: classShielderIcon,
    selectedIcon: classShielderSelectedIcon,
    servantClasses: ["Shielder"],
  },
  {
    value: "Ruler",
    label: "裁阶",
    icon: classRulerIcon,
    selectedIcon: classRulerSelectedIcon,
    servantClasses: ["Ruler"],
  },
  {
    value: "Avenger",
    label: "仇阶",
    icon: classAvengerIcon,
    selectedIcon: classAvengerSelectedIcon,
    servantClasses: ["Avenger"],
  },
  {
    value: "Moon Cancer",
    label: "月癌",
    icon: classMoonCancerIcon,
    selectedIcon: classMoonCancerSelectedIcon,
    servantClasses: ["Moon Cancer"],
  },
  {
    value: "Alterego",
    label: "他人格",
    icon: classAlteregoIcon,
    selectedIcon: classAlteregoSelectedIcon,
    servantClasses: ["Alterego"],
  },
  {
    value: "Foreigner",
    label: "降临者",
    icon: classForeignerIcon,
    selectedIcon: classForeignerSelectedIcon,
    servantClasses: ["Foreigner"],
  },
  {
    value: "Pretender",
    label: "伪装者",
    icon: classPretenderIcon,
    selectedIcon: classPretenderSelectedIcon,
    servantClasses: ["Pretender"],
  },
  {
    value: "Beast",
    label: "兽阶",
    icon: classBeastIcon,
    selectedIcon: classBeastSelectedIcon,
    servantClasses: ["Beast", "BeastEresh"],
  },
  {
    value: "Extra2",
    label: "Extra2",
    icon: classExtra2Icon,
    selectedIcon: classExtra2SelectedIcon,
    servantClasses: ["Alterego", "Pretender", "Foreigner", "Beast", "BeastEresh"],
  },
];

export function normalizeClassFilter(className: string | undefined): string {
  if (!className) return "";
  return (
    CLASS_FILTER_OPTIONS.find((option) => option.value === className)?.value ??
    CLASS_FILTER_OPTIONS.find(
      (option) =>
        option.value !== "Extra1" &&
        option.value !== "Extra2" &&
        option.servantClasses.includes(className),
    )?.value ??
    CLASS_FILTER_OPTIONS.find((option) => option.servantClasses.includes(className))?.value ??
    ""
  );
}

export function getServantClassIcon(servant: Servant): {
  icon: string;
  label: string;
} {
  const option =
    CLASS_FILTER_OPTIONS.find((candidate) => candidate.value === servant.class) ??
    CLASS_FILTER_OPTIONS.find(
      (candidate) =>
        candidate.value !== "" &&
        candidate.value !== "Extra1" &&
        candidate.value !== "Extra2" &&
        candidate.servantClasses.includes(servant.class),
    );
  const isGold = servant.rarity === 4 || servant.rarity === 5;
  return {
    icon: option
      ? isGold
        ? option.selectedIcon
        : option.icon
      : isGold
        ? classUnknownSelectedIcon
        : classUnknownIcon,
    label: option?.label ?? servant.class,
  };
}
