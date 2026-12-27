import { MinusIcon, Pencil1Icon, PersonIcon, PlusIcon } from "@radix-ui/react-icons";
import { Button, Flex, IconButton, Text, TextField } from "@radix-ui/themes";
import { useRef, useState } from "react";
import { Dialog } from "../../components/common/MashDialog";
import type { AutofillBond } from "../../types/bondAutofill";

interface Props {
  name: string;
  face: string | null | undefined;
  bond: AutofillBond;
  disabled: boolean;
  onSave: (rank: number | null) => Promise<void>;
  fallbackFocus: () => void;
}

export function BondRankDialog({ name, face, bond, disabled, onSave, fallbackFocus }: Props) {
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const value = Number(draft);
  const valid = draft !== "" && Number.isSafeInteger(value) && value >= 0;

  async function save(rank: number | null) {
    setSaving(true);
    setError("");
    try {
      await onSave(rank);
      setOpen(false);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  return <Dialog.Root open={open} onOpenChange={next => {
    if (saving) return;
    if (next) {
      setDraft(bond.rank?.toString() ?? "");
      setError("");
    }
    setOpen(next);
  }}>
    <Dialog.Trigger>
      <Button ref={trigger} className="bond-rank-trigger" variant="ghost" size="1" color={bond.manual ? "amber" : "gray"} disabled={disabled}
        aria-label={`修改${name}的牵绊等级，当前 ${bond.rank ?? "?"} 级`}
        aria-description={bond.manual ? "等级已修改" : undefined}>
        <span className="bond-rank-value">牵绊 <span className="bond-rank-current">{bond.rank ?? "?"}</span>/{bond.cap ?? "?"}</span>
        <Pencil1Icon />
      </Button>
    </Dialog.Trigger>
    <Dialog.Content maxWidth="430px" onOpenAutoFocus={event => {
      event.preventDefault();
      input.current?.focus();
      input.current?.select();
    }} onCloseAutoFocus={event => {
      // Recalculating after a save can replace this servant's entire row.
      if (!trigger.current?.isConnected || trigger.current.disabled) {
        event.preventDefault();
        fallbackFocus();
      }
    }}>
      <Dialog.Title size="4">修改牵绊等级</Dialog.Title>
      <Flex gap="3" align="center" mb="4">
        <div className="bond-thumb">
          {face ? <img className="bond-art" src={face} alt="" /> : <PersonIcon aria-hidden="true" />}
        </div>
        <div>
          <Text weight="medium">{name}</Text>
          <Dialog.Description size="2" color="gray" mb="0">
            抓包等级 {bond.captured ?? "未知"} · {bond.cap == null ? "上限待定" : `已开放至 ${bond.cap} 级`}
          </Dialog.Description>
        </div>
      </Flex>
      <form onSubmit={event => {
        event.preventDefault();
        if (valid && !saving) void save(value);
      }}>
        <Flex gap="2" align="center" wrap="wrap" mb="3">
          <Text as="label" size="2" htmlFor="bond-rank" mr="auto">当前牵绊等级</Text>
          <Flex gap="1" align="center">
            <IconButton type="button" aria-label="减少一级" variant="surface" disabled={saving || value <= 0}
              onClick={() => setDraft(String(Math.max(value - 1, 0)))}><MinusIcon /></IconButton>
            <TextField.Root id="bond-rank" ref={input} className="bond-rank" type="number" step="1" min="0"
              value={draft} disabled={saving} onChange={event => setDraft(event.target.value)} />
            <IconButton type="button" aria-label="增加一级" variant="surface" disabled={saving}
              onClick={() => setDraft(String(value + 1))}><PlusIcon /></IconButton>
          </Flex>
        </Flex>
        <Text as="p" color="gray" size="2">仅用于自动补全。下次同服抓包成功后，以新数据为准。</Text>
        {!valid && <Text as="p" color="amber" role="status" size="2">请输入非负整数。</Text>}
        {valid && bond.cap != null && value >= bond.cap && <Text as="p" color="amber" role="status" size="2">
          {value > bond.cap ? "高于抓包中的开放上限，个人收益暂计 0。" : "已达当前上限，个人收益计 0。"}
        </Text>}
        {error && <Text as="p" color="red" role="alert" size="2">{error}</Text>}
        <Dialog.Actions mt="4">
          {bond.manual && <Button type="button" variant="ghost" mr="auto" disabled={saving}
            onClick={() => void save(null)}>恢复抓包值</Button>}
          <Dialog.Close><Button type="button" variant="soft" color="gray" disabled={saving}>取消</Button></Dialog.Close>
          <Button type="submit" disabled={!valid || saving}>{saving ? "保存中…" : "保存并重算"}</Button>
        </Dialog.Actions>
      </form>
    </Dialog.Content>
  </Dialog.Root>;
}
