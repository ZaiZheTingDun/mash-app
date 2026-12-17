import { Dialog } from "../../components/common/MashDialog";
import { Badge, Button, Link, Text } from "@radix-ui/themes";
import type { AutofillSlot, BondBonus } from "../../types/bondAutofill";

interface Props {
  slot: AutofillSlot;
  name: string;
  names: string[];
  equipment: { label: string }[];
  ceName: (id: number) => string;
}

const percent = new Intl.NumberFormat("zh-CN", {
  style: "percent", signDisplay: "exceptZero", maximumFractionDigits: 4,
});

export function BondBonusLink({ slot, name, names, equipment, ceName }: Props) {
  function sourceLabel(bonus: BondBonus) {
    switch (bonus.kind) {
      case "equipment": return equipment[bonus.slot].label;
      case "rewardEquipment": return ceName(bonus.id);
      case "borrowed": return bonus.ids.map(ceName).join(" 或 ");
      case "guidance": return `${names[bonus.slot]} · 梦火的引导`;
      case "frontline": return "从者位于前排";
      case "startingSupport": return "助战位于前排";
    }
  }

  const total = percent.format(slot.after / 1_000_000 - 1);
  let equipmentAndGuidance = 0;
  let position = 0;
  for (const bonus of slot.bonuses) {
    if (bonus.kind === "frontline" || bonus.kind === "startingSupport") position += bonus.rate;
    else equipmentAndGuidance += bonus.rate;
  }
  return <Dialog.Root>
    <Dialog.Trigger>
      <Link asChild underline="always"><button type="button" className="bond-bonus-trigger"
        aria-label={`${name}的牵绊加成 ${total}`}>{total}</button></Link>
    </Dialog.Trigger>
    <Dialog.Content maxWidth="420px">
      <Dialog.Title size="4">{name}的牵绊加成</Dialog.Title>
      <Dialog.Description size="2" color="gray">补全后合计 {total}</Dialog.Description>
      {slot.bonuses.length > 0 ? <ul className="bond-bonus-list">
        {slot.bonuses.map((bonus, i) => <li key={i}>
          <span className="bond-bonus-source">
            <span>{sourceLabel(bonus)}</span>
            {(bonus.kind === "equipment" || bonus.kind === "rewardEquipment" || bonus.kind === "borrowed") && bonus.traitLabels?.map((label) =>
              <Badge key={label} size="1" variant="soft">{label}</Badge>
            )}
          </span><strong>{percent.format(bonus.rate / 10_000)}</strong>
        </li>)}
      </ul> : <Text as="p" size="2">当前没有生效的牵绊加成。</Text>}
      {equipmentAndGuidance > 0 && position > 0 && <Text as="p" size="2" color="gray">
        （1 {percent.format(equipmentAndGuidance / 10_000)}）×（1 {percent.format(position / 10_000)}）− 1 = {total}
      </Text>}
      <Dialog.Actions mt="4"><Dialog.Close><Button variant="soft">关闭</Button></Dialog.Close></Dialog.Actions>
    </Dialog.Content>
  </Dialog.Root>;
}
