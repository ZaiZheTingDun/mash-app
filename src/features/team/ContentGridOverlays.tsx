import { useState } from "react";
import { Text } from "@radix-ui/themes";
import { Cross2Icon, PlusIcon } from "@radix-ui/react-icons";
import { useDraggable, useDroppable } from "@dnd-kit/core";
import { CSS, useCombinedRefs } from "@dnd-kit/utilities";
import type React from "react";
import { singleCraftEssenceToClear, type EquippedCraftEssence, type SlotItem } from "./contentGridTypes";
import type {
  CraftEssenceEndpoint,
  SupportGrandBondCeMode,
  SupportGrandCraftEssenceMlbRequired,
} from "../../types/project";

interface CraftEssenceOverlayProps {
  slot: SlotItem;
  craftEssences: EquippedCraftEssence[];
  cardSrcs: (string | null | undefined)[];
  mlbRequired: boolean;
  mlbIconSrc: string | null | undefined;
  onSelect: () => void;
  onAdd?: () => void;
  onManage?: () => void;
  onClear: () => void;
}

interface GrandCraftEssenceOverlayProps {
  slot: SlotItem;
  craftEssenceGroups: EquippedCraftEssence[][];
  cardSrcGroups: (string | null | undefined)[][];
  mlbRequired?: SupportGrandCraftEssenceMlbRequired;
  mlbIconSrc?: string | null;
  grandBondCeMode?: SupportGrandBondCeMode;
  bondIconSrc?: string | null;
  bondNpIconSrc?: string | null;
  slotLabels?: readonly string[];
  onSelect: (index: number) => void;
  onAdd?: (index: number) => void;
  onManage?: (index: number) => void;
  onClear: (index: number) => void;
}

type PlateProps = React.HTMLAttributes<HTMLDivElement> & {
  owner: SlotItem;
  index?: number;
  filled: boolean;
};

function CraftEssencePlate({ owner, index, filled, ...props }: PlateProps) {
  // Neither the dedicated bond slot nor ordinary support has a swap partner.
  if (index === 1 || (index == null && owner.type === "support")) {
    return <div {...props} />;
  }
  const endpoint: CraftEssenceEndpoint = { slotId: owner.id, position: index === 2 ? "third" : "first" };
  return <SwappablePlate endpoint={endpoint} group={owner.type} filled={filled} {...props} />;
}

function SwappablePlate({ endpoint, group, filled, ...props }: React.HTMLAttributes<HTMLDivElement> & {
  endpoint: CraftEssenceEndpoint;
  group: SlotItem["type"];
  filled: boolean;
}) {
  const id = `ce:${endpoint.position}:${endpoint.slotId}`;
  const data = { endpoint, group };
  const { setNodeRef: setDropRef, isOver } = useDroppable({ id, data });
  const { setNodeRef: setDragRef, listeners, transform, isDragging, activeNodeRect, over } =
    useDraggable({ id, data, disabled: !filled });
  const ref = useCombinedRefs(setDropRef, setDragRef);
  // Keep the hit boxes fixed. Only the occupied target travels back to the
  // source, which can have a different size (ordinary vs. grand).
  const returning = isOver && !isDragging && filled && activeNodeRect && over;
  const preview = returning ? {
    x: activeNodeRect.left - over.rect.left,
    y: activeNodeRect.top - over.rect.top,
    scaleX: activeNodeRect.width / over.rect.width,
    scaleY: activeNodeRect.height / over.rect.height,
  } : transform;

  return (
    <div
      {...props}
      ref={ref}
      onPointerDown={(event) => {
        if (!(event.target as Element).closest("button")) listeners?.onPointerDown(event);
      }}
      data-dragging={isDragging || undefined}
      style={{
        transform: CSS.Transform.toString(preview),
        transformOrigin: returning ? "top left" : undefined,
      }}
    />
  );
}

/**
 * Plate pinned to the bottom of the servant portrait, sized to the
 * natural CE card aspect (`--ce-card-aspect` in CSS).
 */
export function CraftEssenceOverlay({
  slot,
  craftEssences: selected,
  cardSrcs,
  mlbRequired,
  mlbIconSrc,
  onSelect,
  onAdd,
  onManage,
  onClear,
}: CraftEssenceOverlayProps) {
  const cardSrc = cardSrcs[0];
  const primary = selected[0] ?? null;
  const isStack = selected.length > 1;
  const visibleStackSize = Math.min(selected.length, 4);
  const handleClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (primary && onManage) {
      onManage();
    } else {
      onSelect();
    }
  };

  return (
    <CraftEssencePlate
      owner={slot}
      filled={primary != null}
      className={`ce-overlay${primary ? " filled" : " empty"}${isStack ? " stacked" : ""}`}
      onClick={handleClick}
      role="button"
      aria-label={
        primary
          ? isStack
            ? `礼装：${primary.name}等 ${selected.length} 张`
            : `礼装：${primary.name}`
          : "选择礼装"
      }
    >
      {isStack ? (
        <div className="ce-overlay-stack" aria-hidden>
          {selected.slice(0, 4).map((ce, index) => {
            const src = cardSrcs[index];
            return (
              <span
                className="ce-overlay-stack-card"
                key={ce.id}
                style={{
                  left: `${3 + (visibleStackSize - 1) * 10}px`,
                  right: "3px",
                  transform: `translateX(${-index * 10}px)`,
                  zIndex: 4 - index,
                }}
              >
                {src ? <img src={src} alt="" draggable={false} /> : ce.name}
              </span>
            );
          })}
          <span className="ce-overlay-count">{selected.length}</span>
        </div>
      ) : primary && cardSrc ? (
        <img
          className="ce-overlay-img"
          src={cardSrc}
          alt={primary.name}
          draggable={false}
        />
      ) : (
        <div className="ce-overlay-scrim">
          {primary ? (
            <Text
              size="1"
              weight="bold"
              align="center"
              className="ce-overlay-fallback-label"
              truncate
            >
              {primary.name}
            </Text>
          ) : (
            <PlusIcon width={20} height={20} className="ce-overlay-empty-icon" />
          )}
        </div>
      )}
      {!primary && (
        <>
          <span className="ce-overlay-corner tl" aria-hidden />
          <span className="ce-overlay-corner tr" aria-hidden />
          <span className="ce-overlay-corner bl" aria-hidden />
          <span className="ce-overlay-corner br" aria-hidden />
        </>
      )}
      {primary && (
        <>
          {onAdd && selected.length < 10 && (
            <button
              type="button"
              className="ce-overlay-add"
              aria-label="新增礼装"
              onClick={(e) => {
                e.stopPropagation();
                onAdd();
              }}
            >
              <PlusIcon width={11} height={11} />
            </button>
          )}
          <button
            type="button"
            className="ce-overlay-clear"
            aria-label={singleCraftEssenceToClear(selected) ? "清除礼装" : "清除全部礼装"}
            onClick={(e) => {
              e.stopPropagation();
              onClear();
            }}
          >
            <Cross2Icon width={11} height={11} />
          </button>
        </>
      )}
      {primary && mlbRequired && (
        mlbIconSrc ? (
          <img
            className="ce-condition-icon ce-condition-icon-mlb"
            src={mlbIconSrc}
            alt="满破"
            draggable={false}
          />
        ) : (
          <span className="ce-condition-badge ce-condition-icon-mlb">满</span>
        )
      )}
    </CraftEssencePlate>
  );
}

export function GrandCraftEssenceOverlay({
  slot,
  craftEssenceGroups,
  cardSrcGroups,
  mlbRequired,
  mlbIconSrc,
  grandBondCeMode = "any",
  bondIconSrc,
  bondNpIconSrc,
  slotLabels,
  onSelect,
  onAdd,
  onManage,
  onClear,
}: GrandCraftEssenceOverlayProps) {
  const [failedCardSrcs, setFailedCardSrcs] = useState<Record<number, string>>({});
  const bondSrc = grandBondCeMode === "bond" ? bondIconSrc : bondNpIconSrc;
  const bondLabel = grandBondCeMode === "bond" ? "原始牵绊" : "冠位连接牵绊";
  return (
    <div className="grand-ce-overlay" aria-label="冠位礼装设置">
      {craftEssenceGroups.map((craftEssences, index) => {
        const craftEssence = craftEssences[0] ?? null;
        const cardSrc = cardSrcGroups[index]?.[0];
        const label = slotLabels?.[index] ?? `冠位礼装 ${index + 1}`;
        const ceName = craftEssence?.name;
        const isStack = craftEssences.length > 1;
        const visibleStackSize = Math.min(craftEssences.length, 4);
        const showCardImage =
          craftEssence != null && cardSrc != null && failedCardSrcs[index] !== cardSrc;
        const open = craftEssence && index !== 1 && onManage ? onManage : onSelect;
        return (
          <CraftEssencePlate
            key={index}
            owner={slot}
            index={index}
            filled={ceName != null}
            className={`grand-ce-slot${ceName != null ? " filled" : " empty"}${isStack ? " stacked" : ""}`}
            role="button"
            tabIndex={0}
            aria-label={
              ceName != null
                ? isStack
                  ? `${label}：${ceName}等 ${craftEssences.length} 张`
                  : `${label}：${ceName}`
                : `选择${label}`
            }
            onClick={(event) => {
              event.stopPropagation();
              open(index);
            }}
            onKeyDown={(event) => {
              if (event.target === event.currentTarget && (event.key === "Enter" || event.key === " ")) {
                event.preventDefault();
                event.stopPropagation();
                open(index);
              }
            }}
          >
            {isStack ? (
              <div className="grand-ce-slot-stack" aria-hidden>
                {craftEssences.slice(0, 4).map((ce, stackIndex) => {
                  const src = cardSrcGroups[index]?.[stackIndex];
                  return (
                    <span
                      key={ce.id}
                      style={{
                        left: `${1 + (visibleStackSize - 1) * 5}px`,
                        right: "1px",
                        transform: `translateX(${-stackIndex * 5}px)`,
                        zIndex: 4 - stackIndex,
                      }}
                    >
                      {src ? <img src={src} alt="" draggable={false} /> : ce.name}
                    </span>
                  );
                })}
                <b>{craftEssences.length}</b>
              </div>
            ) : showCardImage ? (
              <img
                className="grand-ce-slot-img"
                src={cardSrc}
                alt={craftEssence.name}
                draggable={false}
                onError={() => {
                  setFailedCardSrcs((prev) => ({ ...prev, [index]: cardSrc }));
                }}
              />
            ) : (
              <span className="grand-ce-slot-scrim">
                {!slotLabels && <span className="grand-ce-slot-index">{index + 1}</span>}
                <span className="grand-ce-slot-label">
                  {ceName ?? slotLabels?.[index] ?? "选择礼装"}
                </span>
              </span>
            )}
            {craftEssence && onAdd && index !== 1 && craftEssences.length < 10 && (
              <button
                type="button"
                className="grand-ce-slot-add"
                aria-label={`新增${label}`}
                onClick={(event) => {
                  event.stopPropagation();
                  onAdd(index);
                }}
              >
                <PlusIcon width={10} height={10} />
              </button>
            )}
            {ceName != null && (
              <button
                type="button"
                className="grand-ce-slot-clear"
                aria-label={`清除${label}`}
                onClick={(event) => {
                  event.stopPropagation();
                  onClear(index);
                }}
              >
                <Cross2Icon width={10} height={10} />
              </button>
            )}
            {craftEssence && mlbRequired?.[index] && (
              mlbIconSrc ? (
                <img
                  className="ce-condition-icon ce-condition-icon-mlb"
                  src={mlbIconSrc}
                  alt="满破"
                  draggable={false}
                />
              ) : (
                <span className="ce-condition-badge ce-condition-icon-mlb">满</span>
              )
            )}
            {craftEssence && index === 1 && grandBondCeMode !== "any" && (
              bondSrc ? (
                <img
                  className="ce-condition-icon ce-condition-icon-bond"
                  src={bondSrc}
                  alt={bondLabel}
                  draggable={false}
                />
              ) : (
                <span className="ce-condition-badge ce-condition-icon-bond">绊</span>
              )
            )}
          </CraftEssencePlate>
        );
      })}
    </div>
  );
}
