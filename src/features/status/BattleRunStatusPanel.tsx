import { useEffect, useState } from "react";
import { Box, Button, Flex, IconButton, Text } from "@radix-ui/themes";
import { Cross1Icon } from "@radix-ui/react-icons";
import goldFruitImage from "../../../src-tauri/resources/images/item_fruit_golden.png";
import silverFruitImage from "../../../src-tauri/resources/images/item_fruit_silver.png";
import bronzeFruitImage from "../../../src-tauri/resources/images/item_fruit_bronzed_cobalt.png";
import copperFruitImage from "../../../src-tauri/resources/images/item_fruit_bronze.png";
import saintQuartzImage from "../../../src-tauri/resources/images/item_saint_quartz.png";
import type { BattleApRecoveryItem } from "../../types/project";
import type { usePinnedSupportPause } from "./usePinnedSupportPause";
import { usePageTask, useTaskStatus } from "./useWindowTasks";
import { TaskControl } from "./TaskControl";
import {
  battleRunAverageMs,
  battleRunRemainingMs,
  displayedDailyBattleDurationMs,
  formatBattleRunDuration,
  isBattleRunActive,
  type BattleDailyStatistics,
  type BattleRunApRecoveryUsage,
  type BattleRunStatus,
} from "../../types/battleRunStatus";

const RECOVERY_ITEMS: {
  value: BattleApRecoveryItem;
  label: string;
  imageSrc: string;
}[] = [
  { value: "gold", label: "黄金果实", imageSrc: goldFruitImage },
  { value: "silver", label: "白银果实", imageSrc: silverFruitImage },
  { value: "bronze", label: "青铜果实", imageSrc: bronzeFruitImage },
  { value: "copper", label: "赤铜果实", imageSrc: copperFruitImage },
  { value: "rainbow", label: "圣晶石", imageSrc: saintQuartzImage },
];

interface BattleRunStatusPanelProps {
  supportPause?: ReturnType<typeof usePinnedSupportPause>;
  status: BattleRunStatus | null;
  dailyStatistics: BattleDailyStatistics | null;
  onClose: () => void;
  onStop?: () => void;
}

function consumedRecoveryItems(usage: BattleRunApRecoveryUsage) {
  return RECOVERY_ITEMS.filter((item) => usage[item.value] > 0);
}

function RecoveryUsage({ usage }: { usage: BattleRunApRecoveryUsage }) {
  const items = consumedRecoveryItems(usage);
  if (items.length === 0) return <span className="operation-log-msg">暂无</span>;
  return (
    <span className="operation-log-msg battle-run-status-items">
      {items.map((item) => (
        <span key={item.value} className="battle-run-status-item">
          <img
            src={item.imageSrc}
            alt={item.label}
            className="battle-run-status-item-image"
          />
          <span>× {usage[item.value]}</span>
        </span>
      ))}
    </span>
  );
}

export function BattleRunStatusPanel({
  supportPause,
  status,
  dailyStatistics,
  onClose,
  onStop,
}: BattleRunStatusPanelProps) {
  const { readError, retry } = usePageTask("battle");
  const [nowMs, setNowMs] = useState(() => Date.now());
  const active = isBattleRunActive(status);
  const report = supportPause?.report;
  const { control } = useTaskStatus();
  const current = control.active;
  const matched = control.matches && active ? control.view : undefined;
  const historical = current && !matched;
  const paused = report || (matched ? matched.waiting || current?.phase === "paused" : !current && status?.phase === "paused");

  useEffect(() => {
    if (!active) return;
    const interval = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(interval);
  }, [active, status?.startedAtMs]);

  const displayNowMs = status?.endedAtMs ?? nowMs;
  const averageRunMs = status == null ? null : battleRunAverageMs(status);
  const elapsedText =
    status == null
      ? null
      : formatBattleRunDuration(displayNowMs - status.startedAtMs);
  let estimateText: string | null = null;
  if (status?.maxRuns != null) {
    if (status.completedRuns >= status.maxRuns) {
      estimateText = "已完成";
    } else if (active && paused && !historical) {
      estimateText = "已暂停";
    } else if (matched && (matched.holding || matched.ending)) {
      estimateText = matched.state;
    } else if (active) {
      // The business "paused" event can arrive after a confirmed resume.
      const remainingMs = battleRunRemainingMs(
        matched && status.phase === "paused" ? { ...status, phase: "running" } : status, displayNowMs,
      );
      estimateText =
        remainingMs == null
          ? "计算中..."
          : formatBattleRunDuration(Math.ceil(remainingMs / 1000) * 1000, false);
    }
  }
  const hasDailyRecord =
    dailyStatistics != null &&
    (dailyStatistics.completedRuns > 0 ||
      dailyStatistics.durationMs > 0 ||
      consumedRecoveryItems(dailyStatistics.apRecoveryUsage).length > 0);
  const dailyDurationText =
    dailyStatistics == null
      ? null
      : formatBattleRunDuration(
          displayedDailyBattleDurationMs(dailyStatistics, status, nowMs),
        );

  return (
    <Box className="operation-log-panel battle-run-status-panel">
      <Flex align="center" justify="between" className="operation-log-header">
        <Text size="1" weight="bold">{paused ? "运行状态 · 已暂停" : "运行状态"}</Text>
        <Flex gap="2" align="center">
          {report && supportPause ? (
            <>
              <Button size="1" disabled={supportPause.busy} onClick={() => void supportPause.resolve("retry")}>
                重新查找
              </Button>
              <Button size="1" variant="soft" color="red" disabled={supportPause.busy} onClick={() => void supportPause.resolve("stop")}>
                停止战斗
              </Button>
            </>
          ) : active && !historical && !matched?.ending && onStop && (
            <Button size="1" variant="soft" color="red" onClick={onStop}>
              停止战斗
            </Button>
          )}
          <IconButton
            variant="ghost"
            color="gray"
            aria-label="关闭运行状态"
            onClick={onClose}
          >
            <Cross1Icon width={15} height={15} />
          </IconButton>
        </Flex>
      </Flex>
      <Box className="operation-log-list">
        <TaskControl panel />
        {readError && (
          <Flex gap="2" align="center">
            <Text size="2" color="red" role="alert">{readError}</Text>
            <Button size="1" variant="soft" onClick={retry}>重新读取</Button>
          </Flex>
        )}
        {supportPause?.error && (
          <Flex gap="2" align="center">
            <Text size="2" color="red">{supportPause.error}</Text>
            {!report && <Button size="1" variant="soft" onClick={supportPause.reload}>重试</Button>}
          </Flex>
        )}
        {report && (
          <>
            <div className="operation-log-entry">
              <span className="operation-log-time">暂停原因：</span>
              <span className="operation-log-msg">{report.reason}</span>
            </div>
            <div className="operation-log-entry">
              <span className="operation-log-time">固定助战：</span>
              <span className="operation-log-msg">
                御主 {report.masterName || "未识别"} · 从者 {report.servantName || "未识别"}（已刷新 {report.refreshCount} 次）
              </span>
            </div>
          </>
        )}
        {current === null && !control.error && status == null && !hasDailyRecord && !report && !supportPause?.error && !readError ? (
          <Text size="2" className="operation-log-placeholder">尚无运行记录</Text>
        ) : (
          <>
            {status != null && (
              <>
                {historical && <Text as="div" size="1" weight="bold">战斗记录</Text>}
                {status.errorMessage && (
                  <Text size="2" color="red" role="alert">{status.errorMessage}</Text>
                )}
                <div className="operation-log-entry">
                  <span className="operation-log-time">运行轮次：</span>
                  <span className="operation-log-msg">
                    {status.completedRuns} 次
                    {status.maxRuns != null ? ` / ${status.maxRuns} 次` : ""}
                  </span>
                </div>
                <div className="operation-log-entry">
                  <span className="operation-log-time">运行时间：</span>
                  <span className="operation-log-msg">{elapsedText}</span>
                </div>
                <div className="operation-log-entry">
                  <span className="operation-log-time">单轮时间：</span>
                  <span className="operation-log-msg">
                    {averageRunMs == null ? "—" : formatBattleRunDuration(averageRunMs)}
                  </span>
                </div>
                {estimateText != null && (
                  <div className="operation-log-entry">
                    <span className="operation-log-time">预计完成时间：</span>
                    <span className="operation-log-msg">{estimateText}</span>
                  </div>
                )}
                <div className="operation-log-entry">
                  <span className="operation-log-time">道具消耗：</span>
                  <RecoveryUsage usage={status.apRecoveryUsage} />
                </div>
              </>
            )}
            {dailyStatistics != null && (
              <>
                <div className="operation-log-entry">
                  <span className="operation-log-time">今日运行：</span>
                  <span className="operation-log-msg">
                    {dailyStatistics.completedRuns} 次
                  </span>
                </div>
                <div className="operation-log-entry">
                  <span className="operation-log-time">今日时间：</span>
                  <span className="operation-log-msg">{dailyDurationText}</span>
                </div>
                <div className="operation-log-entry">
                  <span className="operation-log-time">今日道具：</span>
                  <RecoveryUsage usage={dailyStatistics.apRecoveryUsage} />
                </div>
              </>
            )}
          </>
        )}
      </Box>
    </Box>
  );
}
