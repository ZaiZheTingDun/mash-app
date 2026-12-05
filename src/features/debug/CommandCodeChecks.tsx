import { useState } from "react";
import { Button, Flex, Select, Text, TextField } from "@radix-ui/themes";
import { COMMAND_CARD_SUIT_LABELS } from "./debugPageHelpers";
import type {
  CommandCardCheck,
  CommandCardCheckResult,
  CommandCodeCatalogEntry,
} from "./debugTypes";

interface CommandCodeChecksProps {
  catalog: CommandCodeCatalogEntry[] | null;
  conditions: CommandCardCheck[];
  checks: CommandCardCheckResult[];
  draftServantId: number | null;
  servantName: (id: number) => string;
  onPickServant: () => void;
  onAdd: (condition: CommandCardCheck) => void;
  onRemove: (index: number) => void;
}

export function CommandCodeChecks({
  catalog, conditions, checks, draftServantId, servantName, onPickServant, onAdd, onRemove,
}: CommandCodeChecksProps) {
  const [suit, setSuit] = useState<CommandCardCheck["suit"]>("b");
  const [codeId, setCodeId] = useState<number | null>(null);
  const [query, setQuery] = useState("");
  const selectedCode = catalog?.find((code) => code.id === codeId);
  const search = query.trim().toLowerCase();
  const options = catalog?.filter((code) =>
    code.id === codeId
      || code.name.toLowerCase().includes(search)
      || String(code.collectionNo).includes(search)
      || String(code.id).includes(search)
  ) ?? [];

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
      {catalog?.length === 0 && (
        <Text size="1" color="amber">当前服务器没有纹章目录，可在资源管理导入官方 v22→v23 补丁。</Text>
      )}
      <Flex direction="column" gap="1">
        {conditions.map((condition, index) => {
          const result = checks[index];
          const code = catalog?.find((item) => item.id === condition.commandCodeId);
          const hit = result && result.matchedSlots.length > 0;
          const status = !result ? "待验证"
            : !result.templateAvailable ? "纹章素材不可用"
            : hit ? `找到 · ${result.matchedSlots.map((slot) => `C${slot + 1}`).join("、")}`
            : "未找到";
          return <Flex key={index} align="center" gap="2" wrap="wrap">
            <Text size="1">
              {servantName(condition.servantId)} · {COMMAND_CARD_SUIT_LABELS[condition.suit]} · {code?.name ?? `#${condition.commandCodeId}`}
            </Text>
            <Text size="1" color={hit ? "green" : result && !result.templateAvailable ? "amber" : "gray"}>
              {status}
            </Text>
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
