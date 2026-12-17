import { useCallback, useState } from "react";
import { Box, Button, Flex, Text } from "@radix-ui/themes";
import { PageHeader } from "../../components/common/PageHeader";
import { SectionHeading } from "../../components/common/SectionHeading";
import { FooterNote } from "../../components/common/FooterNote";
import { TaskActionButton } from "../../components/common/TaskActionButton";
import { invoke } from "../../tauri";
import { usePageTask } from "../status/useWindowTasks";

interface FriendPointSummonPageProps {
  onBack: () => void;
  onAutomationStart?: () => void;
  onLogEntry?: (message: string) => void;
}

const SCREEN_LABELS: Record<string, string> = {
  FriendPointSummonMain: "友情点召唤主页",
  FriendPointSummonConfirmation: "召唤确认",
  FriendPointSummonAnimation: "召唤动画",
  FriendPointSummonResult: "召唤结果",
};

export function FriendPointSummonPage({
  onBack,
  onAutomationStart,
  onLogEntry,
}: FriendPointSummonPageProps) {
  const { snapshot, readError, refresh, start, starting, busy } = usePageTask("summon");
  const [commandError, setCommandError] = useState("");
  const running = starting || busy;
  const currentScreen = !starting && snapshot?.currentScreen;
  const completedBatches = starting ? 0 : snapshot?.completedBatches ?? (busy ? "—" : 0);
  const summonedCount = starting ? 0 : snapshot?.summonedCount ?? (busy ? "—" : 0);
  const error = readError ? `读取召唤状态失败：${readError}` : commandError ||
    (!starting && snapshot?.status === "error" ? snapshot.message : "");

  const handleStart = useCallback(() => {
    setCommandError("");
    onAutomationStart?.();
    void start(() => invoke("start_friend_point_summon_automation")).catch((reason) => {
      const message = `启动失败: ${String(reason)}`;
      onLogEntry?.(message);
      setCommandError(message);
    });
  }, [onAutomationStart, onLogEntry, start]);

  const handleStop = useCallback(() => {
    setCommandError("");
    void invoke("stop_friend_point_summon_automation").then(refresh)
      .catch(reason => setCommandError(`停止失败：${String(reason)}`));
  }, [refresh]);

  return (
    <main className="main-content-inner workspace-page battle-page friend-point-summon-page" aria-label="友情点召唤">
      <PageHeader title="友情点召唤" english="FRIEND POINT SUMMON" onBack={onBack} backDisabled={running}>
        {null}
      </PageHeader>

      <Flex direction="column" className="battle-body battle-body-scroll">
        <Box asChild className="battle-panel">
          <section aria-label="召唤方式">
            <SectionHeading rail stacked english="SUMMON">召唤方式</SectionHeading>
            <Flex align="baseline" gap="3" className="friend-point-summon-mode">
              <Text size="4" weight="bold">100 次召唤</Text>
              <Text size="2" color="gray">仅支持国服</Text>
            </Flex>
            <Text as="p" size="2" color="gray" className="friend-point-summon-note">
              启动前请停留在友情点召唤主页，无法继续召唤时自动停止。
            </Text>
          </section>
        </Box>

        <Box asChild className="battle-panel">
          <section aria-label="召唤进度">
            <SectionHeading rail stacked english="PROGRESS">召唤进度</SectionHeading>
            <dl className="friend-point-summon-progress" aria-live="polite" aria-atomic="true">
              <div>
                <dt>已完成批次</dt>
                <dd>{completedBatches}<span>批</span></dd>
              </div>
              <div>
                <dt>累计召唤</dt>
                <dd>{summonedCount}<span>次</span></dd>
              </div>
            </dl>
          </section>
        </Box>
      </Flex>

      <Flex justify="between" gap="4" className="page-footer friend-point-summon-footer">
        <FooterNote className="task-status" role={error ? "alert" : "status"}>
          {error || `当前页面：${currentScreen ? SCREEN_LABELS[currentScreen] ?? currentScreen : running ? "正在识别…" : "等待启动"}`}
        </FooterNote>
        {readError && <Button variant="soft" onClick={refresh}>重新读取</Button>}
        <TaskActionButton label={running ? "停止" : "开始"} running={running} onClick={running ? handleStop : handleStart} />
      </Flex>
    </main>
  );
}
