import { useCallback, useEffect, useState } from "react";
import { Box, Checkbox, Flex, Text, TextField } from "@radix-ui/themes";
import { DiamondSwitch } from "../../components/common/DiamondSwitch";
import { OptionCardRadioGroup } from "../../components/common/OptionCardRadioGroup";
import type { FriendPointSummonOptions } from "../../types/friendPointSummon";
import { PageHeader } from "../../components/common/PageHeader";
import { SectionHeading } from "../../components/common/SectionHeading";
import { FooterNote } from "../../components/common/FooterNote";
import { TaskActionButton } from "../../components/common/TaskActionButton";
import { invoke, listen } from "../../tauri";
import { isAutomationTerminal, type AutomationStatus } from "../../types/automation";

interface FriendPointSummonEvent {
  state: string;
  status: AutomationStatus;
  currentScreen: string;
  message: string;
  completedBatches: number;
  summonedCount: number;
}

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
  const [cleanupOnly, setCleanupOnly] = useState(false);
  const [limit, setLimit] = useState("");
  const [sellServants, setSellServants] = useState(false);
  const [emberStars, setEmberStars] = useState<number[]>([]);
  const [craftMode, setCraftMode] = useState<FriendPointSummonOptions["craftMode"]>(null);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const [running, setRunning] = useState(false);
  const [currentScreen, setCurrentScreen] = useState("");
  const [completedBatches, setCompletedBatches] = useState(0);
  const [summonedCount, setSummonedCount] = useState(0);

  useEffect(() => {
    const unlisten = listen<FriendPointSummonEvent>(
      "friend-point-summon-automation-status",
      (event) => {
        const payload = event.payload;
        setCurrentScreen(payload.currentScreen);
        setMessage(payload.message);
        setError(payload.status === "error" ? payload.message : "");
        setCompletedBatches(payload.completedBatches);
        setSummonedCount(payload.summonedCount);
        if (isAutomationTerminal(payload)) {
          setRunning(false);
        }
      }
    );
    return () => {
      unlisten.then((dispose) => dispose());
    };
  }, []);

  const handleStart = useCallback(() => {
    setError("");
    setMessage("");
    setCurrentScreen("");
    setCompletedBatches(0);
    setSummonedCount(0);
    setRunning(true);
    onAutomationStart?.();
    const options: FriendPointSummonOptions = {
      cleanupOnly, sellServants, emberStars, craftMode,
      batchLimit: cleanupOnly || limit === "" ? null : Number(limit),
    };
    invoke("start_friend_point_summon_automation", { options }).catch((error) => {
      const message = `启动失败: ${String(error)}`;
      setError(message);
      onLogEntry?.(message);
      setRunning(false);
    });
  }, [cleanupOnly, limit, sellServants, emberStars, craftMode, onAutomationStart, onLogEntry]);

  const handleStop = useCallback(() => {
    invoke("stop_friend_point_summon_automation").catch(console.error);
  }, []);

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
                  id="friend-limit" type="number" min="1" step="1" placeholder="不限"
                  className="friend-point-limit" value={limit} disabled={running}
                  onChange={(event) => setLimit(event.target.value)}
                />
                <Text size="2" color="gray">每批 100 次，留空持续抽取</Text>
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
        <TaskActionButton label={running ? "停止" : cleanupOnly ? "开始清理" : "开始"} running={running} onClick={running ? handleStop : handleStart} />
      </Flex>
    </main>
  );
}
