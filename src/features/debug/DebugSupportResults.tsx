import { Fragment } from "react";
import { Box, Flex, Text } from "@radix-ui/themes";
import { DebugSection } from "./DebugSection";
import { DEBUG_SECTION_HELP } from "./debugSectionHelp";
import { debugTiming, useDebugTimingSnapshot } from "./debugTiming";
import { supportLevelList, supportPanelLabel, supportSkillDiagnosticsText } from "./debugPageHelpers";
import type { FindSupportsResultDto, ServantMetadataDto } from "./debugTypes";

interface DebugSupportResultsProps {
  supportMetadata: ServantMetadataDto | null;
  supportResult: FindSupportsResultDto | null;
}

export function DebugSupportResults({ supportMetadata, supportResult }: DebugSupportResultsProps) {
  useDebugTimingSnapshot();
  const timingEnabled = debugTiming.enabled;
  return (
    <DebugSection
      title="助战识别"
      help={DEBUG_SECTION_HELP.supportResult}
      timing={timingEnabled ? debugTiming.latest("识别助战") : undefined}
      badge={supportResult?.supports.length || undefined}
    >
      <Box className="debug-match-list">
        {!supportResult && (
          <Text size="1" color="gray">
            暂无识别结果
          </Text>
        )}
        {supportResult && supportMetadata && (
          <Box className="debug-match-entry">
            <Text size="2" weight="medium">
              目标：{supportMetadata.name} (#{supportMetadata.id})
            </Text>
            <Text size="1" color="gray">
              名称候选: {supportMetadata.names.join(" / ")}
            </Text>
            {supportResult.scoreFilter &&
              (supportResult.scoreFilter.starMapScoreMin != null ||
                (supportResult.scoreFilter.grandMode &&
                  supportResult.scoreFilter.grandStarMapScoreMin != null)) && (
                <Text size="1" color="blue">
                  分值条件：星图 ≥ {supportResult.scoreFilter.starMapScoreMin ?? "任意"}
                  {supportResult.scoreFilter.grandMode
                    ? ` · 冠位星图 ≥ ${supportResult.scoreFilter.grandStarMapScoreMin ?? "任意"}`
                    : ""}
                </Text>
              )}
            <Text size="1" color="gray">
              宝具候选: {supportMetadata.npNames.join(" / ")}
            </Text>
            <Text size="1" color="gray">
              OCR 片段 {supportResult.diagnostics.fragmentCount} · 名称候选{" "}
              {supportResult.diagnostics.nameCandidates.length} ·
              宝具候选 {supportResult.diagnostics.npCandidates.length}
            </Text>
            {supportResult.diagnostics.isGrandSectionVisible != null && (
              <Text
                size="1"
                color={
                  supportResult.diagnostics.isGrandSectionVisible
                    ? "amber"
                    : "gray"
                }
              >
                冠位段：
                {supportResult.diagnostics.isGrandSectionVisible
                  ? "✓ 已识别"
                  : "✗ 未识别"}
                （
                {(
                  supportResult.diagnostics.grandIconAnchorScores ?? []
                )
                  .map((s, idx) => {
                    if (s == null) return `#${idx + 1}=n/a`;
                    const tick = s >= 0.80 ? "✓" : "✗";
                    return `#${idx + 1}=${s.toFixed(2)}${tick}`;
                  })
                  .join("  ") ||
                  `${
                    (
                      supportResult.diagnostics.confirmButtonAnchors ??
                      []
                    ).length
                  } 个 ROI`}
                ）
              </Text>
            )}
          </Box>
        )}
        {supportResult?.supports.map((s, i) => (
          <Box
            key={`support-side-${i}`}
            className={`debug-match-entry ${
              s.scoreFilterPassed === false || s.levelFilterPassed === false
                ? "missed"
                : "found"
            }`}
          >
            <Flex justify="between" align="center">
              <Text size="2" weight="medium">
                助战 {i + 1}
              </Text>
              <Text size="1" color="gray">
                tap ({s.tap.x.toFixed(3)}, {s.tap.y.toFixed(3)})
                {s.elapsedMs != null ? ` · ${s.elapsedMs} ms` : ""}
              </Text>
            </Flex>
            <Text size="1" color="green">
              名: {s.nameText} ({s.nameScore.toFixed(2)})
            </Text>
            <Text size="1" color="green">
              宝: {s.npText} ({s.npScore.toFixed(2)})
              {s.npMatchedName ? ` → ${s.npMatchedName}` : ""}
              {s.npLevel != null ? ` · 等级 ${s.npLevel}` : ""}
            </Text>
            <Text size="1" color={s.servantLevel != null ? "green" : "amber"}>
              从者等级：{s.servantLevel ?? "未识别"}
            </Text>
            {s.starMapScore != null && (
              <Text
                size="1"
                color={
                  s.scoreFilterPassed === false
                    ? "red"
                    : s.scoreFilterPassed === true
                      ? "green"
                      : "blue"
                }
              >
                星图分值：{s.starMapScore}
                {s.grandStarMapScore != null ? ` / ${s.grandStarMapScore}` : ""}
                {s.scoreText ? `（OCR: ${s.scoreText}）` : ""}
                {s.scoreFilterPassed === true ? " · ✓ 达标" : ""}
                {s.scoreFilterPassed === false
                  ? ` · ✗ ${s.scoreFilterReason ?? "未达标"}`
                  : ""}
              </Text>
            )}
            {s.starMapScore == null && s.scoreFilterPassed === false && (
              <Text size="1" color="red">
                分值识别失败 · ✗ {s.scoreFilterReason ?? "未达标"}
                {s.scoreText ? `（OCR: ${s.scoreText}）` : ""}
              </Text>
            )}
            {s.levelFilterPassed === true && (
              <Text size="1" color="green">
                等级筛选 · ✓ 达标
              </Text>
            )}
            {s.levelFilterPassed === false && (
              <Text size="1" color="red">
                等级筛选 · ✗ {s.levelFilterReason ?? "未达标"}
              </Text>
            )}
            {s.skillPanel && (
              <Text size="1" color="blue">
                {supportPanelLabel(s.skillPanel)}：
                {s.skillPanel === "append"
                  ? supportLevelList(s.appendSkillLevels)
                  : supportLevelList(s.skillLevels)}
              </Text>
            )}
            {s.skillLevelDiagnostics && s.skillLevelDiagnostics.length > 0 && (
              <Text size="1" color="gray">
                技能诊断：{supportSkillDiagnosticsText(s.skillLevelDiagnostics)}
              </Text>
            )}
            <Text size="1" color="gray">
              行 y={s.rowRegion.y.toFixed(3)} h=
              {s.rowRegion.h.toFixed(3)}
            </Text>
            <Text size="1" color={s.scoreAnchor ? "green" : "amber"}>
              确认锚点：
              {s.scoreAnchor
                ? `(${s.scoreAnchor.x.toFixed(3)}, ${s.scoreAnchor.y.toFixed(3)}, ${s.scoreAnchor.w.toFixed(3)}, ${s.scoreAnchor.h.toFixed(3)})`
                : "未识别"}
            </Text>
            {s.ce && (
              <>
                <Text
                  size="1"
                  color={s.ce.passed ? "green" : "red"}
                >
                  礼装 {s.ce.score.toFixed(3)} /{" "}
                  {s.ce.threshold.toFixed(2)}{" "}
                  {s.ce.passed ? "✓ 匹配" : "✗ 未达阈值"}
                  {s.ce.error ? ` · ${s.ce.error}` : ""}
                </Text>
                {(s.ce.artworkChecks ?? []).map((check) => (
                  <Text
                    key={`ce-artwork-${check.regionKind}-${check.variant}`}
                    size="1"
                    color={check.passed ? "green" : "red"}
                  >
                    区域 {check.regionKind}:{check.variant}:{" "}
                    {check.score.toFixed(3)} /{" "}
                    {check.threshold.toFixed(2)}{" "}
                    {check.selected ? "*" : check.passed ? "✓" : "✗"}
                    {check.error ? ` · ${check.error}` : ""}
                  </Text>
                ))}
                {(s.ce.iconChecks ?? []).map((check) => (
                  <Text
                    key={`ce-icon-${check.kind}-${check.templateKey}`}
                    size="1"
                    color={check.passed ? "green" : "red"}
                  >
                    图标 {check.kind}: {check.score.toFixed(3)} /{" "}
                    {check.threshold.toFixed(2)}{" "}
                    {check.passed ? "✓" : "✗"}
                    {check.error ? ` · ${check.error}` : ""}
                  </Text>
                ))}
              </>
            )}
            {(s.grandCes ?? []).map((ce, ceIndex) => (
              <Fragment key={`grand-ce-side-${i}-${ceIndex}`}>
                <Text
                  size="1"
                  color={ce.passed ? "green" : "red"}
                >
                  冠{ceIndex + 1} {ce.score.toFixed(3)} /{" "}
                  {ce.threshold.toFixed(2)}{" "}
                  {ce.passed ? "✓" : "✗"}
                  {(ce.iconChecks ?? [])
                    .map(
                      (check) =>
                        ` · ${check.kind} ${check.score.toFixed(2)}${check.passed ? "✓" : "✗"}`
                    )
                    .join("")}
                </Text>
                {(ce.artworkChecks ?? []).map((check) => (
                  <Text
                    key={`grand-ce-artwork-${ceIndex}-${check.regionKind}-${check.variant}`}
                    size="1"
                    color={check.passed ? "green" : "red"}
                  >
                    冠{ceIndex + 1} 区域 {check.regionKind}:{check.variant}:{" "}
                    {check.score.toFixed(3)} /{" "}
                    {check.threshold.toFixed(2)}{" "}
                    {check.selected ? "*" : check.passed ? "✓" : "✗"}
                    {check.error ? ` · ${check.error}` : ""}
                  </Text>
                ))}
              </Fragment>
            ))}
          </Box>
        ))}
        {supportResult && supportResult.supports.length === 0 && (
          <>
            {supportResult.diagnostics.nameCandidates.length > 0 && (
              <Box className="debug-match-entry missed">
                <Text size="1" color="gray">
                  名称候选 (未配对):
                </Text>
                {supportResult.diagnostics.nameCandidates
                  .slice(0, 8)
                  .map((c, i) => (
                    <Text
                      size="1"
                      color="gray"
                      key={`name-cand-side-${i}`}
                    >
                      · {c.text} ({c.score.toFixed(2)})
                      {c.matchedName ? ` → ${c.matchedName}` : ""} @ y=
                      {c.region.y.toFixed(3)}
                    </Text>
                  ))}
              </Box>
            )}
            {supportResult.diagnostics.npCandidates.length > 0 && (
              <Box className="debug-match-entry missed">
                <Text size="1" color="gray">
                  宝具候选 (未配对):
                </Text>
                {supportResult.diagnostics.npCandidates
                  .slice(0, 8)
                  .map((c, i) => (
                    <Text size="1" color="gray" key={`np-cand-side-${i}`}>
                      · {c.text} ({c.score.toFixed(2)})
                      {c.matchedName ? ` → ${c.matchedName}` : ""} @ y=
                      {c.region.y.toFixed(3)}
                    </Text>
                  ))}
              </Box>
            )}
          </>
        )}
        {supportResult?.diagnostics.timings && (
          <Text size="1" color="gray">
            耗时：OCR {supportResult.diagnostics.timings.ocrMs ?? 0} ms ·
            逐行明细 {supportResult.diagnostics.timings.detailsMs ?? 0} ms ·
            合计 {supportResult.diagnostics.timings.totalMs ?? 0} ms
          </Text>
        )}
      </Box>
    </DebugSection>
  );
}
