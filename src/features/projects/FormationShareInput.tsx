import { useEffect, useState } from "react";
import { Badge, Box, Button, Callout, Checkbox, Flex, Spinner, Text, TextArea, Tooltip } from "@radix-ui/themes";
import { BattleActorIcon } from "../../components/common/BattleActorIcon";
import { MashSelect } from "../../components/common/MashSelect";
import { convertFileSrc, invoke } from "../../tauri";
import type { FormationShareMember, FormationSharePreview } from "../../types/formationShare";

import type { useFormationShareDraft } from "./useFormationShareDraft";

interface Props {
  grandMode: boolean;
  chaldeaDraft: ReturnType<typeof useFormationShareDraft>["chaldeaDraft"];
  text: string;
  preview: FormationSharePreview | null;
  busy: "preview" | "import" | null;
  error: string | null;
  onChange: (text: string) => void;
  onRetry: () => void;
}

function MemberAvatar({ member }: { member: FormationShareMember }) {
  const [source, setSource] = useState<string | undefined>();
  const { servantId, servantVariantKey, faceId } = member;
  useEffect(() => {
    if (servantId === null) return;
    let cancelled = false;
    void invoke<string | null>("get_servant_face_path", {
      servantId, variantKey: servantVariantKey, faceId,
    }).then((path) => {
      if (!cancelled) setSource(path ? convertFileSrc(path) : undefined);
    }).catch(() => { if (!cancelled) setSource(undefined); });
    return () => { cancelled = true; };
  }, [servantId, servantVariantKey, faceId]);

  const label = `第${member.position}位 · ${member.name}${member.isSupport ? "（助战）" : ""}`;
  return <Tooltip content={label}>
    <Box role="listitem" aria-label={label} flexShrink="0">
      <BattleActorIcon kind="servant" src={source} label={label} isSupport={member.isSupport} />
    </Box>
  </Tooltip>;
}

export function FormationShareInput({ text, preview, busy, error, onChange, onRetry, chaldeaDraft, grandMode }: Props) {
  return <Flex direction="column" gap="3">
    <label>
      <Text as="div" size="2" mb="2" weight="medium">导入编队（可选）</Text>
      <TextArea
        aria-label="导入编队"
        placeholder="粘贴 Mash 分享码、Chaldea 链接或队伍 ID"
        value={text}
        disabled={busy === "import"}
        rows={3}
        className="formation-share-code"
        onChange={(event) => onChange(event.target.value)}
      />
    </label>
    {busy === "preview" && <Flex align="center" gap="2" role="status"><Spinner size="1" /><Text size="2" color="gray">正在读取编队…</Text></Flex>}
    {error && <Callout.Root color="red" role="alert">
      <Flex direction="column" align="start" gap="2">
        <Callout.Text>{error}</Callout.Text>
        <Button type="button" size="1" variant="soft" disabled={busy !== null} onClick={onRetry}>重新读取</Button>
      </Flex>
    </Callout.Root>}
    {preview && <div role="list" aria-label="编队成员" className="formation-share-members">
      {preview.members.map((member) => <MemberAvatar key={`${member.position}:${member.servantId}:${member.servantVariantKey}:${member.faceId}`} member={member} />)}
    </div>}
    {preview?.chaldea && <ChaldeaDetails preview={preview} draft={chaldeaDraft} grandMode={grandMode} disabled={busy === "import"} />}
  </Flex>;
}

function ChaldeaDetails({ preview, draft, grandMode, disabled }: {
  preview: FormationSharePreview;
  draft: Props["chaldeaDraft"];
  grandMode: boolean;
  disabled: boolean;
}) {
  const info = preview.chaldea;
  if (!info) return null;
  const { turns, warnings, supportSlot, supportChoices } = info;
  const showWaves = !grandMode && turns.length > 1;
  const { newWaves, setNewWaves, lineupOnly, setLineupOnly, changeSupport } = draft;
  return <Flex direction="column" gap="2">
    <Flex align="center" gap="2" wrap="wrap">
      <Badge>Chaldea{info.teamId && ` #${info.teamId}`}</Badge>
      {info.questId && <Text size="1" color="gray">关卡 {info.questId}</Text>}
      <Text size="2">{turns.length ? `${turns.length} 回合` : "仅阵容"}</Text>
    </Flex>
    <Flex gap="2" align="center">
      <Box flexShrink="0"><Text size="2">助战</Text></Box>
      <Box flexGrow="1" minWidth="0">
        <MashSelect label="助战位置" value={String(supportSlot)} disabled={disabled}
          onValueChange={value => changeSupport(Number(value))}>
          {preview.members.filter(m => supportChoices.includes(m.position)).map(m =>
            <MashSelect.Item key={m.position} value={String(m.position)}>第 {m.position} 位 · {m.name}</MashSelect.Item>)}
        </MashSelect>
      </Box>
    </Flex>
    {warnings.length > 0 && <Callout.Root color="amber" size="1" role="status">
      <Flex direction="column" gap="1">
        {warnings.map((warning, i) => <Callout.Text key={i}>{warning}</Callout.Text>)}
      </Flex>
    </Callout.Root>}
    {turns.length > 0 && <>
      <Text as="label" size="2">
        <Flex align="center" gap="2">
          <Checkbox checked={lineupOnly} disabled={disabled} onCheckedChange={value => setLineupOnly(value === true)} />
          仅导入阵容
        </Flex>
      </Text>
      {!lineupOnly && <details className="chaldea-turns">
        <summary>核对指令{showWaves && `与分面（共 ${newWaves.filter(Boolean).length} 面）`}</summary>
        <Flex direction="column" gap="2" mt="2">
          {showWaves && <Text size="1" color="gray">模拟记录未标明分面。默认每回合进入下一面，补刀回合请取消勾选。</Text>}
          {turns.map((turn, i) => <Box key={i}>
            <Flex align="center" justify="between" gap="1" wrap="wrap">
              <Text size="2" weight="medium">第 {i + 1} 回合</Text>
              {showWaves && i > 0 && <Text as="label" size="2">
                <Checkbox aria-label={`第 ${i + 1} 回合进入下一面`} disabled={disabled} checked={newWaves[i]}
                  onCheckedChange={value => setNewWaves(old => old.map((start, j) => i === j ? value === true : start))} /> 进入下一面
              </Text>}
            </Flex>
            <Text as="div" color="gray" size="2" mt="1">{turn}</Text>
          </Box>)}
        </Flex>
      </details>}
    </>}
  </Flex>;
}
