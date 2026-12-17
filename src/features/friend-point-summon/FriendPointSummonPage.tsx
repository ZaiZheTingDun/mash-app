import { useCallback, useState } from "react";
import { Box, Button, Checkbox, Flex, Text, TextField } from "@radix-ui/themes";
import { DiamondSwitch } from "../../components/common/DiamondSwitch";
import { OptionCardRadioGroup } from "../../components/common/OptionCardRadioGroup";
import type { FriendPointSummonOptions } from "../../types/friendPointSummon";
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
  const [draftCleanupOnly, setCleanupOnly] = useState(false);
  const [draftLimit, setLimit] = useState("");
  const [draftSellServants, setSellServants] = useState(false);
  const [draftEmberStars, setEmberStars] = useState<number[]>([]);
  const [draftCraftMode, setCraftMode] = useState<FriendPointSummonOptions["craftMode"]>(null);
  const [commandError, setCommandError] = useState("");
  const running = starting || busy;
  // The page can remount while the window still owns an active task.
  const active = running ? initiator : undefined;
  const cleanupOnly = active?.cleanupOnly ?? draftCleanupOnly;
  const limit = active ? String(active.batchLimit ?? "") : draftLimit;
  // Keep incomplete numeric input (e.g. "2e") distinct from an unlimited plan.
  const batchLimit = cleanupOnly || limit === "" ? null : Number(limit);
  const invalidLimit = batchLimit !== null && (!/^\d+$/.test(limit) || batchLimit < 1 || batchLimit > 0xffff_ffff);
  const sellServants = active?.sellServants ?? draftSellServants;
  const emberStars = active?.emberStars ?? draftEmberStars;
  const craftMode = active ? active.craftMode : draftCraftMode;
  const message = !starting && busy && snapshot?.message;
  const currentScreen = !starting && snapshot?.currentScreen;
  const completedBatches = starting ? 0 : snapshot?.completedBatches ?? (busy ? "—" : 0);
  const summonedCount = starting ? 0 : snapshot?.summonedCount ?? (busy ? "—" : 0);
  const error = readError ? `读取召唤状态失败：${readError}` : commandError ||
    (!starting && snapshot?.status === "error" ? snapshot.message : "");

  const handleStart = useCallback(() => {
    setCommandError("");
    if (invalidLimit) return;
    onAutomationStart?.();
    const options: FriendPointSummonOptions = {
      cleanupOnly, sellServants, emberStars, craftMode,
      batchLimit,
    };
    void start(() => invoke("start_friend_point_summon_automation", { options }), options).catch((reason) => {
      const message = `启动失败: ${String(reason)}`;
      onLogEntry?.(message);
      setCommandError(message);
    });
  }, [cleanupOnly, batchLimit, invalidLimit, sellServants, emberStars, craftMode, onAutomationStart, onLogEntry, start]);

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
            <OptionCardRadioGroup
              indicator="diamond"
              className="battle-repeat-cards friend-point-modes"
              value={cleanupOnly ? "cleanup" : "summon"}
              disabled={running}
              onValueChange={(value) => setCleanupOnly(value === "cleanup")}
              options={[
                { value: "summon", title: "100 次召唤", description: "仅支持国服" },
                { value: "cleanup", title: "单独清理", description: "按下方设置处理，不抽卡" },
              ]}
            />
            {!cleanupOnly && (
              <Flex align="center" gap="3" wrap="wrap" my="2">
                <Text as="label" htmlFor="friend-limit" size="2">召唤批次</Text>
                <TextField.Root
                  id="friend-limit" inputMode="numeric" aria-invalid={invalidLimit} placeholder="不限"
                  className="friend-point-limit" value={limit} disabled={running}
                  onChange={(event) => setLimit(event.target.value)}
                />
                {invalidLimit
                  ? <Text size="2" color="red" role="alert">请输入 1 至 4294967295 之间的整数批次</Text>
                  : <Text size="2" color="gray">每批 100 次，留空持续抽取</Text>}
              </Flex>
            )}
            <Text as="p" size="2" color="gray" className="friend-point-summon-note">
              {cleanupOnly ? "从游戏菜单、灵基变还或概念礼装强化主页启动。" :
                "请先进入目标友情池，确认已显示百连。满仓时只处理对应类别，清理后返回原池。"}
            </Text>
          </section>
        </Box>

        <Box asChild className="battle-panel">
          <section aria-label="库存清理">
            <SectionHeading rail stacked english="INVENTORY">{cleanupOnly ? "清理项目" : "满仓处理"}</SectionHeading>
            <Flex direction="column" gap="3">
              <Flex align="center" wrap="wrap" gap="3">
                <Text as="label" size="2" weight="medium" htmlFor="sell-servants">出售从者</Text>
                <DiamondSwitch id="sell-servants" checked={sellServants} disabled={running} onCheckedChange={setSellServants} />
                <Text color="gray" size="2">★1–3 剑、弓、枪、骑、术、杀、狂</Text>
              </Flex>
              <Flex align="center" wrap="wrap" gap="3">
                <Text size="2" weight="medium">出售狗粮</Text>
                {[2, 3, 4, 5].map((star) => (
                  <Text as="label" size="2" key={star}>
                    <Flex as="span" align="center" gap="1">
                      <Checkbox aria-label={`出售 ${star} 星狗粮`} disabled={running}
                        checked={emberStars.includes(star)}
                        onCheckedChange={(checked) => setEmberStars((prev) =>
                          checked === true ? [...prev, star] : prev.filter((value) => value !== star)
                        )}
                      />
                      ★{star}
                    </Flex>
                  </Text>
                ))}
              </Flex>
              <Text size="2" color={sellServants || emberStars.length ? "red" : "gray"}>
                变还会永久出售筛选范围内可选的卡，不会保留最后一张。请先锁定要保留的卡。游戏内自动变还设置不变。
              </Text>
              <Flex align="center" wrap="wrap" gap="3">
                <Text as="label" size="2" weight="medium" htmlFor="craft-bombs">搓丸子</Text>
                <DiamondSwitch id="craft-bombs" checked={craftMode !== null} disabled={running}
                  onCheckedChange={(checked) => setCraftMode(checked ? "qpEfficient" : null)} />
                <Text size="2" color="gray">消耗未锁定的 ★1、★2 礼装和 QP</Text>
              </Flex>
              {craftMode && (
                <OptionCardRadioGroup
                  indicator="diamond" className="battle-repeat-cards friend-point-modes"
                  value={craftMode} disabled={running}
                  onValueChange={(value) => setCraftMode(value as FriendPointSummonOptions["craftMode"])}
                  options={[
                    { value: "qpEfficient", title: "节省 QP 策略", description: "先制作经验包" },
                    { value: "fast", title: "快速策略", description: "连续制作至素材耗尽" },
                  ]}
                />
              )}
            </Flex>
          </section>
        </Box>

        {!cleanupOnly && <Box asChild className="battle-panel">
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
        </Box>}
        {message && !error && <Text size="2" color="gray">{message}</Text>}
      </Flex>

      <Flex justify="between" gap="4" className="page-footer friend-point-summon-footer">
        <FooterNote className="task-status" role={error ? "alert" : "status"}>
          {error || `当前页面：${currentScreen ? SCREEN_LABELS[currentScreen] ?? currentScreen : running ? "正在识别…" : "等待启动"}`}
        </FooterNote>
        {readError && <Button variant="soft" onClick={refresh}>重新读取</Button>}
        <TaskActionButton label={running ? "停止" : cleanupOnly ? "开始清理" : "开始"} running={running} onClick={running ? handleStop : handleStart} />
      </Flex>
    </main>
  );
}
