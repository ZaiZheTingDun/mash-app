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

export async function invoke(command: string) {
  switch (command) {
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
