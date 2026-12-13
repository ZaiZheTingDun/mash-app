import { usePickerScroll, usePickerViewport } from "./usePickerViewport";
import { Dialog, PickerHeader } from "../../components/common/MashDialog";
import { DiamondSwitch } from "../../components/common/DiamondSwitch";
import { MashSelect } from "../../components/common/MashSelect";
import type { Servant } from "../../types/servant";
import { getServantClassIcon } from "./servantClassIcons";
import { useServantFaceImages } from "./useServantFaceImages";
import { convertFileSrc } from "../../tauri";
import { useState, useMemo, useRef, useCallback } from "react";
import {
  Flex,
  HoverCard,
  Text,
  TextField,
} from "@radix-ui/themes";
import { ChevronDown, Search } from "lucide-react";
import type {
  CraftEssence,
  CraftEssenceCategory,
  CraftEssenceBonusDetail,
} from "../../types/craftEssence";
import type { SupportGrandBondCeMode } from "../../types/project";
import { useCeCards } from "./contentGridAssets";
import { useCraftEssencePickerData } from "./useCraftEssencePickerData";

function BonusContent({ detail }: { detail: CraftEssenceBonusDetail }) {
  return <span className="ce-bonus-effect">
    {detail.icons?.map((icon) => <img key={icon.path} className="ce-bonus-item-icon" src={convertFileSrc(icon.path)} alt={icon.name} title={icon.name} />)}
    <span>{detail.text}</span>
  </span>;
}

interface CraftEssenceSelectDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSelect: (ce: CraftEssence) => void;
  craftEssences: CraftEssence[];
  mlbRequired?: boolean;
  onMlbRequiredChange?: (required: boolean) => void;
  grandBondCeMode?: SupportGrandBondCeMode;
  onGrandBondCeModeChange?: (mode: SupportGrandBondCeMode) => void;
  disabledIds?: number[];
  grandBondOnly?: boolean;
  servantId?: number | null;
  owner?: Servant | null;
}

const OVERSCAN = 4;
const RARITY_FILTER_OPTIONS = [null, 5, 4, 3, 2, 1] as const;

const CATEGORY_FILTER_OPTIONS: {
  value: CraftEssenceCategory | "recommended" | null;
  label: string;
}[] = [
  { value: null, label: "全部类型" },
  { value: "recommended", label: "推荐" },
  { value: "normal", label: "常规" },
  { value: "manaExchange", label: "魔力棱镜/进阶关卡礼装" },
  { value: "event", label: "活动礼装" },
  { value: "eventReward", label: "活动报酬礼装" },
];

function craftEssenceSearchText(ce: CraftEssence) {
  return [ce.name, ...(ce.nameAliases ?? []), ce.nameLink ?? ""]
    .join(" ")
    .toLowerCase();
}

function CraftEssenceCardThumbnail({
  craftEssence,
  src,
}: {
  craftEssence: CraftEssence;
  src: string;
}) {
  return (
    <HoverCard.Root openDelay={150} closeDelay={100}>
      <HoverCard.Trigger>
        <span className="ce-card-thumbnail-trigger">
          <img className="ce-card-thumbnail" src={src} alt="" />
        </span>
      </HoverCard.Trigger>
      <HoverCard.Content
        className="ce-card-preview"
        side="left"
        align="center"
        sideOffset={8}
      >
        <img src={src} alt={`${craftEssence.name} 卡面预览`} />
      </HoverCard.Content>
    </HoverCard.Root>
  );
}

/**
 * Picker for craft essences. Modeled after `ServantSelectDialog` but
 * simpler: Rust normalizes the catalog and owns recommendation eligibility.
 * `disabledIds` only prevents selecting the same CE twice inside one
 * managed support slot; duplicate CEs across different team slots remain
 * valid.
 *
 * The CE catalog has ~2600 entries, so we render the list with a tiny
 * fixed-row-height windowed renderer instead of mounting every option.
 * Only the rows visible in the results viewport (+ overscan) are mounted,
 * keeping open/scroll snappy.
 */
export function CraftEssenceSelectDialog(props: CraftEssenceSelectDialogProps) {
  return props.open ? (
    <OpenCraftEssenceSelectDialog
      key={props.grandBondOnly ? `bond:${props.servantId ?? "none"}` : "normal"}
      {...props}
    />
  ) : null;
}

function OpenCraftEssenceSelectDialog({
  open,
  onOpenChange,
  onSelect,
  craftEssences: fallbackCatalog,
  mlbRequired,
  onMlbRequiredChange,
  grandBondCeMode,
  onGrandBondCeModeChange,
  disabledIds = [],
  grandBondOnly = false,
  servantId = null,
  owner,
}: CraftEssenceSelectDialogProps) {
  const { craftEssences, recommendedIds, bonusDetails, emptyReason, loading, error } =
    useCraftEssencePickerData(fallbackCatalog, grandBondOnly, servantId);
  const [search, setSearch] = useState("");
  const [categoryFilter, setCategoryFilter] =
    useState<CraftEssenceCategory | "recommended" | null>("recommended");
  const [rarityFilter, setRarityFilter] = useState<number | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const [scrollTop, setScrollTop] = useState(0);
  const { measure, ...viewport } = usePickerViewport(46, 7);
  const faces = useServantFaceImages(grandBondOnly && owner ? [owner] : []);
  const searchRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  const filtered = useMemo(() => {
    const byId = new Map(craftEssences.map((ce) => [ce.id, ce]));
    const candidates = !grandBondOnly && categoryFilter === "recommended"
      ? recommendedIds.map((id) => byId.get(id)).filter((ce): ce is CraftEssence => ce !== undefined)
      : craftEssences;
    const categoryAndRarityFiltered = candidates.filter((ce) => {
      if (!grandBondOnly && categoryFilter !== null && categoryFilter !== "recommended" && ce.category !== categoryFilter) return false;
      if (!grandBondOnly && rarityFilter !== null && ce.rarity !== rarityFilter) return false;
      return true;
    });
    if (!search.trim()) return categoryAndRarityFiltered;
    const q = search.toLowerCase().trim();
    return categoryAndRarityFiltered.filter((ce) =>
      craftEssenceSearchText(ce).includes(q)
    );
  }, [craftEssences, recommendedIds, grandBondOnly, search, categoryFilter, rarityFilter]);
  const disabledIdSet = useMemo(() => new Set(disabledIds), [disabledIds]);

  // Clamp at read-time rather than via a setState-in-effect (which the
  // lint rule rejects). The stored `activeIndex` may briefly exceed the
  // current `filtered.length` when the search shrinks the list; we just
  // never render past the end.
  const safeActiveIndex =
    filtered.length === 0
      ? 0
      : Math.min(activeIndex, filtered.length - 1);

  const startIndex = Math.max(
    0,
    Math.floor(scrollTop / viewport.rowHeight) - OVERSCAN
  );
  const endIndex = Math.min(
    filtered.length,
    Math.ceil((scrollTop + viewport.height) / viewport.rowHeight) + OVERSCAN
  );
  const visible = filtered.slice(startIndex, endIndex);
  const ceCardSrcById = useCeCards(visible.map((ce) => ce.id));

  const resetScroll = useCallback(() => {
    setScrollTop(0);
    if (scrollRef.current) {
      scrollRef.current.scrollTop = 0;
    }
  }, []);

  const handleSelect = useCallback(
    (ce: CraftEssence) => {
      if (disabledIdSet.has(ce.id)) return;
      onSelect(ce);
      onOpenChange(false);
      setSearch("");
      setCategoryFilter("recommended");
      setRarityFilter(null);
      setActiveIndex(0);
      resetScroll();
    },
    [
      disabledIdSet,
      onSelect,
      onOpenChange,
      resetScroll,
    ]
  );

  const handleOpenChange = useCallback(
    (nextOpen: boolean) => {
      onOpenChange(nextOpen);
      if (!nextOpen) {
        setSearch("");
        setCategoryFilter("recommended");
        setRarityFilter(null);
        setActiveIndex(0);
        resetScroll();
      }
    },
    [onOpenChange, resetScroll]
  );

  const ensureVisible = usePickerScroll(scrollRef, safeActiveIndex, viewport.height, viewport.rowHeight);

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (filtered.length === 0) return;

      switch (e.key) {
        case "ArrowDown": {
          e.preventDefault();
          const next = Math.min(
            safeActiveIndex + 1,
            filtered.length - 1
          );
          setActiveIndex(next);
          ensureVisible(next);
          break;
        }
        case "ArrowUp": {
          e.preventDefault();
          const prev = Math.max(safeActiveIndex - 1, 0);
          setActiveIndex(prev);
          ensureVisible(prev);
          break;
        }
        case "Enter": {
          e.preventDefault();
          if (filtered[safeActiveIndex]) {
            handleSelect(filtered[safeActiveIndex]);
          }
          break;
        }
      }
    },
    [filtered, safeActiveIndex, handleSelect, ensureVisible]
  );

  const mlb = onMlbRequiredChange && (
    <label className="ce-select-option">
      满破礼装
      <DiamondSwitch checked={mlbRequired ?? true} onCheckedChange={onMlbRequiredChange} />
    </label>
  );

  if (grandBondOnly) {
    const ce = filtered[0];
    const taken = ce && disabledIdSet.has(ce.id);
    const face = owner && faces[owner.variantKey];
    return (
      <Dialog.Root open={open} onOpenChange={handleOpenChange}>
        <Dialog.Content maxWidth="436px" className="bond-picker" aria-describedby={undefined}
          onOpenAutoFocus={event => {
            const panel = event.currentTarget as HTMLElement;
            event.preventDefault();
            (panel.querySelector<HTMLElement>(".bond-choice:enabled") ?? panel).focus();
          }}>
          <PickerHeader title="选择冠位牵绊礼装" />
          {servantId != null && (
            <div className="bond-owner">
              {face && <img src={face} alt="" />}
              <div>
                <strong>{owner?.name_cn_server?.trim() || owner?.name_cn || "#" + servantId}</strong>
                <div>{onGrandBondCeModeChange ? "助战" : "自有"}{owner && " · " + getServantClassIcon(owner).label}</div>
              </div>
            </div>
          )}
          {mlb && <div className="bond-conditions">
            {mlb}
            {onGrandBondCeModeChange && (
              <div className="bond-mode">
                牵绊形态
                <span className="bond-mode-select">
                  <MashSelect label="冠位牵绊礼装形态" value={grandBondCeMode ?? "any"}
                    onValueChange={value => onGrandBondCeModeChange(value as SupportGrandBondCeMode)}>
                    <MashSelect.Item value="any">任意</MashSelect.Item>
                    <MashSelect.Item value="bond">原始牵绊</MashSelect.Item>
                    <MashSelect.Item value="bondNp">冠位连接牵绊</MashSelect.Item>
                  </MashSelect>
                  <ChevronDown size={13} strokeWidth={1.75} aria-hidden="true" />
                </span>
              </div>
            )}
          </div>}
          {loading || error || !ce ? (
            <p role={error ? "alert" : "status"}>
              {loading ? "正在加载礼装…" : error ? "加载牵绊礼装失败：" + error : emptyReason ?? "未找到该从者的牵绊礼装数据"}
            </p>
          ) : (
            <button type="button" className="bond-choice" disabled={taken}
              ref={node => {
                if (node && !taken && document.activeElement === node.closest('[role="dialog"]')) node.focus();
              }}
              onClick={() => handleSelect(ce)}>
              {ceCardSrcById[ce.id] && <CraftEssenceCardThumbnail craftEssence={ce} src={ceCardSrcById[ce.id]!} />}
              <span><strong>{ce.name}</strong><small>#{ce.id}</small></span>
              <span className="bond-choice-action">{taken ? "已选择" : "选择"}</span>
            </button>
          )}
        </Dialog.Content>
      </Dialog.Root>
    );
  }

  return (
    <Dialog.Root open={open} onOpenChange={handleOpenChange}>
      <Dialog.Content maxWidth="620px" className="servant-dialog" aria-describedby={undefined}
        onOpenAutoFocus={event => { event.preventDefault(); searchRef.current?.focus(); }}>
        <PickerHeader title="选择礼装" count={loading ? undefined : filtered.length + " 张"} />

        <TextField.Root
          ref={searchRef}
          aria-label="搜索礼装"
          placeholder="搜索礼装名称"
          size="2"
          value={search}
          onChange={(e) => {
            setSearch(e.target.value);
            setActiveIndex(0);
            resetScroll();
          }}
          onKeyDown={handleKeyDown}
          className="servant-search"
        >
          <TextField.Slot>
            <Search size={16} strokeWidth={1.75} aria-hidden="true" />
          </TextField.Slot>
        </TextField.Root>

        <div className="ce-filter-row">
          <div
            className="ce-category-filter-grid"
            role="group"
            aria-label="礼装类型筛选"
          >
            {CATEGORY_FILTER_OPTIONS.map((option) => {
              const selected = categoryFilter === option.value;
              return (
                <button
                  key={option.value ?? "all"}
                  type="button"
                  className={`ce-filter-button${selected ? " selected" : ""}`}
                  aria-label={option.label}
                  aria-pressed={selected}
                  onClick={() => {
                    setCategoryFilter(option.value);
                    setActiveIndex(0);
                    resetScroll();
                  }}
                >
                  {option.label}
                </button>
              );
            })}
          </div>
        </div>
        <div className="ce-rarity-row">
          <div
            className="ce-rarity-filter-grid"
            role="group"
            aria-label="礼装星级筛选"
          >
            {RARITY_FILTER_OPTIONS.map((rarity) => {
              const selected = rarityFilter === rarity;
              const label = rarity === null ? "全部星级" : `★${rarity}`;
              return (
                <button
                  key={rarity ?? "all"}
                  type="button"
                  className={`ce-filter-button${selected ? " selected" : ""}`}
                  aria-label={label}
                  aria-pressed={selected}
                  onClick={() => {
                    setRarityFilter(rarity);
                    setActiveIndex(0);
                    resetScroll();
                  }}
                >
                  {rarity === null ? "全部" : `★${rarity}`}
                </button>
              );
            })}
          </div>
          {mlb}
        </div>

        {error && <Text as="p" size="2" color="red">加载礼装推荐失败：{error}</Text>}

        <div
          className="ce-list-scroll"
          ref={scrollRef}
          onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        >
          <div className="picker-probe" aria-hidden ref={measure} />
          {loading || filtered.length === 0 ? (
            <Flex align="center" justify="center" py="6">
              <Text size="2" color="gray">
                {loading ? "正在加载礼装…" : emptyReason ?? "未找到匹配的礼装"}
              </Text>
            </Flex>
          ) : (
            <div
              style={{
                height: filtered.length * viewport.rowHeight,
                position: "relative",
              }}
              role="listbox"
              aria-label="礼装列表"
            >
              {visible.map((ce, i) => {
                const index = startIndex + i;
                const cardSrc = ceCardSrcById[ce.id];
                return (
                  <button
                    key={ce.id}
                    role="option"
                    aria-selected={index === safeActiveIndex}
                    aria-disabled={disabledIdSet.has(ce.id)}
                    disabled={disabledIdSet.has(ce.id)}
                    className={`servant-option ${index === safeActiveIndex ? "focused" : ""}`}
                    style={{
                      position: "absolute",
                      top: index * viewport.rowHeight,
                      left: 0,
                      right: 0,
                      height: viewport.rowHeight,
                    }}
                    onClick={() => handleSelect(ce)}
                    onMouseEnter={() => setActiveIndex(index)}
                  >
                    <div className="ce-option-content">
                      {cardSrc && (
                        <CraftEssenceCardThumbnail craftEssence={ce} src={cardSrc} />
                      )}
                      <div className="ce-option-text">
                        <Text className="ce-option-number">#{ce.id}</Text>
                        <Text size="2" weight="medium" className="ce-option-name" title={ce.name}>
                          {ce.name}
                        </Text>
                      </div>
                      {bonusDetails[ce.id]?.length > 0 && (
                        <HoverCard.Root openDelay={150}>
                          <HoverCard.Trigger>
                            <Text size="1" color="gray" className="ce-bonus-summary" tabIndex={0}>
                              {bonusDetails[ce.id].map((detail, i) => <span key={i}>
                                {i > 0 && "；"}<BonusContent detail={detail} />
                              </span>)}
                            </Text>
                          </HoverCard.Trigger>
                          <HoverCard.Content maxWidth="440px">
                            <Flex direction="column" gap="2">
                              {bonusDetails[ce.id].map((detail, i) => (
                                <Text key={i} size="2"><BonusContent detail={detail} /></Text>
                              ))}
                            </Flex>
                          </HoverCard.Content>
                        </HoverCard.Root>
                      )}
                    </div>
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </Dialog.Content>
    </Dialog.Root>
  );
}
