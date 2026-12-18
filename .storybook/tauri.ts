import { generalConnection, nativeConnection } from "../src/test/deviceConnection";
import type { Profile } from "../src/types/profile";
import type { Server } from "../src/types/server";
import type { EmulatorMode, EmulatorOptions } from "../src/types/emulator";
import { createServantPickerMock } from "../src/servantPickerDevMock";
import type { CraftEssence } from "../src/types/craftEssence";
import { DEFAULT_RECOGNITION_SETTINGS } from "../src/features/settings/recognitionSettingsModel";
import type { CommandCodeCatalog } from "../src/features/debug/debugTypes";
import type {
  ServantEnhancementEntryInput,
  ServantEnhancementQueueEntry,
  ServantEnhancementQueueState,
} from "../src/types/servantEnhancement";
import human from "../src/assets/preview/command-codes/8400010.webp";
import beast from "../src/assets/preview/command-codes/8400020.webp";

const catalog: CommandCodeCatalog = {
  status: "ready",
  entries: [
    { id: 8400010, collectionNo: 1, name: "纹章：人类", iconPath: human },
    { id: 8400020, collectionNo: 2, name: "纹章：野兽", iconPath: beast },
  ],
};

const defaultProfile: Profile = { id: "preview", name: "默认配置", server: "JP" };
let profile: Profile = { ...defaultProfile };
export const craftEssences: CraftEssence[] = [
  { id: 34, name: "万华镜", category: "normal", rarity: 5 },
  { id: 48, name: "黑之圣杯", category: "normal", rarity: 5 },
];

const pickerImages = import.meta.glob<string>("../src/assets/preview/pickers/*.webp", {
  eager: true, import: "default",
});
const pickerImage = (key: string) => pickerImages["../src/assets/preview/pickers/" + key + ".webp"] ?? null;
const pickerCatalog: CraftEssence[] = [
  {id: 910, name: "迦勒底午茶时光", rarity: 5, category: "manaExchange"},
  {id: 330, name: "迦勒底午餐时光", rarity: 5, category: "manaExchange"},
  {id: 988, name: "贝拉·丽莎", rarity: 5, category: "manaExchange"},
  {id: 80, name: "蒙娜丽莎", rarity: 5, category: "manaExchange"},
  {id: 1080, name: "名侦探芙尔摩斯", rarity: 5, category: "manaExchange"},
  {id: 1121, name: "迦勒底晚餐时光", rarity: 5, category: "manaExchange"},
  {id: 1149, name: "格兰·卡瓦洛", rarity: 5, category: "manaExchange"},
  {id: 1410, name: "无雪之夜过后", rarity: 5, category: "manaExchange"},
  {id: 28, name: "虚数魔术", rarity: 4, category: "normal"},
  {id: 35, name: "天之杯", rarity: 5, category: "normal"},
  {id: 1, name: "顽强", rarity: 1, category: "normal"},
  {id: 9, name: "集中", rarity: 2, category: "normal"},
  {id: 16, name: "凛的吊坠", rarity: 3, category: "normal"},
  {id: 591, name: "午后派对", rarity: 4, category: "event"},
  {id: 1123, name: "少女们的午餐会", rarity: 5, category: "event"},
  {id: 212, name: "黄金捕鲤图", rarity: 5, category: "eventReward"},
  {id: 390, name: "圣夜晚餐", rarity: 5, category: "eventReward"},
  {id: 191, name: "星之王冠", rarity: 4, category: "bond"},
  {id: 862, name: "诸神遗留之爱", rarity: 4, category: "bond"},
  ...craftEssences,
];
const bonuses = new Map([
  [910, "牵绊 +5%（助战 +15%）"],
  [330, "牵绊 +10%"],
  [988, "QP +5%（助战 +15%）"],
  [80, "QP +10%"],
  [1080, "牵绊 +5%"],
  [1121, "牵绊 +5%"],
  [1149, "牵绊 +5%"],
  [1410, "牵绊 +5%"],
]);

// Preview windows do not receive native events. Keep the unlisten contract.
export async function listen() {
  return () => undefined;
}

const switches = new Map([
  ["set_enable_extra_class_filter", "enableExtraClassFilter"],
  ["set_auto_friend_request", "autoFriendRequest"],
  ["set_stop_on_bond_level_up", "stopOnBondLevelUp"],
  ["set_stop_on_bond_max_level", "stopOnBondMaxLevel"],
  ["set_auto_capture_bond_level_up", "autoCaptureBondLevelUp"],
]);
let recognition = DEFAULT_RECOGNITION_SETTINGS;
let servantPicker = createServantPickerMock();
const defaultEmulator: EmulatorOptions = {
  supported: true, mode: "other", selectedPath: null,
  installations: ["D:\\Games\\MuMuPlayer"], scanError: null, otherOverrideReady: false,
};
let emulator = defaultEmulator;

let connection = generalConnection;
export function previewNative() {
  connection = nativeConnection;
}
interface PreviewEnhancementConfig {
  id: string;
  name: string;
  entries: ServantEnhancementQueueEntry[];
}

const previewEnhancementServants: Array<[string, string, number]> = [
  ["玛修·基列莱特", "Shielder", 4],
  ["阿尔托莉雅·潘德拉贡", "Saber", 5],
  ["诸葛孔明〔埃尔梅罗二世〕", "Caster", 5],
  ["斯卡哈·斯卡蒂", "Caster", 5],
  ["阿拉什", "Archer", 1],
  ["陈宫", "Caster", 2],
  ["吉尔伽美什", "Archer", 5],
  ["库·丘林", "Lancer", 3],
  ["美杜莎", "Rider", 3],
  ["佐佐木小次郎", "Assassin", 1],
  ["赫拉克勒斯", "Berserker", 4],
  ["贞德", "Ruler", 5],
];

function createPreviewEnhancementConfigs(): PreviewEnhancementConfig[] {
  return [
    {
      id: "preview-enhancement-config-1",
      name: "默认配置",
      entries: previewEnhancementServants.map(([nameCn, className, rarity], index) => ({
        id: `preview-enhancement-${index + 1}`,
        servantId: index + 1,
        variantKey: `${index + 1}:1`,
        nameCn,
        className,
        rarity,
        targetLevel:
          rarity >= 5 ? 90 : rarity === 4 ? 80 : rarity === 3 ? 70 : rarity === 2 ? 65 : 60,
        twoExp: index === 1,
        faceKey: null,
        enabled: index !== 2,
      })),
    },
    { id: "preview-enhancement-config-2", name: "日服小号", entries: [] },
  ];
}

let enhancementConfigs = createPreviewEnhancementConfigs();
let activeEnhancementConfigId = "preview-enhancement-config-1";
let enhancementAutoDisable = true;

function activeEnhancementConfig(): PreviewEnhancementConfig {
  return (
    enhancementConfigs.find((config) => config.id === activeEnhancementConfigId) ??
    enhancementConfigs[0]
  );
}

function enhancementQueueState(): ServantEnhancementQueueState {
  const active = activeEnhancementConfig();
  return {
    configs: enhancementConfigs.map((config) => ({ id: config.id, name: config.name })),
    activeConfigId: active.id,
    entries: active.entries.map((entry) => ({ ...entry })),
    autoDisableOnSkip: enhancementAutoDisable,
  };
}

export function setPreviewServer(server: Server) {
  profile = { ...profile, server };
}
let showDiagnostic = false;
export function previewDiagnostic() {
  showDiagnostic = true;
}

export function resetPreviewSettings() {
  connection = generalConnection;
  showDiagnostic = false;
  emulator = defaultEmulator;
  recognition = DEFAULT_RECOGNITION_SETTINGS;
  servantPicker = createServantPickerMock();
  profile = { ...defaultProfile };
  enhancementConfigs = createPreviewEnhancementConfigs();
  activeEnhancementConfigId = "preview-enhancement-config-1";
  enhancementAutoDisable = true;
}

interface PreviewArgs {
  backend?: string;
  value?: unknown;
  action?: unknown;
  servantId?: number;
  craftEssenceId?: number;
  grandBondOnly?: boolean;
  mode?: EmulatorMode;
  path?: string | null;
  entries?: ServantEnhancementEntryInput[];
  id?: string;
  name?: string;
  enabled?: boolean;
}

export async function invoke(command: string, args?: PreviewArgs) {
  const field = switches.get(command);
  if (field) {
    recognition = { ...recognition, [field]: args?.value };
    return recognition;
  }
  switch (command) {
    case "list_team_autofill_sources":
      return ["recent", "older"].map((id, i) => ({ id, server: "CN", capturedAt: 1700000000000 - i * 86400000 }));
    case "preview_team_autofill":
      return {
        previewId: "preview", beforeCost: 28, afterCost: 40, cap: 112, before: 0, after: 1000000,
        forms: [], tiers: [], rewardTiers: [], blockers: [], warnings: [],
        slots: [2, 284, 215, 1, 150, 37].map((servantId, i) => ({
          id: "slot-" + i, servantId, variant: servantId + ":1", support: i === 2, addedMember: i > 2,
          ceId: i === 0 ? 330 : null, mlb: true, addedCe: false, note: null, bonuses: [],
          before: 0, after: i === 0 ? 1000000 : 0,
        })),
      };
    case "get_servant_portrait_path":
      return null;
    case "get_servant_face_path":
      return pickerImage("s" + args?.servantId);
    case "get_craft_essence_card_path":
      return pickerImage("ce" + args?.craftEssenceId);
    case "get_servant_picker_settings":
      return servantPicker.read();
    case "update_servant_picker_settings":
      return servantPicker.update(args?.action);
    case "get_craft_essence_picker_data":
      if (args?.grandBondOnly) {
        const id = args.servantId === 2 ? 191 : args.servantId === 215 ? 862 : null;
        return {
          craftEssences: pickerCatalog.filter(ce => ce.id === id), recommendedIds: [], bonusDetails: {},
          emptyReason: id ? null : args.servantId ? "未找到该从者的牵绊礼装数据" : "请先选择冠位从者",
        };
      }
      return {
        craftEssences: pickerCatalog, recommendedIds: [...bonuses.keys()],
        bonusDetails: Object.fromEntries([...bonuses].map(([id, text]) => [id, [{ text }]])),
        emptyReason: null,
      };
    case "get_recent_battle_projects":
      return { limit: 5, projectIds: ["0"] };
    case "get_project_recognition_settings":
    case "get_recognition_settings":
      return recognition;
    case "get_touch_control_mode":
      return "scrcpy";
    case "get_battle_start_panel":
      return "operationLog";
    case "get_mystic_code_gender":
      return "female";
    case "get_skill_editor_layout":
      return "simple";
    case "set_touch_control_mode":
    case "set_battle_start_panel":
    case "set_mystic_code_gender":
    case "set_skill_editor_layout":
      return args?.value;
    case "open_bond_level_up_screenshot_folder":
    case "restart_after_update":
      return null;
    case "current_profile":
      return profile;
    case "list_profiles":
      return [profile];
    case "get_server":
      return profile.server;
    case "set_server":
      return null;
    case "get_servant_enhancement_queue_state":
      return enhancementQueueState();
    case "get_servant_enhancement_queue":
      return activeEnhancementConfig().entries.map((entry) => ({ ...entry }));
    case "get_servant_enhancement_automation_status":
      return { status: "idle", entries: [], currentEntryId: null };
    case "list_servant_faces":
      return [];
    case "set_servant_enhancement_auto_disable_on_skip":
      enhancementAutoDisable = Boolean(args?.enabled);
      return enhancementAutoDisable;
    case "save_servant_enhancement_queue": {
      const active = activeEnhancementConfig();
      const input = args?.entries ?? [];
      const next = input.map((entry, index): ServantEnhancementQueueEntry => {
        const existing =
          active.entries.find((item) => item.id === entry.id) ??
          active.entries.find((item) => item.variantKey === entry.variantKey);
        return {
          id: entry.id || existing?.id || `preview-enhancement-new-${index + 1}`,
          servantId: existing?.servantId ?? index + 1,
          variantKey: entry.variantKey,
          nameCn: existing?.nameCn ?? entry.variantKey,
          className: existing?.className ?? "Caster",
          rarity: existing?.rarity ?? 5,
          targetLevel: entry.targetLevel ?? existing?.targetLevel ?? 90,
          twoExp: entry.twoExp,
          faceKey: entry.faceKey ?? null,
          enabled: entry.enabled,
        };
      });
      active.entries = next;
      return next;
    }
    case "create_servant_enhancement_queue_config": {
      const config: PreviewEnhancementConfig = {
        id: `preview-enhancement-config-${enhancementConfigs.length + 1}-${Date.now()}`,
        name: args?.name?.trim() || "新配置",
        entries: [],
      };
      enhancementConfigs = [...enhancementConfigs, config];
      activeEnhancementConfigId = config.id;
      return enhancementQueueState();
    }
    case "rename_servant_enhancement_queue_config": {
      const config = enhancementConfigs.find((item) => item.id === args?.id);
      const name = args?.name?.trim();
      if (config && name) config.name = name;
      return enhancementQueueState();
    }
    case "delete_servant_enhancement_queue_config": {
      if (enhancementConfigs.length > 1) {
        enhancementConfigs = enhancementConfigs.filter((item) => item.id !== args?.id);
        if (!enhancementConfigs.some((item) => item.id === activeEnhancementConfigId)) {
          activeEnhancementConfigId = enhancementConfigs[0].id;
        }
      }
      return enhancementQueueState();
    }
    case "select_servant_enhancement_queue_config": {
      const id = args?.id;
      if (id && enhancementConfigs.some((item) => item.id === id)) {
        activeEnhancementConfigId = id;
      }
      return enhancementQueueState();
    }
    case "get_automation_status":
    case "get_enhancement_automation_status":
    case "get_friend_point_summon_automation_status":
    case "get_lottery_draw_status":
      return { status: "idle" };
    case "get_craft_essence_enhancement_automation_status":
      return { status: "idle", mode: "qpEfficient" };
    case "get_device_connection":
      return connection;
    case "set_device_backend":
      connection = { ...(args?.backend === "mumu" ? nativeConnection : generalConnection), revision: connection.revision + 1 };
      return connection;
    case "check_device":
      if (connection.backend === "mumu") return { connected: true, deviceName: "MuMu #0" };
      return { connected: false, deviceName: null };
    case "supports_emulator_selection":
      return false;
    case "create_formation_share": {
      const code = "Mash · 日常周回\n" + "eJyrVkrLz1eyUkpKLFKqBQAiTwRR".repeat(4);
      return { code, characters: code.length, copied: true };
    }
    case "get_emulator_options":
      return emulator;
    case "add_mumu_installation": {
      const path = "C:\\Games\\MuMuPlayer";
      emulator = {
        ...emulator, mode: "mumu", selectedPath: path, otherOverrideReady: false,
        installations: [...new Set([...emulator.installations, path])],
      };
      return emulator;
    }
    case "select_emulator":
      emulator = {
        ...emulator, mode: args?.mode ?? "auto", selectedPath: args?.path ?? null, otherOverrideReady: false,
      };
      return null;
    case "allow_other_emulator_once":
      emulator = { ...emulator, otherOverrideReady: true };
      return null;
    case "export_recognition_diagnostic":
      return "Storybook 预览（模拟导出）/diagnostic-sample.zip";
    case "delete_recognition_diagnostic":
    case "clear_recognition_diagnostics":
      connection = generalConnection;
  showDiagnostic = false;
      return null;
    case "list_recognition_diagnostics":
      return showDiagnostic ? [{
        id: "sample", createdAtMs: new Date(2026, 10, 4, 17, 26).getTime(),
        reason: "未能识别当前战斗画面", imagePaths: [], missing: ["现场截图"], userDescription: "",
      }] : [];
    case "refresh_devices":
      if (connection.backend === "mumu") return [{ serial: "0", description: "MuMu · 运行中", selected: true, previewPath: "" }];
      return [];
    case "get_command_codes":
      return catalog;
    case "get_attack_card_icon_paths":
      return ["宝具", "红卡", "蓝卡", "绿卡", "任意"].map(name => ({ path: null, name }));
    default:
      throw new Error(`Storybook 未提供命令示例数据 ${command}`);
  }
}

// The preview catalog uses bundled images with browser-ready URLs.
export function convertFileSrc(path: string) {
  return path;
}
