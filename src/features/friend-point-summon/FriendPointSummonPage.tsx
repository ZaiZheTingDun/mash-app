import { useState } from "react";
import { Button, Flex, Text, TextField } from "@radix-ui/themes";
import { TaskSecondaryActionButton } from "../../components/common/TaskSecondaryActionButton";
import { OptionCardRadioGroup } from "../../components/common/OptionCardRadioGroup";
import type { FriendPointSummonOptions } from "../../types/friendPointSummon";
import { PageHeader } from "../../components/common/PageHeader";
import { SectionHeading } from "../../components/common/SectionHeading";
import { FooterNote } from "../../components/common/FooterNote";
import { TaskActionButton } from "../../components/common/TaskActionButton";
import { invoke } from "../../tauri";
import { TaskControl } from "../status/TaskControl";
import { usePageTask } from "../status/useWindowTasks";
import { InventorySettings, type Inventory } from "./InventorySettings";

const emptyInventory: Inventory = { sellServants: false, emberStars: [], craftMode: null };

interface FriendPointSummonPageProps {
  onBack: () => void;
  onAutomationStart?: () => void;
  onLogEntry?: (message: string) => void;
}

const SCREEN_LABELS: Record<string, string> = {
  Inventory: "库存清理",
  InventorySale: "灵基变还",
  Crafting: "搓丸子",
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
  const { snapshot, readError, refresh, start, starting, busy, initiator } = usePageTask("summon");
  const [cleanupOnly, setCleanupOnly] = useState(initiator?.cleanupOnly ?? false);
  const [continuous, setContinuous] = useState(false);
  const [limit, setLimit] = useState("3");
  const [capacity, setCapacity] = useState(emptyInventory);
  const [cleanup, setCleanup] = useState(emptyInventory);
  const [commandError, setCommandError] = useState("");
  const running = starting || busy;
  const title = cleanupOnly ? "库存清理" : "友情点召唤";
  const inventory = cleanupOnly ? cleanup : capacity;
  const batchLimit = cleanupOnly || continuous ? null : Number(limit);
  // Only an explicit continuous plan may send null for a summon.
  const invalidLimit = batchLimit !== null && (!/^\d+$/.test(limit) || batchLimit < 1 || batchLimit > 0xffff_ffff);
  const message = !starting && busy && snapshot?.message;
  const currentScreen = !starting && snapshot?.currentScreen;
  const completedBatches = starting ? 0 : snapshot?.completedBatches ?? "—";
  const summonedCount = starting ? 0 : snapshot?.summonedCount ?? "—";
  const error = readError ? `读取任务状态失败：${readError}` : commandError ||
    (!starting && snapshot?.status === "error" ? snapshot.message : "");

  function switchView(next: boolean) {
    setCommandError("");
    setCleanupOnly(next);
  }

  function handleStart() {
    setCommandError("");
    if (invalidLimit) return;
    if (cleanupOnly && !cleanup.sellServants && !cleanup.emberStars.length && !cleanup.craftMode) {
      setCommandError("请选择至少一项清理操作");
      return;
    }
    const options: FriendPointSummonOptions = { ...inventory, cleanupOnly, batchLimit };
    onAutomationStart?.();
    void start(() => invoke("start_friend_point_summon_automation", { options }), options).catch(reason => {
      const message = `启动失败: ${String(reason)}`;
      onLogEntry?.(message);
      setCommandError(message);
    });
  }

  function handleStop() {
    setCommandError("");
    void invoke("stop_friend_point_summon_automation").then(refresh)
      .catch(reason => setCommandError(`停止失败：${String(reason)}`));
  }

  const hint = cleanupOnly ? "清理完成后自动结束，不进行召唤" : "仅支持国服，请先进入目标友情池，确认已显示「召唤 ×100」";
  const label = cleanupOnly ? (running ? "停止清理" : "开始清理") : (running ? "停止召唤" : "开始召唤");
  return (
    <main className="main-content-inner workspace-page battle-page friend-point-summon-page" aria-label={title}>
      <PageHeader title={title} english={cleanupOnly ? "INVENTORY CLEANUP" : "FRIEND POINT SUMMON"}
        onBack={cleanupOnly ? () => switchView(false) : onBack} backDisabled={running}>
        {null}
      </PageHeader>

      <Flex direction="column" className="battle-body battle-body-scroll" key={title}>
        {cleanupOnly ? (
          <section className="battle-panel" aria-label="单独清理">
            <SectionHeading rail stacked english="TASK">单独清理</SectionHeading>
            <Flex direction="column" gap="1" className="friend-point-inset">
              <Text className="friend-inventory-title">只整理仓库，不进行召唤</Text>
              <Text className="friend-inventory-description" color="gray">
                从游戏菜单、灵基变还或概念礼装强化主页启动。两项都选时，先变还，再强化。
              </Text>
            </Flex>
          </section>
        ) : !running && (
          <section className="battle-panel" aria-label="召唤计划">
            <SectionHeading rail stacked english="SUMMON">召唤计划</SectionHeading>
            <OptionCardRadioGroup
              indicator="diamond"
              className="battle-repeat-cards friend-point-modes"
              value={continuous ? "continuous" : "fixed"}
              onValueChange={value => setContinuous(value === "continuous")}
              options={[
                { value: "fixed", title: "指定批次", description: "达到设定批次后停止" },
                { value: "continuous", title: "持续召唤", description: "直到友情点不足或无法继续" },
              ]}
            />
            <Flex align="center" gap="3" wrap="wrap" className="friend-point-inset friend-point-amount">
              {!continuous && (
                <>
                  <Text as="label" htmlFor="friend-limit">召唤批次</Text>
                  <TextField.Root id="friend-limit" inputMode="numeric" aria-invalid={invalidLimit}
                    aria-describedby="friend-total" className="friend-point-limit" value={limit}
                    onChange={event => setLimit(event.target.value)} />
                </>
              )}
              <Text size="2" color="gray">每批 100 次</Text>
              <Text id="friend-total" size="2" color={invalidLimit ? "red" : "blue"} role={invalidLimit ? "alert" : undefined}>
                {invalidLimit ? "请输入正整数批次（上限 4,294,967,295）"
                  : batchLimit === null ? "不限批次" : `共 ${(batchLimit * 100).toLocaleString("zh-CN")} 次`}
              </Text>
            </Flex>
          </section>
        )}

        {!cleanupOnly && (running || !!snapshot?.completedBatches) && (
          <section className="battle-panel" aria-label="召唤进度">
            <SectionHeading rail stacked english="PROGRESS">{running ? "召唤进度" : "上次召唤"}</SectionHeading>
            <dl className="friend-point-summon-progress" aria-live="polite" aria-atomic="true">
              <div>
                <dt>已完成批次</dt>
                <dd>{completedBatches}{initiator?.batchLimit && ` / ${initiator.batchLimit}`}<span>批</span></dd>
              </div>
              <div>
                <dt>累计召唤</dt>
                <dd>{summonedCount}<span>次</span></dd>
              </div>
            </dl>
          </section>
        )}

        {running ? (
          initiator && <InventorySettings value={initiator} cleanupOnly={cleanupOnly} />
        ) : (
          <InventorySettings value={inventory} cleanupOnly={cleanupOnly} onChange={next => {
            setCommandError("");
            if (cleanupOnly) setCleanup(next);
            else setCapacity(next);
          }} />
        )}
        {message && !error && <Text size="2" color="gray">{message}</Text>}
      </Flex>

      <Flex justify="between" align="end" gap="4" className="page-footer friend-point-summon-footer">
        <FooterNote className="task-status" role={error ? "alert" : running ? "status" : "note"}>
          {error || (running ? `当前页面：${currentScreen ? SCREEN_LABELS[currentScreen] ?? currentScreen : "正在识别…"}` : hint)}
        </FooterNote>
        <Flex gap="5" align="end" justify="end" wrap="wrap" ml="auto">
          {readError && <Button variant="soft" onClick={refresh}>重新读取</Button>}
          {!cleanupOnly && !running && (
            <TaskSecondaryActionButton label="单独清理" eyebrow="CLEANUP" onClick={() => switchView(true)} />
          )}
          <TaskControl kind="friendPointSummon" running={running}>
            <TaskActionButton label={label} running={running} onClick={running ? handleStop : handleStart} />
          </TaskControl>
        </Flex>
      </Flex>
    </main>
  );
}
