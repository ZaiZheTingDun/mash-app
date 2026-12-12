import type { Profile } from "../src/types/profile";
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

// Preview windows do not receive native events. Keep the unlisten contract.
export async function listen() {
  return () => undefined;
}

export async function invoke(command: string) {
  switch (command) {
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
