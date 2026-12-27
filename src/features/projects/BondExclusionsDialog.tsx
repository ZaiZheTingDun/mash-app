import { ListBulletIcon, PersonIcon } from "@radix-ui/react-icons";
import { Badge, Button, Flex, Text } from "@radix-ui/themes";
import { useMemo, useRef, useState, type RefObject } from "react";
import { Dialog } from "../../components/common/MashDialog";
import type { AutofillExclusion } from "../../types/bondAutofill";
import type { Servant } from "../../types/servant";
import { SERVER_LABELS, type Server } from "../../types/server";
import { getServantClassIcon } from "../team/servantClassIcons";
import { usePickerViewport } from "../team/usePickerViewport";
import { useServantFaceImages } from "../team/useServantFaceImages";

interface Props {
  server: Server;
  servants: Servant[];
  exclusions: AutofillExclusion[] | null;
  error: string;
  saving: boolean;
  loading: boolean;
  applying: boolean;
  onRemove: (id: number) => Promise<void>;
  onRetry: () => void;
}

export function BondExclusionsDialog({ triggerRef, ...props }: Props & { triggerRef: RefObject<HTMLButtonElement> }) {
  const [open, setOpen] = useState(false);
  return <Dialog.Root open={open} onOpenChange={next => { if (!props.saving) setOpen(next); }}>
    <Dialog.Trigger>
      <Button ref={triggerRef} variant="surface" color="gray" disabled={props.applying}>
        <ListBulletIcon />排除名单 <Badge>{props.exclusions?.length ?? "?"}</Badge>
      </Button>
    </Dialog.Trigger>
    <Dialog.Content maxWidth="480px" className="bond-exclusions">
      <Dialog.Title size="4">排除名单</Dialog.Title>
      <Dialog.Description size="2" color="gray" mb="3">
        当前账号 · {SERVER_LABELS[props.server]}，跨队伍保留，直到手动移除。
      </Dialog.Description>
      <ExclusionList {...props} />
    </Dialog.Content>
  </Dialog.Root>;
}

function ExclusionList({ servants, exclusions, error, saving, loading, onRemove, onRetry }: Props) {
  const [failure, setFailure] = useState("");
  const [scrollTop, setScrollTop] = useState(0);
  const done = useRef<HTMLButtonElement>(null);
  const { measure, rowHeight, height } = usePickerViewport(56, 6);
  const entries = useMemo(() => {
    if (!exclusions?.length) return [];
    const catalog = new Map<number, Servant>();
    for (const servant of servants) if (!catalog.has(servant.id)) catalog.set(servant.id, servant);
    return exclusions.map(({ servantId, cost }) => {
      const servant = catalog.get(servantId) ?? null;
      const name = servant?.name_cn || servant?.name_jp || `从者 #${servantId}`;
      const label = servant ? getServantClassIcon(servant).label : "职阶未知";
      return { servantId, cost, servant, name, label };
    });
  }, [exclusions, servants]);
  const visible = entries.slice(
    Math.max(0, Math.floor(scrollTop / rowHeight) - 2), Math.ceil((scrollTop + height) / rowHeight) + 2,
  );
  const faces = useServantFaceImages(visible.map(item => item.servant));

  async function remove(id: number) {
    setFailure("");
    try {
      await onRemove(id);
      requestAnimationFrame(() => done.current?.focus({ preventScroll: true }));
    } catch (e) {
      setFailure(String(e));
    }
  }

  return <>
    <div className="bond-candidates" onScroll={event => setScrollTop(event.currentTarget.scrollTop)}>
      <div className="bond-candidate" aria-hidden="true" ref={measure} />
      {entries.length > 0 && <Text as="p" size="1" color="gray" weight="medium" my="2">已排除 · {entries.length}</Text>}
      {entries.map(({ servantId, cost, servant, name, label }) => {
        const face = servant && faces[servant.variantKey];
        return <div key={servantId} className="bond-candidate">
          <div className="bond-thumb">
            {face ? <img className="bond-art" src={face} alt="" /> : <PersonIcon aria-hidden="true" />}
          </div>
          <div className="bond-candidate-info">
            <span className="bond-item-name" title={name}>{name}</span>
            <Text size="1" color="gray">{label} · Cost {cost ?? "待定"}</Text>
          </div>
          <Button size="1" variant="soft" color="gray" aria-label={`从排除名单移除${name}`}
            disabled={saving} onClick={() => void remove(servantId)}>
            移除
          </Button>
        </div>;
      })}
      {!entries.length && !error && !loading && <Text as="p" size="2" color="gray" mt="3">暂无已排除的从者</Text>}
    </div>
    {failure && <Text as="p" role="alert" size="2" color="red">{failure}</Text>}
    {error && <Flex align="center" gap="2" wrap="wrap" mt="2">
      <Text role="alert" size="2" color="amber">{error}{exclusions && " 这里显示上次读取的名单。"}</Text>
      <Button size="1" variant="soft" disabled={saving || loading} onClick={onRetry}>重新读取</Button>
    </Flex>}
    <Dialog.Actions mt="3">
      <Text role="status" mr="auto" color="gray" size="1">{saving ? "保存中…" : loading ? "正在读取名单…" : "修改后自动保存"}</Text>
      <Dialog.Close><Button ref={done} disabled={saving}>完成</Button></Dialog.Close>
    </Dialog.Actions>
  </>;
}
