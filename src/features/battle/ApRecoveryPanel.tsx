import { useLayoutEffect, useRef } from "react";
import { DndContext, PointerSensor, pointerWithin, useSensor, useSensors } from "@dnd-kit/core";
import { arrayMove, rectSortingStrategy, SortableContext, useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { DragHandleDots2Icon, MinusIcon, PlusIcon } from "@radix-ui/react-icons";
import { Box, Button, CheckboxCards, Text, TextField } from "@radix-ui/themes";
import { SectionHeading } from "../../components/common/SectionHeading";
import type { BattleApRecoveryItem, BattleApRecoveryLimits, RunSettingsPatch } from "../../types/project";
import { HelpTooltip } from "../../components/common/HelpTooltip";
import goldFruitImage from "../../../src-tauri/resources/images/item_fruit_golden.png";
import silverFruitImage from "../../../src-tauri/resources/images/item_fruit_silver.png";
import bronzeFruitImage from "../../../src-tauri/resources/images/item_fruit_bronzed_cobalt.png";
import copperFruitImage from "../../../src-tauri/resources/images/item_fruit_bronze.png";
import saintQuartzImage from "../../../src-tauri/resources/images/item_saint_quartz.png";

const OPTIONS = {
  gold: { label: "黄金果实", recovery: "+100% 行动力", image: goldFruitImage },
  silver: { label: "白银果实", recovery: "+50% 行动力", image: silverFruitImage },
  bronze: { label: "青铜果实", recovery: "+40 行动力", image: bronzeFruitImage },
  copper: { label: "赤铜果实", recovery: "+10 行动力", image: copperFruitImage },
  rainbow: { label: "圣晶石", recovery: "+100% 行动力", image: saintQuartzImage },
} satisfies Record<BattleApRecoveryItem, { label: string; recovery: string; image: string }>;

const MAX_AP_RECOVERY_LIMIT = 4_294_967_295;
const HELP = "拖动道具或聚焦后按左右键排序。按从左到右的顺序使用已勾选的道具，默认无限使用。点击「数量」设置本次上限。某种道具达到上限后会继续尝试其他已选道具，全部达到上限后停止。";

interface Props {
  order?: BattleApRecoveryItem[];
  items: BattleApRecoveryItem[];
  limits: Partial<BattleApRecoveryLimits>;
  disabled: boolean;
  onChange: (patch: RunSettingsPatch) => void;
}

export function ApRecoveryPanel({ order, items, limits, disabled, onChange }: Props) {
  // With no project, keep the same disabled placeholders as the rest of the form.
  const positions = order ?? (Object.keys(OPTIONS) as BattleApRecoveryItem[]);
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }));
  const cancelledDrag = useRef(false);
  function move(from: number, to: number) {
    if (!disabled && from >= 0 && to >= 0 && to < positions.length && from !== to) {
      onChange({ apRecoveryOrder: arrayMove(positions, from, to) });
    }
  }

  return (
    <Box className="battle-panel">
      <SectionHeading rail stacked english="AP RECOVERY"
        accessory={<HelpTooltip ariaLabel="行动力恢复说明" content={HELP} />}
      >
        行动力恢复
      </SectionHeading>
      <DndContext
        sensors={sensors}
        collisionDetection={pointerWithin}
        onDragCancel={() => { cancelledDrag.current = true; }}
        onDragEnd={({ active, over }) => {
          if (over) {
            move(positions.findIndex(item => item === active.id), positions.findIndex(item => item === over.id));
          }
        }}
      >
        <SortableContext items={positions} strategy={rectSortingStrategy}>
          <CheckboxCards.Root
            value={items}
            className="battle-recovery-cards"
            disabled={disabled}
            onPointerDownCapture={() => { cancelledDrag.current = false; }}
            onClickCapture={event => {
              // Escape can end a drag long before mouseup. Block the release
              // click on the label, but keep keyboard activation and new presses.
              if (!cancelledDrag.current || event.detail === 0) return;
              event.preventDefault();
              event.stopPropagation();
            }}
            onValueChange={value => onChange({ apRecoveryItems: value as BattleApRecoveryItem[] })}
          >
            {positions.map((item, index) => (
              <RecoveryOption
                key={item}
                item={item}
                checked={items.includes(item)}
                limit={limits[item] ?? null}
                disabled={disabled}
                onMove={delta => move(index, index + delta)}
                onChange={onChange}
              />
            ))}
          </CheckboxCards.Root>
        </SortableContext>
      </DndContext>
    </Box>
  );
}

interface OptionProps extends Pick<Props, "disabled" | "onChange"> {
  item: BattleApRecoveryItem;
  checked: boolean;
  limit: number | null;
  onMove: (delta: number) => void;
}

function RecoveryOption({ item, checked, limit, disabled, onMove, onChange }: OptionProps) {
  const { label, recovery, image } = OPTIONS[item];
  const { setNodeRef, listeners, transform, transition, isDragging, index } = useSortable({ id: item, disabled });
  const checkbox = useRef<HTMLButtonElement>(null);
  const refocus = useRef(false);
  useLayoutEffect(() => {
    if (refocus.current) checkbox.current?.focus();
    refocus.current = false;
  }, [index]);

  const setLimit = (value: number | null) => {
    const normalized = value == null ? null : Math.min(MAX_AP_RECOVERY_LIMIT, Math.max(1, value));
    onChange({ apRecoveryLimits: { [item]: normalized } });
  };

  return (
    <div
      ref={setNodeRef}
      className={`battle-recovery-option ${checked ? "is-selected" : ""} ${checked && limit != null ? "is-limited" : ""}`}
      style={{ transform: CSS.Transform.toString(transform), transition }}
      data-dragging={isDragging || undefined}
    >
      <div className="battle-recovery-pick" {...listeners}>
        <CheckboxCards.Item
          ref={checkbox}
          value={item}
          className="battle-recovery-card"
          aria-label={`${label} ${recovery}`}
          aria-keyshortcuts="ArrowLeft ArrowRight"
          onKeyDown={event => {
            if (disabled || isDragging || (event.key !== "ArrowLeft" && event.key !== "ArrowRight")) return;
            event.preventDefault();
            refocus.current = true;
            onMove(event.key === "ArrowLeft" ? -1 : 1);
          }}
          onBlur={() => { refocus.current = false; }}
        >
          {!disabled && <DragHandleDots2Icon className="battle-recovery-grip" aria-hidden />}
          <img src={image} alt="" draggable={false} className="battle-recovery-image" />
          <Text size="3" weight="bold">{label}</Text>
          <Text size="2" weight="bold" className="battle-recovery-amount">{recovery}</Text>
        </CheckboxCards.Item>
      </div>
      {checked && (
        <div className="battle-recovery-limit" aria-label={`${label}使用限制`}>
          <div className="battle-recovery-limit-modes">
            <button type="button" className={`battle-recovery-infinity ${limit == null ? "is-active" : ""}`}
              disabled={disabled} aria-pressed={limit == null}
              aria-label={limit == null ? `${label}无限使用` : `${label}当前限量使用，点击改为无限`}
              onClick={() => { if (limit != null) setLimit(null); }}>∞ 无限</button>
            <button type="button" className={`battle-recovery-infinity ${limit != null ? "is-active" : ""}`}
              disabled={disabled} aria-pressed={limit != null}
              aria-label={limit == null ? `${label}当前无限使用，点击设置数量` : `${label}数量使用`}
              onClick={() => { if (limit == null) setLimit(1); }}>数量</button>
          </div>
          {limit != null && (
            <div className="battle-recovery-counter">
              <Button
                color="indigo"
                disabled={disabled || limit <= 1}
                aria-label={`减少${label}使用数量`}
                onClick={() => setLimit(limit - 1)}
              >
                <MinusIcon width={15} height={15} />
              </Button>
              <TextField.Root
                className="battle-recovery-counter-value"
                type="number"
                min="1"
                max={String(MAX_AP_RECOVERY_LIMIT)}
                step="1"
                variant="soft"
                radius="none"
                inputMode="numeric"
                aria-label={`${label}使用数量`}
                value={limit}
                disabled={disabled}
                onChange={(event) => {
                  const parsed = Number(event.target.value);
                  if (Number.isInteger(parsed) && parsed > 0) {
                    setLimit(parsed);
                  }
                }}
              />
              <Button
                color="indigo"
                disabled={disabled || limit >= MAX_AP_RECOVERY_LIMIT}
                aria-label={`增加${label}使用数量`}
                onClick={() => setLimit(limit + 1)}
              >
                <PlusIcon width={15} height={15} />
              </Button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
