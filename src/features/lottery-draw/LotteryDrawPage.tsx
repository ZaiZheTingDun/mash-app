import { useEffect, useState } from "react";
import { Button, Flex } from "@radix-ui/themes";
import { FooterNote } from "../../components/common/FooterNote";
import { PageHeader } from "../../components/common/PageHeader";
import { TaskActionButton } from "../../components/common/TaskActionButton";
import { invoke, listen } from "../../tauri";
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
  const [state, setState] = useState<LotteryDrawStatus | null>(null);
  const [pending, setPending] = useState(false);
  const [commandError, setCommandError] = useState("");
  const [statusError, setStatusError] = useState("");
  const [statusAttempt, setStatusAttempt] = useState(0);

  useEffect(() => {
    let active = true;
    let eventReceived = false;
    const unlisten = listen<LotteryDrawStatus>("lottery-draw-status", ({ payload }) => {
      if (!active) return;
      eventReceived = true;
      setState(payload);
      setStatusError("");
    });

    void unlisten
      .then(async () => {
        if (active) return invoke<LotteryDrawStatus>("get_lottery_draw_status");
      })
      .then((status) => {
        if (active && !eventReceived && status) setState(status);
      })
      .catch((error: unknown) => {
        if (active && !eventReceived) setStatusError(`读取抽取状态失败：${String(error)}`);
      });

    return () => {
      active = false;
      void unlisten.then((dispose) => dispose(), () => {});
    };
  }, [statusAttempt]);

  const status = state?.status;
  const stopping = status === "stopping";
  const running = status === "starting" || status === "running" || stopping;
  const error = statusError || commandError || (state?.status === "error" ? state.message : "");

  async function handleAction() {
    setPending(true);
    setCommandError("");
    try {
      await invoke(running ? "stop_lottery_draw" : "start_lottery_draw");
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
        <FooterNote className="task-status" role={error ? "alert" : "status"}>
          {error || (status ? STATUS_LABELS[status] : "正在读取抽取状态…")}
        </FooterNote>
        {statusError ? (
          <Button variant="soft" onClick={() => {
            setStatusError("");
            setStatusAttempt((attempt) => attempt + 1);
          }}>重新读取</Button>
        ) : (
          <Flex gap={{ initial: "2", sm: "5" }} align="end">
            <LotteryDrawPositionDialog />
            <TaskActionButton
              label={stopping ? "正在停止…" : running ? "停止" : "开始抽取"}
              running={running}
              disabled={!state || pending || stopping}
              onClick={() => void handleAction()}
            />
          </Flex>
        )}
      </Flex>
    </main>
  );
}
