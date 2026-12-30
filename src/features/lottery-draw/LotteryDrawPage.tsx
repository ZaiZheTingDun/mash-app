import { useState } from "react";
import { Button, Flex } from "@radix-ui/themes";
import { FooterNote } from "../../components/common/FooterNote";
import { PageHeader } from "../../components/common/PageHeader";
import { TaskActionButton } from "../../components/common/TaskActionButton";
import { invoke } from "../../tauri";
import { TaskControl } from "../status/TaskControl";
import { usePageTask, useTaskStatus } from "../status/useWindowTasks";
import type { LotteryDrawStatus } from "../../types/lotteryDraw";
import { LotteryDrawPositionDialog } from "./LotteryDrawPositionDialog";

const STATUS_LABELS: Record<LotteryDrawStatus["status"], string> = {
  idle: "等待启动",
  starting: "正在连接设备…",
  running: "正在抽取…",
  stopping: "正在停止…",
  stopped: "已停止",
  error: "抽取失败",
};

export function LotteryDrawPage({ onBack }: { onBack: () => void }) {
  const { snapshot: state, readError, refresh, start, busy: running } = usePageTask("lottery");
  const { active, view } = useTaskStatus().control;
  const [pending, setPending] = useState(false);
  const [commandError, setCommandError] = useState("");
  const statusError = readError ? `读取抽取状态失败：${readError}` : "";
  const status = state?.status;
  const stopping = status === "stopping";
  const error = statusError || commandError || (state?.status === "error" ? state.message : "");
  const showActions = !statusError || !!state;
  // The draw loop keeps its business status unchanged while paused.
  const suppressDrawProgress = active?.kind === "lotteryDraw" && !stopping && (view?.holding || view?.ending);

  async function handleAction() {
    setPending(true);
    setCommandError("");
    try {
      if (running) {
        await invoke("stop_lottery_draw");
        refresh();
      } else {
        await start(() => invoke("start_lottery_draw"));
      }
    } catch (error) {
      setCommandError(`${running ? "停止" : "启动"}失败：${String(error)}`);
    } finally {
      setPending(false);
    }
  }

  return (
    <main className="main-content-inner workspace-page battle-page" aria-label="奖池抽取">
      <PageHeader title="奖池抽取" english="LOTTERY DRAW" onBack={onBack}>{null}</PageHeader>
      <Flex direction="column" className="battle-body battle-body-scroll">
        <div className="lottery-draw-instructions">
          <span className="lottery-draw-instructions-label" aria-hidden="true">STANDBY</span>
          <p className="lottery-draw-instructions-title">请先打开游戏的无限池页面</p>
          <p className="lottery-draw-instructions-note">运行期间请保持该页面，离开前先停止抽取。</p>
        </div>
      </Flex>
      <Flex justify="between" align="center" gap="4" className="page-footer">
        {(error || !suppressDrawProgress) && (
          <FooterNote className="task-status" role={error ? "alert" : "status"}>
            {error || (status ? STATUS_LABELS[status] : "正在读取抽取状态…")}
          </FooterNote>
        )}
        {statusError && <Button variant="soft" onClick={refresh}>重新读取</Button>}
        <Flex gap={{ initial: "2", sm: "5" }} align="end" justify="end" wrap="wrap" ml="auto">
          {showActions && <LotteryDrawPositionDialog />}
          <TaskControl kind="lotteryDraw" running={running}>
            {showActions && (
              <TaskActionButton
                label={stopping ? "正在停止…" : running ? "停止" : "开始抽取"}
                running={running}
                disabled={!state || pending || stopping}
                onClick={() => void handleAction()}
              />
            )}
          </TaskControl>
        </Flex>
      </Flex>
    </main>
  );
}
