import { generalConnection, nativeConnection } from "./test/deviceConnection";
import type { ThresholdKey } from "./features/settings/recognitionSettingsModel";
import { commandEditorDevBridge } from "./commandEditorDevMock";
import { createInitialProjectSlots } from "./features/team/projectSlots";
import type { AdvancedBattleScene, BattleScene } from "./types/command";
import type { CraftEssence } from "./types/craftEssence";
import type { CraftEssenceEnhancementMode } from "./types/automation";
import type { ExportableConfigs } from "./types/dataManagement";
import type { AutoBattleProfile, AutoBattleStrategy } from "./types/autoBattle";
import { editPreviewProject } from "./projectDevMock";
import type { Project, ProjectCatalog } from "./types/project";
import type { Servant } from "./types/servant";
import { isServer, type Server } from "./types/server";
import type { Profile } from "./types/profile";
import type { TouchControlMode } from "./types/deviceControl";
import type { DeviceResolutionStatus } from "./types/deviceResolution";
import { isAppColorTheme, isAppFontScale, type AppColorTheme, type AppFontScale } from "./types/theme";
import { createServantPickerMock } from "./servantPickerDevMock";
import type { CaptureHistoryState, PacketCaptureWorkspace } from "./types/packetCapture";

type InvokeArgs = Record<string, unknown>;
// Explicit browser preview only; native runtime and asset checks are unchanged.
const commandPreview = typeof window !== "undefined" && new URLSearchParams(window.location.search).get("preview") === "commands";

const servants: Servant[] = [
  {
    id: 1,
    variantKey: "1:1",
    faceId: 1,
    name_cn: "玛修·基列莱特",
    name_jp: "マシュ・キリエライト",
    name_en: "Mash Kyrielight",
    class: "Shielder",
    rarity: 4,
    noblePhantasmName: "已然遥远的理想之城",
  },
  {
    id: 2,
    variantKey: "2:1",
    faceId: 1,
    name_cn: "阿尔托莉雅·潘德拉贡",
    name_jp: "アルトリア・ペンドラゴン",
    name_en: "Altria Pendragon",
    class: "Saber",
    rarity: 5,
    noblePhantasmName: "誓约胜利之剑",
  },
  {
    id: 3,
    variantKey: "3:1",
    faceId: 1,
    name_cn: "诸葛孔明〔埃尔梅罗二世〕",
    name_jp: "諸葛孔明〔エルメロイII世〕",
    name_en: "Zhuge Liang",
    class: "Caster",
    rarity: 5,
    noblePhantasmName: "石兵八阵",
  },
  {
    id: 4,
    variantKey: "4:1",
    faceId: 1,
    name_cn: "斯卡哈·斯卡蒂",
    name_jp: "スカサハ＝スカディ",
    name_en: "Scathach-Skadi",
    class: "Caster",
    rarity: 5,
    noblePhantasmName: "死亡满溢的魔境之门",
  },
  {
    id: 5,
    variantKey: "5:1",
    faceId: 1,
    name_cn: "阿拉什",
    name_jp: "アーラシュ",
    name_en: "Arash",
    class: "Archer",
    rarity: 1,
    noblePhantasmName: "流星一条",
  },
  {
    id: 6,
    variantKey: "6:1",
    faceId: 1,
    name_cn: "陈宫",
    name_jp: "陳宮",
    name_en: "Chen Gong",
    class: "Caster",
    rarity: 2,
    noblePhantasmName: "掎角一阵",
  },
];

const altriaBondCe: CraftEssence = { id: 191, rarity: 4, category: "bond", name: "星之王冠" };
const bondCeFor = (servantId: unknown) => servantId === 2 ? altriaBondCe : null;
const craftEssences: CraftEssence[] = [
  { id: 1001, rarity: 5, category: "normal", name: "万华镜" },
  { id: 1002, rarity: 5, category: "normal", name: "黑之圣杯" },
  { id: 1003, rarity: 5, category: "manaExchange", name: "迦勒底午餐时光" },
  { id: 1004, rarity: 4, category: "normal", name: "虚数魔术" },
  altriaBondCe,
];

const defaultAdbSerial = "127.0.0.1:5555";
const connectedAdbSerials = new Set([defaultAdbSerial]);
let selectedAdbSerial: string | null = null;
let deviceResolutionOverridden = true;

function deviceResolutionStatus(): DeviceResolutionStatus {
  if (!selectedAdbSerial) throw new Error("请先在右下角选择 ADB 设备");
  const physicalSize = { width: 1440, height: 2560 };
  const overrideSize = deviceResolutionOverridden ? { width: 720, height: 1280 } : null;
  return { serial: selectedAdbSerial, displayId: 0, physicalSize, overrideSize, effectiveSize: overrideSize ?? physicalSize };
}
let server: Server = "JP";
const previewTasks = new Set<string>();
let previewEnhancementMode: CraftEssenceEnhancementMode = "qpEfficient";
const profiles: Profile[] = [{ id: "preview-profile", name: "默认配置", server }];
let mysticCodeGender: "female" | "male" = "female";
let homeMasterFigureId = 470;
let supportCeThreshold = 0.7;
let supportCeFullGateThreshold = 0.6;
let supportMlbIconThreshold = 0.7;
let supportBondIconThreshold = 0.7;
let touchControlMode: TouchControlMode = "scrcpy";
let commandCodeMode: "strict" | "prefer" = "strict";
let noblePhantasmDetectionMode: "card" | "gauge" | "gaugeBeforeAttack" = "card";
let stopOnBondLevelUp = false;
let stopOnBondMaxLevel = false;
let verifySkillActivation = false;
let enableExtraClassFilter = true;
let supportFullListOcrFallback = false;
let apRecoveryConfirmWaitMs = 1000;
let imageRecognitionDebugMode: "enabled" | "shadow" | "disabled" = "disabled";
let sequenceRecognitionDebugMode: "enabled" | "shadow" | "disabled" = "disabled";
let autoCaptureBattleBeforeAttack = false;
let autoCaptureBattleResultLoot = false;
let autoCaptureSkillUseProbe = false;
let autoCaptureUnrecognizedCriticalChance = false;
let simulateStuckAttackSelection = false;
let nextProjectNumber = 2;
let nextProjectGroupNumber = 1;
let activeProjectId: string | null = "dev-project-1";
let recentBattleProjectIds: string[] = [];
let recentBattleProjectLimit = 5;
let appTheme: "light" | "dark" | "system" | null = null;
let appColorTheme: AppColorTheme = "violet";
let appFontScale: AppFontScale = 100;
const servantPicker = createServantPickerMock();
let skillEditorLayout: "guided" | "simple" = "guided";
let battleStartPanel: "operationLog" | "runStatus" | "none" = "operationLog";

let projects: Project[] = [
  {
    id: "dev-project-1",
    name: "模拟队伍",
    advancedMode: false,
    supportServantId: 4,
    supportServantVariantKey: "4:1",
    supportGrandMode: false,
    supportGrandCraftEssenceIds: [null, null, null],
    supportGrandCraftEssenceIdLists: [[], [], []],
    supportGrandCraftEssenceMlbRequired: [true, true, true],
    supportGrandBondCeMode: "any",
    grandServants: [],
    repeatMission: true,
    slots: createInitialProjectSlots().map((slot, index) => {
      const servant = [servants[1], servants[2], null, servants[4], servants[5], null][index];
      return {
        ...slot,
        servantId: servant?.id ?? null,
        servantVariantKey: servant?.variantKey ?? null,
        craftEssenceId: index === 2 ? 1003 : index === 0 ? 1001 : null,
      };
    }),
  },
];

const projectCatalog: ProjectCatalog = {
  schemaVersion: 1,
  groups: [],
  ungroupedProjectIds: projects.map((project) => project.id),
};

const battleScenesByProject = new Map<string, BattleScene[]>([
  [
    "dev-project-1",
    [
      {
        id: "dev-scene-1",
        turns: [
          {
            id: "dev-scene-1-turn-1",
            preparationActions: [],
            servantActions: [],
            equipmentActions: [],
            commandSpellActions: [],
            attackPriority: [],
          },
        ],
      },
    ],
  ],
]);

const advancedBattleScenesByProject = new Map<string, AdvancedBattleScene[]>();

function defaultAutoBattleStrategy(): AutoBattleStrategy {
  return {
    skill: { mode: "readyOnly", selected: [], includeMysticCode: false, disabledMysticCodeSkills: [], order: "servantMajor" },
    skillTarget: { mode: "ownerSlot", selectedSlot: null },
    noblePhantasm: { mode: "allReady", maxCount: 3 },
    commandCard: { mode: "sameColor", colorOrder: ["buster", "arts", "quick"] },
    enemyTarget: { mode: "default", selected: null },
    failure: "skipStep",
  };
}

const builtinAutoBattleProfile: AutoBattleProfile = {
  id: "builtin-basic",
  name: "基础方案",
  description: "技能只放冷却好的，宝具就绪即用，指令卡优先三同色。",
  builtin: true,
  strategy: defaultAutoBattleStrategy(),
  updatedAt: 0,
};

const autoBattleProfiles: AutoBattleProfile[] = [builtinAutoBattleProfile];
let devAutoBattleProfileSeq = 0;

function clone<T>(value: T): T {
  return structuredClone(value);
}

function createProject(name: string, advancedMode = false, grandClass = "saber"): Project {
  const id = `dev-project-${nextProjectNumber++}`;
  return {
    id,
    name,
    advancedMode,
    grandClass,
    supportServantId: null,
    supportServantVariantKey: null,
    supportGrandMode: advancedMode,
    supportGrandCraftEssenceIds: [null, null, null],
    supportGrandCraftEssenceIdLists: [[], [], []],
    supportGrandCraftEssenceMlbRequired: [true, true, true],
    supportGrandBondCeMode: "any",
    grandServants: [],
    repeatMission: false,
    repeatMode: "single",
    repeatCount: null,
    apRecoveryItems: [],
    slots: createInitialProjectSlots(),
  };
}

function removeProjectFromCatalog(projectId: string) {
  projectCatalog.ungroupedProjectIds = projectCatalog.ungroupedProjectIds.filter(
    (existingId) => existingId !== projectId,
  );
  projectCatalog.groups = projectCatalog.groups.map((group) => ({
    ...group,
    projectIds: group.projectIds.filter((existingId) => existingId !== projectId),
  }));
}

function insertProjectIntoCatalog(projectId: string, groupId: string | null) {
  removeProjectFromCatalog(projectId);
  if (groupId == null) {
    projectCatalog.ungroupedProjectIds.push(projectId);
    return;
  }
  const group = projectCatalog.groups.find((item) => item.id === groupId);
  if (!group) throw new Error(`project group not found: ${groupId}`);
  group.projectIds.push(projectId);
}

function reorderCatalogIds(currentIds: string[], orderedIds: string[], label: string) {
  const current = new Set(currentIds);
  const ordered = new Set(orderedIds);
  if (
    currentIds.length !== orderedIds.length ||
    ordered.size !== orderedIds.length ||
    current.size !== ordered.size ||
    [...current].some((id) => !ordered.has(id))
  ) {
    throw new Error(`${label}排序内容与当前目录不一致`);
  }
  return [...orderedIds];
}

function recognitionSettings() {
  return {
    commandCodeMode,
    noblePhantasmDetectionMode,
    supportCeThreshold,
    supportCeFullGateThreshold,
    supportMlbIconThreshold,
    supportBondIconThreshold,
    stopOnBondLevelUp,
    stopOnBondMaxLevel,
    verifySkillActivation,
    enableExtraClassFilter,
    supportFullListOcrFallback,
    apRecoveryConfirmWaitMs,
  };
}

function debugSettings() {
  return {
    imageRecognitionDebugMode,
    sequenceRecognitionDebugMode,
    autoCaptureBattleBeforeAttack,
    autoCaptureBattleResultLoot,
    autoCaptureSkillUseProbe,
    autoCaptureUnrecognizedCriticalChance,
    simulateStuckAttackSelection,
  };
}

let deviceConnection = generalConnection;
async function invokeLegacyDevMock<T>(cmd: string, args: InvokeArgs = {}): Promise<T> {
  switch (cmd) {
    case "get_window_chrome":
      return { customTitlebar: true, maximized: false, title: "Mash", version: "预览" } as T;
    case "window_chrome_action":
      return undefined as T;
    case "run_startup_migration":
      return { migrated: false, from: null, to: "/dev/mash-app-data" } as T;
    case "get_servants":
      return clone(servants) as T;
    case "get_craft_essences":
      return clone(craftEssences) as T;
    case "get_craft_essence_picker_data": {
      const bondCe = bondCeFor(args.servantId);
      return {
        craftEssences: clone(args.grandBondOnly ? (bondCe ? [bondCe] : []) : craftEssences),
        recommendedIds: args.grandBondOnly ? [] : [1003],
        bonusDetails: { 1003: [{ text: "牵绊点数增加10%" }] },
        emptyReason: args.grandBondOnly && !bondCe
          ? args.servantId == null ? "请先选择冠位从者" : "未找到该从者的牵绊礼装数据"
          : null,
      } as T;
    }
    case "get_team_verification":
      return null as T;
    case "get_mystic_codes":
      return [{
        id: 470,
        name: "御主立绘 470",
        itemMalePath: null,
        itemFemalePath: null,
        masterFigureMalePath: null,
        masterFigureFemalePath: null,
        masterFaceMalePath: null,
        masterFaceFemalePath: null,
        skills: [],
      }] as T;
    case "ensure_default_project":
      if (projects.length === 0) {
        const project = createProject("默认队伍");
        projects.push(project);
        insertProjectIntoCatalog(project.id, null);
        activeProjectId = project.id;
      }
      return null as T;
    case "list_projects":
      return clone(projects) as T;
    case "list_auto_battle_profiles":
      return clone(autoBattleProfiles) as T;
    case "create_auto_battle_profile": {
      const name = String(args.name ?? "").trim();
      if (!name) throw new Error("自动战斗方案名称不能为空");
      devAutoBattleProfileSeq += 1;
      const profile: AutoBattleProfile = {
        id: `dev-auto-battle-${devAutoBattleProfileSeq}`,
        name,
        description: "",
        builtin: false,
        strategy: defaultAutoBattleStrategy(),
        updatedAt: Date.now(),
      };
      autoBattleProfiles.push(profile);
      return clone(profile) as T;
    }
    case "duplicate_auto_battle_profile": {
      const source = autoBattleProfiles.find((profile) => profile.id === args.sourceId);
      if (!source) throw new Error("自动战斗方案不存在");
      devAutoBattleProfileSeq += 1;
      const copy: AutoBattleProfile = {
        ...clone(source),
        id: `dev-auto-battle-${devAutoBattleProfileSeq}`,
        name: String(args.name ?? `${source.name} 副本`),
        builtin: false,
        updatedAt: Date.now(),
      };
      autoBattleProfiles.push(copy);
      return clone(copy) as T;
    }
    case "save_auto_battle_profile": {
      const profile = clone(args.profile as AutoBattleProfile);
      const index = autoBattleProfiles.findIndex((item) => item.id === profile.id);
      if (index >= 0) autoBattleProfiles[index] = profile;
      else autoBattleProfiles.push(profile);
      return clone(profile) as T;
    }
    case "delete_auto_battle_profile": {
      if (args.id === builtinAutoBattleProfile.id) throw new Error("基础方案不能删除");
      const index = autoBattleProfiles.findIndex((profile) => profile.id === args.id);
      if (index >= 0) autoBattleProfiles.splice(index, 1);
      return undefined as T;
    }
    case "reset_auto_battle_profile": {
      const index = autoBattleProfiles.findIndex((profile) => profile.id === args.id);
      const reset = clone(builtinAutoBattleProfile);
      if (index >= 0) autoBattleProfiles[index] = reset;
      return clone(reset) as T;
    }
    case "get_project_catalog":
      return clone(projectCatalog) as T;
    case "create_project_group": {
      const name = String(args.name ?? "").trim();
      if (!name) throw new Error("分组名称不能为空");
      if (projectCatalog.groups.some((group) => group.name === name)) {
        throw new Error(`分组「${name}」已存在`);
      }
      projectCatalog.groups.push({
        id: `dev-group-${nextProjectGroupNumber++}`,
        name,
        projectIds: [],
      });
      return clone(projectCatalog) as T;
    }
    case "rename_project_group": {
      const groupId = String(args.groupId ?? "");
      const name = String(args.name ?? "").trim();
      if (!name) throw new Error("分组名称不能为空");
      const group = projectCatalog.groups.find((item) => item.id === groupId);
      if (!group) throw new Error(`project group not found: ${groupId}`);
      if (projectCatalog.groups.some((item) => item.id !== groupId && item.name === name)) {
        throw new Error(`分组「${name}」已存在`);
      }
      group.name = name;
      return clone(projectCatalog) as T;
    }
    case "delete_project_group": {
      const groupId = String(args.groupId ?? "");
      const index = projectCatalog.groups.findIndex((group) => group.id === groupId);
      if (index < 0) throw new Error(`project group not found: ${groupId}`);
      const [group] = projectCatalog.groups.splice(index, 1);
      projectCatalog.ungroupedProjectIds.push(...group.projectIds);
      return clone(projectCatalog) as T;
    }
    case "move_project_to_group": {
      const projectId = String(args.projectId ?? "");
      const groupId = typeof args.groupId === "string" ? args.groupId : null;
      if (!projects.some((project) => project.id === projectId)) {
        throw new Error(`project not found: ${projectId}`);
      }
      insertProjectIntoCatalog(projectId, groupId);
      return clone(projectCatalog) as T;
    }
    case "reorder_project_groups": {
      const groupIds = args.groupIds as string[];
      const ordered = reorderCatalogIds(
        projectCatalog.groups.map((group) => group.id),
        groupIds,
        "分组",
      );
      const positions = new Map(ordered.map((id, index) => [id, index]));
      projectCatalog.groups.sort(
        (left, right) => (positions.get(left.id) ?? 0) - (positions.get(right.id) ?? 0),
      );
      return clone(projectCatalog) as T;
    }
    case "reorder_projects_in_group": {
      const groupId = typeof args.groupId === "string" ? args.groupId : null;
      const projectIds = args.projectIds as string[];
      if (groupId == null) {
        projectCatalog.ungroupedProjectIds = reorderCatalogIds(
          projectCatalog.ungroupedProjectIds,
          projectIds,
          "队伍",
        );
      } else {
        const group = projectCatalog.groups.find((item) => item.id === groupId);
        if (!group) throw new Error(`project group not found: ${groupId}`);
        group.projectIds = reorderCatalogIds(group.projectIds, projectIds, "队伍");
      }
      return clone(projectCatalog) as T;
    }
    case "get_grand_class_definitions":
      return [
        { id: "saber", label: "剑阶冠位", servantClass: "Saber", roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }], cardPriorityEnabled: true, autoOrderChangeRoles: ["main"], validationMessage: "戴冠战需要选择 1 到 2 名冠位从者" },
        {
          id: "archer",
          label: "弓阶冠位",
          servantClass: "Archer",
          roles: [
            { role: "main", label: "主", required: true },
            { role: "deputy", label: "副", required: false },
          ],
          cardPriorityEnabled: false,
          autoOrderChangeRoles: ["main"],
          validationMessage: "弓阶戴冠战需要选择主冠位，副冠位可选",
        },
        { id: "lancer", label: "枪阶冠位", servantClass: "Lancer", roles: [{ role: "single", label: "单体", required: true }, { role: "aoe", label: "光炮", required: true }], cardPriorityEnabled: false, autoOrderChangeRoles: ["single", "aoe"], validationMessage: "枪阶戴冠战需要分别选择单体和光炮从者" },
        { id: "rider", label: "骑阶冠位", servantClass: "Rider", roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }], cardPriorityEnabled: false, autoOrderChangeRoles: ["main"], validationMessage: "骑阶戴冠战需要选择 1 到 2 名冠位从者" },
        {
          id: "caster",
          label: "术阶冠位",
          servantClass: "Caster",
          roles: [
            { role: "main", label: "主", required: true },
            { role: "deputy", label: "副", required: false },
          ],
          cardPriorityEnabled: false,
          autoOrderChangeRoles: ["main"],
          validationMessage: "术阶戴冠战需要选择主冠位，副冠位可选",
        },
        { id: "berserker", label: "狂阶冠位", servantClass: "Berserker", roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }], cardPriorityEnabled: true, autoOrderChangeRoles: ["main"], validationMessage: "戴冠战需要选择 1 到 2 名冠位从者" },
        { id: "extra1Fire", label: "Extra1 · 火", servantClass: "Extra1", selectionGroup: "extra1", selectionGroupLabel: "额外职阶 Ⅰ 冠位", selectionOptionLabel: "火", roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }], cardPriorityEnabled: false, autoOrderChangeRoles: ["main"], validationMessage: "Extra1 · 火戴冠战需要选择主冠位，副冠位可选" },
        { id: "extra1Earth", label: "Extra1 · 地", servantClass: "Extra1", selectionGroup: "extra1", selectionGroupLabel: "额外职阶 Ⅰ 冠位", selectionOptionLabel: "地", roles: [{ role: "aoe", label: "光炮", required: true }, { role: "single", label: "单体", required: false }], cardPriorityEnabled: false, autoOrderChangeRoles: ["aoe", "single"], validationMessage: "Extra1 · 地戴冠战需要选择光炮从者，单体从者可选" },
        { id: "extra2Wind", label: "Extra2 · 风", servantClass: "Extra2", selectionGroup: "extra2", selectionGroupLabel: "额外职阶 Ⅱ 冠位", selectionOptionLabel: "风", roles: [{ role: "main", label: "主", required: true }, { role: "deputy", label: "副", required: false }], cardPriorityEnabled: false, autoOrderChangeRoles: ["main"], validationMessage: "Extra2 · 风戴冠战需要选择主冠位，副冠位可选" },
        { id: "extra2Water", label: "Extra2 · 水", servantClass: "Extra2", selectionGroup: "extra2", selectionGroupLabel: "额外职阶 Ⅱ 冠位", selectionOptionLabel: "水", roles: [{ role: "aoe", label: "光炮", required: true }, { role: "single", label: "单体", required: false }], cardPriorityEnabled: false, autoOrderChangeRoles: ["aoe", "single"], validationMessage: "Extra2 · 水戴冠战需要选择光炮从者，单体从者可选" },
      ] as T;
    case "get_active_project_id":
      return activeProjectId as T;
    case "get_recent_battle_projects": {
      const available = new Set(args.availableProjectIds as string[]);
      return {
        limit: recentBattleProjectLimit,
        projectIds: recentBattleProjectIds.filter((id) => available.has(id)).slice(0, recentBattleProjectLimit),
      } as T;
    }
    case "set_recent_battle_project_limit": {
      const limit = Number(args.limit);
      if (!Number.isInteger(limit) || limit < 0) throw new Error("请输入非负整数");
      recentBattleProjectLimit = limit;
      return limit as T;
    }
    case "set_active_project_id":
      activeProjectId =
        typeof args.activeProjectId === "string" ? args.activeProjectId : null;
      return null as T;
    case "get_app_theme":
      return appTheme as T;
    case "set_app_theme":
      if (args.theme === "light" || args.theme === "dark" || args.theme === "system") {
        appTheme = args.theme;
      }
      return null as T;
    case "get_app_color_theme":
      return appColorTheme as T;
    case "get_app_font_scale":
      return appFontScale as T;
    case "set_app_font_scale":
      if (!isAppFontScale(args.value)) throw new Error("无效的字号");
      appFontScale = args.value;
      return appFontScale as T;
    case "get_servant_picker_settings":
      return servantPicker.read() as T;
    case "update_servant_picker_settings":
      return servantPicker.update(args.action) as T;
    case "set_app_color_theme":
      if (!isAppColorTheme(args.value)) throw new Error("无效的主题配色");
      appColorTheme = args.value;
      return appColorTheme as T;
    case "get_mystic_code_gender":
      return mysticCodeGender as T;
    case "set_mystic_code_gender":
      if (args.value === "female" || args.value === "male") mysticCodeGender = args.value;
      return mysticCodeGender as T;
    case "get_home_master_figure_id":
      return homeMasterFigureId as T;
    case "set_home_master_figure_id":
      if (args.id === 470) homeMasterFigureId = 470;
      return homeMasterFigureId as T;
    case "get_touch_control_mode":
      return touchControlMode as T;
    case "set_touch_control_mode":
      if (args?.value !== "scrcpy" && args?.value !== "adb") throw new Error("无效的触控方式");
      touchControlMode = args.value;
      return touchControlMode as T;
    case "get_skill_editor_layout":
      return skillEditorLayout as T;
    case "set_skill_editor_layout":
      if (args.value === "guided" || args.value === "simple") skillEditorLayout = args.value;
      return skillEditorLayout as T;
    case "get_battle_start_panel":
      return battleStartPanel as T;
    case "set_battle_start_panel":
      if (
        args.value === "operationLog" ||
        args.value === "runStatus" ||
        args.value === "none"
      ) {
        battleStartPanel = args.value;
      }
      return battleStartPanel as T;
    case "create_project": {
      const groupId = typeof args.groupId === "string" ? args.groupId : null;
      if (groupId != null && !projectCatalog.groups.some((group) => group.id === groupId)) {
        throw new Error(`project group not found: ${groupId}`);
      }
      const project = createProject(
        String(args.name ?? `模拟队伍 ${nextProjectNumber}`),
        args.advancedMode === true,
        typeof args.grandClass === "string" ? args.grandClass : undefined,
      );
      projects = [...projects, project];
      insertProjectIntoCatalog(project.id, groupId);
      activeProjectId = project.id;
      return clone(project) as T;
    }
    case "duplicate_project": {
      const source = projects.find((project) => project.id === args.sourceId);
      if (!source) {
        return null as T;
      }
      const project: Project = {
        ...clone(source),
        id: `dev-project-${nextProjectNumber++}`,
        name: String(args.name ?? `${source.name} 副本`),
      };
      projects = [...projects, project];
      const sourceGroupId =
        projectCatalog.groups.find((group) => group.projectIds.includes(source.id))?.id ?? null;
      insertProjectIntoCatalog(project.id, sourceGroupId);
      activeProjectId = project.id;
      battleScenesByProject.set(
        project.id,
        clone(battleScenesByProject.get(source.id) ?? [])
      );
      advancedBattleScenesByProject.set(
        project.id,
        clone(advancedBattleScenesByProject.get(source.id) ?? [])
      );
      return clone(project) as T;
    }
    case "patch_project":
    case "delete_slot_servant":
    case "mutate_formation":
    case "update_owned_grand_slot":
      return editPreviewProject(cmd, args, {
        projects, battleScenesByProject, advancedBattleScenesByProject,
        bondCeId: servantId => bondCeFor(servantId)?.id,
      }) as T;
    case "get_project_recognition_settings": {
      const project = projects.find((item) => item.id === args.projectId);
      if (!project) throw new Error(`project not found: ${args.projectId}`);
      return { ...recognitionSettings(), ...project.recognitionSettings } as T;
    }
    case "set_project_recognition_threshold": {
      const project = projects.find((item) => item.id === args.projectId);
      if (!project) throw new Error(`project not found: ${args.projectId}`);
      const key = args.key as ThresholdKey;
      const settings = { ...project.recognitionSettings };
      if (args.value == null) delete settings[key];
      else settings[key] = Number(args.value);
      project.recognitionSettings = Object.keys(settings).length ? settings : null;
      return clone(project) as T;
    }
    case "delete_project":
      recentBattleProjectIds = recentBattleProjectIds.filter((id) => id !== args.id);
      projects = projects.filter((project) => project.id !== args.id);
      removeProjectFromCatalog(String(args.id));
      if (activeProjectId === args.id) {
        activeProjectId = projects[0]?.id ?? null;
      }
      battleScenesByProject.delete(String(args.id));
      advancedBattleScenesByProject.delete(String(args.id));
      return null as T;
    case "load_battle_scenes":
      return clone(battleScenesByProject.get(String(args.projectId)) ?? []) as T;
    case "save_battle_scenes":
      battleScenesByProject.set(String(args.projectId), clone(args.scenes as BattleScene[]));
      return null as T;
    case "load_advanced_battle_scenes":
      return clone(advancedBattleScenesByProject.get(String(args.projectId)) ?? []) as T;
    case "save_advanced_battle_scenes":
      advancedBattleScenesByProject.set(
        String(args.projectId),
        clone(args.scenes as AdvancedBattleScene[])
      );
      return null as T;
    case "list_exportable_configs":
      {
        const configsById = new Map(
          projects.map((project) => [
            project.id,
            {
              id: project.id,
              name: project.name,
              advancedMode: project.advancedMode === true,
              battleSceneCount: battleScenesByProject.get(project.id)?.length ?? 0,
              advancedBattleSceneCount:
                advancedBattleScenesByProject.get(project.id)?.length ?? 0,
            },
          ]),
        );
        const sections: ExportableConfigs["sections"] = [
          {
            groupId: null,
            name: "未分组",
            configs: projectCatalog.ungroupedProjectIds.flatMap((id) => {
              const config = configsById.get(id);
              if (!config) return [];
              configsById.delete(id);
              return [config];
            }),
          },
          ...projectCatalog.groups.map((group) => ({
            groupId: group.id,
            name: group.name,
            configs: group.projectIds.flatMap((id) => {
              const config = configsById.get(id);
              if (!config) return [];
              configsById.delete(id);
              return [config];
            }),
          })),
        ];
        sections[0].configs.push(...configsById.values());
        return { sections, catalogWarning: null } as T;
      }
    case "export_configs":
      return {
        filePath: "/tmp/mash-config-dev.mashconfig.zip",
        exportedCount: Array.isArray(args.projectIds) ? args.projectIds.length : 0,
      } as T;
    case "pick_config_import_file":
      return "/tmp/mash-config-dev.mashconfig.json" as T;
    case "preview_config_import":
      return {
        fileName: "mash-config-dev.mashconfig.json",
        validConfigs: [
          {
            importKey: "0",
            sourceName: "示例配置",
            targetName: "示例配置（导入）",
            advancedMode: false,
            battleSceneCount: 1,
            advancedBattleSceneCount: 0,
          },
        ],
        invalidItems: [],
      } as T;
    case "import_configurations":
      return { importedProjects: [] } as T;
    case "get_device_connection": return deviceConnection as T;
    case "set_mumu_window_fallback":
      deviceConnection = {
        ...deviceConnection, mumuWindowFallback: args.value === true, revision: deviceConnection.revision + 1,
      };
      return deviceConnection as T;
    case "set_device_backend":
      deviceConnection = {
        ...(args.backend === "adb" ? generalConnection : nativeConnection),
        mumuWindowFallback: deviceConnection.mumuWindowFallback, revision: deviceConnection.revision + 1,
      };
      return deviceConnection as T;
    case "check_device":
      if (deviceConnection.backend === "mumu") return { connected: true, deviceName: "MuMu #0" } as T;
      return { connected: selectedAdbSerial != null, deviceName: selectedAdbSerial } as T;
    case "pending_restart_version":
    case "check_application_update":
      return null as T;
    case "get_packet_capture_authorization":
      return null as T;
    case "submit_packet_capture_api_key":
      return undefined as T;
    case "get_packet_capture_apps":
    case "select_packet_capture_app":
    case "install_capture_certificate":
    case "configure_packet_capture":
    case "setup_packet_capture":
    case "stop_packet_capture":
    case "start_packet_capture":
      throw new Error("请在 Mash 桌面端连接设备后执行此操作");
    case "list_team_autofill_sources":
      return [] as T;
    case "get_packet_capture_workspace":
      return { capture: { phase: "idle", serial: null, message: "", warnings: [], retryAfterMs: 1000 }, history: { revision: 0, records: [], defaultRecordId: null } } satisfies PacketCaptureWorkspace as T;
    case "begin_packet_capture_import":
    case "preview_packet_capture_import":
      throw new Error("请在 Mash 桌面端导入登录响应");
    case "select_packet_capture_record":
      throw new Error("抓包记录不存在");
    case "delete_packet_capture_record":
      return { revision: 0, records: [], defaultRecordId: null } satisfies CaptureHistoryState as T;
    case "copy_packet_capture_response":
      throw new Error("暂无可复制的抓包结果");
    case "get_device_resolution":
      return deviceResolutionStatus() as T;
    case "reset_device_resolution": {
      if (args.serial !== selectedAdbSerial) throw new Error("所选 ADB 设备已变化，请刷新后重试");
      const before = deviceResolutionStatus();
      deviceResolutionOverridden = false;
      return { before, after: deviceResolutionStatus(), verified: true, message: "已恢复设备默认分辨率" } as T;
    }
    case "refresh_devices":
      if (deviceConnection.backend === "mumu") return [{ serial: "0", selected: true, description: "MuMu · 运行中", previewPath: "" }] as T;
      if (selectedAdbSerial == null && connectedAdbSerials.has(defaultAdbSerial)) {
        selectedAdbSerial = defaultAdbSerial;
      }
      return Array.from(connectedAdbSerials, (serial) => ({
        serial,
        description: serial === defaultAdbSerial ? "product:bluestacks model:dev" : "",
        previewPath: "/tmp/mash-dev-adb-preview.png",
        selected: selectedAdbSerial === serial,
      })) as T;
    case "select_device":
      if (deviceConnection.backend === "mumu") return { connected: true, deviceName: "MuMu #0" } as T;
      selectedAdbSerial = String(args.serial);
      return { connected: true, deviceName: selectedAdbSerial } as T;
    case "connect_adb_device": {
      const host = String(args.host).trim();
      const portText = String(args.port).trim();
      const port = Number(portText);
      if (!/^\+?[0-9]+$/.test(portText) || port < 1 || port > 65535) {
        throw new Error("请输入 1-65535 之间的端口号");
      }

      const address = host.startsWith("[") && host.endsWith("]") ? host.slice(1, -1) : host;
      const invalidHost = "请输入设备的 IP 地址或主机名，端口号请单独填写";
      if (!address || /[[\]/\\@?#\p{White_Space}\p{Cc}]/u.test(address)) {
        throw new Error(invalidHost);
      }
      const isIpv6 = address.includes(":");
      if (isIpv6) {
        const [ip] = address.split("%", 1);
        if (!URL.canParse(`http://[${ip}]/`)) throw new Error(invalidHost);
      } else if (host !== address) {
        throw new Error(invalidHost);
      }
      const serial = `${isIpv6 ? `[${address}]` : address}:${port}`;
      connectedAdbSerials.add(serial);
      return serial as T;
    }
    case "reset_adb_connection": {
      if (selectedAdbSerial == null) throw new Error("请先在状态栏选择或连接 ADB 设备");
      const serial = selectedAdbSerial;
      const ok = connectedAdbSerials.has(serial);
      return {
        serial,
        ok,
        message: ok
          ? `ADB 连接已恢复：${serial}`
          : `ADB 连接未恢复：${serial}。请检查设备连接后重试，或重新选择设备`,
      } as T;
    }
    case "get_use_bluestack":
      return false as T;
    case "begin_application_update":
    case "finish_application_update":
    case "save_debug_page_preferences":
      return null as T;
    case "load_debug_page_preferences":
      return { saved: null, useLegacyPreferences: false } as T;
    case "set_use_bluestack":
      return null as T;
    case "current_profile":
      return { ...profiles[0], server } as T;
    case "list_profiles":
      return [{ ...profiles[0], server }, ...profiles.slice(1)] as T;
    case "create_profile": {
      const name = String(args.name ?? "").trim();
      if (!name) throw new Error("请输入账号配置名称");
      if (profiles.some((profile) => profile.name === name)) throw new Error("已存在同名账号配置");
      const created: Profile = { id: crypto.randomUUID(), name, server: args.server as Server };
      profiles.push(created);
      return created as T;
    }
    case "rename_profile": {
      const profile = profiles.find((entry) => entry.id === args.id);
      if (!profile) throw new Error("找不到该账号配置");
      const name = String(args.name ?? "").trim();
      if (!name) throw new Error("请输入账号配置名称");
      if (profiles.some((entry) => entry.id !== profile.id && entry.name === name)) throw new Error("已存在同名账号配置");
      profile.name = name;
      return { ...profile } as T;
    }
    case "delete_profile": {
      const index = profiles.findIndex((entry) => entry.id === args.id);
      if (index < 0) throw new Error("找不到该账号配置");
      if (index === 0) throw new Error("请先关闭该账号窗口，再删除配置");
      if (profiles[index].name !== args.confirmation) throw new Error("输入的名称与当前账号配置不一致");
      profiles.splice(index, 1);
      return null as T;
    }
    case "open_profile":
      throw new Error("请在 Mash 桌面版打开账号窗口");
    case "get_command_codes":
      return { status: "ready", entries: [
        { id: 8400010, iconPath: new URL("./assets/preview/command-codes/8400010.webp", import.meta.url).href, collectionNo: 1, name: server === "JP" ? "コード：モータル" : "纹章：人类" },
        { id: 8400020, iconPath: new URL("./assets/preview/command-codes/8400020.webp", import.meta.url).href, collectionNo: 2, name: server === "JP" ? "コード：ブルート" : "纹章：野兽" },
      ] } as T;
    case "get_server":
      return server as T;
    case "set_server":
      if (isServer(args.value)) {
        server = args.value;
      }
      return null as T;
    case "get_recognition_settings":
      return recognitionSettings() as T;
    case "get_debug_settings":
      return debugSettings() as T;
    case "set_command_code_mode":
      commandCodeMode = args.value === "prefer" ? "prefer" : "strict";
      return recognitionSettings() as T;
    case "set_noble_phantasm_detection_mode":
      if (
        args.value === "card" ||
        args.value === "gauge" ||
        args.value === "gaugeBeforeAttack"
      ) {
        noblePhantasmDetectionMode = args.value;
      }
      return recognitionSettings() as T;
    case "set_support_ce_threshold":
      supportCeThreshold =
        typeof args.value === "number"
          ? Math.min(0.85, Math.max(0.6, args.value))
          : supportCeThreshold;
      return recognitionSettings() as T;
    case "set_support_ce_full_gate_threshold":
      supportCeFullGateThreshold =
        typeof args.value === "number"
          ? Math.min(0.7, Math.max(0.4, args.value))
          : supportCeFullGateThreshold;
      return recognitionSettings() as T;
    case "set_support_mlb_icon_threshold":
      supportMlbIconThreshold =
        typeof args.value === "number"
          ? Math.min(0.85, Math.max(0.6, args.value))
          : supportMlbIconThreshold;
      return recognitionSettings() as T;
    case "set_support_bond_icon_threshold":
      supportBondIconThreshold =
        typeof args.value === "number"
          ? Math.min(0.85, Math.max(0.6, args.value))
          : supportBondIconThreshold;
      return recognitionSettings() as T;
    case "set_stop_on_bond_level_up":
      stopOnBondLevelUp = Boolean(args.value);
      return recognitionSettings() as T;
    case "set_stop_on_bond_max_level":
      stopOnBondMaxLevel = Boolean(args.value);
      if (stopOnBondMaxLevel) {
        stopOnBondLevelUp = false;
      }
      return recognitionSettings() as T;
    case "set_verify_skill_activation":
      verifySkillActivation = Boolean(args.value);
      return recognitionSettings() as T;
    case "set_enable_extra_class_filter":
      enableExtraClassFilter = Boolean(args.value);
      return recognitionSettings() as T;
    case "set_ap_recovery_confirm_wait_ms":
      if (typeof args.value !== "number" || !Number.isInteger(args.value) || args.value < 500 || args.value > 60000) {
        throw new Error("回复道具确认等待时长必须在 500 到 60000 毫秒之间");
      }
      apRecoveryConfirmWaitMs = args.value;
      return recognitionSettings() as T;
    case "set_support_full_list_ocr_fallback":
      supportFullListOcrFallback = Boolean(args.value);
      return recognitionSettings() as T;
    case "set_image_recognition_debug_mode":
      imageRecognitionDebugMode = String(args.value) as typeof imageRecognitionDebugMode;
      return debugSettings() as T;
    case "set_sequence_recognition_debug_mode":
      sequenceRecognitionDebugMode = String(args.value) as typeof sequenceRecognitionDebugMode;
      return debugSettings() as T;
    case "set_auto_capture_battle_before_attack":
      autoCaptureBattleBeforeAttack = Boolean(args.value);
      return debugSettings() as T;
    case "set_auto_capture_battle_result_loot":
      autoCaptureBattleResultLoot = Boolean(args.value);
      return debugSettings() as T;
    case "set_auto_capture_skill_use_probe":
      autoCaptureSkillUseProbe = Boolean(args.value);
      return debugSettings() as T;
    case "set_auto_capture_unrecognized_critical_chance":
      autoCaptureUnrecognizedCriticalChance = Boolean(args.value);
      return debugSettings() as T;
    case "set_simulate_stuck_attack_selection":
      simulateStuckAttackSelection = Boolean(args.value);
      return debugSettings() as T;
    case "pick_asset_bundle":
    case "pick_runtime_bundle":
    case "get_servant_portrait_path":
    case "get_servant_face_path":
    case "get_craft_essence_card_path":
    case "get_template_asset_path":
      return null as T;
    case "get_skill_icon_paths":
      return [{ path: null, name: "" }, { path: null, name: "" }, { path: null, name: "" }] as T;
    case "get_append_skill_icon_paths":
      return Array.from({ length: 5 }, () => ({ path: null, name: "" })) as T;
    case "get_command_spell_icon_paths":
      return [{ path: null, name: "宝具解放" }, { path: null, name: "灵基修复" }] as T;
    case "get_attack_card_icon_paths":
      return ["宝具", "红卡", "蓝卡", "绿卡", "任意"].map(name => ({ path: null, name })) as T;
    case "get_runtime_status":
      return {
        requiredRuntimeVersion: "2026.05.08-runtime1",
        installedRuntimeVersion: null,
        runtimeInstalled: commandPreview,
        installed: commandPreview,
        platform: "darwin-aarch64",
        runtimeDownloadUrl:
          "https://cdn.example.com/mash-cv-runtime-darwin-aarch64-v2026.05.08-runtime1.zip",
        runtimeExpectedSha256:
          "0000000000000000000000000000000000000000000000000000000000000000",
        runtimeInstallDir: "/dev/runtime/mash-cv/runtime/2026.05.08-runtime1",
        executablePath:
          "/dev/runtime/mash-cv/runtime/2026.05.08-runtime1/mash-cv-runtime/mash-cv",
      } as T;
    case "get_asset_bundle_status":
      return {
        installed: commandPreview,
        importedServants: false,
        importedCraftEssences: false,
        servantFiles: 0,
        craftEssenceFiles: 0,
        installDir: "/dev/mash-assets",
        currentVersion: null,
        appAssetsVersion: 2,
        remoteLatestVersion: null,
        remoteLatestBaseVersion: null,
        targetVersion: 2,
        updateAvailable: true,
        updateDownloadSize: 0,
        updatePlan: "pending",
        latestUrl: "https://mash.xiaotongx.com/mash/assets/latest.json",
        remoteManifestUrl: null,
        updateCheckError: null,
      } as T;
    case "get_self_check_status":
      return {
        appVersion: "0.5.4",
        cvRuntimeVersion: "2026.05.08-runtime1",
        templates: [
          { server: "JP", checked: 180, errors: [] },
          { server: "CN", checked: 150, errors: [] },
        ],
        cvRuntimeInstalled: false,
        assetVersion: null,
        appAssetsVersion: 2,
        servants: { entries: 0, hasImage: false, hasJson: false },
        ces: { entries: 0, hasImage: false, hasJson: false },
      } as T;
    case "import_asset_bundle":
      return {
        importedServants: false,
        importedCraftEssences: false,
        servantFiles: 0,
        craftEssenceFiles: 0,
        installDir: "/dev/mash-assets",
      } as T;
    case "download_asset_bundles":
      return {
        installed: true,
        installedVersion: 2,
        plan: "base",
        servantFiles: 0,
        craftEssenceFiles: 0,
        installDir: "/dev/mash-assets",
      } as T;
    case "cancel_asset_operation":
      return null as T;
    case "import_runtime_bundle":
      return {
        installedKind: "runtime",
        installedVersion: "2026.05.08-runtime1",
        platform: "darwin-aarch64",
        installDir: "/dev/runtime/mash-cv/runtime/2026.05.08-runtime1",
        executablePath:
          "/dev/runtime/mash-cv/runtime/2026.05.08-runtime1/mash-cv-runtime/mash-cv",
      } as T;
    case "download_runtime_bundles":
      return {
        installed: [
          {
            installedKind: "runtime",
            installedVersion: "2026.05.08-runtime1",
            platform: "darwin-aarch64",
            installDir: "/dev/runtime/mash-cv/runtime/2026.05.08-runtime1",
            executablePath:
              "/dev/runtime/mash-cv/runtime/2026.05.08-runtime1/mash-cv-runtime/mash-cv",
          },
        ],
      } as T;
    case "start_automation":
    case "start_rank_up_quest_automation":
    case "start_interlude_automation": {
      previewTasks.add("automation");
      const id = args.projectId as string;
      if (id && projects.some((project) => project.id === id)) {
        recentBattleProjectIds = [id, ...recentBattleProjectIds.filter((entry) => entry !== id)];
      }
      return null as T;
    }
    case "get_craft_essence_enhancement_automation_status":
      return {
        status: previewTasks.has("craft_essence_enhancement_automation") ? "running" : "idle",
        mode: previewEnhancementMode,
      } as T;
    case "get_automation_status":
    case "get_enhancement_automation_status":
    case "get_friend_point_summon_automation_status":
    case "get_lottery_draw_status":
      return { status: previewTasks.has(cmd.slice("get_".length, -"_status".length)) ? "running" : "idle" } as T;
    case "start_craft_essence_enhancement_automation":
      previewEnhancementMode = args.mode === "fast" ? "fast" : "qpEfficient";
      previewTasks.add("craft_essence_enhancement_automation");
      return null as T;
    case "start_enhancement_automation":
    case "start_friend_point_summon_automation":
    case "start_lottery_draw":
      previewTasks.add(cmd.slice("start_".length));
      return null as T;
    case "stop_automation":
    case "stop_enhancement_automation":
    case "stop_craft_essence_enhancement_automation":
    case "stop_friend_point_summon_automation":
    case "stop_lottery_draw":
      previewTasks.delete(cmd.slice("stop_".length));
      return null as T;
    case "stop_automation_after_current":
    case "debug_shutdown":
    case "debug_reload_sidecar":
      return null as T;
    case "capture_rank_up_quest_page":
    case "capture_interlude_page":
      return {
        captureId: "dev-rank-up-capture",
        imagePath: "/dev/rank-up-quest.png",
        rows: [],
      } as T;
    case "debug_get_cv_config":
      return { screens: {} } as T;
    case "debug_list_templates":
    case "debug_list_template_files":
      return [] as T;
    case "debug_list_servant_assets":
      return servants.map((servant) => servant.id) as T;
    case "debug_runner_coordinates":
    case "debug_get_runner_coordinates":
      return { groups: [] } as T;
    case "bench_list_presets":
      return [
        {
          id: "basic.performance",
          name: "基础性能",
          description: "ADB 响应、截图、取帧、OCR、模板匹配的基础耗时；不依赖游戏当前画面",
          caseIds: ["adb.connect", "adb.command", "ocr.full_frame"],
          deviceInput: false,
          estimatedSeconds: 45,
        },
        {
          id: "device.input",
          name: "设备输入",
          description: "ADB 点击注入耗时（会真实点击设备，需要勾选允许）",
          caseIds: ["adb.tap"],
          deviceInput: true,
          estimatedSeconds: 5,
        },
      ] as T;
    case "bench_list_cases":
      return [] as T;
    case "bench_get_status":
      return { running: false, currentCase: null, completed: 0, total: 0 } as T;
    case "bench_get_runs":
      return [] as T;
    case "bench_run_preset":
    case "bench_clear_runs":
    case "bench_cancel":
      return null as T;
    case "get_servant_metadata": {
      const servant =
        servants.find(
          (item) =>
            item.id === args.servantId && item.variantKey === args.variantKey
        ) ?? servants.find((item) => item.id === args.servantId);
      return {
        id: servant?.id ?? args.servantId,
        name: servant?.name_cn ?? "模拟从者",
        names: servant ? [servant.name_cn] : ["模拟从者"],
        npNames: servant?.noblePhantasmName ? [servant.noblePhantasmName] : [],
      } as T;
    }
    default:
      throw new Error(`开发模式暂未模拟 Tauri 命令：${cmd}`);
  }
}

const editorDevInvoke = commandEditorDevBridge(invokeLegacyDevMock);
export async function invokeDevMock<T>(command: string, args: InvokeArgs = {}): Promise<T> {return await editorDevInvoke(command,args) as T;}
