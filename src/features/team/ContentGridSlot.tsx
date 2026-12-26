import { useRef } from "react";
import type { usePinnedSupport } from "./usePinnedSupport";
import { PinnedSupportPortrait, PinnedSupportPreview } from "./PinnedSupportCard";
import {
  ContextMenu,
  Flex,
  Text,
} from "@radix-ui/themes";
import { PlusIcon, PersonIcon } from "@radix-ui/react-icons";
import { arraySwap, useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import {
  CraftEssenceOverlay,
  GrandCraftEssenceOverlay,
} from "./ContentGridOverlays";

import { BondLimitTargetMenu, type BondLimitTargetMenuProps } from "./BondLimitTargetMenu";
import { MashSelect } from "../../components/common/MashSelect";
import { FormationLevels } from "./FormationLevels";
import type {
  EmptyGrandMode,
  SupportAppendSkillLevelMins,
  SupportGrandBondCeMode,
  SupportGrandCraftEssenceMlbRequired,
  SupportSkillLevelMins,
} from "../../types/project";
import type { EquippedCraftEssence, SlotItem } from "./contentGridTypes";

interface SortableSlotProps {
  slot: SlotItem;
  pin: ReturnType<typeof usePinnedSupport>;
  slotIndex: number;
  portraitSrc: string | null | undefined;
  craftEssences: EquippedCraftEssence[];
  ceCardSrcs: (string | null | undefined)[];
  supportGrandMode: boolean;
  supportGrandCraftEssenceGroups: EquippedCraftEssence[][];
  supportGrandCeCardSrcGroups: (string | null | undefined)[][];
  supportGrandCeMlbRequired: SupportGrandCraftEssenceMlbRequired;
  supportGrandBondCeMode: SupportGrandBondCeMode;
  emptyGrand?: { mode: EmptyGrandMode; onChange: (mode: EmptyGrandMode) => void };
  ownedGrand?: {
    craftEssenceGroups: EquippedCraftEssence[][];
    cardSrcGroups: (string | null | undefined)[][];
    onSelect: (index: number) => void;
    onClear: (index: number) => void;
  };
  mlbIconSrc: string | null | undefined;
  bondIconSrc: string | null | undefined;
  bondNpIconSrc: string | null | undefined;
  supportServantLevel: number | null | undefined;
  supportNpLevel: number | null | undefined;
  supportStarMapScore: number | null | undefined;
  supportGrandStarMapScore: number | null | undefined;
  supportSkillLevels: SupportSkillLevelMins;
  supportAppendSkillLevels: SupportAppendSkillLevelMins;
  onSelect: () => void;
  onCeSelect: () => void;
  onCeAdd: () => void;
  onCeManage: () => void;
  onCeClear: () => void;
  onGrandModeToggle?: () => void;
  bondLimitRelease?: BondLimitTargetMenuProps;
  onGrandCeSelect: (index: number) => void;
  onGrandCeAdd: (index: number) => void;
  onGrandCeManage: (index: number) => void;
  onGrandCeClear: (index: number) => void;
  onSupportSettingsOpen: () => void;
  onDeleteRequest?: () => void;
  onPortraitSettingsOpen?: () => void;
}

function rarityFrameClass(rarity: number): string {
  if (rarity >= 4) return "rarity-gold";
  if (rarity === 3) return "rarity-silver";
  if (rarity >= 1) return "rarity-brass";
  return "";
}

/**
 * One unified servant+CE card. It owns portrait rendering, support
 * badges, per-slot CE overlays, and the support requirement affordance.
 */
export function SortableSlot({
  slot,
  pin,
  slotIndex,
  portraitSrc,
  craftEssences,
  ceCardSrcs,
  supportGrandMode,
  supportGrandCraftEssenceGroups,
  supportGrandCeCardSrcGroups,
  supportGrandCeMlbRequired,
  supportGrandBondCeMode,
  emptyGrand,
  ownedGrand,
  mlbIconSrc,
  bondIconSrc,
  bondNpIconSrc,
  supportServantLevel,
  supportNpLevel,
  supportStarMapScore,
  supportGrandStarMapScore,
  supportSkillLevels,
  supportAppendSkillLevels,
  onSelect,
  onCeSelect,
  onCeAdd,
  onCeManage,
  onCeClear,
  onGrandModeToggle,
  bondLimitRelease,
  onGrandCeSelect,
  onGrandCeAdd,
  onGrandCeManage,
  onGrandCeClear,
  onSupportSettingsOpen,
  onDeleteRequest,
  onPortraitSettingsOpen,
}: SortableSlotProps) {
  const {
    attributes,
    listeners,
    setNodeRef,
    setActivatorNodeRef,
    transform,
    transition,
    isDragging,
  } = useSortable({
    id: slot.id,
    getNewIndex: ({ items, activeIndex, overIndex, id }) =>
      arraySwap(items, activeIndex, overIndex).indexOf(id),
  });

  const style = {
    transform: CSS.Transform.toString(transform),
    transition,
    opacity: isDragging ? 0.4 : 1,
    zIndex: isDragging ? 10 : undefined,
  };

  const { servant } = slot;
  const isSupport = slot.type === "support";
  const grandMode = isSupport ? supportGrandMode : ownedGrand != null;
  const rarityClass = servant ? rarityFrameClass(servant.rarity) : "";

  const activator = useRef<HTMLDivElement | null>(null);
  const target = pin?.target;
  const showConfig = !pin || target === null;

  const portrait = (
    <div
      ref={node => {
        activator.current = node;
        setActivatorNodeRef(node);
      }}
      className="formation-portrait-select"
      {...attributes}
      onPointerDown={(event) => {
        if (!(event.target as Element).closest("button")) listeners?.onPointerDown(event);
      }}
      onClick={showConfig ? onSelect : undefined}
    >
      <div className="slot-header">
        <span className="formation-slot-number">{String(slotIndex + 1).padStart(2, "0")}</span>
        {emptyGrand ? (
          <div className="empty-grand-mode"
            onPointerDown={(event) => event.stopPropagation()}
            onKeyDown={(event) => event.stopPropagation()}
            onClick={(event) => event.stopPropagation()}
          >
            <MashSelect size="1" label={`第 ${slotIndex + 1} 位补全模式`}
              value={emptyGrand.mode} onValueChange={(value) => emptyGrand.onChange(value as EmptyGrandMode)}>
              <MashSelect.Item value="normal">普通</MashSelect.Item>
              <MashSelect.Item value="grand">冠位</MashSelect.Item>
              <MashSelect.Item value="auto">自动</MashSelect.Item>
            </MashSelect>
          </div>
        ) : <span className="formation-servant-name" title={target ? undefined : servant?.name_cn}>{target ? "固定助战" : servant?.name_cn}</span>}
        {pin && target && <PinnedSupportPreview key={pin.projectId} projectId={pin.projectId} />}
      </div>
      <div
        className={`servant-portrait${servant || target ? " filled" : " empty"}${isSupport ? " support" : ""}${isSupport && showConfig && supportGrandMode ? " grand-support" : ""}${rarityClass ? ` ${rarityClass}` : ""}`}
      >
        {target ? (
          <PinnedSupportPortrait target={target} portraitSrc={portraitSrc} />
        ) : servant ? (
          portraitSrc ? (
            <img
              className="servant-portrait-img"
              src={portraitSrc}
              alt={servant.name_cn}
              draggable={false}
            />
          ) : (
            <Flex align="center" justify="center" className="servant-portrait-placeholder"><PersonIcon width={32} height={32} /></Flex>
          )
        ) : isSupport ? (
          <Flex
            direction="column"
            align="center"
            justify="center"
            gap="1"
            className="servant-portrait-placeholder"
          >
            <PersonIcon width={28} height={28} className="support-slot-icon" />
            <Text size="1" weight="medium" className="support-slot-label">
              {showConfig ? "助战" : pin.error ? "固定状态未知" : "正在读取助战…"}
            </Text>
          </Flex>
        ) : (
          <Flex
            direction="column"
            align="center"
            justify="center"
            gap="1"
            className="servant-portrait-placeholder"
          >
            <PlusIcon width={28} height={28} className="servant-slot-icon" />
            <Text size="1" color="gray">
              选择从者
            </Text>
          </Flex>
        )}
        {isSupport && showConfig && (
          <span className="support-corner-badge">支援</span>
        )}
        {showConfig && onGrandModeToggle && (
          <button
            type="button"
            className={`support-grand-toggle${grandMode ? " active" : ""}`}
            aria-pressed={grandMode}
            aria-label={grandMode ? "关闭冠位模式" : "开启冠位模式"}
            onClick={(event) => {
              event.stopPropagation();
              onGrandModeToggle();
            }}
          >
            冠位
          </button>
        )}
        {bondLimitRelease && <BondLimitTargetMenu {...bondLimitRelease} />}
      </div>
    </div>
  );

  const card = (
    <Flex direction="column" className={`slot-card${isSupport ? " is-support" : ""}${servant || target ? " is-filled" : " is-empty"}`}>
      {pin ? portrait : <ContextMenu.Trigger disabled={!servant}>{portrait}</ContextMenu.Trigger>}
      {target ? (
        <div className="pinned-support-names">
          <span title={target.masterName}><small>御主</small>{target.masterName || "未识别"}</span>
          <span title={target.servantName}><small>从者</small>{target.servantName || "未识别"}</span>
        </div>
      ) : (
        showConfig && (servant || isSupport || craftEssences.length > 0) && <div className="formation-card-details">
          {isSupport && (
            <FormationLevels onOpen={onSupportSettingsOpen} support level={supportServantLevel} np={supportNpLevel} skills={supportSkillLevels} append={supportAppendSkillLevels} starMapScore={supportStarMapScore} grandStarMapScore={supportGrandMode ? supportGrandStarMapScore : null} />
          )}
          {isSupport && supportGrandMode ? (
            <GrandCraftEssenceOverlay
              slot={slot}
              craftEssenceGroups={supportGrandCraftEssenceGroups}
              cardSrcGroups={supportGrandCeCardSrcGroups}
              mlbRequired={supportGrandCeMlbRequired}
              mlbIconSrc={mlbIconSrc}
              grandBondCeMode={supportGrandBondCeMode}
              bondIconSrc={bondIconSrc}
              bondNpIconSrc={bondNpIconSrc}
              onSelect={onGrandCeSelect}
              onAdd={onGrandCeAdd}
              onManage={onGrandCeManage}
              onClear={onGrandCeClear}
            />
          ) : ownedGrand ? (
            <GrandCraftEssenceOverlay
              slot={slot}
              {...ownedGrand}
              slotLabels={["普通礼装", "羁绊礼装", "冠位礼装"]}
            />
          ) : (
            <CraftEssenceOverlay
              slot={slot}
              craftEssences={craftEssences}
              cardSrcs={ceCardSrcs}
              mlbRequired={isSupport ? slot.craftEssenceMlbRequired ?? true : false}
              mlbIconSrc={mlbIconSrc}
              onSelect={onCeSelect}
              onAdd={isSupport ? onCeAdd : undefined}
              onManage={isSupport ? onCeManage : undefined}
              onClear={onCeClear}
            />
          )}
        </div>
      )}
    </Flex>
  );

  return (
    <div ref={setNodeRef} style={style} className="slot-drag-wrapper">
      <ContextMenu.Root>
        {pin ? <ContextMenu.Trigger>{card}</ContextMenu.Trigger> : card}
        <ContextMenu.Content>
          {pin && <ContextMenu.Item onSelect={() => { if (activator.current) pin.open(activator.current); }}>
            {target ? "重新选择助战" : "固定助战"}
          </ContextMenu.Item>}
          {servant && <ContextMenu.Item disabled={!onPortraitSettingsOpen} onSelect={onPortraitSettingsOpen}>
            立绘设置
          </ContextMenu.Item>}
          {(servant || target) && <ContextMenu.Separator />}
          {pin && target ? (
            <ContextMenu.Item onSelect={() => void pin.unpin()}>解除固定</ContextMenu.Item>
          ) : servant && (
            <ContextMenu.Item color="red" onSelect={onDeleteRequest}>删除</ContextMenu.Item>
          )}
        </ContextMenu.Content>
      </ContextMenu.Root>
    </div>
  );
}
