import type { Profile } from "../src/types/profile";
import { createServantPickerMock } from "../src/servantPickerDevMock";
import type { CraftEssence } from "../src/types/craftEssence";
import { DEFAULT_RECOGNITION_SETTINGS } from "../src/features/settings/recognitionSettingsModel";
import type { CommandCodeCatalog } from "../src/features/debug/debugTypes";
import human from "../src/assets/preview/command-codes/8400010.webp";
import beast from "../src/assets/preview/command-codes/8400020.webp";

const catalog: CommandCodeCatalog = {
  status: "ready",
  entries: [
    { id: 8400010, collectionNo: 1, name: "纹章：人类", iconPath: human },
    { id: 8400020, collectionNo: 2, name: "纹章：野兽", iconPath: beast },
  ],
};

const profile: Profile = { id: "preview", name: "默认配置", server: "JP" };
export const craftEssences: CraftEssence[] = [
  { id: 34, name: "万华镜", category: "normal", rarity: 5 },
  { id: 48, name: "黑之圣杯", category: "normal", rarity: 5 },
];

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

export function resetPreviewSettings() {
  recognition = DEFAULT_RECOGNITION_SETTINGS;
  servantPicker = createServantPickerMock();
}

export async function invoke(command: string, args?: { value?: unknown; action?: unknown }) {
  const field = switches.get(command);
  if (field) {
    recognition = { ...recognition, [field]: args?.value };
    return recognition;
  }
  switch (command) {
    case "get_servant_portrait_path":
    case "get_servant_face_path":
    case "get_craft_essence_card_path":
      return null;
    case "get_servant_picker_settings":
      return servantPicker.read();
    case "update_servant_picker_settings":
      return servantPicker.update(args?.action);
    case "get_craft_essence_picker_data":
      return { craftEssences, recommendedIds: [], bonusDetails: {}, emptyReason: null };
    case "get_recent_battle_projects":
      return { limit: 5, projectIds: ["0"] };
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
      return null;
    case "current_profile":
      return profile;
    case "list_profiles":
      return [profile];
    case "get_server":
      return profile.server;
    case "set_server":
      return null;
    case "get_automation_status":
    case "get_enhancement_automation_status":
    case "get_friend_point_summon_automation_status":
    case "get_lottery_draw_status":
      return { status: "idle" };
    case "get_craft_essence_enhancement_automation_status":
      return { status: "idle", mode: "qpEfficient" };
    case "check_adb":
      return { connected: false, deviceName: null };
    case "supports_emulator_selection":
      return false;
    case "list_recognition_diagnostics":
    case "refresh_adb_devices_with_previews":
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
