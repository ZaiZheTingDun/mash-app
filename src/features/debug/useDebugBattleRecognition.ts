import { useCallback, useEffect, useRef, useState } from "react";
import type { Dispatch, SetStateAction } from "react";
import { invoke } from "../../tauri";
import { debugTiming } from "./debugTiming";
import { BATTLE_SCENE_FAIL_HINTS, debugPercent, npCardStatus, npGaugeStatus } from "./debugPageHelpers";
import type {
  AttackButtonResultDto,
  BattleSceneResultDto,
  BondLevelUpReadResultDto,
  DebugCaptureResult,
  DebugHistoryEntry,
  DebugLog,
  DebugSkillCooldownsResultDto,
  DebugSkillSlotsResultDto,
  NoblePhantasmMatchDto,
  ProbeResult,
} from "./debugTypes";

export function useDebugBattleRecognition(
  capture: DebugCaptureResult | null,
  log: DebugLog,
  pushHistory: (entry: Omit<DebugHistoryEntry, "id" | "timestamp">) => void,
  setProbes: Dispatch<SetStateAction<ProbeResult[]>>,
) {
  const [npGaugeSlots, setNpGaugeSlots] = useState<NoblePhantasmMatchDto[]>([]);
  const [debuggingNpGauges, setDebuggingNpGauges] = useState(false);
  const [recognizingDigitRegions, setRecognizingDigitRegions] = useState(false);
  const [dynamicNpGaugeDebug, setDynamicNpGaugeDebug] = useState(false);
  const [battleScene, setBattleScene] =
    useState<BattleSceneResultDto | null>(null);
  const [readingBattleScene, setReadingBattleScene] = useState(false);
  const [bondLevelUpResult, setBondLevelUpResult] =
    useState<BondLevelUpReadResultDto | null>(null);
  const [readingBondLevelUp, setReadingBondLevelUp] = useState(false);
  const [attackButton, setAttackButton] =
    useState<AttackButtonResultDto | null>(null);
  const [findingAttackButton, setFindingAttackButton] = useState(false);
  const [skillSlots, setSkillSlots] = useState<DebugSkillSlotsResultDto | null>(
    null
  );
  const [findingSkillSlots, setFindingSkillSlots] = useState(false);
  const [skillSlotThreshold, setSkillSlotThreshold] = useState(185);
  const [skillSlotMinFraction, setSkillSlotMinFraction] = useState(0.95);
  const [skillCooldowns, setSkillCooldowns] =
    useState<DebugSkillCooldownsResultDto | null>(null);
  const [findingSkillCooldowns, setFindingSkillCooldowns] = useState(false);
  const [cooldownCornerDx, setCooldownCornerDx] = useState(0.012);
  const [cooldownCornerDy, setCooldownCornerDy] = useState(0.009);
  const [cooldownCornerW, setCooldownCornerW] = useState(0.015);
  const [cooldownCornerH, setCooldownCornerH] = useState(0.04);
  const [cooldownScale, setCooldownScale] = useState(1);
  const [cooldownMinConfidence, setCooldownMinConfidence] = useState(0.6);
  const [cooldownSection, setCooldownSection] = useState<"servant" | "equipment">(
    "servant"
  );
  const [requireCooldownLabel, setRequireCooldownLabel] = useState(true);
  const [cooldownMode, setCooldownMode] = useState<"det" | "rec">("det");
  const npGaugePollingInFlight = useRef(false);

  const readNpGauges = useCallback(
    async (options: { logResult: boolean; live: boolean }) => {
      const slots = await debugTiming.run(
        options.live ? "动态宝具检测" : "读取宝具识别",
        () =>
          invoke<NoblePhantasmMatchDto[]>(
            options.live
              ? "debug_read_noble_phantasm_gauges_live"
              : "debug_read_noble_phantasm_gauges"
          ),
        options.live ? { replace: true } : undefined
      );
      setNpGaugeSlots(slots);
      if (options.logResult) {
        const cardReadyCount = slots.filter((s) => s.cardReady === true).length;
        const gaugeReadyCount = slots.filter((s) => s.npGlowReady === true).length;
        const turnCount = slots[0]?.turnCountModelLabel ?? "未识别";
        const summary = slots
          .map(
            (s) =>
              `NP${s.slot + 1}:卡:${npCardStatus(s)} 条:${npGaugeStatus(s)}(${
                s.npGlowScore != null ? ` 端帽:${s.npGlowScore.toFixed(3)}` : ""
              }${s.gaugeDigitCount != null ? ` digit:${s.gaugeDigitCount}位` : ""}${
                s.gaugeHundredsVisible != null
                  ? ` 百位:${s.gaugeHundredsVisible ? "有" : "无"}`
                  : ""
              }${
                s.cardReady != null ? ` edge:${(s.edgeFrac * 100).toFixed(2)}%` : ""
              } 模型:${s.gaugeDigitModelLabels?.join("/") ?? "未识别"})`
          )
          .join("  ");
        const label = options.live ? "动态宝具识别" : "宝具识别";
        const ctcSummary = slots[0]?.turnSequenceValue != null
          ? ` · CNN-CTC 回合 ${slots[0].turnSequenceValue || "未识别"}；${slots.map((slot) =>
              `NP${slot.slot + 1}=${slot.gaugeSequenceValue || "未识别"}(${(slot.gaugeSequenceConfidence ?? 0).toFixed(3)}${slot.gaugeSequenceAccepted ? "" : " 拒绝"})`
            ).join("；")}`
          : "";
        log(`${label}: 回合 ${turnCount} · 卡 ${cardReadyCount}/${slots.length} · 条 ${gaugeReadyCount}/${slots.length} | ${summary}${ctcSummary}`);
        pushHistory({
          label,
          summary: `回合 ${turnCount} · 卡 ${cardReadyCount}/${slots.length} · 条 ${gaugeReadyCount}/${slots.length}`,
          ok: cardReadyCount + gaugeReadyCount > 0,
          elapsedMs: debugTiming.latest(label),
        });
      }
      return slots;
    },
    [log, pushHistory]
  );

  const handleRecognizeDigitRegions = useCallback(async () => {
    if (!capture) return;
    setRecognizingDigitRegions(true);
    try {
      const slots = await readNpGauges({ logResult: false, live: false });
      const turnCount = slots[0]?.turnCountModelLabel ?? "未识别";
      const gauges = [...slots]
        .sort((left, right) => left.slot - right.slot)
        .map((slot) => {
          const digits = slot.gaugeDigitModelLabels ?? ["未识别", "未识别", "未识别"];
          return `NP${slot.slot + 1}[百=${digits[0] ?? "未识别"} 十=${digits[1] ?? "未识别"} 个=${digits[2] ?? "未识别"}]`;
        })
        .join("；");
      const ctcSummary = slots[0]?.turnSequenceValue != null
        ? `；CNN-CTC 回合=${slots[0].turnSequenceValue || "未识别"}；${slots.map((slot) =>
            `NP${slot.slot + 1}=${slot.gaugeSequenceValue || "未识别"}(${(slot.gaugeSequenceConfidence ?? 0).toFixed(3)}${slot.gaugeSequenceAccepted ? "" : " 拒绝"})`
          ).join("；")}`
        : "";
      log(`数字识别：回合=${turnCount}${gauges ? `；${gauges}` : ""}${ctcSummary}`);
    } catch (err) {
      log(`数字识别失败: ${err}`, "error");
    } finally {
      setRecognizingDigitRegions(false);
    }
  }, [capture, log, readNpGauges]);

  const handleDebugNpGauges = useCallback(async () => {
    if (!capture) return;
    setDebuggingNpGauges(true);
    log("调用 debug_read_noble_phantasm_gauges");
    try {
      await readNpGauges({ logResult: true, live: false });
    } catch (err) {
      log(`debug_read_noble_phantasm_gauges 失败: ${err}`, "error");
    } finally {
      setDebuggingNpGauges(false);
    }
  }, [capture, log, readNpGauges]);

  const handleToggleDynamicNpGaugeDebug = useCallback(() => {
    setDynamicNpGaugeDebug((enabled) => {
      const next = !enabled;
      log(
        next
          ? "动态宝具识别已开启，每 1 秒连续采样"
          : "动态宝具识别已停止"
      );
      return next;
    });
  }, [log]);

  useEffect(() => {
    if (!dynamicNpGaugeDebug) return;

    let cancelled = false;
    const poll = async () => {
      if (npGaugePollingInFlight.current) return;
      npGaugePollingInFlight.current = true;
      try {
        await readNpGauges({ logResult: true, live: true });
      } catch (err) {
        if (!cancelled) {
          log(`动态宝具识别失败: ${err}`, "error");
          setDynamicNpGaugeDebug(false);
        }
      } finally {
        npGaugePollingInFlight.current = false;
      }
    };

    poll();
    const intervalId = window.setInterval(poll, 200);
    return () => {
      cancelled = true;
      window.clearInterval(intervalId);
    };
  }, [dynamicNpGaugeDebug, log, readNpGauges]);

  const handleReadBattleScene = useCallback(async () => {
    if (!capture) return;
    setReadingBattleScene(true);
    log("调用 debug_read_battle_scene");
    try {
      const result = await debugTiming.run("战斗场景识别", () =>
        invoke<BattleSceneResultDto>("debug_read_battle_scene")
      );
      setBattleScene(result);
      const anchor = `锚点 ${(result.anchorScore * 100).toFixed(1)}% (阈值 ${(
        result.labelThreshold * 100
      ).toFixed(0)}%)`;
      const digits =
        result.kept.length > 0
          ? `命中数字 [${result.kept
              .map((d) => `${d.value}@${(d.score * 100).toFixed(0)}%`)
              .join(", ")}]`
          : `数字 0 个 (阈值 ${(result.digitThreshold * 100).toFixed(0)}%)`;
      const trimNote =
        result.trimmedLeft + result.trimmedRight > 0
          ? ` | 已剔除 ${result.trimmedLeft + result.trimmedRight} 个噪声数字`
          : "";
      pushHistory({
        label: "战斗场景识别",
        summary:
          result.scene !== null && result.total !== null
            ? `${result.scene}/${result.total} · ${anchor}`
            : `未识别（${BATTLE_SCENE_FAIL_HINTS[result.failReason ?? "unknown"] ?? result.failReason ?? "unknown"}）`,
        ok: result.scene !== null && result.total !== null,
      });
      if (result.scene !== null && result.total !== null) {
        log(
          `战斗场景: ${result.scene}/${result.total} → 第 ${result.scene} 组指令 | ${anchor} | ${digits}${trimNote}`
        );
      } else {
        const reason = result.failReason ?? "unknown";
        const hint = BATTLE_SCENE_FAIL_HINTS[reason] ?? reason;
        log(
          `战斗场景: 未识别 (${hint}) | ${anchor} | ${digits}`,
          "warn"
        );
        if (result.missingDigitTemplates.length > 0) {
          log(
            `缺失数字模板: ${result.missingDigitTemplates.join(", ")}`,
            "warn"
          );
        }
      }
    } catch (err) {
      log(`debug_read_battle_scene 失败: ${err}`, "error");
    } finally {
      setReadingBattleScene(false);
    }
  }, [capture, log, pushHistory]);

  const handleReadBondLevelUp = useCallback(async () => {
    if (!capture) return;
    setReadingBondLevelUp(true);
    log("调用 debug_read_bond_level_up");
    try {
      const result = await debugTiming.run("牵绊升级识别", () =>
        invoke<BondLevelUpReadResultDto>("debug_read_bond_level_up")
      );
      setBondLevelUpResult(result);
      pushHistory({
        label: "牵绊升级识别",
        summary: result.ok
          ? `Lv.${result.bondLevelAfter ?? "?"} · ${result.servantNameMatched ?? result.servantName ?? "未知从者"}`
          : `未识别（${result.reason ?? "unknown"}）`,
        ok: result.ok,
      });
      const confidence = result.confidence;
      const scoreText = [
        `anchor ${debugPercent(confidence?.anchor)}`,
        `level ${debugPercent(confidence?.bondLevelAfter)}`,
        `ocr ${debugPercent(confidence?.servantOcr)}`,
      ].join(" · ");
      if (result.ok) {
        log(
          `牵绊升级: Lv.${result.bondLevelAfter ?? "?"} · ${
            result.servantNameMatched ?? result.servantName ?? "未知从者"
          } | ${scoreText}`
        );
      } else {
        log(
          `牵绊升级: 未识别 (${result.reason ?? "unknown"}) | ${scoreText}`,
          "warn"
        );
      }
    } catch (err) {
      log(`debug_read_bond_level_up 失败: ${err}`, "error");
    } finally {
      setReadingBondLevelUp(false);
    }
  }, [capture, log, pushHistory]);

  const handleFindAttackButton = useCallback(async () => {
    if (!capture) return;
    setFindingAttackButton(true);
    log("调用 debug_find_attack_button");
    try {
      const result = await debugTiming.run("攻击按钮识别", () =>
        invoke<AttackButtonResultDto>("debug_find_attack_button")
      );
      setAttackButton(result);
      const scorePct = (result.score * 100).toFixed(1);
      const thresholdPct = (result.threshold * 100).toFixed(0);
      pushHistory({
        label: "攻击按钮识别",
        summary: `${result.found ? "命中" : "未命中"} · ${scorePct}% / 阈值 ${thresholdPct}%`,
        ok: result.found,
      });
      if (result.found) {
        log(
          `攻击按钮: ✓ ${scorePct}% / ${thresholdPct}% | 中心 (${result.matchX.toFixed(3)}, ${result.matchY.toFixed(3)}) | 点击 (${result.tapPoint.x.toFixed(3)}, ${result.tapPoint.y.toFixed(3)})`
        );
      } else {
        log(
          `攻击按钮: ✗ ${scorePct}% < ${thresholdPct}% | 模板 ${result.template}`,
          "warn"
        );
      }
    } catch (err) {
      log(`debug_find_attack_button 失败: ${err}`, "error");
    } finally {
      setFindingAttackButton(false);
    }
  }, [capture, log, pushHistory]);

  const handleFindSkillSlots = useCallback(async () => {
    if (!capture) return;
    setFindingSkillSlots(true);
    log(
      `调用 debug_find_skill_slots (threshold=${skillSlotThreshold}, minFraction=${skillSlotMinFraction})`
    );
    try {
      const result = await debugTiming.run("技能位识别", () =>
        invoke<DebugSkillSlotsResultDto>("debug_find_skill_slots", {
          threshold: Number(skillSlotThreshold),
          minFraction: Number(skillSlotMinFraction),
        })
      );
      setSkillSlots(result);
      const found = result.slots.filter((slot) => slot.present).length;
      setProbes((previous) => [
        ...previous.filter((probe) => !probe.label.startsWith("技能位")),
        ...result.slots
          .filter((slot) => slot.present && slot.region)
          .map((slot) => {
            const region = slot.region!;
            return {
              label: `技能位 ${slot.index + 1}`,
              threshold: result.threshold,
              match: {
                found: true,
                x: region.x + region.w / 2,
                y: region.y + region.h / 2,
                score: slot.score,
                region,
              },
              timestamp: new Date().toLocaleTimeString(),
            };
          }),
      ]);
      pushHistory({
        label: "技能位识别",
        summary: `${found}/9`,
        ok: found === 9,
      });
      log(`技能位: ${found}/9 存在 · 判定占比 ${result.minFraction.toFixed(2)}`);
    } catch (err) {
      log(`debug_find_skill_slots 失败: ${err}`, "error");
    } finally {
      setFindingSkillSlots(false);
    }
  }, [capture, log, pushHistory, setProbes, skillSlotThreshold, skillSlotMinFraction]);

  const handleFindSkillCooldowns = useCallback(async () => {
    if (!capture) return;
    setFindingSkillCooldowns(true);
    log(
      `调用 debug_find_skill_cooldowns (${cooldownSection}/${cooldownMode}, dx=${cooldownCornerDx}, dy=${cooldownCornerDy}, w=${cooldownCornerW}, h=${cooldownCornerH}, scale=${cooldownScale}, minConf=${cooldownMinConfidence})`
    );
    try {
      const result = await debugTiming.run("技能冷却识别", () =>
        invoke<DebugSkillCooldownsResultDto>("debug_find_skill_cooldowns", {
          section: cooldownSection,
          mode: cooldownMode,
          cornerDx: Number(cooldownCornerDx),
          cornerDy: Number(cooldownCornerDy),
          cornerW: Number(cooldownCornerW),
          cornerH: Number(cooldownCornerH),
          scale: Number(cooldownScale),
          minConfidence: Number(cooldownMinConfidence),
          requireLabel: requireCooldownLabel,
        })
      );
      setSkillCooldowns(result);
      const cooling = result.slots.filter((slot) => slot.cooling).length;
      setProbes((previous) => [
        ...previous.filter((probe) => !probe.label.includes("冷却位")),
        ...result.slots.map((slot) => ({
          label: `${cooldownSection === "equipment" ? "礼装冷却位" : "冷却位"} ${slot.index + 1}`,
          threshold: result.minConfidence,
          match: {
            found: true,
            x: slot.region.x + slot.region.w / 2,
            y: slot.region.y + slot.region.h / 2,
            score: slot.cooling ? 1 : 0,
            region: slot.region,
          },
          timestamp: new Date().toLocaleTimeString(),
        })),
      ]);
      pushHistory({
        label: "技能冷却识别",
        summary: `${cooling}/${result.slots.length} 冷却 · ${result.elapsedMs.toFixed(0)}ms`,
        ok: true,
      });
      const labelHits = result.slots.filter((slot) => slot.labelMatched).length;
      log(
        `技能冷却: ${cooling}/${result.slots.length} · ${result.elapsedMs.toFixed(
          0
        )}ms · 剩余命中 ${labelHits} · ${result.slots
          .map((slot) => slot.text || "—")
          .join(" | ")}`
      );
    } catch (err) {
      log(`debug_find_skill_cooldowns 失败: ${err}`, "error");
    } finally {
      setFindingSkillCooldowns(false);
    }
  }, [
    capture,
    log,
    pushHistory,
    setProbes,
    cooldownCornerDx,
    cooldownCornerDy,
    cooldownCornerW,
    cooldownCornerH,
    cooldownScale,
    cooldownMinConfidence,
    cooldownSection,
    cooldownMode,
    requireCooldownLabel,
  ]);

  const clearBattleResults = useCallback(() => {
    setNpGaugeSlots([]);
    setBattleScene(null);
    setAttackButton(null);
    setSkillSlots(null);
    setSkillCooldowns(null);
  }, []);

  return {
    npGaugeSlots, battleScene, attackButton, bondLevelUpResult,
    debuggingNpGauges, dynamicNpGaugeDebug, recognizingDigitRegions, readingBattleScene,
    readingBondLevelUp, findingAttackButton,
    handleRecognizeDigitRegions, handleDebugNpGauges, handleToggleDynamicNpGaugeDebug,
    handleReadBattleScene, handleReadBondLevelUp, handleFindAttackButton,
    clearBattleResults, setBondLevelUpResult, setDynamicNpGaugeDebug,
    skillSlots, skillCooldowns, findingSkillSlots, findingSkillCooldowns,
    skillSlotThreshold, setSkillSlotThreshold, skillSlotMinFraction, setSkillSlotMinFraction,
    cooldownCornerDx, setCooldownCornerDx, cooldownCornerDy, setCooldownCornerDy,
    cooldownCornerW, setCooldownCornerW, cooldownCornerH, setCooldownCornerH,
    cooldownScale, setCooldownScale, cooldownMinConfidence, setCooldownMinConfidence,
    cooldownSection, setCooldownSection, requireCooldownLabel, setRequireCooldownLabel,
    cooldownMode, setCooldownMode, handleFindSkillSlots, handleFindSkillCooldowns,
  };
}
