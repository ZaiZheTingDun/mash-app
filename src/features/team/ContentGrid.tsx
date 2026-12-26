import { AlertDialog } from "../../components/common/MashDialog";
import { useState } from "react";
import { Box, Button, Text } from "@radix-ui/themes";
import {
  DndContext,
  pointerWithin,
  PointerSensor,
  useSensor,
  useSensors,
  type CollisionDetection,
  type DragEndEvent,
} from "@dnd-kit/core";
import {
  SortableContext,
  arraySwap,
  rectSwappingStrategy,
} from "@dnd-kit/sortable";
import { ServantSelectDialog } from "./ServantSelectDialog";
import { CraftEssenceSelectDialog } from "./CraftEssenceSelectDialog";
import { CraftEssenceManageDialog } from "./CraftEssenceManageDialog";
import { useCeCards, usePortraits } from "./contentGridAssets";
import { SortableSlot } from "./ContentGridSlot";
import { SupportSettingsDialog } from "./SupportSettingsDialog";
import { PortraitSelectDialog } from "./PortraitSelectDialog";
import { PinnedSupportPicker } from "./PinnedSupportPicker";
import { usePinnedSupport } from "./usePinnedSupport";
import {
  grandClassToServantClass,
  normalizeSupportAppendSkillLevels,
  normalizeSupportGrandCraftEssenceIdLists,
  normalizeSupportGrandCraftEssenceIds,
  normalizeSupportGrandCraftEssenceMlbRequired,
  normalizeSupportSkillLevels,
} from "./supportSettingsModel";
import { singleCraftEssenceToClear, type EquippedCraftEssence, type SlotItem } from "./contentGridTypes";
import type { Servant } from "../../types/servant";
import type { CraftEssence } from "../../types/craftEssence";
import { DUPLICATE_OWNED_SERVANT } from "../../types/project";
import type {
  Project,
  ProjectPatch,
  FormationChange,
  CraftEssenceEndpoint,
  OwnedGrandSlotChange,
  SupportGrandBondCeMode,
  SupportGrandCraftEssenceIdLists,
  SupportGrandCraftEssenceIds,
  SupportGrandCraftEssenceMlbRequired,
  GrandClassDefinition,
} from "../../types/project";
import mlbIconSrc from "../../../src-tauri/resources/images/icon_mlb_mark.png";
import grandBondIconSrc from "../../../src-tauri/resources/images/icon_grand_bond_ce.png";
import grandBondNpIconSrc from "../../../src-tauri/resources/images/icon_grand_bond_ce_np.png";

export type { SlotItem } from "./contentGridTypes";

type ManagedCeTarget = { type: "slot"; slotId: string } | { type: "grand"; index: number };
type OwnedGrandCeTarget = {
  type: "ownedGrand";
  slotId: string;
  servantId: number;
  position: "bondCraftEssence" | "grandCraftEssence";
};
type CeTarget = ManagedCeTarget | OwnedGrandCeTarget;

// Whole cards, owned equipment and support groups overlap in the grid.
// The pointer must be inside a compatible target, never just near one.
const formationCollision: CollisionDetection = (args) => {
  const group = args.active.data.current?.group;
  const hits = pointerWithin({
    ...args,
    droppableContainers: args.droppableContainers.filter(item => item.data.current?.group === group),
  });
  // Keep the sortable card following the pointer in the gaps. A drop on
  // its own ID is a no-op. Equipment is draggable even without a hit.
  return !group && !hits.length ? [{ id: args.active.id }] : hits;
};

interface ContentGridProps {
  servants: Servant[];
  craftEssences: CraftEssence[];
  slots: SlotItem[];
  onFormationChange: (change: FormationChange | { type: "deleteServant"; slotId: string }) => Promise<void>;
  activeProject: Project | null;
  pinSupportEnabled?: boolean;
  needsProjectFieldRetry?: (projectId: string, field: string) => boolean;
  grandClassDefinitions?: GrandClassDefinition[];
  onUpdateActiveProject: (patch: ProjectPatch) => Promise<void>;
  /** Only servers whose bond-cap screens are recognized offer the setting. */
  bondLimitReleaseSupported?: boolean;
  onUpdateOwnedGrandSlot: (
    projectId: string, slotId: string, servantId: number, change: OwnedGrandSlotChange,
  ) => Promise<void>;
}

export function ContentGrid({
  servants,
  craftEssences,
  slots,
  onFormationChange,
  activeProject,
  pinSupportEnabled = false,
  needsProjectFieldRetry,
  grandClassDefinitions = [],
  onUpdateActiveProject,
  bondLimitReleaseSupported = false,
  onUpdateOwnedGrandSlot,
}: ContentGridProps) {
  const [dialogOpen, setDialogOpen] = useState(false);
  const [activeSlotId, setActiveSlotId] = useState<string | null>(null);
  const [ceDialogOpen, setCeDialogOpen] = useState(false);
  const [activeCeTarget, setActiveCeTarget] = useState<CeTarget | null>(null);
  const [cePickerMode, setCePickerMode] = useState<"single" | "add" | "replace">(
    "single"
  );
  const [ceReplaceId, setCeReplaceId] = useState<number | null>(null);
  const [ceManageTarget, setCeManageTarget] = useState<ManagedCeTarget | null>(null);
  const [ceManageOpen, setCeManageOpen] = useState(false);
  const [supportSettingsOpen, setSupportSettingsOpen] = useState(false);

  const [deleteTargetSlotId, setDeleteTargetSlotId] = useState<string | null>(null);
  const [deleteConfirmOpen, setDeleteConfirmOpen] = useState(false);
  const [clearAllCeTarget, setClearAllCeTarget] = useState<ManagedCeTarget | null>(null);
  const [clearAllCeConfirmOpen, setClearAllCeConfirmOpen] = useState(false);
  const [portraitSlotId, setPortraitSlotId] = useState<string | null>(null);
  const [portraitRefreshKey, setPortraitRefreshKey] = useState(0);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [ownedGrandError, setOwnedGrandError] = useState<{ projectId: string; message: string } | null>(null);

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 5 } })
  );

  const pin = usePinnedSupport(pinSupportEnabled ? activeProject : null);
  const configuredSupport: Servant | null = (() => {
    const id = activeProject?.supportServantId;
    if (id == null) return null;
    return (
      servants.find((s) => s.variantKey === activeProject?.supportServantVariantKey) ??
      servants.find((s) => s.id === id) ??
      null
    );
  })();

  // Only the card and portrait settings use the borrowed servant. The
  // formation, instructions and all ordinary picker inputs retain their IDs.
  const target = pin?.target;
  const displayedSupport = target
    ? servants.find(s => s.id === target.servantId && s.variantKey === target.variantKey) ?? null
    : pin && target === undefined ? null : configuredSupport;
  const displaySlots: SlotItem[] = slots.map((s) =>
    s.type === "support" ? { ...s, servant: displayedSupport } : s
  );

  const portraitMap = usePortraits(
    displaySlots
      .map((s) => s.servant)
      .filter((servant): servant is Servant => servant != null),
    portraitRefreshKey,
  );

  const ceCardMap = useCeCards(
    [
      ...displaySlots.flatMap((s) =>
        s.craftEssences?.length
          ? s.craftEssences.map((ce) => ce.id)
          : s.craftEssence
            ? [s.craftEssence.id]
            : []
      ),
      ...(activeProject?.supportGrandCraftEssenceIds ?? []),
      ...(activeProject?.supportGrandCraftEssenceIdLists ?? []).flat(),
      ...(activeProject?.slots ?? []).flatMap((slot) => slot.ownedGrandMode
        ? [slot.ownedGrandBondCraftEssenceId, slot.ownedGrandCraftEssenceId]
        : []),
    ]
      .filter((id): id is number => id != null)
  );

  const save = async (request: Promise<void>) => {
    try {
      await request;
      setSaveError(null);
    } catch (error) {
      setSaveError(error === DUPLICATE_OWNED_SERVANT
        ? "该从者已在其他自有位置，请选择其他从者。"
        : `保存编队失败，请重试。${String(error)}`);
    }
  };

  const handleDragEnd = (event: DragEndEvent) => {
    const { active, over } = event;
    if (!over || active.id === over.id) return;

    const from: CraftEssenceEndpoint | undefined = active.data.current?.endpoint;
    const to: CraftEssenceEndpoint | undefined = over.data.current?.endpoint;
    if (from && to) {
      void save(onFormationChange({ type: "swapCraftEssences", from, to }));
      return;
    }

    const oldIndex = slotIds.indexOf(String(active.id));
    const newIndex = slotIds.indexOf(String(over.id));
    if (oldIndex < 0 || newIndex < 0) return;
    void save(onFormationChange({
      type: "reorder", slotIds: arraySwap(slotIds, oldIndex, newIndex),
    }));
  };

  const handleSlotClick = (slot: SlotItem) => {
    setActiveSlotId(slot.id);
    setDialogOpen(true);
  };

  const openCePicker = (
    target: CeTarget,
    mode: "single" | "add" | "replace",
    replaceId: number | null = null
  ) => {
    setActiveCeTarget(target);
    setCePickerMode(mode);
    setCeReplaceId(replaceId);
    setCeDialogOpen(true);
  };

  const supportGrandCeIds = normalizeSupportGrandCraftEssenceIds(
    activeProject?.supportGrandCraftEssenceIds,
  );
  const supportGrandCeIdLists = normalizeSupportGrandCraftEssenceIdLists(
    activeProject?.supportGrandCraftEssenceIdLists,
    supportGrandCeIds,
  );
  const supportGrandCeMlbRequired = normalizeSupportGrandCraftEssenceMlbRequired(
    activeProject?.supportGrandCraftEssenceMlbRequired,
  );
  const supportGrandBondCeMode = activeProject?.supportGrandBondCeMode ?? "any";
  const defaultServantClassFilter =
    activeProject?.advancedMode === true
      ? grandClassToServantClass(activeProject.grandClass, grandClassDefinitions)
      : undefined;

  const handleGrandModeToggle = () => {
    if (!activeProject) return;
    void save(onUpdateActiveProject({ supportGrandMode: !activeProject.supportGrandMode }));
  };

  const saveOwnedGrand = (slotId: string, servantId: number, change: OwnedGrandSlotChange) => {
    if (!activeProject) return;
    const projectId = activeProject.id;
    setOwnedGrandError(null);
    void onUpdateOwnedGrandSlot(projectId, slotId, servantId, change).catch((error: unknown) => {
      setOwnedGrandError({ projectId, message: String(error) });
    });
  };

  const ownedGrandCeId = (target: OwnedGrandCeTarget) => {
    const slot = activeProject?.slots.find((item) => item.id === target.slotId);
    return target.position === "bondCraftEssence"
      ? slot?.ownedGrandBondCraftEssenceId
      : slot?.ownedGrandCraftEssenceId;
  };

  // A missing catalog entry is still equipped and must not look like
  // an empty drop target. Keep the saved order for support alternatives.
  const savedSelection = (ids: number[]): EquippedCraftEssence[] => ids.map(id =>
    craftEssences.find(ce => ce.id === id) ?? { id, name: `未识别 #${id}`, unavailable: true }
  );
  const slotCraftEssences = (slotId: string) => {
    const saved = activeProject?.slots.find(item => item.id === slotId);
    if (saved?.craftEssenceIds?.length) return savedSelection(saved.craftEssenceIds);
    if (saved?.craftEssenceId != null) return savedSelection([saved.craftEssenceId]);
    const slot = slots.find(item => item.id === slotId);
    if (slot?.craftEssences?.length) return slot.craftEssences;
    return slot?.craftEssence ? [slot.craftEssence] : [];
  };
  const supportSlot = displaySlots.find(slot => slot.type === "support");
  const supportCraftEssences = supportSlot ? slotCraftEssences(supportSlot.id) : [];
  const supportGrandCraftEssenceGroups = supportGrandCeIdLists.map(savedSelection);
  const cardSources = (group: EquippedCraftEssence[]) =>
    group.map(ce => ce.unavailable ? null : ceCardMap[ce.id]);
  const supportGrandCeCardSrcGroups = supportGrandCraftEssenceGroups.map(cardSources);

  const selectedForTarget = (target: ManagedCeTarget | null): EquippedCraftEssence[] => {
    if (!target) return [];
    if (target.type === "grand") return supportGrandCraftEssenceGroups[target.index];
    return target.slotId === supportSlot?.id ? supportCraftEssences : slotCraftEssences(target.slotId);
  };

  const updateTargetCraftEssences = (target: ManagedCeTarget, selected: number[]) => {
    if (!activeProject) return;
    if (target.type === "slot") {
      void save(onFormationChange({
        type: "setCraftEssences", slotId: target.slotId, craftEssenceIds: selected,
      }));
      return;
    }
    const index = target.index;
    const ids = Array.from(new Set(selected)).slice(0, index === 1 ? 1 : 10);
    const nextLists = supportGrandCeIdLists.map((list) => [...list]) as
      SupportGrandCraftEssenceIdLists;
    const nextIds = [...supportGrandCeIds] as SupportGrandCraftEssenceIds;
    nextLists[index] = ids;
    nextIds[index] = ids[0] ?? null;
    void save(onUpdateActiveProject({
      supportGrandCraftEssenceIds: nextIds,
      supportGrandCraftEssenceIdLists: nextLists,
      ...(index === 1 && ids.length === 0 ? { supportGrandBondCeMode: "any" } : {}),
    }));
  };

  const handleCeSelect = (ce: CraftEssence) => {
    if (!activeCeTarget) return;
    if (activeCeTarget.type === "ownedGrand") {
      saveOwnedGrand(activeCeTarget.slotId, activeCeTarget.servantId, {
        type: activeCeTarget.position, craftEssenceId: ce.id,
      });
      return;
    }
    const current = selectedForTarget(activeCeTarget).map(item => item.id);
    const next =
      cePickerMode === "add"
        ? [...current, ce.id]
        : cePickerMode === "replace" && ceReplaceId != null
          ? current.map((id) => (id === ceReplaceId ? ce.id : id))
          : [ce.id];
    updateTargetCraftEssences(activeCeTarget, next);
  };

  const openCeManager = (target: NonNullable<typeof ceManageTarget>) => {
    setCeManageTarget(target);
    setCeManageOpen(true);
  };

  const handleCeClear = (target: NonNullable<typeof clearAllCeTarget>) => {
    const selected = selectedForTarget(target);
    const single = singleCraftEssenceToClear(selected);
    if (!single && selected.length > 1) {
      setClearAllCeTarget(target);
      setClearAllCeConfirmOpen(true);
    } else {
      const remaining = selected.filter(item => item.id !== single?.id).map(item => item.id);
      updateTargetCraftEssences(target, remaining);
    }
  };

  const handleCeMlbRequiredChange = (required: boolean) => {
    if (!activeCeTarget || activeCeTarget.type === "ownedGrand") return;
    if (activeCeTarget.type === "slot") {
      void save(onFormationChange({ type: "setMlbRequired", slotId: activeCeTarget.slotId, required }));
      return;
    }
    if (!activeProject) return;
    const nextMlb = [...supportGrandCeMlbRequired] as SupportGrandCraftEssenceMlbRequired;
    nextMlb[activeCeTarget.index] = required;
    void save(onUpdateActiveProject({ supportGrandCraftEssenceMlbRequired: nextMlb }));
  };

  const handleGrandBondCeModeChange = (mode: SupportGrandBondCeMode) => {
    if (activeProject) void save(onUpdateActiveProject({ supportGrandBondCeMode: mode }));
  };

  const handleSelect = (servant: Servant) => {
    if (!activeProject || !activeSlotId) return;
    void save(onFormationChange({
      type: "setServant", slotId: activeSlotId, servantId: servant.id,
      servantVariantKey: servant.variantKey ?? null,
    }));
  };

  // Disallow picking the same servant into two non-support slots. The
  // support slot is intentionally exempt — the player can stack their own
  // copy of a friend's servant — so we only build the block-list for
  // party slots and exclude the slot currently being edited (so the user
  // can re-open the dialog on a filled slot without that slot's own
  // servant disappearing from the list).
  const activeSlot = slots.find((s) => s.id === activeSlotId);
  const activeCeSlot =
    activeCeTarget?.type === "slot"
      ? slots.find((s) => s.id === activeCeTarget.slotId)
      : null;
  const activeCeTargetMlbRequired =
    activeCeTarget?.type === "grand"
      ? supportGrandCeMlbRequired[activeCeTarget.index]
      : activeCeSlot?.craftEssenceMlbRequired ?? true;
  const showCeMlbOption =
    activeCeTarget?.type === "grand" || activeCeSlot?.type === "support";
  const showSupportGrandBondOption =
    activeCeTarget?.type === "grand" && activeCeTarget.index === 1;
  const showOwnedGrandBondOption =
    activeCeTarget?.type === "ownedGrand" && activeCeTarget.position === "bondCraftEssence";
  const disabledIds: number[] | undefined =
    activeSlot && activeSlot.type !== "support"
      ? slots
        .filter(
          (s) =>
            s.type !== "support" &&
            s.id !== activeSlotId &&
            s.servant != null
        )
        .map((s) => s.servant!.id)
      : undefined;
  const selectedCeIds = activeCeTarget?.type === "ownedGrand"
    ? [ownedGrandCeId(activeCeTarget)]
    : selectedForTarget(activeCeTarget).map((ce) => ce.id);
  const cePickerDisabledIds = selectedCeIds.filter((id): id is number => id != null && id !== ceReplaceId);
  const managedCraftEssences = selectedForTarget(ceManageTarget);

  const leftSlots = displaySlots.slice(0, 3);
  const rightSlots = displaySlots.slice(3, 6);
  const slotIds = displaySlots.map((s) => s.id);
  const supportSkillLevels = normalizeSupportSkillLevels(
    activeProject?.supportSkillLevelMins,
  );
  const supportAppendSkillLevels = normalizeSupportAppendSkillLevels(
    activeProject?.supportAppendSkillLevelMins,
  );

  const handleDeleteRequest = (slot: SlotItem) => {
    if (!slot.servant && slot.type !== "support") return;
    if (slot.type === "support" && !activeProject?.supportServantId) return;
    setDeleteTargetSlotId(slot.id);
    setDeleteConfirmOpen(true);
  };

  const handleDeleteConfirm = (slotId: string) => {
    if (!activeProject) return Promise.resolve();
    return save(onFormationChange({ type: "deleteServant", slotId }));
  };

  const handlePortraitSettingsOpen = (slot: SlotItem) => {
    if (!slot.servant) return;
    setPortraitSlotId(slot.id);
  };

  const portraitSlot = portraitSlotId
    ? displaySlots.find((s) => s.id === portraitSlotId) ?? null
    : null;

  const renderSlot = (slot: SlotItem) => {
    const ownedServant = slot.type === "servant" ? slot.servant : null;
    const savedSlot = slot.type === "servant" ? activeProject?.slots.find((item) => item.id === slot.id) : null;
    const ownedGrandMode = savedSlot?.ownedGrandMode === true;
    const ownedExtraCeIds = [
      savedSlot?.ownedGrandBondCraftEssenceId,
      savedSlot?.ownedGrandCraftEssenceId,
    ];
    const ceTarget = { type: "slot", slotId: slot.id } as const;
    const equipped = selectedForTarget(ceTarget);
    const ownedCeGroups = [
      equipped,
      ...ownedExtraCeIds.map(id => id == null ? [] : savedSelection([id])),
    ];
    const targetForOwnedCe = (index: number, servantId: number): OwnedGrandCeTarget => ({
      type: "ownedGrand", slotId: slot.id, servantId,
      position: index === 1 ? "bondCraftEssence" : "grandCraftEssence",
    });
    const toggleOwnedGrand = ownedServant && activeProject
      ? () => saveOwnedGrand(slot.id, ownedServant.id, { type: "mode", enabled: !ownedGrandMode })
      : undefined;
    return <SortableSlot
      key={slot.id}
      slot={slot}
      pin={slot.type === "support" ? pin : null}
      slotIndex={displaySlots.findIndex(item => item.id === slot.id)}
      portraitSrc={slot.servant ? portraitMap[slot.servant.variantKey] : null}
      craftEssences={equipped}
      ceCardSrcs={cardSources(equipped)}
      supportGrandMode={activeProject?.supportGrandMode ?? false}
      supportGrandCraftEssenceGroups={supportGrandCraftEssenceGroups}
      supportGrandCeCardSrcGroups={supportGrandCeCardSrcGroups}
      supportGrandCeMlbRequired={supportGrandCeMlbRequired}
      supportGrandBondCeMode={supportGrandBondCeMode}
      ownedGrand={ownedGrandMode && ownedServant ? {
        craftEssenceGroups: ownedCeGroups,
        cardSrcGroups: ownedCeGroups.map(cardSources),
        onSelect: (index) => openCePicker(
          index === 0 ? ceTarget : targetForOwnedCe(index, ownedServant.id), "single",
        ),
        onClear: (index) => {
          if (index === 0) handleCeClear(ceTarget);
          else saveOwnedGrand(slot.id, ownedServant.id, {
            type: targetForOwnedCe(index, ownedServant.id).position, craftEssenceId: null,
          });
        },
      } : undefined}
      mlbIconSrc={mlbIconSrc}
      bondIconSrc={grandBondIconSrc}
      bondNpIconSrc={grandBondNpIconSrc}
      supportServantLevel={activeProject?.supportServantLevelMin ?? null}
      supportNpLevel={activeProject?.supportNoblePhantasmLevelMin ?? null}
      supportStarMapScore={activeProject?.supportStarMapScoreMin ?? null}
      supportGrandStarMapScore={activeProject?.supportGrandStarMapScoreMin ?? null}
      supportSkillLevels={supportSkillLevels}
      supportAppendSkillLevels={supportAppendSkillLevels}
      onSelect={() => handleSlotClick(slot)}
      onCeSelect={() => openCePicker(ceTarget, slot.type === "support" ? "add" : "single")}
      onCeAdd={() => openCePicker({ type: "slot", slotId: slot.id }, "add")}
      onCeManage={() => openCeManager({ type: "slot", slotId: slot.id })}
      onCeClear={() => handleCeClear({ type: "slot", slotId: slot.id })}
      emptyGrand={savedSlot?.type === "servant" && savedSlot.servantId == null && !ownedServant ? {
        mode: savedSlot.emptyGrandMode ?? "normal",
        onChange: (mode) => void save(onFormationChange({ type: "setEmptyGrandMode", slotId: slot.id, mode })),
      } : undefined}
      onGrandModeToggle={slot.type === "support" ? handleGrandModeToggle : toggleOwnedGrand}
      bondLimitRelease={bondLimitReleaseSupported && ownedServant && activeProject ? {
        target: savedSlot?.bondLimitTarget ?? null,
        onChange: (target) => void save(onFormationChange({
          type: "setBondLimitTarget", slotId: slot.id, servantId: ownedServant.id, target,
        })),
      } : undefined}
      onGrandCeSelect={(index) =>
        openCePicker({ type: "grand", index }, index === 1 ? "single" : "add")
      }
      onGrandCeAdd={(index) =>
        openCePicker({ type: "grand", index }, "add")
      }
      onGrandCeManage={(index) => openCeManager({ type: "grand", index })}
      onGrandCeClear={(index) => handleCeClear({ type: "grand", index })}
      onSupportSettingsOpen={() => setSupportSettingsOpen(true)}
      onDeleteRequest={() => handleDeleteRequest(slot)}
      onPortraitSettingsOpen={
        slot.servant ? () => handlePortraitSettingsOpen(slot) : undefined
      }
    />;
  };

  return (
    <>
      {pin?.opener && (
        <PinnedSupportPicker key={pin.projectId} projectId={pin.projectId} opener={pin.opener}
          replacing={!!pin.target} onSelected={pin.selected} onClose={pin.close} />
      )}
      {saveError && <Text as="p" size="2" color="red" role="alert">{saveError}</Text>}
      {ownedGrandError && ownedGrandError.projectId === activeProject?.id && (
        <Text as="p" size="2" color="red" role="alert">保存冠位设置失败：{ownedGrandError.message}</Text>
      )}
      <DndContext
        sensors={sensors}
        collisionDetection={formationCollision}
        onDragEnd={handleDragEnd}
      >
        <SortableContext items={slotIds} strategy={rectSwappingStrategy}>
          <Box className="formation-grid-viewport">
            {pin?.error && (
              <Text as="p" role="alert" color="red" size="2">
                {pin.error} <Button size="1" variant="soft" onClick={pin.retry}>重新读取</Button>
              </Text>
            )}
            <Box className="content-unified-grid formation-grid">
              <div className="formation-group-label frontline">前排 · FRONTLINE</div>
              <div className="formation-group-label backline">后排 · BACKLINE</div>
              {leftSlots.map(renderSlot)}
              {rightSlots.map(renderSlot)}
            </Box>
          </Box>
        </SortableContext>
      </DndContext>

      <ServantSelectDialog
        open={dialogOpen}
        onOpenChange={setDialogOpen}
        onSelect={handleSelect}
        servants={servants}
        disabledIds={disabledIds}
        defaultClassFilter={defaultServantClassFilter}
        portraitRefreshKey={portraitRefreshKey}
        onPortraitSaved={() => setPortraitRefreshKey((key) => key + 1)}
      />

      <CraftEssenceSelectDialog
        open={ceDialogOpen}
        onOpenChange={(open) => {
          setCeDialogOpen(open);
          if (!open) {
            setActiveCeTarget(null);
            setCePickerMode("single");
            setCeReplaceId(null);
          }
        }}
        onSelect={handleCeSelect}
        craftEssences={craftEssences}
        grandBondOnly={showSupportGrandBondOption || showOwnedGrandBondOption}
        servantId={activeCeTarget?.type === "ownedGrand" ? activeCeTarget.servantId : activeProject?.supportServantId ?? null}
        owner={activeCeTarget?.type === "ownedGrand"
          ? slots.find(slot => slot.id === activeCeTarget.slotId)?.servant
          : configuredSupport}
        mlbRequired={activeCeTargetMlbRequired}
        onMlbRequiredChange={showCeMlbOption ? handleCeMlbRequiredChange : undefined}
        grandBondCeMode={supportGrandBondCeMode}
        onGrandBondCeModeChange={
          showSupportGrandBondOption ? handleGrandBondCeModeChange : undefined
        }
        disabledIds={cePickerDisabledIds}
      />

      <CraftEssenceManageDialog
        open={ceManageOpen}
        onOpenChange={(open) => {
          setCeManageOpen(open);
          if (!open) setCeManageTarget(null);
        }}
        craftEssences={managedCraftEssences}
        maxSelections={ceManageTarget?.type === "grand" && ceManageTarget.index === 1 ? 1 : 10}
        onAdd={() => {
          if (ceManageTarget) openCePicker(ceManageTarget, "add");
        }}
        onRemove={(ce) => {
          if (!ceManageTarget) return;
          updateTargetCraftEssences(
            ceManageTarget,
            managedCraftEssences.filter(item => item.id !== ce.id).map(item => item.id)
          );
        }}
        onReplace={(ce) => {
          if (ceManageTarget) openCePicker(ceManageTarget, "replace", ce.id);
        }}
      />

      {supportSettingsOpen && (
        <SupportSettingsDialog
          open={supportSettingsOpen}
          project={activeProject}
          needsProjectFieldRetry={needsProjectFieldRetry}
          servant={configuredSupport}
          portraitSrc={configuredSupport ? portraitMap[configuredSupport.variantKey] : null}
          slotNumber={displaySlots.findIndex(slot => slot.type === "support") + 1}
          craftEssenceGroups={[
            { count: supportCraftEssences.length, images: cardSources(supportCraftEssences) },
            ...supportGrandCraftEssenceGroups.map((group, index) => ({ count: group.length, images: supportGrandCeCardSrcGroups[index] })),
          ]}
          onCraftEssenceOpen={(index, grandMode) => {
            if (grandMode) openCeManager({ type: "grand", index });
            else if (supportSlot) openCeManager({ type: "slot", slotId: supportSlot.id });
          }}
          onOpenChange={setSupportSettingsOpen}
          onConfirm={patch => {
            if (activeProject && Object.keys(patch).length) void save(onUpdateActiveProject(patch));
          }}
        />
      )}

      <AlertDialog.Root
        open={deleteConfirmOpen}
        onOpenChange={(open) => {
          setDeleteConfirmOpen(open);
          if (!open) setDeleteTargetSlotId(null);
        }}
      >
        <AlertDialog.Content maxWidth="420px">
          <AlertDialog.Title>确认删除从者</AlertDialog.Title>
          <AlertDialog.Description size="2">
            删除从者会同步清楚所有指令设置，请自行检查指令设置是否需要重新配置。删除后无法撤销，请谨慎操作。
          </AlertDialog.Description>
          <AlertDialog.Actions mt="4">
            <AlertDialog.Cancel>
              <Button variant="soft" color="gray">
                取消
              </Button>
            </AlertDialog.Cancel>
            <AlertDialog.Action>
              <Button
                color="red"
                onClick={() => {
                  if (deleteTargetSlotId) {
                    void handleDeleteConfirm(deleteTargetSlotId);
                  }
                  setDeleteConfirmOpen(false);
                  setDeleteTargetSlotId(null);
                }}
              >
                确认
              </Button>
            </AlertDialog.Action>
          </AlertDialog.Actions>
        </AlertDialog.Content>
      </AlertDialog.Root>

      <AlertDialog.Root
        open={clearAllCeConfirmOpen}
        onOpenChange={(open) => {
          setClearAllCeConfirmOpen(open);
          if (!open) setClearAllCeTarget(null);
        }}
      >
        <AlertDialog.Content maxWidth="420px">
          <AlertDialog.Title>确认清空礼装</AlertDialog.Title>
          <AlertDialog.Description size="2">
            将删除这个槽位中已选择的全部礼装，是否继续？
          </AlertDialog.Description>
          <AlertDialog.Actions mt="4">
            <AlertDialog.Cancel>
              <Button variant="soft" color="gray">取消</Button>
            </AlertDialog.Cancel>
            <AlertDialog.Action>
              <Button
                color="red"
                onClick={() => {
                  if (clearAllCeTarget) {
                    updateTargetCraftEssences(clearAllCeTarget, []);
                  }
                  setClearAllCeConfirmOpen(false);
                  setClearAllCeTarget(null);
                }}
              >
                删除全部
              </Button>
            </AlertDialog.Action>
          </AlertDialog.Actions>
        </AlertDialog.Content>
      </AlertDialog.Root>

      {portraitSlot?.servant && (
        <PortraitSelectDialog
          open={portraitSlotId != null}
          onOpenChange={(open) => {
            if (!open) setPortraitSlotId(null);
          }}
          servantId={portraitSlot.servant.id}
          variantKey={portraitSlot.servant.variantKey}
          servantName={portraitSlot.servant.name_cn}
          onSaved={() => setPortraitRefreshKey((k) => k + 1)}
        />
      )}
    </>
  );
}
