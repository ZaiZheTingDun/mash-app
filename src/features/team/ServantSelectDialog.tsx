import { usePickerScroll, usePickerViewport } from "./usePickerViewport";
import { useServantSearch } from "./useServantSearch";
import { Dialog, PickerHeader } from "../../components/common/MashDialog";
import { useState, useMemo, useRef, useCallback, useContext, useEffect, useLayoutEffect } from "react";
import { CatalogRevision } from "../catalogRevision";
import {
  Flex,
  Button,
  IconButton,
  Text,
  TextField,
  Tooltip,
} from "@radix-ui/themes";
import { invoke, convertFileSrc } from "../../tauri";
import { LayoutGrid, List, Scaling, Search } from "lucide-react";
import type { Servant } from "../../types/servant";
import type { ServantPickerAction, ServantPickerSettings } from "../../types/appUiSettings";
import { PortraitSelectDialog } from "./PortraitSelectDialog";
import { CLASS_FILTER_OPTIONS, getServantClassIcon, normalizeClassFilter } from "./servantClassIcons";

interface ServantSelectDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSelect: (servant: Servant) => void;
  servants: Servant[];
  /**
   * Servant ids to hide from the picker. Used by the team-builder to
   * prevent the same servant from being picked into two non-support
   * slots at once. Defaults to nothing-disabled, so callers (like the
   * support slot) that want to allow duplicates can simply omit it.
   */
  disabledIds?: number[];
  defaultClassFilter?: string;
  portraitRefreshKey?: number;
  onPortraitSaved?: () => void;
}

const RARITY_FILTER_OPTIONS = [null, 5, 4, 3, 2, 1] as const;
const GRID_SIZES = {
  small: { label: "小", faceSize: 48, nextLabel: "中" },
  medium: { label: "中", faceSize: 64, nextLabel: "大" },
  large: { label: "大", faceSize: 80, nextLabel: "小" },
} as const;
const GRID_MAX_COLUMNS = 8;
const GRID_GAP = 8;
const OVERSCAN = 4;

function displayCnName(servant: Servant): string {
  return servant.name_cn_server?.trim() || servant.name_cn;
}

function wheelOption(list: HTMLElement, x: number, y: number) {
  const target = document.elementFromPoint(x, y);
  if (!target || !list.contains(target)) return;
  const hovered = target.closest('[role="option"]');
  if (hovered) return hovered;

  // In grid gaps keep a visible selection, or choose the closest visible face.
  const visibleTop = list.getBoundingClientRect().top + list.clientTop;
  const visibleBottom = visibleTop + list.clientHeight;
  let nearest: Element | undefined;
  let distance = Infinity;
  for (const option of list.querySelectorAll('[role="option"]')) {
    const box = option.getBoundingClientRect();
    if (box.bottom <= visibleTop || box.top >= visibleBottom) continue;
    if (option.getAttribute("aria-selected") === "true") return;
    const d = Math.hypot(box.x + box.width / 2 - x, box.y + box.height / 2 - y);
    if (d < distance) {
      nearest = option;
      distance = d;
    }
  }
  return nearest;
}

export function ServantSelectDialog({
  open,
  onOpenChange,
  onSelect,
  servants,
  disabledIds,
  defaultClassFilter,
  portraitRefreshKey,
  onPortraitSaved,
}: ServantSelectDialogProps) {
  const [search, setSearch] = useState("");
  const revision = useContext(CatalogRevision);
  const [pickerSettings, setPickerSettings] = useState<ServantPickerSettings | null>(null);
  const [savingPickerSettings, setSavingPickerSettings] = useState(false);
  const [pickerSettingsError, setPickerSettingsError] = useState<string | null>(null);
  const { measure, ...viewport } = usePickerViewport(60, 5);
  const [classFilter, setClassFilter] = useState(
    normalizeClassFilter(defaultClassFilter)
  );
  const [rarityFilter, setRarityFilter] = useState<number | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const [scrollTop, setScrollTop] = useState(0);
  const [faceSrcByKey, setFaceSrcByKey] = useState<Record<string, string | null>>({});
  const [portraitTarget, setPortraitTarget] = useState<Servant | null>(null);
  const [localPortraitRefreshKey, setLocalPortraitRefreshKey] = useState(0);
  const searchRef = useRef<HTMLInputElement>(null);
  const composing = useRef(false);
  const scrollRef = useRef<HTMLDivElement>(null);
  const wheelPointer = useRef<{ x: number; y: number } | null>(null);
  const lastFaceRefreshToken = useRef<string | null>(null);

  const classOptions = useMemo(
    () => [
      CLASS_FILTER_OPTIONS[0],
      ...CLASS_FILTER_OPTIONS.slice(1).filter((option) =>
        servants.some((servant) => option.servantClasses.includes(servant.class))
      ),
    ],
    [servants]
  );
  // Hide already-picked servants entirely. Filtering (vs disabling) keeps
  // keyboard navigation simple — every visible item is selectable, so we
  // never have to skip-over disabled rows on ArrowUp/Down.
  const candidates = useMemo(() => {
    const blocked = new Set(disabledIds ?? []);
    const selectedClass = CLASS_FILTER_OPTIONS.find(option => option.value === classFilter);
    return servants.filter(s =>
      !blocked.has(s.id)
      && (!selectedClass?.value || selectedClass.servantClasses.includes(s.class))
      && (rarityFilter === null || s.rarity === rarityFilter)
    );
  }, [servants, classFilter, rarityFilter, disabledIds]);
  const { results: filtered, loading, failed } = useServantSearch(open, search, candidates, revision);

  useEffect(() => {
    if (!classFilter) return;
    if (!classOptions.some((option) => option.value === classFilter)) {
      setClassFilter("");
    }
  }, [classFilter, classOptions]);

  const safeActiveIndex =
    filtered.length === 0 ? 0 : Math.min(activeIndex, filtered.length - 1);

  const isGrid = pickerSettings?.layout === "grid";
  const gridSize = pickerSettings ? GRID_SIZES[pickerSettings.gridSize] : null;
  const columns = isGrid && gridSize
    ? Math.max(1, Math.min(
      GRID_MAX_COLUMNS,
      Math.floor((viewport.width + GRID_GAP) / (gridSize.faceSize + 8 + GRID_GAP)),
    ))
    : 1;
  const rowHeight = isGrid && gridSize ? gridSize.faceSize + 8 + GRID_GAP : viewport.rowHeight;
  const rowCount = Math.ceil(filtered.length / columns);

  const startIndex = Math.max(
    0,
    Math.floor(scrollTop / rowHeight) - OVERSCAN
  ) * columns;
  const endIndex = Math.min(
    filtered.length,
    (Math.ceil((scrollTop + viewport.height) / rowHeight) + OVERSCAN) * columns
  );
  const visible = useMemo(
    () => filtered.slice(startIndex, endIndex),
    [filtered, startIndex, endIndex]
  );

  const faceEntries = useMemo(
    () =>
      visible.map((s) => ({
        variantKey: s.variantKey,
        id: s.id,
        faceId: s.faceId ?? null,
      })),
    [visible]
  );

  useEffect(() => {
    const refreshToken = `${revision}:${portraitRefreshKey ?? 0}:${localPortraitRefreshKey}`;
    const forceRefresh = lastFaceRefreshToken.current !== refreshToken;
    const missing = forceRefresh
      ? faceEntries
      : faceEntries.filter((entry) => !(entry.variantKey in faceSrcByKey));
    if (missing.length === 0) return;
    let cancelled = false;
    Promise.all(
      missing.map((entry) =>
        invoke<string | null>("get_servant_face_path", {
          servantId: entry.id,
          faceId: entry.faceId,
          variantKey: entry.variantKey,
        })
          .then((path) => [entry.variantKey, path ? convertFileSrc(path) : null] as const)
          .catch(() => [entry.variantKey, null] as const)
      )
    ).then((results) => {
      if (cancelled) return;
      lastFaceRefreshToken.current = refreshToken;
      setFaceSrcByKey((prev) => {
        const next = forceRefresh ? {} : { ...prev };
        for (const [variantKey, src] of results) {
          next[variantKey] = src;
        }
        return next;
      });
    });
    return () => {
      cancelled = true;
    };
    // `faceSrcByKey` is intentionally excluded; this effect should fetch
    // only when the visible id set or a portrait refresh key changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [faceEntries, portraitRefreshKey, localPortraitRefreshKey, revision]);

  const resetScroll = useCallback(() => {
    wheelPointer.current = null;
    setScrollTop(0);
    if (scrollRef.current) {
      scrollRef.current.scrollTop = 0;
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    composing.current = false;
    let cancelled = false;
    setPickerSettings(null);
    setPickerSettingsError(null);
    invoke<ServantPickerSettings>("get_servant_picker_settings")
      .then((settings) => {
        if (cancelled) return;
        setPickerSettings(settings);
        setActiveIndex(0);
        resetScroll();
      })
      .catch((error: unknown) => {
        if (!cancelled) setPickerSettingsError(`读取显示设置失败：${String(error)}`);
      });
    return () => { cancelled = true; };
  }, [open, resetScroll]);

  const changePickerSettings = async (action: ServantPickerAction) => {
    if (!pickerSettings || savingPickerSettings) return;
    setSavingPickerSettings(true);
    setPickerSettingsError(null);
    try {
      const saved = await invoke<ServantPickerSettings>("update_servant_picker_settings", { action });
      setPickerSettings(saved);
      setActiveIndex(0);
      resetScroll();
    } catch (error) {
      setPickerSettingsError(`保存显示设置失败：${String(error)}`);
    } finally {
      setSavingPickerSettings(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    setClassFilter(normalizeClassFilter(defaultClassFilter));
  }, [open, defaultClassFilter]);

  useEffect(() => {
    if (!open) return;
    setActiveIndex(0);
    resetScroll();
  }, [open, defaultClassFilter, revision, resetScroll]);

  const handleSelect = useCallback(
    (servant: Servant) => {
      onSelect(servant);
      onOpenChange(false);
      setSearch("");
      setActiveIndex(0);
      resetScroll();
    },
    [onSelect, onOpenChange, resetScroll]
  );

  const handleOpenChange = useCallback(
    (nextOpen: boolean) => {
      onOpenChange(nextOpen);
      if (nextOpen) {
        setClassFilter(normalizeClassFilter(defaultClassFilter));
        setActiveIndex(0);
        resetScroll();
        return;
      }
      if (!nextOpen) {
        setSearch("");
        setClassFilter("");
        setRarityFilter(null);
        setActiveIndex(0);
        resetScroll();
      }
    },
    [defaultClassFilter, onOpenChange, resetScroll]
  );

  const ensureVisible = usePickerScroll(scrollRef, safeActiveIndex, viewport.height, rowHeight, columns);

  // Hit-test only after a wheel scroll has mounted the new virtual rows.
  // A stationary pointer must not override a search reset or keyboard navigation.
  useLayoutEffect(() => {
    const pointer = wheelPointer.current;
    wheelPointer.current = null;
    const list = scrollRef.current;
    if (!pointer || !list || list.contains(document.activeElement)) return;
    const option = wheelOption(list, pointer.x, pointer.y);
    if (option) setActiveIndex(Number(option.getAttribute("aria-posinset")) - 1);
  }, [scrollTop]);

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent, index = safeActiveIndex) => {
      wheelPointer.current = null;
      if (!filtered.length) return;
      const fromSearch = e.currentTarget instanceof HTMLInputElement;
      // WebKit can end composition before dispatching the confirming keydown.
      if (fromSearch && (composing.current || e.nativeEvent.isComposing || e.keyCode === 229)) return;
      if (e.key === "Enter") {
        e.preventDefault();
        handleSelect(filtered[index]);
        return;
      }

      let offset: number;
      switch (e.key) {
        case "ArrowDown": offset = columns; break;
        case "ArrowUp": offset = -columns; break;
        case "ArrowLeft":
        case "ArrowRight":
          if (!isGrid || fromSearch) return;
          offset = e.key === "ArrowRight" ? 1 : -1;
          break;
        default: return;
      }
      e.preventDefault();
      const next = Math.max(0, Math.min(index + offset, filtered.length - 1));
      setActiveIndex(next);
      ensureVisible(next);
      const list = scrollRef.current;
      if (!fromSearch && list) {
        // The adjacent row is in overscan. Move focus before scrolling unmounts the old row.
        list.querySelector<HTMLButtonElement>(`[aria-posinset="${next + 1}"]`)?.focus({ preventScroll: true });
        setScrollTop(list.scrollTop);
      }
    },
    [filtered, safeActiveIndex, handleSelect, ensureVisible, columns, isGrid]
  );

  return (
    <Dialog.Root open={open} onOpenChange={handleOpenChange}>
      <Dialog.Content maxWidth="620px" className="servant-dialog" aria-describedby={undefined}
        onOpenAutoFocus={event => { event.preventDefault(); searchRef.current?.focus(); }}>
        <PickerHeader title="选择从者" count={loading ? undefined : filtered.length + " 位"} />

        <Flex align="center" gap="2" className="servant-search-row">
          <TextField.Root
            ref={searchRef}
            aria-label="搜索从者"
            placeholder="搜索从者名称、别名或宝具"
            size="2"
            value={search}
            onCompositionStart={() => { composing.current = true; }}
            onCompositionEnd={() => { composing.current = false; }}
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
          {isGrid && gridSize && (
            <Tooltip content={`头像大小：${gridSize.label}，点击切换为${gridSize.nextLabel}`}>
              <Button
                variant="ghost"
                color="gray"
                className="servant-grid-size"
                aria-label={`调整头像大小（当前：${gridSize.label}）`}
                disabled={savingPickerSettings}
                onClick={() => void changePickerSettings("cycleGridSize")}
              >
                <Scaling size={16} strokeWidth={1.75} aria-hidden="true" />{gridSize.label}
              </Button>
            </Tooltip>
          )}
          <div className="servant-layout" role="group" aria-label="从者布局">
            {(["list", "grid"] as const).map(layout => {
              const label = layout === "list" ? "切换为列表布局" : "切换为网格布局";
              const selected = (layout === "grid") === isGrid;
              const LayoutIcon = layout === "list" ? List : LayoutGrid;
              return (
                <Tooltip key={layout} content={label}>
                  <IconButton
                    type="button"
                    variant="ghost"
                    color="gray"
                    aria-label={label}
                    aria-pressed={selected}
                    disabled={!pickerSettings || savingPickerSettings}
                    onClick={() => { if (!selected) void changePickerSettings("toggleLayout"); }}
                  >
                    <LayoutIcon size={16} strokeWidth={1.75} aria-hidden="true" />
                  </IconButton>
                </Tooltip>
              );
            })}
          </div>
        </Flex>

        {pickerSettingsError && <Text size="1" color="red" role="alert">{pickerSettingsError}</Text>}
        {failed && <Text size="1" color="amber" role="status">增强搜索暂不可用，已改用原文搜索。修改搜索词可重试。</Text>}

        <Flex gap="2" className="servant-filter-row">
          <div
            className="servant-class-filter-grid"
            role="group"
            aria-label="职阶筛选"
          >
            {classOptions.map((option) => {
              const selected = classFilter === option.value;
              return (
                <button
                  key={option.value || "all"}
                  type="button"
                  className="servant-class-filter-button"
                  aria-label={option.label}
                  aria-pressed={selected}
                  title={option.label}
                  onClick={() => {
                    setClassFilter(option.value);
                    setActiveIndex(0);
                    resetScroll();
                  }}
                >
                  <img
                    className="servant-class-filter-icon silver"
                    src={option.icon}
                    alt=""
                  />
                  <img
                    className="servant-class-filter-icon gold"
                    src={option.selectedIcon}
                    alt=""
                  />
                </button>
              );
            })}
          </div>
          <div
            className="servant-rarity-filter-grid"
            role="group"
            aria-label="稀有度筛选"
          >
            {RARITY_FILTER_OPTIONS.map((rarity) => {
              const selected = rarityFilter === rarity;
              const label = rarity === null ? "全部稀有度" : `★${rarity}`;
              return (
                <button
                  key={rarity ?? "all"}
                  type="button"
                  className={`servant-rarity-filter-button${selected ? " selected" : ""}`}
                  aria-label={label}
                  aria-pressed={selected}
                  title={label}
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
        </Flex>

        <div
          className="servant-list-scroll"
          data-grid-size={isGrid ? pickerSettings?.gridSize : undefined}
          ref={scrollRef}
          onWheel={e => {
            if (e.deltaY) wheelPointer.current = { x: e.clientX, y: e.clientY };
          }}
          onMouseLeave={() => { wheelPointer.current = null; }}
          onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        >
          <div className="picker-probe" aria-hidden ref={measure} />
          {filtered.length === 0 ? (
            <Flex align="center" justify="center" py="6">
              <Text size="2" color="gray" role="status">
                {loading ? "正在搜索从者…" : "未找到匹配的从者"}
              </Text>
            </Flex>
          ) : (
            <div
              style={{
                height: rowCount * rowHeight,
                position: "relative",
              }}
              className={isGrid ? "servant-options-grid" : undefined}
              role="listbox"
              aria-label="从者列表"
            >
              {visible.map((servant, i) => {
                const index = startIndex + i;
                const classIcon = getServantClassIcon(servant);
                const option = (
                  <button
                    key={servant.variantKey}
                    role="option"
                    aria-posinset={index + 1}
                    aria-setsize={filtered.length}
                    aria-selected={index === safeActiveIndex}
                    aria-label={isGrid ? displayCnName(servant) : undefined}
                    className={`servant-option ${index === safeActiveIndex ? "focused" : ""}`}
                    style={{
                      position: "absolute",
                      top: Math.floor(index / columns) * rowHeight,
                      left: `calc(${index % columns} * (100% + ${GRID_GAP}px) / ${columns})`,
                      width: `calc((100% - ${(columns - 1) * GRID_GAP}px) / ${columns})`,
                      height: rowHeight - (isGrid ? GRID_GAP : 0),
                    }}
                    onFocus={() => setActiveIndex(index)}
                    onKeyDown={event => handleKeyDown(event, index)}
                    onClick={() => handleSelect(servant)}
                    onContextMenu={(event) => {
                      event.preventDefault();
                      event.stopPropagation();
                      setPortraitTarget(servant);
                    }}
                    onMouseMove={() => {
                      // Remounting results under a stationary mouse also fires mouseenter.
                      wheelPointer.current = null;
                      if (index !== safeActiveIndex && !scrollRef.current?.contains(document.activeElement)) {
                        setActiveIndex(index);
                      }
                    }}
                  >
                    <div className="servant-option-content">
                      <div
                        className="servant-face-frame"
                        style={isGrid && gridSize ? {
                          width: gridSize.faceSize,
                          height: gridSize.faceSize,
                          flexBasis: gridSize.faceSize,
                        } : undefined}
                      >
                        {faceSrcByKey[servant.variantKey] ? (
                          <img className="servant-face-image" src={faceSrcByKey[servant.variantKey] ?? ""} alt="" />
                        ) : (
                          <span>{servant.class.slice(0, 2)}</span>
                        )}
                        {isGrid && (
                          <img
                            className="servant-face-class-icon"
                            src={classIcon.icon}
                            alt={classIcon.label}
                            title={classIcon.label}
                          />
                        )}
                        {isGrid && <Text className="servant-rarity" aria-label={`稀有度 ${servant.rarity} 星`}>
                          {"★".repeat(servant.rarity)}
                        </Text>}
                      </div>
                      {!isGrid && <>
                        <div className="servant-option-text">
                          <span className="servant-option-name" title={displayCnName(servant)}>{displayCnName(servant)}</span>
                          <span className="servant-np-name" title={servant.noblePhantasmName ?? "宝具未记录"}>
                            {servant.noblePhantasmName ?? "宝具未记录"}
                          </span>
                        </div>
                        <span className="servant-list-stars" aria-label={`稀有度 ${servant.rarity} 星`}>
                          {"★".repeat(servant.rarity)}
                        </span>
                        <img src={classIcon.icon} alt={classIcon.label} title={classIcon.label} className="servant-option-class-icon" />
                      </>}
                    </div>
                  </button>
                );
                return isGrid ? (
                  <Tooltip
                    key={servant.variantKey}
                    delayDuration={1000}
                    disableHoverableContent
                    content={
                      <>
                        <Text weight="medium">{displayCnName(servant)}</Text>
                        <br />
                        宝具：{servant.noblePhantasmName ?? "宝具未记录"}
                      </>
                    }
                  >
                    {option}
                  </Tooltip>
                ) : option;
              })}
            </div>
          )}
        </div>
      </Dialog.Content>

      {portraitTarget && (
        <PortraitSelectDialog
          open
          onOpenChange={(nextOpen) => {
            if (!nextOpen) setPortraitTarget(null);
          }}
          servantId={portraitTarget.id}
          variantKey={portraitTarget.variantKey}
          servantName={displayCnName(portraitTarget)}
          onSaved={() => {
            setLocalPortraitRefreshKey((key) => key + 1);
            onPortraitSaved?.();
          }}
        />
      )}
    </Dialog.Root>
  );
}
