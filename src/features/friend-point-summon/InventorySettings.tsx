import { useState } from "react";
import { ChevronRightIcon, ExclamationTriangleIcon } from "@radix-ui/react-icons";
import { Button, Checkbox, Flex, RadioGroup, Text } from "@radix-ui/themes";
import { DiamondSwitch } from "../../components/common/DiamondSwitch";
import { Dialog } from "../../components/common/MashDialog";
import { SectionHeading } from "../../components/common/SectionHeading";
import type { FriendPointSummonOptions } from "../../types/friendPointSummon";

export type Inventory = Pick<FriendPointSummonOptions, "sellServants" | "emberStars" | "craftMode">;
type Category = "sale" | "craft";

const craftLabels = {
  qpEfficient: "制作丸子 · 节省 QP",
  fast: "制作丸子 · 快速策略",
};

function saleSummary({ sellServants, emberStars }: Inventory) {
  return [
    sellServants && "★1–3 从者",
    emberStars.length > 0 && `★${emberStars.join("、")} 狗粮`,
  ].filter(Boolean).join("、");
}

function SaleOptions({ draft, onChange }: { draft: Inventory; onChange: (value: Inventory) => void }) {
  const { sellServants, emberStars } = draft;
  return (
    <>
      <Flex align="center" justify="between" gap="3" wrap="wrap" py="3">
        <Flex direction="column" gap="1">
          <Text as="label" weight="medium" htmlFor="sell-servants">出售从者</Text>
          <Text size="2" color="gray">★1–3 剑、弓、枪、骑、术、杀、狂</Text>
        </Flex>
        <DiamondSwitch id="sell-servants" checked={sellServants}
          onCheckedChange={checked => onChange({ ...draft, sellServants: checked })} />
      </Flex>
      <Flex align="center" justify="between" gap="3" wrap="wrap" py="3" className="friend-ember-row">
        <Flex direction="column" gap="1">
          <Text weight="medium">出售狗粮</Text>
          <Text size="2" color="gray">按星级选择经验值卡，不含芙芙</Text>
        </Flex>
        <Flex gap="4" wrap="wrap">
          {[2, 3, 4, 5].map(star => (
            <Flex key={star} asChild align="center" gap="1">
              <label>
                <Checkbox aria-label={`出售 ${star} 星狗粮`} checked={emberStars.includes(star)}
                  onCheckedChange={checked => onChange({
                    ...draft,
                    emberStars: checked === true
                      ? [...emberStars, star].sort((a, b) => a - b)
                      : emberStars.filter(value => value !== star),
                  })} />
                ★{star}
              </label>
            </Flex>
          ))}
        </Flex>
      </Flex>
      <Text asChild size="2" color={saleSummary(draft) ? "red" : "gray"}>
        <Flex gap="2" align="center" mt="2">
          <ExclamationTriangleIcon aria-hidden style={{ flexShrink: 0 }} />
          自动确认变还，出售后无法撤回，也不会保留最后一张。请先锁定要保留的卡。游戏内自动变还设置不变。
        </Flex>
      </Text>
    </>
  );
}

interface InventoryProps {
  cleanupOnly: boolean;
  value: Inventory;
  onChange?: (value: Inventory) => void;
}

function InventoryRow({ category, cleanupOnly, value, onChange }: InventoryProps & { category: Category }) {
  const [draft, setDraft] = useState(value);
  const sale = category === "sale";
  const title = sale
    ? (cleanupOnly ? "灵基变还" : "从者仓满时")
    : (cleanupOnly ? "概念礼装强化" : "礼装仓满时");
  const off = cleanupOnly ? "不处理" : "停止召唤";
  const scope = saleSummary(value);
  const action = sale
    ? scope && (cleanupOnly ? "出售已选类别" : "自动变还")
    : value.craftMode && craftLabels[value.craftMode];
  const description = sale
    ? (scope ? `${scope} · 出售后无法撤回，不保留最后一张` : "可出售低星从者和指定星级的狗粮")
    : (action ? "消耗未锁定的 ★1、★2 礼装和 QP" : "可使用未锁定的 ★1、★2 礼装和 QP 制作丸子");

  if (!onChange) {
    return (
      <Flex className="friend-inventory-row" align="center" justify="between" gap="3" wrap="wrap">
        <Text className="friend-inventory-title">{title}</Text>
        <Text className="friend-inventory-action">{sale && scope ? `${action} · ${scope}` : action || off}</Text>
      </Flex>
    );
  }

  return (
    <Dialog.Root onOpenChange={open => { if (open) setDraft(value); }}>
      <Dialog.Trigger>
        <button type="button" className="friend-inventory-row" aria-label={title} aria-describedby={`friend-${category}-description friend-${category}-action`}>
          <Flex as="span" direction="column" gap="1">
            <Text className="friend-inventory-title">{title}</Text>
            <Text id={`friend-${category}-description`} color={sale && scope ? "red" : "gray"} className="friend-inventory-description">
              {description}
            </Text>
          </Flex>
          <Flex as="span" align="center" gap="2" id={`friend-${category}-action`} className="friend-inventory-action" data-active={!!action}>
            {action || off}<ChevronRightIcon aria-hidden />
          </Flex>
        </button>
      </Dialog.Trigger>
      <Dialog.Content maxWidth="520px">
        <Dialog.Title>{title}</Dialog.Title>
        {sale ? (
          <>
            <Dialog.Description size="2" color="gray" mb="2">
              {cleanupOnly ? "选择本次要出售的卡，不勾选则跳过灵基变还。" : "不勾选时停止召唤。勾选后，仓满时仅出售以下类别。"}
            </Dialog.Description>
            <SaleOptions draft={draft} onChange={setDraft} />
          </>
        ) : (
          <>
            <Dialog.Description size="2" color="gray">
              {cleanupOnly ? "选择本次清理使用的制作策略。" : "满仓时调用「概念礼装强化」，完成后回到原友情池。"}
            </Dialog.Description>
            <RadioGroup.Root my="4" className="friend-craft-modes" value={draft.craftMode ?? "off"}
              onValueChange={mode => setDraft({ ...draft, craftMode: mode === "fast" || mode === "qpEfficient" ? mode : null })}>
              {[
                ["off", off, cleanupOnly ? "跳过礼装仓库" : "保留礼装，等待手动整理"],
                ["qpEfficient", craftLabels.qpEfficient, "先制作经验包，再集中强化"],
                ["fast", craftLabels.fast, "直接使用推荐素材，连续制作至素材耗尽或底卡不足"],
              ].map(([mode, label, detail]) => (
                <Flex asChild key={mode} align="baseline" gap="3">
                  <label>
                    <RadioGroup.Item value={mode} aria-label={label} />
                    <Flex as="span" direction="column" gap="1">
                      <Text weight="medium">{label}</Text>
                      <Text size="2" color="gray">{detail}</Text>
                    </Flex>
                  </label>
                </Flex>
              ))}
            </RadioGroup.Root>
            <Text size="2" color="gray">制作丸子会消耗未锁定的 ★1、★2 礼装和 QP。</Text>
          </>
        )}
        <Dialog.Actions mt="5">
          <Dialog.Close><Button variant="soft" color="gray">取消</Button></Dialog.Close>
          <Dialog.Close><Button onClick={() => onChange(draft)}>确定</Button></Dialog.Close>
        </Dialog.Actions>
      </Dialog.Content>
    </Dialog.Root>
  );
}

export function InventorySettings(props: InventoryProps) {
  const { cleanupOnly, value, onChange } = props;
  const title = cleanupOnly ? "清理项目" : "满仓处理";
  return (
    <section className="battle-panel" aria-label={title}>
      <SectionHeading rail stacked english={cleanupOnly ? "INVENTORY" : "CAPACITY"}>{title}</SectionHeading>
      <div>
        <InventoryRow {...props} category="sale" />
        <InventoryRow {...props} category="craft" />
      </div>
      {!cleanupOnly && onChange && (saleSummary(value) || value.craftMode) && (
        <Text className="friend-point-inset" size="2" color="gray">仅处理已满的仓库，清理后回到原友情池继续召唤。</Text>
      )}
    </section>
  );
}
