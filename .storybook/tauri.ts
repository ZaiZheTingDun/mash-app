import { createPinPreview } from "../src/pinnedSupportDevMock";
import { createAutomationPreview } from "../src/automationControlDevMock";
import type { BattlePreviewArgs } from "../src/battleRunDevMock";
import type { CraftEssenceEnhancementMode } from "../src/types/automation";
import type { ActiveAutomationControl, SetAutomationRunPausedRequest } from "../src/types/automationControl";
import type { BattleRunSnapshot } from "../src/types/battleRunStatus";
import type { PinnedSupportPause } from "../src/types/pinnedSupport";
import mashPortrait from "../sidecar/cv-code/tests/test_data/templates/team-confirm/narrow_servant_1_800190.png";
import { generalConnection, nativeConnection } from "../src/test/deviceConnection";
import type { Profile } from "../src/types/profile";
import type { EmulatorMode, EmulatorOptions } from "../src/types/emulator";
import { createServantPickerMock, searchPreviewServants } from "../src/servantPickerDevMock";
import type { Servant } from "../src/types/servant";
import { createAutofillMock, type AutofillArgs } from "./bondAutofill";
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

const pickerImages = import.meta.glob<string>("../src/assets/preview/pickers/*.webp", {
  eager: true, import: "default",
});
const pickerImage = (key: string) => pickerImages["../src/assets/preview/pickers/" + key + ".webp"] ?? null;
export const pickerCatalog: CraftEssence[] = [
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

export async function listen(name: string, handler: (event: {payload: unknown}) => void) {
  const receive = (event: Event) => handler({ payload: (event as CustomEvent).detail });
  window.addEventListener(name, receive);
  return () => window.removeEventListener(name, receive);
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
let servantCatalog: Servant[] = [];
export function previewServantCatalog(servants: Servant[]) {
  servantCatalog = servants;
}
let pinPreview = createPinPreview();
let pinReadState: "loading" | "failed" | undefined;
let pause: PinnedSupportPause | null = null;
let automation = createAutomationPreview();
let controlReadFailed = false;
export function previewControlReadFailure(failed: boolean) {
  controlReadFailed = failed;
}
export function previewAutomationControl(active: ActiveAutomationControl | null) {
  automation.publish(active);
}
export function previewBattleRun(snapshot: BattleRunSnapshot) {
  automation = createAutomationPreview(snapshot);
}
export function previewPinRead(state: "loading" | "failed") {
  pinReadState = state;
}
export async function previewPinnedSupport(candidateId: string, warning?: string | null) {
  return pinPreview.select("preview", candidateId, warning);
}
export async function previewPinnedSupportPause() {
  const { masterName, servantName } = await previewPinnedSupport("0");
  const active = automation.active;
  if (active?.kind !== "battle") throw new Error("请先设置战斗预览");
  pause = {
    masterName, servantName, runId: active.runId, projectId: "preview", checkId: 1, refreshCount: 99,
    reason: "刷新 99 次后仍未找到可确认的固定助战",
  };
  previewAutomationControl({ ...active, phase: "awaitingDecision", manualPause: false });
}
export let autofill = createAutofillMock();
export function previewGrandAutofill() {
  autofill = createAutofillMock("CN", true);
}
export function previewJpAutofill() {
  autofill = createAutofillMock("JP");
}
export function previewAutofillNoCapture() {
  autofill = createAutofillMock();
  autofill.sources.length = 0;
  autofill.excluded.add(16);
}
const defaultEmulator: EmulatorOptions = {
  supported: true, mode: "other", selectedPath: null,
  installations: ["D:\\Games\\MuMuPlayer"], scanError: null, otherOverrideReady: false,
};
let emulator = defaultEmulator;

let connection = generalConnection;
export function previewNative() {
  connection = nativeConnection;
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
  servantCatalog = [];
  pinPreview = createPinPreview();
  pinReadState = undefined;
  pause = null;
  automation = createAutomationPreview();
  controlReadFailed = false;
  autofill = createAutofillMock();
}

interface PreviewArgs extends AutofillArgs, BattlePreviewArgs, Partial<SetAutomationRunPausedRequest> {
  query?: string;
  checkId?: number;
  decision?: "retry" | "stop";
  backend?: string;
  value?: unknown;
  action?: unknown;
  supportSlot?: number;
  projectId?: string;
  candidateId?: string;
  craftEssenceId?: number;
  grandBondOnly?: boolean;
  mode?: EmulatorMode | CraftEssenceEnhancementMode;
  path?: string | null;
}

export async function invoke(command: string, args?: PreviewArgs) {
  if (command === "get_automation_control" && controlReadFailed) throw new Error("连接超时");
  const field = switches.get(command);
  if (field) {
    recognition = { ...recognition, [field]: args?.value };
    return recognition;
  }
  switch (command) {
    case "list_team_autofill_sources":
      return autofill.sources;
    case "preview_team_autofill":
      return autofill.preview(args ?? {});
    case "list_team_autofill_exclusions":
    case "set_team_autofill_excluded":
      if (args?.server !== autofill.server) throw new Error("预览依据已变化，请重新计算");
      if (command === "set_team_autofill_excluded") {
        if (args.servantId == null) throw new Error("请指定从者");
        if (args.excluded) autofill.excluded.add(args.servantId);
        else autofill.excluded.delete(args.servantId);
      }
      return autofill.listExclusions();
    case "set_team_autofill_bond_rank": {
      const key = args?.captureId + ":" + args?.servantId;
      if (args?.rank == null) autofill.edits.delete(key);
      else autofill.edits.set(key, args.rank);
      return;
    }
    case "apply_team_autofill":
      return autofill.project;
    case "get_pinned_support":
      if (pinReadState === "loading") return new Promise<never>(() => {});
      if (pinReadState === "failed") {
        pinReadState = undefined;
        throw new Error("暂时无法读取队伍");
      }
      return pinPreview.saved.get(args?.projectId ?? "")?.target ?? null;
    case "get_pinned_support_preview":
      return pinPreview.preview(args?.projectId ?? "");
    case "capture_support_candidates":
      return pinPreview.capture();
    case "pin_support_candidate":
      return pinPreview.select(args!.projectId!, args!.candidateId!);
    case "discard_support_capture":
      return;
    case "unpin_support":
      pinPreview.saved.delete(args!.projectId!);
      return;
    case "get_pinned_support_pause":
      return pause;
    case "resolve_pinned_support_pause": {
      const active = automation.active;
      if (!pause || args?.runId !== pause.runId || args.checkId !== pause.checkId
        || active?.kind !== "battle" || active.runId !== pause.runId || active.phase !== "awaitingDecision") {
        throw new Error("助战暂停状态已变化");
      }
      pause = null;
      window.dispatchEvent(new CustomEvent("pinned-support-pause-updated", { detail: null }));
      if (args.decision === "stop") automation.invoke("stop_automation");
      else automation.retryBattle();
      return;
    }
    case "get_servant_portrait_path":
      return args?.servantId === 1 && pinPreview.saved.size > 0 ? mashPortrait : null;
    case "get_servant_face_path":
      return pickerImage("s" + args?.servantId);
    case "get_craft_essence_card_path":
      return pickerImage("ce" + args?.craftEssenceId);
    case "get_servant_picker_settings":
      return servantPicker.read();
    case "search_servants":
      return searchPreviewServants(servantCatalog, args?.query ?? "");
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
      return pause ? "CN" : profile.server;
    case "set_server":
      return null;
    case "stop_automation_after_current":
      return null;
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
    case "preview_formation_share":
      return {
        token: "preview", targetName: "Chaldea #77881（导入）",
        members: [2, 284, 215, 1, 150, 37].map((servantId, i) => ({
          position: i + 1, servantId, name: ["阿尔托莉雅", "卡斯特", "斯卡蒂", "玛修", "梅林", "孔明"][i],
          servantVariantKey: servantId + ":1", faceId: 1, isSupport: i + 1 === (args?.supportSlot ?? 3),
        })),
        chaldea: {
          teamId: 77881, questId: 94145437, supportSlot: args?.supportSlot ?? 3, supportChoices: [1, 2, 3, 4, 5, 6],
          warnings: ["只导入出卡优先级，无法保证模拟中的暴击"],
          turns: ["2 号位技能 1 · 2 号位技能 2 → 1 号位 · 1 号位宝具", "换人 3 ↔ 4 · 1 号位蓝卡", "1 号位宝具"],
        },
      };
    case "discard_formation_share_preview":
      return;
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
        ...emulator, mode: (args?.mode as EmulatorMode) ?? "auto", selectedPath: args?.path ?? null, otherOverrideReady: false,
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
    default: {
      const result = automation.invoke(command, args);
      if (result !== undefined) return result;
      throw new Error(`Storybook 未提供命令示例数据 ${command}`);
    }
  }
}

// The preview catalog uses bundled images with browser-ready URLs.
export function convertFileSrc(path: string) {
  return path;
}
