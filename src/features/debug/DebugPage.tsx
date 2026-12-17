import { useState, useEffect, useCallback, useRef, useMemo } from "react";
import {
  Box,
  Button,
  Checkbox,
  Flex,
  Select,
  Text,
  TextField,
} from "@radix-ui/themes";
import {
  ChevronLeftIcon,
  ExternalLinkIcon,
  ReloadIcon,
} from "@radix-ui/react-icons";
import { convertFileSrc, invoke } from "../../tauri";
import { DebugRecognitionResults } from "./DebugRecognitionResults";
import { useDebugBattleRecognition } from "./useDebugBattleRecognition";
import { useDebugCapture } from "./useDebugCapture";
import { useDebugTemplateProbes } from "./useDebugTemplateProbes";
import type { CraftEssence } from "../../types/craftEssence";
import type { Servant } from "../../types/servant";
import type {
  Project,
  SupportAppendSkillLevelMins,
  SupportGrandBondCeMode,
  SupportSkillLevelMins,
} from "../../types/project";
import type { Server } from "../../types/server";
import { DebugCanvas, type DebugCanvasState } from "./DebugCanvas";
import { TemplateKeyPickerDialog } from "./TemplateKeyPickerDialog";
import { TemplatePreviewDialog } from "./TemplatePreviewDialog";
import { FlowTracePanel } from "./FlowTracePanel";
import { CraftEssenceSelectDialog } from "../team/CraftEssenceSelectDialog";
import { ServantSelectDialog } from "../team/ServantSelectDialog";
import { SupportSettingsDialog, type SupportSettingsPatch } from "../team/SupportSettingsDialog";
import { useCeCards, usePortraits } from "../team/contentGridAssets";
import { DebugSection } from "./DebugSection";
import { CommandCodeChecks } from "./CommandCodeChecks";
import { useDebugCanvasPopout } from "./useDebugCanvasPopout";
import { DEBUG_SECTION_HELP } from "./debugSectionHelp";
import { DebugHelpButton } from "./DebugHelpButton";
import { debugTiming, useDebugTimingSnapshot } from "./debugTiming";
import {
  COMMAND_CARD_SUIT_LABELS,
  EMPTY_DEBUG_SELECT_VALUE,
  asGrandCeIds,
  asGrandMlbRequired,
  asNumberOrNull,
  asSupportAppendSkillLevelMins,
  asSupportSkillLevelMins,
  readLegacyDebugPrefs,
  supportCeArtworkChecksText,
  supportCeIconChecksText,
  supportDebugConfigFromProject,
  supportLevelList,
  supportPanelLabel,
  supportSkillDiagnosticsText,
  timestamp,
  type DebugPagePrefs,
} from "./debugPageHelpers";
import type {
  CommandCardCheck,
  CommandCardCheckResult,
  CommandCardMatchDto,
  CommandCodeCatalog,
  DebugCommandCardResult,
  DebugHistoryEntry,
  ServantMetadataDto,
  EnhancementServantMatchResultDto,
  FindSupportsResultDto,
  RunnerCoordinatesDto,
} from "./debugTypes";

interface LogEntry {
  time: string;
  level: "info" | "warn" | "error";
  message: string;
}

export interface DebugPageProps {
  onBack: () => void;
  server: Server | null;
  assetRevision: number;
  servants: Servant[];
  craftEssences: CraftEssence[];
  /**
   * Front-line servant ids (party slots 0–2 + support, deduped) derived
   * from the currently active project. Used to seed the "候选从者 id"
   * input so the face-matcher has candidates to compare against on first
   * click — without this, the input is empty and every card returns as
   * "未识别从者", which is what tripped users up before. Pass `[]` when
   * no project is active or none of the slots have a servant pinned.
   */
  defaultCardServantIds: number[];
  /**
   * All saved teams ("项目"), used by the debug page's support section to
   * apply one team's support requirements instead of hand-entering them.
   */
  projects?: Project[];
}

type DebugServantPickerTarget = "card" | "commandCode" | "support" | "enhancement";

export function DebugPage(props: DebugPageProps) {
  const [settings, setSettings] = useState<{ preferences: DebugPagePrefs; writable: boolean } | null>(null);
  useEffect(() => {
    let mounted = true;
    void invoke<{ saved: DebugPagePrefs | null; useLegacyPreferences: boolean }>("load_debug_page_preferences")
      .then((data) => {
        if (mounted) setSettings({
          preferences: data?.saved ?? (data?.useLegacyPreferences ? readLegacyDebugPrefs() : {}),
          writable: true,
        });
      }).catch((error: unknown) => {
        console.error("Failed to load debug preferences", error);
        if (mounted) setSettings({ preferences: {}, writable: false });
      });
    return () => { mounted = false; };
  }, []);

  if (settings === null) return null;
  return <DebugPageContent {...props} initialPrefs={settings.preferences} savePrefs={settings.writable} />;
}

function DebugPageContent({
  onBack,
  server,
  assetRevision,
  servants,
  craftEssences,
  defaultCardServantIds,
  projects = [],
  initialPrefs,
  savePrefs,
}: DebugPageProps & { initialPrefs: DebugPagePrefs; savePrefs: boolean }) {
  const timingEnabled = debugTiming.enabled;
  const { total: timingTotal } = useDebugTimingSnapshot();
  // Timings are a per-visit measurement ("本次合计"), not a cross-session log.
  useEffect(() => {
    debugTiming.clear();
  }, []);
  // 画面 = full-size canvas only; 工具 = the option/result rows without the
  // inline canvas (the canvas was too short to be usable inside the column).
  const [debugView, setDebugView] = useState<"canvas" | "tools" | "flow">(
    initialPrefs.debugView === "canvas"
      ? "canvas"
      : initialPrefs.debugView === "flow"
        ? "flow"
        : "tools"
  );
  const [history, setHistory] = useState<DebugHistoryEntry[]>([]);
  const [previewTemplateKey, setPreviewTemplateKey] = useState<string | null>(
    null
  );
  const [templatePickerOpen, setTemplatePickerOpen] = useState(false);
  const [supportSettingsOpen, setSupportSettingsOpen] = useState(false);
  const [reloading, setReloading] = useState(false);
  const [logs, setLogs] = useState<LogEntry[]>([]);

  const [coordinates, setCoordinates] = useState<RunnerCoordinatesDto | null>(
    null
  );
  const [showDigitRecognitionRegions, setShowDigitRecognitionRegions] = useState(
    initialPrefs.showDigitRecognitionRegions === true
  );
  const [visibleCoordGroups, setVisibleCoordGroups] = useState<Set<string>>(
    () => new Set(initialPrefs.visibleCoordGroups ?? [])
  );

  const [availableServantIds, setAvailableServantIds] = useState<number[]>([]);
  // Seed the candidate list with the active project's front-line team.
  // The lazy initializer runs once on mount; users can still add/remove
  // names afterwards, and switching projects remounts the page via the
  // view router so we'll re-seed naturally.
  const [selectedCardServantIds, setSelectedCardServantIds] = useState<
    number[]
  >(() =>
    Array.isArray(initialPrefs.selectedCardServantIds)
      ? initialPrefs.selectedCardServantIds.filter(
          (id): id is number => typeof id === "number" && Number.isFinite(id)
        )
      : defaultCardServantIds
  );
  const [commandCards, setCommandCards] = useState<CommandCardMatchDto[]>([]);
  const [commandCodeCatalog, setCommandCodeCatalog] = useState<CommandCodeCatalog | null>(null);
  const [catalogRetry, setCatalogRetry] = useState(0);
  const [commandCardScreen, setCommandCardScreen] = useState<DebugCommandCardResult["screen"] | null>(null);
  const [commandCardConditions, setCommandCardConditions] = useState<CommandCardCheck[]>([]);
  const [commandCardChecks, setCommandCardChecks] = useState<CommandCardCheckResult[]>([]);
  const [checkServantId, setCheckServantId] = useState<number | null>(null);
  const [findingCards, setFindingCards] = useState(false);
  const commandCardRequest = useRef(0);
  const clearCommandCardResults = useCallback(() => {
    commandCardRequest.current += 1;
    setFindingCards(false);
    setCommandCardScreen(null);
    setCommandCards([]);
    setCommandCardChecks([]);
  }, []);
  useEffect(() => {
    clearCommandCardResults();
  }, [assetRevision, server, clearCommandCardResults]);
  useEffect(() => {
    let active = true;
    setCommandCodeCatalog(null);
    void invoke<CommandCodeCatalog>("get_command_codes")
      .then((catalog) => { if (active) setCommandCodeCatalog(catalog ?? { status: "ipcError" }); })
      .catch(() => { if (active) setCommandCodeCatalog({ status: "ipcError" }); });
    return () => { active = false; };
  }, [assetRevision, server, catalogRetry]);
  const [supportServantId, setSupportServantId] = useState<number | null>(
    asNumberOrNull(initialPrefs.supportServantId)
  );
  const [supportServantVariantKey, setSupportServantVariantKey] = useState<
    string | null
  >(() => {
    const stored = initialPrefs.supportServantVariantKey;
    if (typeof stored === "string" && stored.trim()) return stored;
    const servantId = asNumberOrNull(initialPrefs.supportServantId);
    return (
      servants.find((servant) => servant.id === servantId)?.variantKey ?? null
    );
  });
  const [supportTeamProjectId, setSupportTeamProjectId] = useState<
    string | null
  >(
    typeof initialPrefs.supportTeamProjectId === "string"
      ? initialPrefs.supportTeamProjectId
      : null
  );
  const [supportServantLevelMin, setSupportServantLevelMin] = useState<
    number | null
  >(asNumberOrNull(initialPrefs.supportServantLevelMin));
  const [supportNoblePhantasmLevelMin, setSupportNoblePhantasmLevelMin] =
    useState<number | null>(asNumberOrNull(initialPrefs.supportNoblePhantasmLevelMin));
  const [supportSkillLevelMins, setSupportSkillLevelMins] =
    useState<SupportSkillLevelMins>(() =>
      asSupportSkillLevelMins(initialPrefs.supportSkillLevelMins)
    );
  const [supportAppendSkillLevelMins, setSupportAppendSkillLevelMins] =
    useState<SupportAppendSkillLevelMins>(() =>
      asSupportAppendSkillLevelMins(initialPrefs.supportAppendSkillLevelMins)
    );
  const [supportCraftEssenceId, setSupportCraftEssenceId] =
    useState<number | null>(asNumberOrNull(initialPrefs.supportCraftEssenceId));
  const [supportCraftEssenceMlbRequired, setSupportCraftEssenceMlbRequired] =
    useState(initialPrefs.supportCraftEssenceMlbRequired !== false);
  const [supportGrandCraftEssenceIds, setSupportGrandCraftEssenceIds] =
    useState<[number | null, number | null, number | null]>(() =>
      asGrandCeIds(initialPrefs.supportGrandCraftEssenceIds)
    );
  const [
    supportGrandCraftEssenceMlbRequired,
    setSupportGrandCraftEssenceMlbRequired,
  ] = useState<[boolean, boolean, boolean]>(() =>
    asGrandMlbRequired(initialPrefs.supportGrandCraftEssenceMlbRequired)
  );
  const [supportGrandBondCeMode, setSupportGrandBondCeMode] =
    useState<SupportGrandBondCeMode>(initialPrefs.supportGrandBondCeMode ?? "any");
  const [supportScoreGrandMode, setSupportScoreGrandMode] = useState(
    initialPrefs.supportScoreGrandMode === true
  );
  const [supportStarMapScoreMin, setSupportStarMapScoreMin] =
    useState<number | null>(asNumberOrNull(initialPrefs.supportStarMapScoreMin));
  const [supportReleaseOcr, setSupportReleaseOcr] = useState(
    initialPrefs.supportReleaseOcr === true
  );
  const [supportGrandStarMapScoreMin, setSupportGrandStarMapScoreMin] =
    useState<number | null>(
      asNumberOrNull(initialPrefs.supportGrandStarMapScoreMin)
    );
  const [supportMetadata, setSupportMetadata] =
    useState<ServantMetadataDto | null>(null);
  const [supportResult, setSupportResult] =
    useState<FindSupportsResultDto | null>(null);
  const [findingSupports, setFindingSupports] = useState(false);
  const [enhancementServantId, setEnhancementServantId] =
    useState<number | null>(asNumberOrNull(initialPrefs.enhancementServantId));
  const [enhancementServantThreshold, setEnhancementServantThreshold] =
    useState(initialPrefs.enhancementServantThreshold ?? "0.60");
  const [enhancementTwoExp, setEnhancementTwoExp] = useState(
    initialPrefs.enhancementTwoExp === true
  );
  const [enhancementUpperFace, setEnhancementUpperFace] = useState(
    initialPrefs.enhancementUpperFace === true
  );
  const [enhancementUseLiveFrame, setEnhancementUseLiveFrame] = useState(
    initialPrefs.enhancementUseLiveFrame === true
  );
  const [enhancementServantResult, setEnhancementServantResult] =
    useState<EnhancementServantMatchResultDto | null>(null);
  const [findingEnhancementServant, setFindingEnhancementServant] =
    useState(false);
  const [servantPickerTarget, setServantPickerTarget] =
    useState<DebugServantPickerTarget | null>(null);
  const [craftEssencePickerOpen, setCraftEssencePickerOpen] = useState(false);
  const [craftEssencePickerTarget, setCraftEssencePickerTarget] = useState<
    "single" | 0 | 1 | 2 | null
  >(null);
  const logEndRef = useRef<HTMLDivElement>(null);
  const didShutdown = useRef(false);

  const log = useCallback(
    (message: string, level: LogEntry["level"] = "info") => {
      setLogs((prev) => [...prev, { time: timestamp(), level, message }]);
      const tag = `[DebugPage ${level}]`;
      if (level === "error") console.error(tag, message);
      else if (level === "warn") console.warn(tag, message);
      else console.log(tag, message);
    },
    []
  );

  const pushHistory = useCallback(
    (entry: Omit<DebugHistoryEntry, "id" | "timestamp">) => {
      setHistory((prev) =>
        [
          {
            ...entry,
            id: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
            timestamp: timestamp(),
          },
          ...prev,
        ].slice(0, 60)
      );
    },
    []
  );

  const clearHistory = useCallback(() => {
    setHistory([]);
    log("已清空匹配历史");
  }, [log]);

  const source = useDebugCapture(log);
  const {
    capture, imageSrc, streamStatus, capturing, connectingStream, disconnectingStream,
    dynamicCapture, dynamicCapturePaused, handleConnectStream,
    handleToggleDynamicCapturePaused, resetStream, pickImage,
  } = source;
  const templates = useDebugTemplateProbes(initialPrefs, log, pushHistory);
  const {
    loadConfig, loadTemplateList, selectedScreen, setSelectedScreen, screenNames,
    selectedElement, setSelectedElement, elementNames, templateFiles, rawTemplateInput,
    setRawTemplateInput, threshold, setThreshold, probes, setProbes, probing,
    handleProbeByName, handleProbeRaw,
  } = templates;
  const {
    npGaugeSlots, battleScene, attackButton, bondLevelUpResult, debuggingNpGauges,
    dynamicNpGaugeDebug, readingBattleScene, readingBondLevelUp,
    findingAttackButton, handleDebugNpGauges,
    handleToggleDynamicNpGaugeDebug, handleReadBattleScene, handleReadBondLevelUp,
    handleFindAttackButton, clearBattleResults, setBondLevelUpResult, setDynamicNpGaugeDebug,
    skillSlots, skillCooldowns, findingSkillSlots, findingSkillCooldowns,
    skillSlotThreshold, setSkillSlotThreshold, skillSlotMinFraction, setSkillSlotMinFraction,
    cooldownCornerDx, setCooldownCornerDx, cooldownCornerDy, setCooldownCornerDy,
    cooldownCornerW, setCooldownCornerW, cooldownCornerH, setCooldownCornerH,
    cooldownScale, setCooldownScale, cooldownMinConfidence, setCooldownMinConfidence,
    cooldownSection, setCooldownSection, requireCooldownLabel, setRequireCooldownLabel,
    cooldownMode, setCooldownMode, handleFindSkillSlots, handleFindSkillCooldowns,
  } = useDebugBattleRecognition(capture, log, pushHistory, setProbes);

  const loadAvailableServantIds = useCallback(async () => {
    try {
      const ids = await invoke<number[]>("debug_list_servant_assets");
      if (!Array.isArray(ids)) {
        throw new Error("debug_list_servant_assets 未返回数组");
      }
      setAvailableServantIds(ids);
      log(
        `已加载 ${ids.length} 个从者素材${ids.length > 0 ? ": " + ids.slice(0, 8).join(", ") + (ids.length > 8 ? " …" : "") : ""}`
      );
    } catch (err) {
      log(`读取从者素材失败: ${err}`, "error");
    }
  }, [log]);

  const loadCoordinates = useCallback(async () => {
    try {
      const coords = await invoke<RunnerCoordinatesDto>(
        "debug_get_runner_coordinates"
      );
      setCoordinates(coords);
      log(
        `已加载坐标分组: ${coords.groups.map((g) => g.label).join(", ") || "(空)"}`
      );
    } catch (err) {
      log(`读取坐标配置失败: ${err}`, "error");
    }
  }, [log]);

  useEffect(() => {
    log("初始化 CV 调试页面");
    loadConfig();
    loadTemplateList();
    loadCoordinates();
    loadAvailableServantIds();
  }, [loadAvailableServantIds, loadConfig, loadCoordinates, loadTemplateList, log]);

  const templateThumbnails = useMemo(
    () =>
      templateFiles.map((file) => ({
        templateKey: file.templateKey,
        src: convertFileSrc(file.path),
        path: file.path,
      })),
    [templateFiles]
  );

  const visibleCoordGroupIds = useMemo(
    () => Array.from(visibleCoordGroups),
    [visibleCoordGroups]
  );

  useEffect(() => {
    if (!savePrefs) return;
    const preferences: DebugPagePrefs = {
      debugView,
      selectedScreen,
      selectedElement,
      rawTemplateInput,
      threshold,
      selectedCardServantIds,
      supportTeamProjectId,
      supportServantId,
      supportServantVariantKey,
      supportServantLevelMin,
      supportNoblePhantasmLevelMin,
      supportSkillLevelMins,
      supportAppendSkillLevelMins,
      supportCraftEssenceId,
      supportCraftEssenceMlbRequired,
      supportGrandCraftEssenceIds,
      supportGrandCraftEssenceMlbRequired,
      supportGrandBondCeMode,
      supportScoreGrandMode,
      supportStarMapScoreMin,
      supportGrandStarMapScoreMin,
      supportReleaseOcr,
      enhancementServantId,
      enhancementServantThreshold,
      enhancementTwoExp,
      enhancementUpperFace,
      enhancementUseLiveFrame,
      showDigitRecognitionRegions,
      visibleCoordGroups: visibleCoordGroupIds,
    };
    void invoke("save_debug_page_preferences", { preferences }).catch(console.error);
  }, [
    savePrefs,
    debugView,
    selectedScreen,
    selectedElement,
    rawTemplateInput,
    threshold,
    selectedCardServantIds,
    supportTeamProjectId,
    supportServantId,
    supportServantVariantKey,
    supportServantLevelMin,
    supportNoblePhantasmLevelMin,
    supportSkillLevelMins,
    supportAppendSkillLevelMins,
    supportCraftEssenceId,
    supportCraftEssenceMlbRequired,
    supportGrandCraftEssenceIds,
    supportGrandCraftEssenceMlbRequired,
    supportGrandBondCeMode,
    supportScoreGrandMode,
    supportStarMapScoreMin,
    supportGrandStarMapScoreMin,
    supportReleaseOcr,
    enhancementServantId,
    enhancementServantThreshold,
    enhancementTwoExp,
    enhancementUpperFace,
    enhancementUseLiveFrame,
    showDigitRecognitionRegions,
    visibleCoordGroupIds,
  ]);

  useEffect(() => {
    logEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [logs]);

  useEffect(() => {
    return () => {
      if (didShutdown.current) return;
      didShutdown.current = true;
      invoke("debug_shutdown").catch(() => {});
    };
  }, []);

  const clearFrameOverlays = useCallback(() => {
    setProbes([]);
    clearCommandCardResults();
    clearBattleResults();
    setSupportResult(null);
    setEnhancementServantResult(null);
  }, [clearCommandCardResults, clearBattleResults, setProbes]);

  const handlePickImage = useCallback(async () => {
    const result = await pickImage();
    if (!result) return;
    setProbes([]);
    clearCommandCardResults();
    clearBattleResults();
    pushHistory({
      label: "载入截图",
      summary: result.imagePath,
      ok: true,
    });
    log(`已载入截图 | ${result.imagePath}`);
  }, [clearCommandCardResults, clearBattleResults, log, pickImage, pushHistory, setProbes]);

  const handleCapture = useCallback(async () => {
    const result = await source.takeSnapshot();
    if (!result) return;
    clearFrameOverlays();
    pushHistory({
      label: "截取画面",
      summary: `${result.screen} · score ${result.score.toFixed(3)}`,
      ok: true,
    });
    if (result.screen !== "Unknown" && screenNames.includes(result.screen)) {
      setSelectedScreen(result.screen);
    }
  }, [clearFrameOverlays, pushHistory, screenNames, setSelectedScreen, source]);

  const handleDisconnectStream = useCallback(async () => {
    if (await source.disconnectStream()) setDynamicNpGaugeDebug(false);
  }, [setDynamicNpGaugeDebug, source]);

  const handleToggleDynamicCapture = useCallback(() => {
    if (!dynamicCapture) setDebugView("canvas");
    source.handleToggleDynamicCapture();
  }, [dynamicCapture, source]);

  const handleClearOverlays = useCallback(() => {
    clearFrameOverlays();
    setBondLevelUpResult(null);
    log("已清除标注");
  }, [clearFrameOverlays, log, setBondLevelUpResult]);

  const servantById = useMemo(() => {
    const map = new Map<number, Servant>();
    for (const servant of servants) {
      if (!map.has(servant.id)) {
        map.set(servant.id, servant);
      }
    }
    return map;
  }, [servants]);

  const availableServantIdSet = useMemo(
    () => new Set(availableServantIds),
    [availableServantIds]
  );

  const availableServants = useMemo(() => {
    if (availableServantIdSet.size === 0) return servants;
    return servants.filter((servant) => availableServantIdSet.has(servant.id));
  }, [availableServantIdSet, servants]);

  const selectedSupportServant =
    supportServantId === null
      ? null
      : servants.find(
          (servant) =>
            servant.id === supportServantId &&
            servant.variantKey === supportServantVariantKey
        ) ??
        servantById.get(supportServantId) ??
        null;
  const selectedEnhancementServant = enhancementServantId
    ? servantById.get(enhancementServantId) ?? null
    : null;
  const selectedSupportCraftEssence = supportCraftEssenceId
    ? craftEssences.find((ce) => ce.id === supportCraftEssenceId) ?? null
    : null;
  const selectedSupportGrandCraftEssences = supportGrandCraftEssenceIds.map((id) =>
    id == null ? null : craftEssences.find((ce) => ce.id === id) ?? null
  );

  const displayServantName = useCallback(
    (id: number) => {
      const servant = servantById.get(id);
      if (!servant) return `#${id}`;
      return servant.name_cn_server?.trim() || servant.name_cn;
    },
    [servantById]
  );

  const handleSelectDebugServant = useCallback(
    (servant: Servant) => {
      if (servantPickerTarget === "card") {
        setSelectedCardServantIds((prev) =>
          prev.includes(servant.id) ? prev : [...prev, servant.id]
        );
      } else if (servantPickerTarget === "commandCode") {
        setCheckServantId(servant.id);
      } else if (servantPickerTarget === "support") {
        if (servant.id !== supportServantId) {
          setSupportGrandCraftEssenceIds((previous) => [previous[0], null, previous[2]]);
          setSupportGrandBondCeMode("any");
        }
        setSupportServantId(servant.id);
        setSupportServantVariantKey(servant.variantKey);
        setSupportMetadata(null);
        setSupportResult(null);
      } else if (servantPickerTarget === "enhancement") {
        setEnhancementServantId(servant.id);
        setEnhancementServantResult(null);
      }
      setServantPickerTarget(null);
    },
    [servantPickerTarget, supportServantId]
  );

  const handleRemoveCardServant = useCallback((id: number) => {
    setSelectedCardServantIds((prev) => prev.filter((item) => item !== id));
  }, []);

  const handleFindCommandCards = useCallback(async () => {
    if (!capture) return;
    const request = ++commandCardRequest.current;
    setFindingCards(true);
    const candidateIds = new Set([
      ...selectedCardServantIds,
      ...commandCardConditions.map((condition) => condition.servantId),
    ]);
    const candidates = Array.from(candidateIds, displayServantName).join("、");
    log(`开始识别指令卡 · 候选从者 ${candidates || "无"}`);
    try {
      const { cards, checks, screen } = await debugTiming.run("识别指令卡", () =>
        invoke<DebugCommandCardResult>("debug_find_command_cards", {
          servantIds: selectedCardServantIds,
          conditions: commandCardConditions,
        })
      );
      if (request !== commandCardRequest.current) return;
      setCommandCardScreen(screen);
      setCommandCards(cards);
      setCommandCardChecks(checks);
      const identified = cards.filter((card) => card.servantId != null).length;
      pushHistory({
        label: "指令卡识别",
        summary:
          cards.length === 0
            ? "未识别到指令卡"
            : `${cards.length} 张 · 归属 ${identified}/${cards.length}`,
        ok: cards.length > 0,
        elapsedMs: debugTiming.latest("识别指令卡"),
      });
      if (screen === "other") {
        log("当前截图不是选卡画面，请重新截取选卡画面。", "warn");
        return;
      }
      if (screen === "unknown") {
        log("无法确认截图是否为选卡画面，请手动检查或重新截图。", "warn");
      }
      if (cards.length === 0) {
        log("未识别到指令卡，请重新截取选卡画面。", "warn");
      } else {
        const summary = cards.map((card) => {
          const color = card.suit ? COMMAND_CARD_SUIT_LABELS[card.suit] : "未识别卡色";
          const owner = card.servantId == null ? "未识别从者" : displayServantName(card.servantId);
          const details = [`C${card.slot + 1} ${color}`, owner];
          if (card.isSupport) details.push("助战");
          if (card.isStunned) details.push("无法行动");
          if (card.ascension != null) details.push(`头像模板 ${card.ascension}`);
          if (card.faceScore != null) details.push(`头像相似度 ${card.faceScore.toFixed(2)}`);
          if (card.commandCode) {
            const id = card.commandCode.id;
            const name = commandCodeCatalog?.status === "ready"
              ? commandCodeCatalog.entries.find((code) => code.id === id)?.name
              : undefined;
            details.push(`纹章 ${name ?? `#${id}`}`, `纹章相似度 ${card.commandCode.score.toFixed(2)}`);
            if (card.servantId == null) details.push("无法确认从者");
          }
          return details.join(" · ");
        });
        log([`识别到 ${cards.length} 张指令卡`, ...summary].join("\n"));
      }
    } catch (err) {
      if (request === commandCardRequest.current) {
        log(`debug_find_command_cards 失败: ${err}`, "error");
      }
    } finally {
      if (request === commandCardRequest.current) setFindingCards(false);
    }
  }, [
    capture,
    commandCardConditions,
    commandCodeCatalog,
    selectedCardServantIds,
    displayServantName,
    log,
    pushHistory,
  ]);

  const handleUseAllAvailableIds = useCallback(() => {
    setSelectedCardServantIds(availableServantIds);
  }, [availableServantIds]);

  const parsedEnhancementServantThreshold = useMemo<number>(() => {
    const n = Number(enhancementServantThreshold.trim());
    return Number.isFinite(n) && n > 0 && n <= 1 ? n : 0.60;
  }, [enhancementServantThreshold]);

  const handleFindEnhancementServant = useCallback(async () => {
    if ((!capture && !enhancementUseLiveFrame) || enhancementServantId === null) {
      return;
    }
    setFindingEnhancementServant(true);
    const cropLabel = enhancementUpperFace
      ? "上半脸"
      : enhancementTwoExp
        ? "2EXP 左下角"
        : "旧中段（仅调试对比）";
    log(
      `调用 debug_find_enhancement_servant (servant=${displayServantName(enhancementServantId)}, threshold=${parsedEnhancementServantThreshold}, crop=${cropLabel})`
    );
    try {
      const result = await debugTiming.run("强化从者头像识别", () =>
        invoke<EnhancementServantMatchResultDto>(
          "debug_find_enhancement_servant",
          {
            servantId: enhancementServantId,
            threshold: parsedEnhancementServantThreshold,
            twoExp: enhancementTwoExp,
            upperFace: enhancementUpperFace,
            useLiveFrame: enhancementUseLiveFrame,
            directSearchThreshold: parsedEnhancementServantThreshold,
          }
        )
      );
      setEnhancementServantResult(result);
      const sorted = [...result.matches].sort((a, b) => b.score - a.score);
      const best = sorted[0];
      pushHistory({
        label: "强化从者头像识别",
        summary: best
          ? `#${result.servantId} r${best.row}c${best.col} score ${best.score.toFixed(3)} ${
              best.found ? "✓" : `✗ < ${result.threshold.toFixed(2)}`
            }`
          : `#${result.servantId} 没有可用头像模板`,
        ok: best?.found === true,
      });
      log(
        `强化从者网格: size=${result.templateSize.w}×${result.templateSize.h} ` +
          `anchors=${result.anchors.length} cells=${result.gridCells.length} ` +
          `method=${result.diagnostics.matchMethod ?? "grid"} ` +
          `直接阈值=${result.diagnostics.directSearchThreshold?.toFixed(2) ?? "-"} ` +
          `attempts=${result.diagnostics.attempts || 1}`
      );
      if (result.listSevenColumns != null) {
        log(
          result.listSevenColumns
            ? "从者列表密度：7 列（头像模板尺寸匹配）"
            : `从者列表密度：非 7 列（左下角按钮 score ${(result.listScaleButtonScore ?? 0).toFixed(3)}）；请先切换到 7 列再识别`,
          result.listSevenColumns ? undefined : "warn"
        );
      }
      if (!best) {
        log(
          `从者 #${result.servantId}: 没有可用头像模板 (${result.diagnostics.failReason ?? "unknown"})`,
          "warn"
        );
      } else if (best.found) {
        log(
          `强化从者 #${result.servantId}: 最佳 r${best.row}c${best.col} ${best.template} score=${best.score.toFixed(3)} ✓ center=(${best.x.toFixed(3)}, ${best.y.toFixed(3)})`
        );
      } else {
        log(
          `强化从者 #${result.servantId}: 最佳 r${best.row}c${best.col} ${best.template} score=${best.score.toFixed(3)} < ${result.threshold.toFixed(2)} (${result.diagnostics.failReason ?? "unknown"})`,
          "warn"
        );
      }
      for (const m of sorted.slice(0, 6)) {
        log(
          `  r${m.row}c${m.col} ${m.template}: ${m.score.toFixed(3)} ${m.found ? "✓" : "✗"}` +
            (m.region ? ` @ (${m.x.toFixed(3)}, ${m.y.toFixed(3)})` : "")
        );
      }
    } catch (err) {
      log(`debug_find_enhancement_servant 失败: ${err}`, "error");
    } finally {
      setFindingEnhancementServant(false);
    }
  }, [
    capture,
    enhancementServantId,
    parsedEnhancementServantThreshold,
    enhancementTwoExp,
    enhancementUpperFace,
    enhancementUseLiveFrame,
    displayServantName,
    log,
    pushHistory,
  ]);

  const handleSelectSupportTeam = useCallback(
    (value: string) => {
      const projectId = value === EMPTY_DEBUG_SELECT_VALUE ? null : value;
      setSupportTeamProjectId(projectId);
      if (projectId === null) return;
      const project = projects.find((item) => item.id === projectId);
      if (!project) return;
      const config = supportDebugConfigFromProject(project);
      setSupportServantId(config.supportServantId);
      setSupportServantVariantKey(config.supportServantVariantKey);
      setSupportServantLevelMin(config.supportServantLevelMin);
      setSupportNoblePhantasmLevelMin(config.supportNoblePhantasmLevelMin);
      setSupportSkillLevelMins(config.supportSkillLevelMins);
      setSupportAppendSkillLevelMins(config.supportAppendSkillLevelMins);
      setSupportCraftEssenceId(config.supportCraftEssenceId);
      setSupportCraftEssenceMlbRequired(config.supportCraftEssenceMlbRequired);
      setSupportGrandCraftEssenceIds(config.supportGrandCraftEssenceIds);
      setSupportGrandCraftEssenceMlbRequired(
        config.supportGrandCraftEssenceMlbRequired
      );
      setSupportGrandBondCeMode(config.supportGrandBondCeMode);
      setSupportScoreGrandMode(config.supportScoreGrandMode);
      setSupportStarMapScoreMin(config.supportStarMapScoreMin);
      setSupportGrandStarMapScoreMin(config.supportGrandStarMapScoreMin);
      setSupportResult(null);
      setSupportMetadata(null);
      log(
        `套用队伍「${project.name || project.id}」的助战配置` +
          `（从者 ${config.supportServantId ?? "未设置"}）`
      );
    },
    [projects, log]
  );

  const supportPortraitServants = useMemo(
    () => (selectedSupportServant ? [selectedSupportServant] : []),
    [selectedSupportServant]
  );
  const supportPortraitMap = usePortraits(supportPortraitServants);
  const supportCeIds = useMemo(
    () =>
      [supportCraftEssenceId, ...supportGrandCraftEssenceIds].filter(
        (id): id is number => id != null
      ),
    [supportCraftEssenceId, supportGrandCraftEssenceIds]
  );
  const supportCeCardMap = useCeCards(supportCeIds);

  const supportCraftEssenceGroups = useMemo(() => {
    const single = selectedSupportCraftEssence
      ? [supportCeCardMap[selectedSupportCraftEssence.id]]
      : [];
    return [
      { count: single.length, images: single },
      ...selectedSupportGrandCraftEssences.map((ce) => {
        const images = ce ? [supportCeCardMap[ce.id]] : [];
        return { count: images.length, images };
      }),
    ];
  }, [
    selectedSupportCraftEssence,
    selectedSupportGrandCraftEssences,
    supportCeCardMap,
  ]);

  // The shared battle-config panel reads a `Project`; build a throwaway one so
  // both screens edit the exact same requirement set.
  const supportSettingsProject = useMemo<Project>(
    () => ({
      id: "debug-support-settings",
      name: "调试助战",
      slots: [],
      supportGrandMode: supportScoreGrandMode,
      supportServantLevelMin,
      supportNoblePhantasmLevelMin,
      supportStarMapScoreMin,
      supportGrandStarMapScoreMin,
      supportSkillLevelMins,
      supportAppendSkillLevelMins,
    }),
    [
      supportScoreGrandMode,
      supportServantLevelMin,
      supportNoblePhantasmLevelMin,
      supportStarMapScoreMin,
      supportGrandStarMapScoreMin,
      supportSkillLevelMins,
      supportAppendSkillLevelMins,
    ]
  );

  const supportSettingsSummary = useMemo(() => {
    const parts: string[] = [];
    if (supportServantLevelMin !== null) {
      parts.push(`等级≥${supportServantLevelMin}`);
    }
    if (supportNoblePhantasmLevelMin !== null) {
      parts.push(`宝具≥${supportNoblePhantasmLevelMin}`);
    }
    if (supportStarMapScoreMin !== null) {
      parts.push(`星图≥${supportStarMapScoreMin}`);
    }
    if (supportScoreGrandMode) {
      parts.push(
        supportGrandStarMapScoreMin !== null
          ? `冠位星图≥${supportGrandStarMapScoreMin}`
          : "冠位模式"
      );
    }
    const skillParts = supportSkillLevelMins
      .map((min, index) => (min == null ? null : `技${index + 1}≥${min}`))
      .filter((part): part is string => part !== null);
    const appendParts = supportAppendSkillLevelMins
      .map((min, index) => (min == null ? null : `追${index + 1}≥${min}`))
      .filter((part): part is string => part !== null);
    parts.push(...skillParts, ...appendParts);
    if (supportCraftEssenceId !== null) {
      parts.push(supportCraftEssenceMlbRequired ? "礼装满破" : "礼装");
    }
    const grandCeCount = supportGrandCraftEssenceIds.filter(
      (id) => id != null
    ).length;
    if (grandCeCount > 0) {
      parts.push(`冠位礼装 ${grandCeCount} 张`);
    }
    if (supportReleaseOcr) {
      parts.push("释放 OCR");
    }
    return parts.length > 0
      ? parts.join(" · ")
      : "默认参数（不限等级/分值、不校验礼装）";
  }, [
    supportServantLevelMin,
    supportNoblePhantasmLevelMin,
    supportStarMapScoreMin,
    supportScoreGrandMode,
    supportGrandStarMapScoreMin,
    supportSkillLevelMins,
    supportAppendSkillLevelMins,
    supportCraftEssenceId,
    supportCraftEssenceMlbRequired,
    supportGrandCraftEssenceIds,
    supportReleaseOcr,
  ]);

  const handleSupportSettingsConfirm = useCallback(
    (patch: SupportSettingsPatch) => {
      if (patch.supportGrandMode !== undefined) {
        setSupportScoreGrandMode(patch.supportGrandMode);
      }
      if (patch.supportServantLevelMin !== undefined) {
        setSupportServantLevelMin(patch.supportServantLevelMin);
      }
      if (patch.supportStarMapScoreMin !== undefined) {
        setSupportStarMapScoreMin(patch.supportStarMapScoreMin);
      }
      if (patch.supportGrandStarMapScoreMin !== undefined) {
        setSupportGrandStarMapScoreMin(patch.supportGrandStarMapScoreMin);
      }
      if (patch.supportNoblePhantasmLevelMin !== undefined) {
        setSupportNoblePhantasmLevelMin(patch.supportNoblePhantasmLevelMin);
      }
      if (patch.supportSkillLevelMins !== undefined) {
        setSupportSkillLevelMins(patch.supportSkillLevelMins);
      }
      if (patch.supportAppendSkillLevelMins !== undefined) {
        setSupportAppendSkillLevelMins(patch.supportAppendSkillLevelMins);
      }
      setSupportResult(null);
      setSupportSettingsOpen(false);
      log("已更新助战识别设置");
    },
    [log]
  );

  const handleFindSupports = useCallback(async () => {
    if (!capture || supportServantId === null) return;
    const servantVariantKey =
      selectedSupportServant?.variantKey ?? supportServantVariantKey;
    setFindingSupports(true);
    log(
      `调用 debug_find_supports (servant=${displayServantName(supportServantId)}, variant=${servantVariantKey ?? "未指定"})`
    );
    try {
      // Fetch metadata first so the log + side panel can show what we
      // actually fed the OCR detector (helpful when a row misses).
      let meta = supportMetadata;
      if (!meta || meta.id !== supportServantId) {
        meta = await invoke<ServantMetadataDto>("get_servant_metadata", {
          id: supportServantId,
          variantKey: servantVariantKey,
        });
        setSupportMetadata(meta);
        log(
          `加载从者元数据: ${meta.name} · 名称 [${meta.names.join(" / ")}] · 宝具 [${meta.npNames.join(" / ")}]`
        );
      }
      const result = await debugTiming.run("识别助战", () =>
        invoke<FindSupportsResultDto>("debug_find_supports", {
          servantId: supportServantId,
          servantVariantKey,
          craftEssenceId: supportCraftEssenceId,
          grandCraftEssenceIds: supportGrandCraftEssenceIds,
          craftEssenceMlbRequired: supportCraftEssenceMlbRequired,
          grandCraftEssenceMlbRequired: supportGrandCraftEssenceMlbRequired,
          grandBondCeMode: supportGrandBondCeMode,
          supportGrandMode: supportScoreGrandMode,
          supportStarMapScoreMin,
          supportGrandStarMapScoreMin: supportScoreGrandMode
            ? supportGrandStarMapScoreMin
            : null,
          supportServantLevelMin,
          supportNoblePhantasmLevelMin,
          supportSkillLevelMins,
          supportAppendSkillLevelMins,
          releaseOcr: supportReleaseOcr,
        })
      );
      setSupportResult(result);
      pushHistory({
        label: "助战识别",
        summary:
          result.supports.length > 0
            ? `${result.supports.length} 行 · OCR ${result.diagnostics.fragmentCount} 片段`
            : "未匹配到助战行",
        ok: result.supports.length > 0,
        elapsedMs: debugTiming.latest("识别助战"),
      });
      const diag = result.diagnostics;
      const scoreFilter = result.scoreFilter;
      const cvInfo =
        diag.cvFingerprint || diag.cvFile
          ? ` · CV ${diag.cvFingerprint || "unknown"} split:${
              diag.supportSkillContourSplit ? "on" : "off"
            }`
          : "";
      log(
        `识别到 ${result.supports.length} 行助战 | OCR ${diag.fragmentCount} 片段` +
          ` · 名称候选 ${diag.nameCandidates.length}` +
          ` · 宝具候选 ${diag.npCandidates.length}` +
          cvInfo
      );
      if (
        scoreFilter &&
        (scoreFilter.starMapScoreMin != null ||
          (scoreFilter.grandMode && scoreFilter.grandStarMapScoreMin != null))
      ) {
        log(
          `分值筛选：星图 ≥ ${scoreFilter.starMapScoreMin ?? "任意"}` +
            (scoreFilter.grandMode
              ? ` · 冠位星图 ≥ ${scoreFilter.grandStarMapScoreMin ?? "任意"}`
              : "")
        );
      }
      const levelFilter = result.levelFilter;
      if (
        levelFilter &&
        (levelFilter.servantLevelMin != null ||
          levelFilter.noblePhantasmLevelMin != null ||
          (levelFilter.skillLevelMins ?? []).some((min) => min != null) ||
          (levelFilter.appendSkillLevelMins ?? []).some((min) => min != null))
      ) {
        log(
          `等级筛选：从者 ≥ ${levelFilter.servantLevelMin ?? "任意"}` +
            ` · 宝具 ≥ ${levelFilter.noblePhantasmLevelMin ?? "任意"}` +
            ` · 持有技能 ${supportLevelList(levelFilter.skillLevelMins)}` +
            ` · 追加技能 ${supportLevelList(levelFilter.appendSkillLevelMins)}`
        );
      }
      // Surface the Grand craft-essence icon probe — info level on a hit
      // so it lines up with the runner's user-facing operation log,
      // muted-gray otherwise. `null`/`undefined` means the active
      // probe result is unavailable, so we
      // skip the line instead of pretending we know. Include the
      // per-anchor scores so a partly-Grand list ("row 1 是冠位, row
      // 2 不是") is obvious from the log alone — the aggregate flag
      // alone reads as "everything matched" on those frames.
      const grandScores = diag.grandIconAnchorScores ?? [];
      const grandThreshold = 0.80;
      const formatGrandScores = () =>
        grandScores.length === 0
          ? ""
          : ` [${grandScores
              .map((s, idx) => {
                if (s == null) return `#${idx + 1}=n/a`;
                const tick = s >= grandThreshold ? "✓" : "✗";
                return `#${idx + 1}=${s.toFixed(2)}${tick}`;
              })
              .join(", ")}]`;
      if (diag.isGrandSectionVisible === true) {
        log(
          `识别到冠位从者：助战编队确认按钮 ${
            (diag.confirmButtonAnchors ?? []).length
          } 个，其中至少一行命中冠位礼装图标${formatGrandScores()}`
        );
      } else if (diag.isGrandSectionVisible === false) {
        log(
          `未识别到冠位从者（${
            (diag.confirmButtonAnchors ?? []).length
          } 个助战编队确认按钮均未命中冠位礼装图标）${formatGrandScores()}`
        );
      }
      if (diag.nameOnlyFallback) {
        // Surface the degraded path immediately instead of waiting for
        // the user to expand the diagnostics panel — when this fires
        // the rows are real but their CE / NP cross-check was skipped.
        const why =
          diag.nameOnlyReason === "noNpExpected"
            ? "目标宝具没有可用的 CN OCR 名称映射"
            : diag.nameOnlyReason === "noNpAboveThreshold"
              ? "OCR 未找到匹配的宝具文本（mooncell 译名与游戏内不一致）"
              : "回退到仅按名称识别";
        log(`仅按名称识别（已跳过宝具核对）: ${why}`, "warn");
      }
      if (result.supports.length === 0) {
        log("未匹配到助战行 — 检查截图是否为助战选择画面", "warn");
        // When OCR ran but nothing matched, dump the closest 5 fragments
        // by best-NP-score so the user can immediately see what OCR
        // actually read in the NP region. Replaces the "lower the
        // threshold and re-run" round-trip.
        const frags = (diag.fragments ?? [])
          .filter((f) => f.text.trim().length > 0)
          .sort((a, b) => b.bestNpScore - a.bestNpScore)
          .slice(0, 5);
        for (const f of frags) {
          log(
            `  片段 '${f.text}' | 名称分 ${f.nameScore.toFixed(2)}` +
              ` | 宝具最佳 ${f.bestNpScore.toFixed(2)}` +
              (f.bestNpName ? ` (vs '${f.bestNpName}')` : "")
          );
        }
      } else {
        for (const s of result.supports) {
          const cePart = s.ce
            ? ` | 礼装 ${s.ce.score.toFixed(2)}/${s.ce.threshold.toFixed(2)} ${s.ce.passed ? "✓" : "✗"}`
            : "";
          const ceArtworkPart = supportCeArtworkChecksText(s.ce?.artworkChecks);
          const grandArtworkPart = (s.grandCes ?? [])
            .map((ce, index) => {
              const text = supportCeArtworkChecksText(ce.artworkChecks);
              return text ? `冠${index + 1} ${text}` : "";
            })
            .filter(Boolean)
            .join(" | ");
          const npPart = s.npText
            ? ` | 宝具='${s.npText}' (${s.npScore.toFixed(2)})`
            : ` | 宝具(未核对)`;
          const npLevelPart =
            s.npLevel != null ? ` | 宝具等级 ${s.npLevel}` : "";
          const servantLevelPart =
            s.servantLevel != null ? ` | 从者等级 ${s.servantLevel}` : "";
          const scorePart = s.starMapScore != null
            ? ` | 星图 ${s.starMapScore}${s.grandStarMapScore != null ? `/${s.grandStarMapScore}` : ""}`
            : "";
          const scoreFilterPart =
            s.scoreFilterPassed == null
              ? ""
              : s.scoreFilterPassed
                ? " | 分值筛选 ✓"
                : ` | 分值筛选 ✗ ${s.scoreFilterReason ?? "未达标"}`;
          const levelFilterPart =
            s.levelFilterPassed == null
              ? ""
              : s.levelFilterPassed
                ? " | 等级筛选 ✓"
                : ` | 等级筛选 ✗ ${s.levelFilterReason ?? "未达标"}`;
          const skillLevels =
            s.skillPanel === "append"
              ? supportLevelList(s.appendSkillLevels)
              : supportLevelList(s.skillLevels);
          const skillPart = s.skillPanel
            ? ` | ${supportPanelLabel(s.skillPanel)} ${skillLevels}`
            : "";
          const skillDiag = supportSkillDiagnosticsText(s.skillLevelDiagnostics);
          const skillDiagPart = skillDiag ? ` | 技能诊断 ${skillDiag}` : "";
          const scoreAnchorPart = s.scoreAnchor
            ? ` | 确认锚点 (${s.scoreAnchor.x.toFixed(3)}, ${s.scoreAnchor.y.toFixed(3)})`
            : " | 确认锚点未识别";
          const iconCheckPart = [
            ...(s.ce?.iconChecks ?? []),
            ...(s.grandCes ?? []).flatMap((ce) => ce.iconChecks ?? []),
          ];
          const iconCheckText = supportCeIconChecksText(iconCheckPart);
          log(
            `  行 y=${s.rowRegion.y.toFixed(3)} | 名称='${s.nameText}' (${s.nameScore.toFixed(2)})` +
              npPart +
              scorePart +
              scoreFilterPart +
              levelFilterPart +
              npLevelPart +
              servantLevelPart +
              skillPart +
              skillDiagPart +
              scoreAnchorPart +
              cePart +
              (ceArtworkPart ? ` | 礼装variants ${ceArtworkPart}` : "") +
              (grandArtworkPart ? ` | 冠位variants ${grandArtworkPart}` : "") +
              (iconCheckText ? ` | 图标 ${iconCheckText}` : "")
          );
        }
      }
    } catch (err) {
      log(`debug_find_supports 失败: ${err}`, "error");
    } finally {
      setFindingSupports(false);
    }
  }, [
    capture,
    supportServantId,
    supportServantVariantKey,
    selectedSupportServant,
    supportCraftEssenceId,
    supportGrandCraftEssenceIds,
    supportCraftEssenceMlbRequired,
    supportGrandCraftEssenceMlbRequired,
    supportGrandBondCeMode,
    supportScoreGrandMode,
    supportStarMapScoreMin,
    supportGrandStarMapScoreMin,
    supportServantLevelMin,
    supportNoblePhantasmLevelMin,
    supportSkillLevelMins,
    supportAppendSkillLevelMins,
    supportReleaseOcr,
    supportMetadata,
    displayServantName,
    log,
    pushHistory,
  ]);

  const handleClearLogs = useCallback(() => setLogs([]), []);

  const handleReloadSidecar = useCallback(async () => {
    setReloading(true);
    log("重启 sidecar 并重新加载模板/配置…");
    try {
      await debugTiming.run("重启 CV/重载配置", () => invoke("debug_reload_sidecar"));
      resetStream();
      setDynamicNpGaugeDebug(false);
      log("sidecar 已重启，模板、cv.json 与 CV 代码已重新读取");
      await loadConfig();
      await loadTemplateList();
    } catch (err) {
      log(`重新加载失败: ${err}`, "error");
    } finally {
      setReloading(false);
    }
  }, [log, loadConfig, loadTemplateList, resetStream, setDynamicNpGaugeDebug]);

  const canvasState: DebugCanvasState = useMemo(
    () => ({
      imageSrc,
      probes,
      commandCards,
      npGaugeSlots,
      battleScene,
      attackButton,
      enhancementServantResult,
      supportResult,
      coordinates,
      showDigitRecognitionRegions,
      visibleCoordGroups: Array.from(visibleCoordGroups),
    }),
    [
      imageSrc,
      probes,
      commandCards,
      npGaugeSlots,
      battleScene,
      attackButton,
      enhancementServantResult,
      supportResult,
      coordinates,
      showDigitRecognitionRegions,
      visibleCoordGroups,
    ]
  );
  const { popoutOpen, openPopout: handleOpenPopout } =
    useDebugCanvasPopout(canvasState, log);

  return (
    <Flex direction="column" className="debug-page">
      <Flex
        align="center"
        justify="between"
        gap="3"
        className="debug-header"
      >
        <Flex align="center" gap="3">
          <Button type="button" variant="ghost" color="gray" onClick={onBack}>
            <ChevronLeftIcon width={16} height={16} />
            <Text size="2">返回</Text>
          </Button>
          <Text size="4" weight="bold">
            CV 调试
          </Text>
          {timingEnabled && timingTotal > 0 && (
            <Text size="1" color="gray" className="debug-timing-header">
              本次合计 {timingTotal} ms
            </Text>
          )}
        </Flex>
        <Flex align="center" gap="2" wrap="wrap">
          <Flex align="center" gap="1" className="debug-view-switch">
            <Button
              type="button"
              size="2"
              variant={debugView === "canvas" ? "solid" : "soft"}
              color={debugView === "canvas" ? undefined : "gray"}
              onClick={() => setDebugView("canvas")}
              title="全屏查看截图与识别标注"
            >
              <Text size="1">调试画面</Text>
            </Button>
            <Button
              type="button"
              size="2"
              variant={debugView === "tools" ? "solid" : "soft"}
              color={debugView === "tools" ? undefined : "gray"}
              onClick={() => setDebugView("tools")}
              title="识别选项、结果与日志"
            >
              <Text size="1">工具</Text>
            </Button>
            <Button
              type="button"
              size="2"
              variant={debugView === "flow" ? "solid" : "soft"}
              color={debugView === "flow" ? undefined : "gray"}
              onClick={() => setDebugView("flow")}
              title="记录强化任务整个流程的动作与工具耗时"
            >
              <Text size="1">流程测试</Text>
            </Button>
          </Flex>
          <Button
            type="button"
            size="2"
            variant="surface"
            color="gray"
            disabled={reloading}
            onClick={handleReloadSidecar}
            title="重启 sidecar，并重新加载 CV 代码、cv.json 和模板"
          >
            <ReloadIcon width={14} height={14} />
            <Text size="1">{reloading ? "重启中…" : "重启 CV/重载配置"}</Text>
          </Button>
        </Flex>
      </Flex>

      <Flex
        className={`debug-body${debugView === "canvas" ? " debug-body-canvas" : ""}${
          debugView === "flow" ? " debug-body-flow" : ""
        }`}
        gap="4"
      >
        {debugView === "flow" && <FlowTracePanel />}
        <Flex
          direction="column"
          className={`debug-canvas-col${debugView === "tools" ? " debug-canvas-col-tools" : ""}`}
          gap="2"
        >
          <Flex gap="2" align="center" wrap="wrap" className="debug-toolbar">
            <Button
              type="button"
              size="3"
              disabled={capturing || dynamicCapture}
              onClick={handleCapture}
            >
              {capturing ? "截取中…" : "截取画面"}
            </Button>

            <Button
              type="button"
              size="1"
              variant="surface"
              onClick={handlePickImage}
              title="从磁盘载入一张截图，所有 CV 工具都会使用它"
            >
              载入截图
            </Button>

            <Button
              type="button"
              size="1"
              variant={streamStatus?.connected ? "solid" : "soft"}
              color={streamStatus?.connected ? "green" : "gray"}
              disabled={connectingStream || disconnectingStream}
              onClick={
                streamStatus?.connected
                  ? handleDisconnectStream
                  : handleConnectStream
              }
            >
              {connectingStream
                ? "连接中…"
                : disconnectingStream
                  ? "断开中…"
                  : streamStatus?.connected
                    ? "断开 scrcpy"
                    : "连接 scrcpy"}
            </Button>

            <Button
              type="button"
              size="1"
              variant={dynamicCapture ? "solid" : "soft"}
              color={dynamicCapture ? "amber" : "gray"}
              disabled={connectingStream || disconnectingStream}
              onClick={handleToggleDynamicCapture}
            >
              {dynamicCapture ? "停止动态画面" : "动态读取画面"}
            </Button>

            {dynamicCapture && (
              <Button
                type="button"
                size="1"
                variant="surface"
                onClick={handleToggleDynamicCapturePaused}
              >
                {dynamicCapturePaused ? "继续" : "暂停"}
              </Button>
            )}

            <Button
              type="button"
              size="1"
              variant="surface"
              onClick={handleOpenPopout}
              title="把画面 + 标注弹到独立窗口，可拖到副屏全屏查看"
            >
              <ExternalLinkIcon width={12} height={12} />
              <Text size="1">{popoutOpen ? "聚焦画面窗口" : "弹出画面"}</Text>
            </Button>

            <Flex align="center" gap="1">
              <Text size="1" color="gray">
                画面
              </Text>
              <Select.Root
                value={selectedScreen || EMPTY_DEBUG_SELECT_VALUE}
                onValueChange={(value) => setSelectedScreen(value)}
                disabled={screenNames.length === 0}
              >
                <Select.Trigger className="debug-select-trigger" aria-label="画面" />
                <Select.Content>
                  {screenNames.length === 0 && (
                    <Select.Item value={EMPTY_DEBUG_SELECT_VALUE} disabled>
                      —
                    </Select.Item>
                  )}
                  {screenNames.map((s) => (
                    <Select.Item key={s} value={s}>
                      {s}
                    </Select.Item>
                  ))}
                </Select.Content>
              </Select.Root>
            </Flex>

            <Flex align="center" gap="1">
              <Text size="1" color="gray">
                元素
              </Text>
              <Select.Root
                value={selectedElement || EMPTY_DEBUG_SELECT_VALUE}
                onValueChange={(value) => setSelectedElement(value)}
                disabled={elementNames.length === 0}
              >
                <Select.Trigger className="debug-select-trigger" aria-label="元素" />
                <Select.Content>
                  {elementNames.length === 0 && (
                    <Select.Item value={EMPTY_DEBUG_SELECT_VALUE} disabled>
                      —
                    </Select.Item>
                  )}
                  {elementNames.map((e) => (
                    <Select.Item key={e} value={e}>
                      {e}
                    </Select.Item>
                  ))}
                </Select.Content>
              </Select.Root>
            </Flex>

            <Button
              type="button"
              disabled={
                probing || !capture || !selectedScreen || !selectedElement
              }
              onClick={handleProbeByName}
            >
              {probing ? "查找中…" : "查找元素"}
            </Button>

            <Button
              type="button"
              color="red"
              disabled={
                probes.length === 0 &&
                commandCards.length === 0 &&
                npGaugeSlots.length === 0 &&
                supportResult === null &&
                enhancementServantResult === null &&
                bondLevelUpResult === null &&
                battleScene === null &&
                attackButton === null &&
                skillSlots === null
              }
              onClick={handleClearOverlays}
            >
              清除标注
            </Button>
            <DebugHelpButton
              title="调试工具栏"
              help={DEBUG_SECTION_HELP.toolbar}
              className="debug-toolbar-help"
            />
          </Flex>

          {debugView === "canvas" && (
            <>
              <DebugCanvas {...canvasState} className="debug-canvas-embedded" />
              <Box className="debug-coord-bar">
                <Flex gap="2" align="center" wrap="wrap">
                  <Text size="1" color="gray">
                    坐标叠层（勾选任意分组即开启）
                  </Text>
                  <label
                    className="debug-coord-toggle"
                    title="标记当前回合数与三个宝具槽的百位、十位、个位取值区域"
                  >
                    <Checkbox
                      checked={showDigitRecognitionRegions}
                      onCheckedChange={(checked) =>
                        setShowDigitRecognitionRegions(checked === true)
                      }
                    />
                    <Text size="1">数字取值位置</Text>
                  </label>
                  {(coordinates?.groups.length ?? 0) === 0 ? (
                    <Text size="1" color="gray">
                      暂无坐标分组
                    </Text>
                  ) : (
                    coordinates?.groups.map((group) => (
                      <label key={group.id} className="debug-coord-toggle">
                        <Checkbox
                          checked={visibleCoordGroups.has(group.id)}
                          onCheckedChange={(checked) => {
                            setVisibleCoordGroups((prev) => {
                              const next = new Set(prev);
                              if (checked === true) next.add(group.id);
                              else next.delete(group.id);
                              return next;
                            });
                          }}
                        />
                        <Text size="1">{group.label}</Text>
                      </label>
                    ))
                  )}
                  <DebugHelpButton
                    title="坐标叠层"
                    help={DEBUG_SECTION_HELP.coordOverlay}
                  />
                </Flex>
              </Box>
            </>
          )}

          <DebugSection title="原始模板探针" help={DEBUG_SECTION_HELP.rawTemplateProbe}>
            <Flex gap="2" align="center" wrap="wrap" className="debug-toolbar">
              <Button
                type="button"
                size="1"
                variant="surface"
                className="debug-template-key-button"
                onClick={() => setTemplatePickerOpen(true)}
                title="点击从列表中选择模板 key"
              >
                {rawTemplateInput.trim() || "选择模板 key"}
              </Button>
              <Flex align="center" gap="1">
                <Text size="1" color="gray">
                  阈值
                </Text>
                <TextField.Root
                  className="debug-threshold-field"
                  type="number"
                  min={0}
                  max={1}
                  step={0.05}
                  value={threshold}
                  onChange={(e) =>
                    setThreshold(
                      Math.max(0, Math.min(1, Number(e.target.value) || 0))
                    )
                  }
                />
              </Flex>
              <Button
                type="button"
                size="1"
                disabled={probing || !capture || !rawTemplateInput.trim()}
                onClick={handleProbeRaw}
              >
                {probing ? "查找中…" : "查找"}
              </Button>
              <Button
                type="button"
                size="1"
                variant="surface"
                disabled={!rawTemplateInput.trim()}
                title="查看该模板 key 对应的原始 PNG"
                onClick={() => setPreviewTemplateKey(rawTemplateInput.trim())}
              >
                预览
              </Button>
            </Flex>
          </DebugSection>

          <DebugSection title="指令卡识别" help={DEBUG_SECTION_HELP.commandCardsInput}>
            <Flex gap="2" align="center" wrap="wrap" className="debug-toolbar">
              <Flex align="center" gap="1" wrap="wrap" className="debug-servant-choice-list">
                {selectedCardServantIds.length === 0 ? (
                  <Text size="1" color="gray">
                    {commandCardConditions.length > 0
                      ? "条件中的从者会自动加入候选"
                      : "未选择候选从者，可留空只定位卡槽"}
                  </Text>
                ) : (
                  selectedCardServantIds.map((id) => (
                    <Button
                      key={`card-servant-${id}`}
                      type="button"
                      size="1"
                      variant="soft"
                      color="gray"
                      onClick={() => handleRemoveCardServant(id)}
                      title="点击移除"
                    >
                      {displayServantName(id)}
                    </Button>
                  ))
                )}
              </Flex>
              <Button
                type="button"
                size="1"
                variant="surface"
                onClick={() => setServantPickerTarget("card")}
              >
                添加从者
              </Button>
              <Button
                type="button"
                size="1"
                variant="surface"
                disabled={availableServantIds.length === 0}
                onClick={handleUseAllAvailableIds}
                title={`填入全部 ${availableServantIds.length} 个有素材的从者 id`}
              >
                全选 ({availableServantIds.length})
              </Button>
              <Button
                type="button"
                size="1"
                disabled={findingCards || !capture}
                onClick={handleFindCommandCards}
              >
                {findingCards ? "识别中…" : "识别指令卡"}
              </Button>
            </Flex>
            <CommandCodeChecks
              catalog={commandCodeCatalog}
              onRetryCatalog={() => setCatalogRetry((retry) => retry + 1)}
              screen={commandCardScreen}
              conditions={commandCardConditions}
              checks={commandCardChecks}
              draftServantId={checkServantId}
              servantName={displayServantName}
              onPickServant={() => setServantPickerTarget("commandCode")}
              onAdd={(condition) => {
                clearCommandCardResults();
                setCommandCardConditions((conditions) => [...conditions, condition]);
              }}
              onRemove={(index) => {
                clearCommandCardResults();
                setCommandCardConditions((conditions) => conditions.filter((_, i) => i !== index));
              }}
            />
          </DebugSection>

          <DebugSection title="宝具调试" help={DEBUG_SECTION_HELP.npDebugInput}>
            <Flex gap="2" align="center" wrap="wrap" className="debug-toolbar">
              <Button
                type="button"
                size="1"
                disabled={debuggingNpGauges || dynamicNpGaugeDebug || !capture}
                onClick={handleDebugNpGauges}
              >
                {debuggingNpGauges ? "读取中…" : "读取宝具识别"}
              </Button>
              <Button
                type="button"
                size="1"
                variant={dynamicNpGaugeDebug ? "solid" : "soft"}
                color={dynamicNpGaugeDebug ? "amber" : "gray"}
                disabled={connectingStream || disconnectingStream}
                onClick={handleToggleDynamicNpGaugeDebug}
              >
                {dynamicNpGaugeDebug ? "停止动态检测" : "动态检测宝具"}
              </Button>
            </Flex>
          </DebugSection>

          <DebugSection
            title="技能位识别"
            help={DEBUG_SECTION_HELP.skillSlotsResult}
            timing={timingEnabled ? debugTiming.latest("技能位识别") : undefined}
            badge={
              skillSlots
                ? `${skillSlots.slots.filter((slot) => slot.present).length}/9`
                : undefined
            }
          >
            <Box className="debug-match-list">
              {!skillSlots && (
                <Text size="1" color="gray">
                  暂无识别结果
                </Text>
              )}
              {skillSlots && (
                <>
                  {skillSlots.slots.map((slot) => (
                    <Box
                      key={`skill-slot-${slot.index}`}
                      className={`debug-match-entry ${slot.present ? "found" : "missed"}`}
                    >
                      <Flex justify="between" align="center">
                        <Text size="2" weight="medium">
                          技能位 {slot.index + 1}
                        </Text>
                        <Text size="1" color={slot.present ? "green" : "red"}>
                          {slot.present ? "存在" : "空位"}
                        </Text>
                      </Flex>
                      <Text size="1" color="gray">
                        白边占比 {slot.score.toFixed(2)}
                        {slot.region
                          ? ` · 区域 (${slot.region.x.toFixed(3)}, ${slot.region.y.toFixed(3)}, ${slot.region.w.toFixed(3)}, ${slot.region.h.toFixed(3)})`
                          : ""}
                      </Text>
                    </Box>
                  ))}
                  <Text size="1" color="gray">
                    阈值 {skillSlots.threshold.toFixed(0)} · 判定占比{" "}
                    {skillSlots.minFraction.toFixed(2)} · 扫描 9 个技能位
                  </Text>
                </>
              )}
            </Box>
          </DebugSection>

          <DebugSection
            title="技能冷却识别"
            help={DEBUG_SECTION_HELP.skillCooldownsResult}
            timing={
              timingEnabled ? debugTiming.latest("技能冷却识别") : undefined
            }
            badge={
              skillCooldowns
                ? `${skillCooldowns.slots.filter((slot) => slot.cooling).length}/${skillCooldowns.slots.length}`
                : undefined
            }
          >
            <Box className="debug-match-list">
              {!skillCooldowns && (
                <Text size="1" color="gray">
                  暂无识别结果
                </Text>
              )}
              {skillCooldowns && (
                <>
                  {skillCooldowns.slots.map((slot) => (
                    <Box
                      key={`skill-cooldown-${slot.index}`}
                      className={`debug-match-entry ${slot.cooling ? "found" : "missed"}`}
                    >
                      <Flex justify="between" align="center">
                        <Text size="2" weight="medium">
                          {skillCooldowns.section === "equipment"
                            ? "礼装技能"
                            : "技能位"}{" "}
                          {slot.index + 1}
                        </Text>
                        <Text size="1" color={slot.cooling ? "green" : "gray"}>
                          {slot.cooling ? "冷却中" : "就绪/无数字"}
                        </Text>
                      </Flex>
                      <Text size="1" color="gray">
                        OCR：{slot.text || "（空）"} ·{" "}
                        {slot.elapsedMs.toFixed(0)}ms
                      </Text>
                      <Text size="1" color="gray">
                        区域 ({slot.region.x.toFixed(3)}, {slot.region.y.toFixed(3)},{" "}
                        {slot.region.w.toFixed(3)}, {slot.region.h.toFixed(3)})
                      </Text>
                    </Box>
                  ))}
                  <Text size="1" color="gray">
                    耗时 {skillCooldowns.elapsedMs.toFixed(0)}ms · 模式{" "}
                    {skillCooldowns.mode === "rec" ? "纯识别" : "检测+识别"} ·
                    剩余确认 {skillCooldowns.requireLabel ? "开" : "关"} ·
                    偏移 dx {skillCooldowns.cornerDx} · dy{" "}
                    {skillCooldowns.cornerDy} · 尺寸 {skillCooldowns.cornerW}×
                    {skillCooldowns.cornerH} · 放大 {skillCooldowns.scale} ·
                    置信度 {skillCooldowns.minConfidence}
                  </Text>
                </>
              )}
            </Box>
          </DebugSection>

          <DebugSection
            title="强化从者头像识别"
            help={DEBUG_SECTION_HELP.enhancementServantInput}
            badge={
              enhancementServantResult
                ? `#${enhancementServantResult.servantId}`
                : undefined
            }
          >
            <Flex gap="2" align="center" wrap="wrap" className="debug-toolbar">
              <Button
                type="button"
                size="1"
                variant="surface"
                onClick={() => setServantPickerTarget("enhancement")}
              >
                {selectedEnhancementServant
                  ? displayServantName(selectedEnhancementServant.id)
                  : "选择从者"}
              </Button>
              <TextField.Root
                className="debug-threshold-field"
                type="number"
                step="0.01"
                min="0"
                max="1"
                value={enhancementServantThreshold}
                onChange={(e) => setEnhancementServantThreshold(e.target.value)}
                title="强化从者头像匹配阈值"
              />
              <label className="debug-coord-toggle">
                <Checkbox
                  checked={enhancementTwoExp}
                  onCheckedChange={(checked) => {
                    const on = checked === true;
                    setEnhancementTwoExp(on);
                    if (on) setEnhancementUpperFace(false);
                  }}
                />
                <Text size="1">2EXP（左下角裁剪）</Text>
              </label>
              <label className="debug-coord-toggle">
                <Checkbox
                  checked={enhancementUpperFace}
                  onCheckedChange={(checked) => {
                    const on = checked === true;
                    setEnhancementUpperFace(on);
                    if (on) setEnhancementTwoExp(false);
                  }}
                />
                <Text size="1">上半脸（满级遮罩）</Text>
              </label>
              <label className="debug-coord-toggle">
                <Checkbox
                  checked={enhancementUseLiveFrame}
                  onCheckedChange={(checked) =>
                    setEnhancementUseLiveFrame(checked === true)
                  }
                />
                <Text size="1">使用实时帧</Text>
              </label>
              <Button
                type="button"
                size="1"
                disabled={
                  findingEnhancementServant ||
                  (!capture && !enhancementUseLiveFrame) ||
                  enhancementServantId === null
                }
                onClick={handleFindEnhancementServant}
              >
                {findingEnhancementServant ? "识别中…" : "识别强化从者"}
              </Button>
              <Text size="2" color="gray">
                与国服队列一致：国服列表区域、按截图缩放模板、直接搜索阈值可调。
              </Text>
            </Flex>
          </DebugSection>

          <DebugSection
            title="战斗场景识别"
            help={DEBUG_SECTION_HELP.battleSceneInput}
            badge={
              battleScene && battleScene.scene !== null && battleScene.total !== null
                ? `${battleScene.scene}/${battleScene.total}`
                : battleScene
                  ? "未识别"
                  : undefined
            }
          >
            <Flex gap="2" align="center" wrap="wrap" className="debug-toolbar">
              <Text size="2" color="gray">
                读取右上角 BATTLE m/n，用于挑选第 m 组指令配置。
              </Text>
              <Button
                type="button"
                size="1"
                disabled={readingBattleScene || !capture}
                onClick={handleReadBattleScene}
              >
                {readingBattleScene ? "识别中…" : "识别战斗场景"}
              </Button>
            </Flex>
          </DebugSection>

          <DebugSection
            title="牵绊升级识别"
            help={DEBUG_SECTION_HELP.bondLevelInput}
            badge={
              bondLevelUpResult
                ? bondLevelUpResult.ok
                  ? `Lv.${bondLevelUpResult.bondLevelAfter ?? "?"}`
                  : "未识别"
                : undefined
            }
          >
            <Flex gap="2" align="center" wrap="wrap" className="debug-toolbar">
              <Text size="2" color="gray">
                调用生产逻辑 `read_bond_level_up`，使用配置 anchor、多尺度数字模板和从者币 OCR 行。
              </Text>
              <Button
                type="button"
                size="1"
                disabled={readingBondLevelUp || !capture}
                onClick={handleReadBondLevelUp}
              >
                {readingBondLevelUp ? "识别中…" : "识别牵绊升级"}
              </Button>
            </Flex>
          </DebugSection>

          <DebugSection
            title="攻击按钮识别"
            help={DEBUG_SECTION_HELP.attackButtonInput}
            badge={
              attackButton
                ? `${(attackButton.score * 100).toFixed(0)}% ${attackButton.found ? "✓" : "✗"}`
                : undefined
            }
          >
            <Flex gap="2" align="center" wrap="wrap" className="debug-toolbar">
              <Text size="2" color="gray">
                复用 `cv.json` 的 `Battle.variants.main.elements.attack_button` 探针，确认战斗回合开始时是否能命中攻击按钮。
              </Text>
              <Button
                type="button"
                size="1"
                disabled={findingAttackButton || !capture}
                onClick={handleFindAttackButton}
              >
                {findingAttackButton ? "识别中…" : "识别攻击按钮"}
              </Button>
            </Flex>
          </DebugSection>

          <DebugSection
            title="技能位识别"
            help={DEBUG_SECTION_HELP.skillSlotsInput}
            badge={
              skillSlots
                ? `${skillSlots.slots.filter((slot) => slot.present).length}/9`
                : undefined
            }
          >
            <Flex gap="2" align="center" wrap="wrap" className="debug-toolbar">
              <Flex align="center" gap="1">
                <Text size="1" color="gray">
                  白框阈值
                </Text>
                <TextField.Root
                  className="debug-threshold-field"
                  type="number"
                  min={0}
                  max={255}
                  step={5}
                  value={skillSlotThreshold}
                  onChange={(event) =>
                    setSkillSlotThreshold(
                      Math.max(0, Math.min(255, Number(event.target.value) || 0))
                    )
                  }
                />
              </Flex>
              <Flex align="center" gap="1">
                <Text size="1" color="gray">
                  判定占比
                </Text>
                <TextField.Root
                  className="debug-threshold-field"
                  type="number"
                  min={0}
                  max={1}
                  step={0.05}
                  value={skillSlotMinFraction}
                  onChange={(event) =>
                    setSkillSlotMinFraction(
                      Math.max(0, Math.min(1, Number(event.target.value) || 0))
                    )
                  }
                />
              </Flex>
              <Button
                type="button"
                size="1"
                disabled={findingSkillSlots || !capture}
                onClick={handleFindSkillSlots}
              >
                {findingSkillSlots ? "识别中…" : "识别技能位"}
              </Button>
            </Flex>
          </DebugSection>

          <DebugSection
            title="技能冷却识别"
            help={DEBUG_SECTION_HELP.skillCooldownsInput}
            badge={
              skillCooldowns
                ? `${skillCooldowns.slots.filter((slot) => slot.cooling).length}/${skillCooldowns.slots.length}`
                : undefined
            }
          >
            <Flex gap="2" align="center" wrap="wrap" className="debug-toolbar">
              <Select.Root
                value={cooldownSection}
                onValueChange={(value) =>
                  setCooldownSection(value as "servant" | "equipment")
                }
              >
                <Select.Trigger aria-label="冷却识别目标" />
                <Select.Content>
                  <Select.Item value="servant">从者技能</Select.Item>
                  <Select.Item value="equipment">御主礼装技能</Select.Item>
                </Select.Content>
              </Select.Root>
              <label className="debug-coord-toggle" title="只有同时识别到「剩余/残り」文字才判冷却">
                <Checkbox
                  checked={requireCooldownLabel}
                  onCheckedChange={(checked) =>
                    setRequireCooldownLabel(checked === true)
                  }
                />
                <Text size="1">需要剩余确认</Text>
              </label>
              <Select.Root
                value={cooldownMode}
                onValueChange={(value) =>
                  setCooldownMode(value as "det" | "rec")
                }
              >
                <Select.Trigger aria-label="冷却识别模式" />
                <Select.Content>
                  <Select.Item value="det">检测+识别（慢）</Select.Item>
                  <Select.Item value="rec">纯识别（快）</Select.Item>
                </Select.Content>
              </Select.Root>
              {[
                ["dx", cooldownCornerDx, setCooldownCornerDx, -0.1, 0.1],
                ["dy", cooldownCornerDy, setCooldownCornerDy, 0, 0.15],
                ["w", cooldownCornerW, setCooldownCornerW, 0.01, 0.1],
                ["h", cooldownCornerH, setCooldownCornerH, 0.01, 0.1],
              ].map(([label, value, setter, min, max]) => (
                <Flex align="center" gap="1" key={`cooldown-${label}`}>
                  <Text size="1" color="gray">
                    {label as string}
                  </Text>
                  <TextField.Root
                    className="debug-threshold-field"
                    type="number"
                    min={min as number}
                    max={max as number}
                    step={0.002}
                    value={value as number}
                    onChange={(event) =>
                      (setter as (next: number) => void)(
                        Math.max(
                          min as number,
                          Math.min(max as number, Number(event.target.value) || 0)
                        )
                      )
                    }
                  />
                </Flex>
              ))}
              <Flex align="center" gap="1">
                <Text size="1" color="gray">
                  放大
                </Text>
                <TextField.Root
                  className="debug-threshold-field"
                  type="number"
                  min={1}
                  max={6}
                  step={0.5}
                  value={cooldownScale}
                  onChange={(event) =>
                    setCooldownScale(
                      Math.max(1, Math.min(6, Number(event.target.value) || 3))
                    )
                  }
                />
              </Flex>
              <Flex align="center" gap="1">
                <Text size="1" color="gray">
                  置信度
                </Text>
                <TextField.Root
                  className="debug-threshold-field"
                  type="number"
                  min={0}
                  max={1}
                  step={0.05}
                  value={cooldownMinConfidence}
                  onChange={(event) =>
                    setCooldownMinConfidence(
                      Math.max(0, Math.min(1, Number(event.target.value) || 0))
                    )
                  }
                />
              </Flex>
              <Button
                type="button"
                size="1"
                disabled={findingSkillCooldowns || !capture}
                onClick={handleFindSkillCooldowns}
              >
                {findingSkillCooldowns ? "识别中…" : "识别冷却"}
              </Button>
            </Flex>
          </DebugSection>

          <DebugSection
            title="助战识别"
            help={DEBUG_SECTION_HELP.supportInput}
            badge={
              supportMetadata
                ? `${supportMetadata.name} · ${supportMetadata.npNames.length} 宝具`
                : undefined
            }
          >
            <Flex gap="2" align="center" wrap="wrap" className="debug-toolbar">
              <Flex align="center" gap="1">
                <Text size="1" color="gray">
                  队伍配置
                </Text>
                <Select.Root
                  value={
                    supportTeamProjectId !== null &&
                    projects.some(
                      (project) => project.id === supportTeamProjectId
                    )
                      ? supportTeamProjectId
                      : EMPTY_DEBUG_SELECT_VALUE
                  }
                  onValueChange={handleSelectSupportTeam}
                >
                  <Select.Trigger
                    className="debug-select-trigger"
                    aria-label="助战队伍配置"
                  />
                  <Select.Content>
                    <Select.Item value={EMPTY_DEBUG_SELECT_VALUE}>
                      不套用
                    </Select.Item>
                    {projects.map((project) => (
                      <Select.Item key={project.id} value={project.id}>
                        {project.name || project.id}
                      </Select.Item>
                    ))}
                  </Select.Content>
                </Select.Root>
              </Flex>
              <Button
                type="button"
                size="1"
                variant="surface"
                onClick={() => setServantPickerTarget("support")}
              >
                {selectedSupportServant
                  ? selectedSupportServant.name_cn_server?.trim() ||
                    selectedSupportServant.name_cn
                  : "选择助战从者"}
              </Button>
              <Button
                type="button"
                size="1"
                variant="surface"
                onClick={() => setSupportSettingsOpen(true)}
                title="星图分、冠位模式、礼装与 OCR 设置"
              >
                设置
              </Button>
              <label
                className="debug-coord-toggle"
                title="默认关闭以保持 OCR 进程热启动；开启后每次识别结束释放 OCR 进程，下次识别需要重新加载模型。"
              >
                <Checkbox
                  checked={supportReleaseOcr}
                  onCheckedChange={(checked) =>
                    setSupportReleaseOcr(checked === true)
                  }
                />
                <Text size="1">识别后释放 OCR</Text>
              </label>
              <Text size="1" color="gray">
                {supportSettingsSummary}
              </Text>
              <Button
                type="button"
                size="1"
                disabled={
                  findingSupports || !capture || supportServantId === null
                }
                onClick={handleFindSupports}
              >
                {findingSupports ? "识别中…" : "识别助战"}
              </Button>
            </Flex>
          </DebugSection>


          <Box className="debug-log-container">
            <Flex justify="between" align="center" style={{ marginBottom: 6 }}>
              <Text size="1" color="gray" className="debug-side-label">
                调试日志
              </Text>
              <Button
                type="button"
                size="1"
                variant="surface"
                color="gray"
                disabled={logs.length === 0}
                onClick={handleClearLogs}
              >
                清空
              </Button>
            </Flex>
            <Box className="debug-log">
              {logs.length === 0 && (
                <Text size="1" color="gray">
                  暂无日志
                </Text>
              )}
              {logs.map((entry, i) => (
                <div
                  key={i}
                  className={`debug-log-entry debug-log-${entry.level}`}
                >
                  <span className="debug-log-time">{entry.time}</span>
                  <span className="debug-log-msg">{entry.message}</span>
                </div>
              ))}
              <div ref={logEndRef} />
            </Box>
          </Box>
        </Flex>

        <DebugRecognitionResults
          source={source}
          templates={templates}
          state={canvasState}
          supportMetadata={supportMetadata}
          bondLevelUpResult={bondLevelUpResult}
          history={history}
          onClearHistory={clearHistory}
        />
      </Flex>
      {supportSettingsOpen && (
        <SupportSettingsDialog
          open={supportSettingsOpen}
          project={supportSettingsProject}
          servant={selectedSupportServant ?? null}
          portraitSrc={
            selectedSupportServant
              ? supportPortraitMap[selectedSupportServant.variantKey] ?? null
              : null
          }
          slotNumber={1}
          craftEssenceGroups={supportCraftEssenceGroups}
          onCraftEssenceOpen={(index, grandMode) => {
            if (grandMode) {
              setCraftEssencePickerTarget(index as 0 | 1 | 2);
            } else {
              setCraftEssencePickerTarget("single");
            }
            setCraftEssencePickerOpen(true);
          }}
          onOpenChange={setSupportSettingsOpen}
          onConfirm={handleSupportSettingsConfirm}
        />
      )}
      <TemplateKeyPickerDialog
        open={templatePickerOpen}
        onOpenChange={setTemplatePickerOpen}
        templates={templateThumbnails}
        selectedKey={rawTemplateInput.trim() || null}
        onSelect={(key) => {
          setRawTemplateInput(key);
          log(`选择模板 key: ${key}`);
        }}
      />
      <TemplatePreviewDialog
        templateKey={previewTemplateKey}
        onOpenChange={(open) => {
          if (!open) setPreviewTemplateKey(null);
        }}
      />
      <ServantSelectDialog
        open={servantPickerTarget !== null}
        onOpenChange={(open) => {
          if (!open) setServantPickerTarget(null);
        }}
        onSelect={handleSelectDebugServant}
        servants={availableServants}
        disabledIds={
          servantPickerTarget === "card" ? selectedCardServantIds : undefined
        }
      />
      <CraftEssenceSelectDialog
        open={craftEssencePickerOpen}
        onOpenChange={(open) => {
          setCraftEssencePickerOpen(open);
          if (!open) setCraftEssencePickerTarget(null);
        }}
        onSelect={(ce) => {
          if (craftEssencePickerTarget === "single") {
            setSupportCraftEssenceId(ce.id);
          } else if (craftEssencePickerTarget != null) {
            setSupportGrandCraftEssenceIds((prev) => {
              const next = [...prev] as [number | null, number | null, number | null];
              next[craftEssencePickerTarget] = ce.id;
              return next;
            });
          }
          setSupportResult(null);
        }}
        craftEssences={craftEssences}
        grandBondOnly={craftEssencePickerTarget === 1}
        servantId={supportServantId}
        owner={selectedSupportServant}
        mlbRequired={
          craftEssencePickerTarget === "single"
            ? supportCraftEssenceMlbRequired
            : craftEssencePickerTarget != null
              ? supportGrandCraftEssenceMlbRequired[craftEssencePickerTarget]
              : true
        }
        onMlbRequiredChange={
          craftEssencePickerTarget === "single"
            ? setSupportCraftEssenceMlbRequired
            : craftEssencePickerTarget != null
              ? (required) =>
                  setSupportGrandCraftEssenceMlbRequired((prev) => {
                    const next = [...prev] as [boolean, boolean, boolean];
                    next[craftEssencePickerTarget] = required;
                    return next;
                  })
              : undefined
        }
        grandBondCeMode={supportGrandBondCeMode}
        onGrandBondCeModeChange={
          craftEssencePickerTarget === 1 ? setSupportGrandBondCeMode : undefined
        }
      />
    </Flex>
  );
}
