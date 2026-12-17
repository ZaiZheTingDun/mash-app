import { Box, Button, Flex, Text } from "@radix-ui/themes";
import type { DebugCanvasState } from "./DebugCanvas";
import { DebugSection } from "./DebugSection";
import { DebugSupportResults } from "./DebugSupportResults";
import { DEBUG_SECTION_HELP } from "./debugSectionHelp";
import { debugTiming, useDebugTimingSnapshot } from "./debugTiming";
import { debugPercent, npCardStatus, npGaugeStatus } from "./debugPageHelpers";
import type {
  BondLevelUpReadResultDto,
  DebugHistoryEntry,
  NoblePhantasmMatchDto,
  ServantMetadataDto,
} from "./debugTypes";
import type { useDebugCapture } from "./useDebugCapture";
import type { useDebugTemplateProbes } from "./useDebugTemplateProbes";

interface DebugRecognitionResultsProps {
  source: Pick<ReturnType<typeof useDebugCapture>, "capture" | "liveFrame" | "streamStatus" | "dynamicCapturePaused">;
  templates: Pick<ReturnType<typeof useDebugTemplateProbes>, "selectedScreen" | "selectedElement" | "selectedElementSpec">;
  state: DebugCanvasState;
  supportMetadata: ServantMetadataDto | null;
  bondLevelUpResult: BondLevelUpReadResultDto | null;
  history: DebugHistoryEntry[];
  onClearHistory: () => void;
}

function npAnyReady(slot: NoblePhantasmMatchDto) {
  return slot.cardReady === true || slot.npGlowReady === true;
}

function npAllUnknown(slot: NoblePhantasmMatchDto) {
  return slot.cardReady == null && slot.npGlowReady == null;
}

export function DebugRecognitionResults({
  source, templates, state, supportMetadata, bondLevelUpResult, history, onClearHistory,
}: DebugRecognitionResultsProps) {
  const { capture, liveFrame, streamStatus, dynamicCapturePaused } = source;
  const { selectedScreen, selectedElement, selectedElementSpec } = templates;
  const { commandCards, npGaugeSlots, attackButton, enhancementServantResult, supportResult } = state;
  const { entries: timingEntries, total: timingTotal } = useDebugTimingSnapshot();
  const timingEnabled = debugTiming.enabled;

  return (
    <Flex direction="column" className="debug-side" gap="3">
      <Box>
        <Text size="1" color="gray" className="debug-side-label">
          识别画面
        </Text>
        <Box className="debug-screen-badge">
          <Text size="3" weight="bold">
            {capture?.screen ?? liveFrame?.screen ?? "—"}
          </Text>
          {capture && (
            <Text size="1" color="gray">
              score {capture.score.toFixed(3)}
            </Text>
          )}
          {capture?.screenSize && (
            <Text size="1" color="gray">
              设备 {capture.screenSize.w} × {capture.screenSize.h}
            </Text>
          )}
          {liveFrame && (
            <Text size="1" color="gray">
              scrcpy {liveFrame.width} × {liveFrame.height}
              {dynamicCapturePaused ? " · 已暂停" : ""}
            </Text>
          )}
          {streamStatus?.connected && !liveFrame && streamStatus.screenSize && (
            <Text size="1" color="gray">
              scrcpy {streamStatus.screenSize.w} × {streamStatus.screenSize.h}
            </Text>
          )}
        </Box>
      </Box>

      {timingEnabled && (
        <DebugSection title="识别耗时" badge={`${timingEntries.length} 项`}>
          <Flex justify="between" align="center" gap="2">
            <Text size="1" color="gray">
              单位毫秒，含 IPC 与 CV 处理
            </Text>
            <Button
              type="button"
              size="1"
              variant="surface"
              color="gray"
              disabled={timingEntries.length === 0}
              onClick={() => debugTiming.clear()}
            >
              清空
            </Button>
          </Flex>
          <Box className="debug-timing-list">
            {timingEntries.length === 0 ? (
              <Text size="1" color="gray">
                暂无记录
              </Text>
            ) : (
              <>
                {timingEntries.map((entry, index) => (
                  <Flex
                    key={`${entry.label}-${index}`}
                    justify="between"
                    gap="3"
                    className="debug-timing-row"
                  >
                    <Text size="1" color="gray">
                      {entry.label}
                    </Text>
                    <Text size="1" className="debug-timing-value">
                      {entry.ms} ms
                    </Text>
                  </Flex>
                ))}
                <Flex
                  justify="between"
                  gap="3"
                  className="debug-timing-total"
                >
                  <Text size="1" weight="medium">
                    合计
                  </Text>
                  <Text size="1" weight="medium">
                    {timingTotal} ms
                  </Text>
                </Flex>
              </>
            )}
          </Box>
        </DebugSection>
      )}

      {selectedElementSpec && (
        <DebugSection title="当前元素配置" help={DEBUG_SECTION_HELP.selectedElementConfig}>
          <Box className="debug-screen-badge">
            <Text size="2" weight="medium">
              {selectedScreen}.{selectedElement}
            </Text>
            <Text size="1" color="gray">
              模板:{" "}
              {selectedElementSpec.templates?.join(", ") ??
                selectedElementSpec.template ??
                "(未配置)"}
            </Text>
            {selectedElementSpec.region && (
              <Text size="1" color="gray">
                区域:{" "}
                {`(${selectedElementSpec.region.x.toFixed(2)}, ${selectedElementSpec.region.y.toFixed(2)}, ${selectedElementSpec.region.w.toFixed(2)}, ${selectedElementSpec.region.h.toFixed(2)})`}
              </Text>
            )}
            {selectedElementSpec.threshold !== undefined && (
              <Text size="1" color="gray">
                阈值: {selectedElementSpec.threshold}
              </Text>
            )}
          </Box>
        </DebugSection>
      )}

      <DebugSection
        title="指令卡识别"
        help={DEBUG_SECTION_HELP.commandCardsResult}
        timing={timingEnabled ? debugTiming.latest("识别指令卡") : undefined}
        badge={commandCards.length || undefined}
      >
        <Box className="debug-match-list">
          {commandCards.length === 0 && (
            <Text size="1" color="gray">
              暂无识别结果
            </Text>
          )}
          {commandCards.map((c) => (
            <Box
              key={`card-row-${c.slot}`}
              className={`debug-match-entry ${c.servantId !== undefined ? "found" : "missed"}`}
            >
              <Flex justify="between" align="center">
                <Text size="2" weight="medium">
                  C{c.slot + 1}
                  {c.suit ? ` · ${c.suit.toUpperCase()}` : " · ?"}
                </Text>
                <Text size="1" color="gray">
                  {c.iconScore !== undefined
                    ? `icon ${c.iconScore.toFixed(3)}`
                    : "无图标"}
                </Text>
              </Flex>
              {c.servantId !== undefined ? (
                <Text size="1" color="green">
                  从者 {c.servantId} · 进阶 {c.ascension ?? "?"} · face{" "}
                  {(c.faceScore ?? 0).toFixed(3)}
                </Text>
              ) : (
                <Text size="1" color="gray">
                  未识别从者
                </Text>
              )}
              <Text size="1" color="gray">
                中心 ({c.x.toFixed(3)}, {c.y.toFixed(3)})
                {c.critChance !== undefined
                  ? ` · 暴击 ${c.critChance}%`
                  : ""}
              </Text>
              {c.critDigitReads && c.critDigitReads.length > 0 && (
                <Text size="1" color="gray">
                  暴击位{" "}
                  {c.critDigitReads
                    .map((r) => {
                      const glyph =
                        r.digit !== null && r.digit !== undefined
                          ? String(r.digit)
                          : "-";
                      const score = r.score.toFixed(2);
                      return r.kept
                        ? `${glyph}@${score}`
                        : `(${glyph}@${score})`;
                    })
                    .join(" · ")}
                </Text>
              )}
            </Box>
          ))}
        </Box>
      </DebugSection>

      <DebugSection
        title="宝具调试"
        help={DEBUG_SECTION_HELP.npDebugResult}
        timing={timingEnabled ? debugTiming.latest("读取宝具识别") : undefined}
        badge={
          npGaugeSlots.length > 0
            ? `卡 ${npGaugeSlots.filter((s) => s.cardReady === true).length}/${npGaugeSlots.length} · 条 ${npGaugeSlots.filter((s) => s.npGlowReady === true).length}/${npGaugeSlots.length}`
            : undefined
        }
      >
        <Box className="debug-match-list">
          {npGaugeSlots.length === 0 && (
            <Text size="1" color="gray">
              暂无调试结果
            </Text>
          )}
          {npGaugeSlots[0]?.turnCountModelLabel && (
            <Text size="1" color="gray">
              模型当前回合：{npGaugeSlots[0].turnCountModelLabel}
            </Text>
          )}
          {npGaugeSlots[0]?.turnSequenceValue != null && (
            <Text size="1" color="gray">
              CNN-CTC 当前回合：{npGaugeSlots[0].turnSequenceValue || "未识别"}
              {npGaugeSlots[0].turnSequenceAccepted ? "" : "（置信度不足）"}
            </Text>
          )}
          {npGaugeSlots.map((s) => (
            <Box
              key={`np-row-${s.slot}`}
              className={`debug-match-entry ${
                npAllUnknown(s) ? "missed" : npAnyReady(s) ? "found" : ""
              }`}
            >
              <Flex justify="between" align="center">
                <Text size="2" weight="medium">
                  NP{s.slot + 1}
                </Text>
                <Text
                  size="1"
                  color={npAllUnknown(s) ? "gray" : npAnyReady(s) ? "green" : "amber"}
                >
                  卡 {npCardStatus(s)} · 条 {npGaugeStatus(s)}
                </Text>
              </Flex>
              <Text size="1" color="gray">
                {s.cardReady != null
                  ? `宝具卡 ${s.cardReady ? "ready" : "not ready"} · edge ${(s.edgeFrac * 100).toFixed(2)}%`
                  : "宝具卡 unknown"}
                {s.npGlowScore != null
                  ? ` · 宝具条端帽 ${s.npGlowScore.toFixed(3)}${
                      s.npGlowReady ? " 亮" : ""
                    }`
                  : " · 宝具条端帽未识别"}
                {s.gaugeDigitCount != null ? ` · digit ${s.gaugeDigitCount}位` : ""}
                {s.gaugeHundredsVisible != null
                  ? ` · 百位${s.gaugeHundredsVisible ? "有" : "无"}`
                  : ""}
                {s.gaugeDigitModelLabels?.length === 3
                  ? ` · 模型 百/十/个 ${s.gaugeDigitModelLabels.join(" / ")}`
                  : ""}
                {s.gaugeSequenceValue != null
                  ? ` · CNN-CTC ${s.gaugeSequenceValue || "未识别"} (${(s.gaugeSequenceConfidence ?? 0).toFixed(3)}${s.gaugeSequenceAccepted ? "" : " 拒绝"})`
                  : ""}
              </Text>
            </Box>
          ))}
        </Box>
      </DebugSection>

      <DebugSection
        title="牵绊升级识别"
        help={DEBUG_SECTION_HELP.bondLevelResult}
        timing={timingEnabled ? debugTiming.latest("牵绊升级识别") : undefined}
        badge={
          bondLevelUpResult
            ? bondLevelUpResult.ok
              ? "ok"
              : bondLevelUpResult.reason || "failed"
            : undefined
        }
      >
        <Box className="debug-match-list">
          {!bondLevelUpResult && (
            <Text size="1" color="gray">
              暂无识别结果
            </Text>
          )}
          {bondLevelUpResult && (
            <Box
              className={`debug-match-entry ${bondLevelUpResult.ok ? "found" : "missed"}`}
            >
              <Flex justify="between" align="center">
                <Text size="2" weight="medium">
                  {bondLevelUpResult.ok ? "识别成功" : "识别失败"}
                </Text>
                <Text size="1" color={bondLevelUpResult.ok ? "green" : "red"}>
                  {bondLevelUpResult.ok
                    ? `Lv.${bondLevelUpResult.bondLevelAfter ?? "?"}`
                    : bondLevelUpResult.reason || "unknown"}
                </Text>
              </Flex>
              <Text size="1" color="gray">
                matched:{" "}
                {bondLevelUpResult.servantNameMatched ??
                  bondLevelUpResult.servantName ??
                  "—"}
                {bondLevelUpResult.servantMatchScore != null
                  ? ` (${debugPercent(bondLevelUpResult.servantMatchScore)})`
                  : ""}
              </Text>
              {bondLevelUpResult.servantName &&
                bondLevelUpResult.servantNameMatched &&
                bondLevelUpResult.servantName !==
                  bondLevelUpResult.servantNameMatched && (
                  <Text size="1" color="gray">
                    OCR raw: {bondLevelUpResult.servantName}
                  </Text>
                )}
              <Text size="1" color="gray">
                anchor {debugPercent(bondLevelUpResult.confidence?.anchor)} · 数字{" "}
                {debugPercent(bondLevelUpResult.confidence?.bondLevelAfter)} · OCR{" "}
                {debugPercent(bondLevelUpResult.confidence?.servantOcr)}
              </Text>
              {bondLevelUpResult.diagnostics !== undefined && (
                <Text size="1" color="gray">
                  diagnostics 已返回，可在 DevTools / Rust 日志中对照查看。
                </Text>
              )}
            </Box>
          )}
        </Box>
      </DebugSection>

      <DebugSection
        title="攻击按钮识别"
        help={DEBUG_SECTION_HELP.attackButtonResult}
        timing={timingEnabled ? debugTiming.latest("攻击按钮识别") : undefined}
        badge={
          attackButton
            ? `${(attackButton.score * 100).toFixed(0)}% ${attackButton.found ? "✓" : "✗"}`
            : undefined
        }
      >
        <Box className="debug-match-list">
          {!attackButton && (
            <Text size="1" color="gray">
              暂无识别结果
            </Text>
          )}
          {attackButton && (
            <Box
              className={`debug-match-entry ${attackButton.found ? "found" : "missed"}`}
            >
              <Flex justify="between" align="center">
                <Text size="2" weight="medium">
                  {attackButton.template}
                </Text>
                <Text
                  size="1"
                  color={attackButton.found ? "green" : "red"}
                >
                  {attackButton.found ? "命中" : "未命中"}
                </Text>
              </Flex>
              <Text size="1" color="gray">
                score {attackButton.score.toFixed(3)} · 阈值{" "}
                {attackButton.threshold.toFixed(2)}
              </Text>
              <Text size="1" color="gray">
                搜索区域 (
                {attackButton.region.x.toFixed(3)},{" "}
                {attackButton.region.y.toFixed(3)},{" "}
                {attackButton.region.w.toFixed(3)},{" "}
                {attackButton.region.h.toFixed(3)})
              </Text>
              {attackButton.found && (
                <Text size="1" color="gray">
                  命中中心 ({attackButton.matchX.toFixed(3)},{" "}
                  {attackButton.matchY.toFixed(3)})
                </Text>
              )}
              <Text size="1" color="gray">
                点击 ({attackButton.tapPoint.x.toFixed(3)},{" "}
                {attackButton.tapPoint.y.toFixed(3)})
              </Text>
            </Box>
          )}
        </Box>
      </DebugSection>

      <DebugSection
        title="强化从者头像识别"
        help={DEBUG_SECTION_HELP.enhancementServantResult}
        timing={timingEnabled ? debugTiming.latest("强化从者头像识别") : undefined}
        badge={
          enhancementServantResult
            ? `${enhancementServantResult.matches.filter((m) => m.found).length}/${enhancementServantResult.matches.length}`
            : undefined
        }
      >
        <Box className="debug-match-list">
          {!enhancementServantResult && (
            <Text size="1" color="gray">
              暂无识别结果
            </Text>
          )}
          {enhancementServantResult && (
            <Box className="debug-match-entry">
              <Text size="2" weight="medium">
                目标：#{enhancementServantResult.servantId}
              </Text>
              <Text size="1" color="gray">
                模板缩放: {enhancementServantResult.templateSize.w} ×{" "}
                {enhancementServantResult.templateSize.h}
              </Text>
              <Text size="1" color="gray">
                crop (
                {enhancementServantResult.templateCrop.x.toFixed(3)},{" "}
                {enhancementServantResult.templateCrop.y.toFixed(3)},{" "}
                {enhancementServantResult.templateCrop.w.toFixed(3)},{" "}
                {enhancementServantResult.templateCrop.h.toFixed(3)})
              </Text>
              <Text size="1" color="gray">
                搜索区域 (
                {enhancementServantResult.searchRegion.x.toFixed(3)},{" "}
                {enhancementServantResult.searchRegion.y.toFixed(3)},{" "}
                {enhancementServantResult.searchRegion.w.toFixed(3)},{" "}
                {enhancementServantResult.searchRegion.h.toFixed(3)})
              </Text>
              <Text size="1" color="gray">
                anchors {enhancementServantResult.anchors.length} · cells{" "}
                {enhancementServantResult.gridCells.length} · attempts{" "}
                {enhancementServantResult.diagnostics.attempts || 1}
                {enhancementServantResult.diagnostics.failReason
                  ? ` · ${enhancementServantResult.diagnostics.failReason}`
                  : ""}
              </Text>
              <Text size="1" color="gray">
                method {enhancementServantResult.diagnostics.matchMethod ?? "grid"}
                {enhancementServantResult.diagnostics.gridSkipped
                  ? "（国服已跳过网格，直接搜索头像）"
                  : enhancementServantResult.diagnostics.gridFailReason
                    ? `（网格失败：${enhancementServantResult.diagnostics.gridFailReason}）`
                    : ""}
                {" · "}直接搜索阈值{" "}
                {enhancementServantResult.diagnostics.directSearchThreshold?.toFixed(2) ??
                  "0.85"}
              </Text>
              {enhancementServantResult.diagnostics.timings && (
                <Text size="1" color="gray">
                  耗时：网格{" "}
                  {enhancementServantResult.diagnostics.timings.gridMs ?? 0} ms · 模板{" "}
                  {enhancementServantResult.diagnostics.timings.templateMs ?? 0} ms ·
                  匹配 {enhancementServantResult.diagnostics.timings.matchMs ?? 0} ms ·
                  直接搜索{" "}
                  {enhancementServantResult.diagnostics.timings.directSearchMs ?? 0} ms ·
                  合计 {enhancementServantResult.diagnostics.timings.totalMs ?? 0} ms
                </Text>
              )}
            </Box>
          )}
          {enhancementServantResult?.referenceAnchor && (
            <Box className="debug-match-entry found">
              <Text size="2" weight="medium">
                参考 anchor
              </Text>
              <Text size="1" color="gray">
                col {enhancementServantResult.referenceAnchor.col ?? "?"} ·
                edge{" "}
                {enhancementServantResult.referenceAnchor.edgeScore.toFixed(3)} ·
                gray{" "}
                {enhancementServantResult.referenceAnchor.grayScore.toFixed(3)}
              </Text>
            </Box>
          )}
          {enhancementServantResult?.matches
            .slice()
            .sort((a, b) => b.score - a.score)
            .map((m) => (
              <Box
                key={`enhancement-side-${m.row}-${m.col}-${m.template}`}
                className={`debug-match-entry ${m.found ? "found" : "missed"}`}
              >
                <Flex justify="between" align="center">
                  <Text size="2" weight="medium">
                    {m.template}
                  </Text>
                  <Text size="1" color={m.found ? "green" : "red"}>
                    {m.score.toFixed(3)}
                  </Text>
                </Flex>
                <Text size="1" color="gray">
                  r{m.row} c{m.col} · 阈值{" "}
                  {enhancementServantResult.threshold.toFixed(2)}
                  {m.elapsedMs != null ? ` · ${m.elapsedMs} ms` : ""}
                  {m.region
                    ? ` · center (${m.x.toFixed(3)}, ${m.y.toFixed(3)})`
                    : ""}
                </Text>
              </Box>
            ))}
        </Box>
      </DebugSection>

      <DebugSupportResults supportResult={supportResult} supportMetadata={supportMetadata} />

      <DebugSection
        title="匹配历史"
        help={DEBUG_SECTION_HELP.matchHistory}
        badge={history.length || undefined}
        defaultOpen
      >
        <Flex justify="between" align="center" mb="2">
          <Text size="1" color="gray">
            最近 {history.length} 条（最多保留 60 条）
          </Text>
          <Button
            type="button"
            size="1"
            variant="surface"
            color="gray"
            disabled={history.length === 0}
            onClick={onClearHistory}
          >
            清空历史
          </Button>
        </Flex>
        <Box className="debug-match-list">
          {history.length === 0 && (
            <Text size="1" color="gray">
              暂无记录：模板查找、指令卡、宝具、助战、战斗场景、攻击按钮、强化从者识别都会记到这里。
            </Text>
          )}
          {history.map((entry) => (
            <Box
              key={entry.id}
              className={`debug-match-entry ${
                entry.ok === false ? "missed" : "found"
              }`}
            >
              <Flex justify="between" align="center">
                <Text size="2" weight="medium">
                  {entry.label}
                </Text>
                <Text size="1" color="gray">
                  {entry.timestamp}
                </Text>
              </Flex>
              <Text
                size="1"
                color={entry.ok === false ? "red" : entry.ok ? "green" : "gray"}
              >
                {entry.summary}
                {entry.elapsedMs != null ? ` · ${entry.elapsedMs} ms` : ""}
              </Text>
            </Box>
          ))}
        </Box>
      </DebugSection>
    </Flex>
  );
}
