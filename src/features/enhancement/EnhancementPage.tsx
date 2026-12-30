import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Box, Button, Flex, Text } from "@radix-ui/themes";
import { ChevronLeftIcon } from "@radix-ui/react-icons";
import { invoke, listen } from "../../tauri";
import { TaskControl } from "../status/TaskControl";
import { usePageTask } from "../status/useWindowTasks";
import { ServantSelectDialog } from "../team/ServantSelectDialog";
import type { Servant } from "../../types/servant";

interface LogEntry {
  time: string;
  message: string;
}

interface EnhancementPageProps {
  servants: Servant[];
  onBack: () => void;
  onAutomationStart?: () => void;
  onLogEntry?: (message: string) => void;
}

function timestamp(): string {
  const d = new Date();
  return [d.getHours(), d.getMinutes(), d.getSeconds()]
    .map((n) => String(n).padStart(2, "0"))
    .join(":");
}

export function EnhancementPage({
  servants,
  onBack,
  onAutomationStart,
  onLogEntry,
}: EnhancementPageProps) {
  const { snapshot, readError, refresh, start, starting, busy, initiator } = usePageTask("enhancement");
  const running = starting || busy;
  const currentScreen = !starting && snapshot?.currentScreen;
  const [selectedVariantKey, setSelectedVariantKey] = useState<string>(
    initiator ?? servants[0]?.variantKey ?? ""
  );
  const [dialogOpen, setDialogOpen] = useState(false);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const logEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    // Only progress events append to the local log. Status reads and control changes do not.
    let active = true;
    const unlisten = listen<{ message?: string }>(
      "enhancement-automation-status",
      ({ payload }) => {
        const { message } = payload;
        if (active && message) setLogs((prev) => [...prev, { time: timestamp(), message }]);
      }
    );
    return () => {
      active = false;
      void unlisten.then(dispose => dispose(), () => {});
    };
  }, []);

  useEffect(() => {
    logEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [logs]);

  const selectedServant = useMemo(
    () =>
      servants.find((servant) => servant.variantKey === selectedVariantKey) ??
      servants[0] ??
      null,
    [servants, selectedVariantKey]
  );

  const handleStart = useCallback(() => {
    if (!selectedServant) return;
    setLogs([]);
    onAutomationStart?.();
    void start(() => invoke("start_enhancement_automation", {
      config: {
        targetServantId: selectedServant.id,
        targetServantVariantKey: selectedServant.variantKey,
      },
    }), selectedServant.variantKey).catch((err) => {
      setLogs((prev) => [
        ...prev,
        { time: timestamp(), message: `启动失败: ${String(err)}` },
      ]);
      onLogEntry?.(`启动失败: ${String(err)}`);
    });
  }, [onAutomationStart, onLogEntry, selectedServant, start]);

  const handleStop = useCallback(() => {
    void invoke("stop_enhancement_automation").then(refresh).catch((error) => {
      setLogs(prev => [...prev, { time: timestamp(), message: `停止失败：${String(error)}` }]);
    });
  }, [refresh]);

  return (
    <Flex direction="column" className="battle-page">
      <Flex align="center" gap="3" className="battle-header">
        <Button variant="soft" color="gray" onClick={onBack}>
          <ChevronLeftIcon width={16} height={16} />
          <Text size="2">返回</Text>
        </Button>
        <Text size="4" weight="bold">
          强化从者
        </Text>
      </Flex>

      <Flex direction="column" gap="4" className="battle-body">
        <Box>
          <Text size="2" weight="medium" style={{ marginBottom: 6, display: "block" }}>
            目标从者
          </Text>
          <Button
            type="button"
            variant="surface"
            color="gray"
            className="enhancement-servant-trigger"
            onClick={() => setDialogOpen(true)}
            disabled={running}
          >
            {selectedServant
              ? `${selectedServant.name_cn} / ${selectedServant.class} / ${selectedServant.rarity} 星`
              : "选择从者"}
          </Button>
        </Box>

        <Box className="enhancement-summary">
          <Text size="2" color="gray">
            当前页面：{currentScreen || (running ? "正在识别…" : "等待启动")}
          </Text>
          {readError && (
            <Flex align="center" gap="2">
              <Text role="alert" size="2" color="red">读取强化状态失败：{readError}</Text>
              <Button variant="soft" onClick={refresh}>重新读取</Button>
            </Flex>
          )}
          {selectedServant && (
            <Text size="2" color="gray">
              目标：{selectedServant.name_cn} / {selectedServant.class} / {selectedServant.rarity} 星
            </Text>
          )}
        </Box>

        <Flex gap="3" wrap="wrap" align="center" className="battle-controls">
          <Button
            disabled={running || !selectedServant}
            onClick={handleStart}
          >
            开始
          </Button>
          <TaskControl kind="servantEnhancement" running={running}>
            <Button
              color="red"
              variant="soft"
              disabled={!running}
              onClick={handleStop}
            >
              停止
            </Button>
          </TaskControl>
        </Flex>

        <Box className="battle-log-container">
          <Text size="2" weight="medium" style={{ marginBottom: 6, display: "block" }}>
            运行日志
          </Text>
          <Box className="battle-log">
            {logs.length === 0 && (
              <Text size="1" className="battle-log-placeholder">
                {running ? "等待进度…" : "等待启动…"}
              </Text>
            )}
            {logs.map((entry, index) => (
              <div key={index} className="battle-log-entry">
                <span className="battle-log-time">{entry.time}</span>
                <span className="battle-log-msg">{entry.message}</span>
              </div>
            ))}
            <div ref={logEndRef} />
          </Box>
        </Box>
      </Flex>
      <ServantSelectDialog
        open={dialogOpen}
        onOpenChange={setDialogOpen}
        onSelect={(servant) => setSelectedVariantKey(servant.variantKey)}
        servants={servants}
      />
    </Flex>
  );
}
