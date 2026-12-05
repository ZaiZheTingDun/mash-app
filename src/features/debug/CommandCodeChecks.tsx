import { useState } from "react";
import { Button, Flex, Select, Text, TextField } from "@radix-ui/themes";
import { COMMAND_CARD_SUIT_LABELS } from "./debugPageHelpers";
import type {
  CommandCardCheck,
  CommandCardCheckResult,
  CommandCodeCatalog,
  DebugCommandCardResult,
} from "./debugTypes";

interface CommandCodeChecksProps {
  catalog: CommandCodeCatalog | null;
  onRetryCatalog: () => void;
  screen: DebugCommandCardResult["screen"] | null;
  conditions: CommandCardCheck[];
  checks: CommandCardCheckResult[];
  draftServantId: number | null;
  servantName: (id: number) => string;
  onPickServant: () => void;
  onAdd: (condition: CommandCardCheck) => void;
  onRemove: (index: number) => void;
}

export function CommandCodeChecks({
  catalog, onRetryCatalog, screen, conditions, checks, draftServantId, servantName, onPickServant, onAdd, onRemove,
}: CommandCodeChecksProps) {
  const [suit, setSuit] = useState<CommandCardCheck["suit"]>("b");
  const [codeId, setCodeId] = useState<number | null>(null);
  const [query, setQuery] = useState("");
  const entries = catalog?.status === "ready" ? catalog.entries : [];
  const selectedCode = entries.find((code) => code.id === codeId);
  const search = query.trim().toLowerCase();
  const options = entries.filter((code) =>
    code.id === codeId
      || code.name.toLowerCase().includes(search)
      || String(code.collectionNo).includes(search)
      || String(code.id).includes(search)
  );

  return (
    <Flex direction="column" gap="2" mt="3" aria-label="纹章匹配条件">
      <Text size="2" weight="medium">纹章匹配条件</Text>
      <Flex gap="2" wrap="wrap" align="center">
        <Button type="button" size="1" variant="surface" onClick={onPickServant}
          aria-label="选择条件从者">
          {draftServantId === null ? "选择从者" : servantName(draftServantId)}
        </Button>
        <Select.Root value={suit} onValueChange={(value) => setSuit(value as CommandCardCheck["suit"])}>
          <Select.Trigger aria-label="条件卡色" />
          <Select.Content>
            {Object.entries(COMMAND_CARD_SUIT_LABELS).map(([value, name]) =>
              <Select.Item key={value} value={value}>{name}</Select.Item>
            )}
          </Select.Content>
        </Select.Root>
        <TextField.Root size="1" aria-label="搜索纹章" placeholder="名称或编号"
          value={query} onChange={(event) => setQuery(event.target.value)} />
        <Select.Root value={selectedCode ? String(selectedCode.id) : ""}
          onValueChange={(value) => setCodeId(Number(value))} disabled={options.length === 0}>
          <Select.Trigger aria-label="选择纹章" placeholder="选择纹章" />
          <Select.Content position="popper">
            {options.map((code) =>
              <Select.Item key={code.id} value={String(code.id)}>
                {code.collectionNo} · {code.name}
              </Select.Item>
            )}
          </Select.Content>
        </Select.Root>
        <Button type="button" size="1" variant="soft"
          disabled={draftServantId === null || !selectedCode}
          onClick={() => {
            if (draftServantId === null || !selectedCode) return;
            onAdd({ servantId: draftServantId, suit, commandCodeId: selectedCode.id });
            setCodeId(null);
            setQuery("");
          }}>
          添加条件
        </Button>
      </Flex>
      {catalog === null && <Text size="1">正在读取纹章目录…</Text>}
      {catalog && catalog.status !== "ready" && (
        <Flex gap="2" align="center" wrap="wrap">
          <Text size="1" color="amber">
            {catalog.status === "ipcError" ? "无法获取纹章目录。"
              : catalog.status === "missing" ? "当前服务器缺少纹章目录。"
              : "当前服务器的纹章目录无法读取。"}
            {catalog.status !== "ipcError" && (
              catalog.installedVersion === 22 ? "可在资源管理导入官方 v22→v23 补丁。"
                : catalog.installedVersion === null ? "请在资源管理确认已安装的素材版本。"
                : `已安装 v${catalog.installedVersion}，请在资源管理检查已安装的素材。`
            )}
          </Text>
          <Button type="button" size="1" variant="soft" onClick={onRetryCatalog}>重试读取目录</Button>
        </Flex>
      )}
      {screen === "other" && <Text size="1" color="amber">请重新截取选卡画面。</Text>}
      {screen === "unknown" && <Text size="1" color="amber">无法确认画面类型，请手动检查或重新截图。</Text>}
      <Flex direction="column" gap="1">
        {conditions.map((condition, index) => {
          const result = checks[index];
          const code = entries.find((item) => item.id === condition.commandCodeId);
          const hit = result && result.matchedSlots.length > 0;
          const ownerCandidates = result?.unconfirmedOwnerSlots.map((slot) => `C${slot + 1}`).join("、");
          const status = !result ? "待验证"
            : !result.templateAvailable ? "纹章素材不可用"
            : hit ? `找到 · ${result.matchedSlots.map((slot) => `C${slot + 1}`).join("、")}`
            : ownerCandidates ? null
            : screen === "unknown" ? "待手动确认"
            : "未找到";
          return <Flex key={index} align="center" gap="2" wrap="wrap">
            <Text size="1">
              {servantName(condition.servantId)} · {COMMAND_CARD_SUIT_LABELS[condition.suit]} · {code?.name ?? `#${condition.commandCodeId}`}
            </Text>
            {status && (
              <Text size="1" color={hit ? "green" : result && !result.templateAvailable ? "amber" : "gray"}>
                {status}
              </Text>
            )}
            {ownerCandidates && (
              <Text size="1" color="amber">无法确认从者 · {ownerCandidates}</Text>
            )}
            <Button type="button" size="1" variant="ghost" color="gray"
              aria-label={`移除条件 ${index + 1}`} onClick={() => onRemove(index)}>
              移除
            </Button>
          </Flex>;
        })}
      </Flex>
    </Flex>
  );
}
