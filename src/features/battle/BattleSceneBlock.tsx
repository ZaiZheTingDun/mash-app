import { NormalAttackEditor } from "./NormalAttackEditor";
import { membersInOrder } from "./partyPreview";
import { MashSkillTwoSummary } from "./MashSkillTwoChoice";
import { EnemyTargetActionSummary } from "../../components/common/EnemyTargetActionSummary";
import { useCommandSpellSkillIcons, type CommandSpellSkillIcons } from "./useCommandSpellSkillIcons";
import { CommandSpellChoice } from "../../components/common/CommandSpellChoice";
import { SimplePreparationPanel } from "./SimplePreparationPanel";
import { collectPreparationSkillUsage, type PreparationSkillUsage } from "./preparationSkillUsage";
import { usePreparationEditor } from "./usePreparationEditor";
import type { MysticCodeGender, SkillEditorLayout } from "../../types/appUiSettings";
import { Fragment, useMemo } from "react";
import type React from "react";
import { Text } from "@radix-ui/themes";
import { Cross2Icon } from "@radix-ui/react-icons";
import { SkillTargetChoices } from "../../components/common/SkillTargetChoices";
import { convertFileSrc } from "../../tauri";
import { MysticCodeIcon } from "../../components/common/MysticCodeIcon";
import { BattleActorIcon } from "../../components/common/BattleActorIcon";
import { battleActorLabel, servantLabel } from "../../components/common/battleActorLabels";
import { useServantFaceImages } from "../team/useServantFaceImages";
import { useServantSkillIcons, type SkillIcons } from "../team/useServantSkillIcons";
import { CommandSpellOptionButtons } from "../../components/common/CommandSpellOptionButtons";
import { SkillOptionButtons } from "../../components/common/SkillOptionButtons";
import { AddRowTrigger } from "../../components/common/AddRowTrigger";
import { EnemyTargetButtons, EnemyTargetSelector } from "./EnemyTargetSelector";
import { useServantSkillTargeting } from "./useServantSkillTargeting";
import { useServantSkillSelections } from "./useServantSkillSelections";
import type { CommandStep } from "./CommandWorkspace";
import { ServantChoice } from "../../components/common/ServantChoice";
import { MysticCodeChoice } from "../../components/common/MysticCodeChoice";
import { CommandDraftHeading } from "../../components/common/CommandDraftHeading";
import { ActionRowControls } from "../../components/common/ActionRowControls";
import { CriticalStrategyEditor } from "./CriticalStrategyEditor";
import { GrandCardStrategyPanel } from "../advanced/AdvancedGrandStrategyPanel";
import {
  partyMembersToServants,
  resolveMemberRefIndex,
  toPartyMembers,
  type PartyMember,
} from "../team/partyServants";
import {
  COMMAND_SPELL_LABELS,
  SKILL_LABELS,
  skillSlotIndex,
  emptyLegacyFields,
  lastPreparationTarget,
  sourceIndex,
  type EnemyTarget,
  type PartySlot,
  preparationDraftTitle,
  type PrepSource,
} from "./battleSceneModel";
import type {
  TurnPartyPreview,
  BattleTurn,
  PreparationAction,
} from "../../types/command";
import type { Servant } from "../../types/servant";
import { mysticCodeSkill, type MysticCode } from "../../types/mysticCode";

interface BattleSceneBlockProps {
  preview?: TurnPartyPreview;
  previousSkillUsage?: PreparationSkillUsage;
  skillEditorLayout?: SkillEditorLayout;
  scene: BattleTurn;
  partyServants: (Servant | null)[];
  partyMembers?: PartyMember[];
  disableAutoSkillTargetRecognition?: boolean;
  mysticCode?: MysticCode | null;
  homeMasterCode?: MysticCode | null;
  mysticCodeGender?: MysticCodeGender;
  turnAttackModesEnabled?: boolean;
  step?: CommandStep;
  onChange: (updated: BattleTurn) => void;
}

function ServantFaceButton({
  servant,
  index,
  faceSrc,
  onClick,
  disabled = false,
  selected = false,
  isSupport = false,
}: {
  servant: Servant | null;
  index: number;
  faceSrc: string | null | undefined;
  onClick: () => void;
  disabled?: boolean;
  selected?: boolean;
  isSupport?: boolean;
}) {
  return <ServantChoice servant={servant} index={index} src={faceSrc} isSupport={isSupport} disabled={disabled} selected={selected} onClick={onClick} className="battle-face-btn" />;
}

function ServantInlineFace({
  servant,
  index,
  faceSrc,
  isSupport = false,
}: {
  servant: Servant | null;
  index: number;
  faceSrc: string | null | undefined;
  isSupport?: boolean;
}) {
  return (
    <BattleActorIcon
      kind="servant"
      src={faceSrc}
      label={servantLabel(index, servant)}
      isSupport={isSupport}
      size="inline"
    />
  );
}

function PreparationActionSummary({
  action,
  partyMembers,
  faces,
  skillIcons,
  commandSpellIcons,
  mysticCode,
  homeMasterCode,
  mysticCodeGender,
}: {
  action: PreparationAction;
  partyMembers: PartyMember[];
  faces: Record<string, string | null>;
  skillIcons: Record<string, SkillIcons>;
  commandSpellIcons: CommandSpellSkillIcons;
  mysticCode?: MysticCode | null;
  homeMasterCode?: MysticCode | null;
  mysticCodeGender?: MysticCodeGender;
}) {
  if (action.type === "enemyTarget") {
    return <EnemyTargetActionSummary target={action.target} code={mysticCode ?? homeMasterCode} gender={mysticCodeGender} label={actionSummary(action, partyMembers)} />;
  }
  const partyServants = partyMembersToServants(partyMembers);
  const targetIndex = frontMemberIndex(
    partyMembers,
    action.target,
    action.type === "servant" ||
      action.type === "equipment" ||
      action.type === "commandSpell"
      ? action.targetMemberId
      : null,
    action.type === "servant" ||
      action.type === "equipment" ||
      action.type === "commandSpell"
      ? action.targetServantId
      : null,
    action.type === "servant" ||
      action.type === "equipment" ||
      action.type === "commandSpell"
      ? action.targetIsSupport
      : false
  );
  const orderChangeSlots =
    action.type === "equipment" && action.orderChange
      ? {
        front: memberIndex(
          partyMembers,
          action.orderChange.front,
          action.orderChange.frontMemberId,
          action.orderChange.frontServantId,
          action.orderChange.frontIsSupport
        ),
        back: memberIndex(
          partyMembers,
          action.orderChange.back,
          action.orderChange.backMemberId,
          action.orderChange.backServantId,
          action.orderChange.backIsSupport
        ),
      }
      : null;
  let sourceFace: React.ReactNode;
  let sourceText: string;
  let skillIconSrc: string | null;
  let skillLabel: string;
  let skillSlot = 0;
  let skillServant: Servant | null = null;

  if (action.type === "servant") {
    const src = frontMemberIndex(
      partyMembers,
      action.servant,
      action.servantMemberId,
      action.servantId,
      action.servantIsSupport
    );
    const member =
      src == null
        ? { servant: null, isSupport: false }
        : partyMembers[src] ?? { servant: null, isSupport: false };
    const servant = member.servant;
    skillServant = servant;
    sourceFace = (
      <ServantInlineFace
        servant={servant}
        index={src ?? 0}
        faceSrc={servant ? faces[servant.variantKey] : null}
        isSupport={member.isSupport}
      />
    );
    sourceText = src == null ? "从者" : servantLabel(src, servant);
    const idx = skillSlotIndex(action.skill);
    const skillEntry = servant && idx >= 0 ? (skillIcons[servant.variantKey]?.[idx] ?? null) : null;
    skillIconSrc = skillEntry?.src ?? null;
    skillLabel = skillEntry?.name || (SKILL_LABELS[action.skill ?? ""] ?? "技能");
    skillSlot = idx >= 0 ? idx : 0;

  } else {
    const kind = action.type === "equipment" ? "equipment" : "commandSpell";
    sourceFace = action.type === "equipment" ? (
      <MysticCodeIcon code={mysticCode} gender={mysticCodeGender} label="御主礼装" size="2" inline />
    ) : (
      <BattleActorIcon kind={kind} gender={mysticCodeGender} label={battleActorLabel({ kind })} size="inline" />
    );
    sourceText = action.type === "equipment" ? (mysticCode?.name ?? "御主礼装") : "令咒";
    if (action.type === "equipment") {
      const entry = mysticCodeSkill(mysticCode, action.skill ?? "");
      skillIconSrc = entry?.iconPath ? convertFileSrc(entry.iconPath) : null;
      skillLabel = entry?.name ?? SKILL_LABELS[action.skill ?? ""] ?? "技能";
      skillSlot = Math.max(0, skillSlotIndex(action.skill));
    } else {
      const entry = action.spell ? commandSpellIcons[action.spell] : null;
      skillIconSrc = entry?.src ?? null;
      skillLabel = entry?.name ?? "行动";
    }
  }

  return (
    <span
      className="battle-action-summary"
      aria-label={actionSummary(action, partyMembers)}
    >
      <span className="command-row-source">{sourceFace}<Text size="2" weight="medium" className="battle-action-name">
        {sourceText}
      </Text></span>
      <span className="command-row-skill">
        <MashSkillTwoSummary action={action} servant={skillServant} src={skillIconSrc} name={skillLabel} fallback={String(skillSlot + 1)} />
        {action.type === "servant" && action.skillSelection ? <small>并选择 {action.skillSelection.label ?? `选项 ${action.skillSelection.index + 1}`}</small> : null}
      </span>
      <span className="command-row-outcome">
      {orderChangeSlots?.front != null && orderChangeSlots.back != null ? (
        <>
          <ServantInlineFace
            servant={partyServants[orderChangeSlots.front] ?? null}
            index={orderChangeSlots.front}
            faceSrc={
              partyServants[orderChangeSlots.front]
                ? faces[partyServants[orderChangeSlots.front]!.variantKey]
                : null
            }
            isSupport={partyMembers[orderChangeSlots.front]?.isSupport ?? false}
          />
          <span className="battle-action-to">↔</span>
          <ServantInlineFace
            servant={partyServants[orderChangeSlots.back] ?? null}
            index={orderChangeSlots.back}
            faceSrc={
              partyServants[orderChangeSlots.back]
                ? faces[partyServants[orderChangeSlots.back]!.variantKey]
                : null
            }
            isSupport={partyMembers[orderChangeSlots.back]?.isSupport ?? false}
          />
        </>
      ) : (
        targetIndex != null && (
          <>
            <ServantInlineFace
              servant={partyServants[targetIndex] ?? null}
              index={targetIndex}
              faceSrc={
                partyServants[targetIndex]
                  ? faces[partyServants[targetIndex]!.variantKey]
                  : null
              }
              isSupport={partyMembers[targetIndex]?.isSupport ?? false}
            />
            <Text size="2" weight="medium" className="battle-action-name">
              {servantLabel(targetIndex, partyServants[targetIndex] ?? null)}
            </Text>
          </>
        )
      )}
      </span>
    </span>
  );
}

function memberIndex(
  members: PartyMember[],
  fallbackValue: string | null | undefined,
  memberId: string | null | undefined,
  servantId: number | null | undefined,
  isSupport: boolean | null | undefined
): number | null {
  return resolveMemberRefIndex(members, fallbackValue, memberId, servantId, isSupport);
}

function frontMemberIndex(
  members: PartyMember[],
  fallbackValue: string | null | undefined,
  memberId: string | null | undefined,
  servantId: number | null | undefined,
  isSupport: boolean | null | undefined
): number | null {
  const index = memberIndex(members, fallbackValue, memberId, servantId, isSupport);
  return index != null && index >= 0 && index < 3 ? index : null;
}

function ActionDeleteButton({ onClick, disabled = false }: { onClick: () => void; disabled?: boolean }) {
  return (
    <button
      type="button"
      className="battle-action-delete"
      aria-label="删除行动"
      disabled={disabled}
      onClick={onClick}
    >
      <Cross2Icon width={13} height={13} />
    </button>
  );
}

function actionSummary(
  action: PreparationAction,
  partyMembers: PartyMember[]
): string {
  if (action.type === "enemyTarget") {
    return `选择敌方目标 ${action.target?.replace("enemy_", "") ?? "?"}`;
  }
  const partyServants = partyMembersToServants(partyMembers);
  if (action.type === "servant") {
    const src = frontMemberIndex(
      partyMembers,
      action.servant,
      action.servantMemberId,
      action.servantId,
      action.servantIsSupport
    );
    const target = frontMemberIndex(
      partyMembers,
      action.target,
      action.targetMemberId,
      action.targetServantId,
      action.targetIsSupport
    );
    const sourceLabel = src == null ? "从者" : servantLabel(src, partyServants[src] ?? null);
    const selection = action.skillSelection
      ? `并选择 ${action.skillSelection.label ?? `选项 ${action.skillSelection.index + 1}`}`
      : "";
    return target == null
      ? `${sourceLabel} 释放 ${SKILL_LABELS[action.skill ?? ""] ?? "技能"}${selection}`
      : `${sourceLabel} 释放 ${SKILL_LABELS[action.skill ?? ""] ?? "技能"}${selection} to ${servantLabel(target, partyServants[target] ?? null)}`;
  }

  if (action.type === "equipment") {
    if (action.orderChange) {
      const front = memberIndex(
        partyMembers,
        action.orderChange.front,
        action.orderChange.frontMemberId,
        action.orderChange.frontServantId,
        action.orderChange.frontIsSupport
      );
      const back = memberIndex(
        partyMembers,
        action.orderChange.back,
        action.orderChange.backMemberId,
        action.orderChange.backServantId,
        action.orderChange.backIsSupport
      );
      const summary =
        front == null || back == null
          ? null
          : `${servantLabel(front, partyServants[front] ?? null)} ↔ ${servantLabel(back, partyServants[back] ?? null)}`;
      return summary
        ? `御主礼装 释放 ${SKILL_LABELS[action.skill ?? ""] ?? "技能"} Order Change ${summary}`
        : `御主礼装 释放 ${SKILL_LABELS[action.skill ?? ""] ?? "技能"} Order Change`;
    }
    const target = frontMemberIndex(
      partyMembers,
      action.target,
      action.targetMemberId,
      action.targetServantId,
      action.targetIsSupport
    );
    return target == null
      ? `御主礼装 释放 ${SKILL_LABELS[action.skill ?? ""] ?? "技能"}`
      : `御主礼装 释放 ${SKILL_LABELS[action.skill ?? ""] ?? "技能"} to ${servantLabel(target, partyServants[target] ?? null)}`;
  }

  const target = frontMemberIndex(
    partyMembers,
    action.target,
    action.targetMemberId,
    action.targetServantId,
    action.targetIsSupport
  );
  return target == null
    ? `令咒 ${COMMAND_SPELL_LABELS[action.spell ?? ""] ?? "行动"}`
    : `令咒 ${COMMAND_SPELL_LABELS[action.spell ?? ""] ?? "行动"} to ${servantLabel(target, partyServants[target] ?? null)}`;
}

export function BattleSceneBlock({
  preview,
  previousSkillUsage,
  skillEditorLayout = "guided",
  scene,
  partyServants,
  partyMembers,
  disableAutoSkillTargetRecognition = false,
  mysticCode = null,
  homeMasterCode = null,
  mysticCodeGender = "female",
  turnAttackModesEnabled = false,
  step,
  onChange,
}: BattleSceneBlockProps) {
  const initialPartyMembers = useMemo(
    () => partyMembers ?? toPartyMembers(partyServants),
    [partyMembers, partyServants]
  );
  const initialPartyServants = partyMembersToServants(initialPartyMembers);
  const faces = useServantFaceImages(initialPartyServants);
  const skillIcons = useServantSkillIcons(initialPartyServants);
  const commandSpellIcons = useCommandSpellSkillIcons();
  const skillTargetStatus = useServantSkillTargeting(initialPartyServants);
  const skillSelection = useServantSkillSelections(initialPartyServants);
  const mysticSkillEntries: SkillIcons = [1, 2, 3].map((slot) => {
    const skill = mysticCode?.skills.find((entry) => entry.slot === slot);
    return {
      src: skill?.iconPath ? convertFileSrc(skill.iconPath) : null,
      name: skill?.name ?? "",
    };
  }) as SkillIcons;
  const attackMode = turnAttackModesEnabled ? (scene.attackMode ?? "normal") : "normal";
  const preparationActions = useMemo(
    () =>
      scene.preparationActions ??
      [
        ...(scene.servantActions ?? []),
        ...(scene.equipmentActions ?? []),
        ...(scene.commandSpellActions ?? []),
      ],
    [
      scene.commandSpellActions,
      scene.equipmentActions,
      scene.preparationActions,
      scene.servantActions,
    ]
  );
  const prep = usePreparationEditor(
    preparationActions,
    { members: initialPartyMembers, mysticCode, disableAutoSkillTargetRecognition, skillTargetStatus, skillSelection },
    next => onChange(emptyLegacyFields({ ...scene, preparationActions: next })),
    preview?.actions,
  );
  const {
    scrollToDraft: prepDraftRef,
    draft: prepDraft,
    setDraft: setPrepDraft,
    draftMembers: draftPartyMembers,
    currentMembers: currentPartyMembers,
  } = prep;
  const usedSkills = useMemo(
    () => collectPreparationSkillUsage(initialPartyMembers, preparationActions, preview?.actions, previousSkillUsage),
    [initialPartyMembers, preparationActions, preview?.actions, previousSkillUsage]
  );
  const attackMembers = membersInOrder(initialPartyMembers, preview?.attack);
  const updateAttackMode = (attackMode: "normal" | "critical" | "advanced") => {
    onChange(emptyLegacyFields({ ...scene, attackMode }));
  };

  const updateEnemyTarget = (enemyTarget: EnemyTarget | null) => {
    onChange(emptyLegacyFields({ ...scene, enemyTarget }));
  };

  const preparationDraftEditor = (
    <div ref={prepDraftRef} className={`battle-add-row${prepDraft ? " command-inline-draft" : ""}`}>
      {prepDraft && <CommandDraftHeading title={preparationDraftTitle(prepDraft, prep.actionId != null)} {...prep.heading} />}
      {!prepDraft ? (
        skillEditorLayout === "simple" ? null : <div className="command-entry-actions">
          <AddRowTrigger iconSize={16} transparentIconBackground onClick={() => setPrepDraft({ step: "source" })}>添加技能指令</AddRowTrigger>
          <button type="button" onClick={() => setPrepDraft({ step: "option", source: "commandSpell" })}><i className="command-diamond" />使用令咒</button>
          <button type="button" onClick={() => setPrepDraft({ step: "target", source: "enemyTarget", option: "select" })}><i className="command-diamond" />选择敌方目标</button>
        </div>
      ) : prepDraft.step === "source" ? (
        <div className="battle-choice-row">
          {draftPartyMembers.slice(0, 3).map((member, index) => {
            const servant = member.servant;
            return (
              <ServantFaceButton
                key={index}
                servant={servant}
                index={index}
                faceSrc={servant ? faces[servant.variantKey] : null}
                isSupport={member.isSupport}
                onClick={() =>
                  setPrepDraft({
                    step: "option",
                    source: `servant_${index + 1}` as PrepSource,
                  })
                }
              />
            );
          })}
          <MysticCodeChoice code={mysticCode} gender={mysticCodeGender} onClick={() => setPrepDraft({ step: "option", source: "equipment" })} />
        </div>
      ) : prepDraft.step === "option" ? (
        <div className="battle-choice-row">
          {prepDraft.source !== "equipment" &&
            prepDraft.source !== "commandSpell" && (
              (() => {
                const index = sourceIndex(prepDraft.source) ?? 0;
                const member = draftPartyMembers[index] ?? { servant: null, isSupport: false };
                const servant = member.servant;
                return (
                  <ServantFaceButton
                    servant={servant}
                    index={index}
                    faceSrc={servant ? faces[servant.variantKey] : null}
                    isSupport={member.isSupport}
                    selected
                    onClick={() => setPrepDraft({ step: "source" })}
                  />
                );
              })()
            )}
          {prepDraft.source === "equipment" && (
            <MysticCodeChoice code={mysticCode} gender={mysticCodeGender} selected onClick={() => setPrepDraft({ step: "source" })} />
          )}
          {prepDraft.source === "commandSpell" && (
            <CommandSpellChoice gender={mysticCodeGender} selected onClick={() => setPrepDraft({ step: "option", source: "commandSpell" })} />
          )}
          <div className="battle-option-group command-skill-options">
            {prepDraft.source === "commandSpell"
              ? <CommandSpellOptionButtons onSelect={option => setPrepDraft({ step: "target", source: prepDraft.source, option })} />
              : (
                <SkillOptionButtons
                  showLabel
                  servant={
                    prepDraft.source !== "equipment"
                      ? (draftPartyMembers[sourceIndex(prepDraft.source) ?? 0]?.servant ?? null)
                      : null
                  }
                  skillIcons={skillIcons}
                  entries={prepDraft.source === "equipment" ? mysticSkillEntries : undefined}
                  onSelect={(skill) => prep.selectSkill(prepDraft.source, skill)}
                />
              )}
          </div>
        </div>
      ) : prepDraft.step === "skillSelection" ? (
        <div className="battle-choice-row">
          <div className="battle-option-group">
            {prepDraft.options.map((option) => (
              <button
                type="button"
                key={option.index}
                className="battle-option-btn"
                onClick={() => prep.finishSkillSelection(prepDraft, option)}
              >
                {option.label}
              </button>
            ))}
          </div>
        </div>
      ) : prepDraft.step === "target" ? (
        <div className="battle-choice-row">
          {prepDraft.source === "enemyTarget" ? (
            <EnemyTargetButtons
              ariaLabel="选择敌方目标"
              onChange={(target) => {
                if (target) prep.finishTarget(prepDraft, target);
              }}
            />
          ) : <>
            <SkillTargetChoices
              allowNoTarget={prepDraft.allowNoTarget !== false}
              onNoTarget={() => prep.finishTarget(prepDraft, null)}
              onOrderChange={
                prepDraft.source === "equipment" &&
                (disableAutoSkillTargetRecognition ||
                  mysticCodeSkill(mysticCode, prepDraft.option)?.targetingMode == null ||
                  mysticCodeSkill(mysticCode, prepDraft.option)?.targetingMode === "unknown")
                  ? () => setPrepDraft({
                      step: "orderChange",
                      source: "equipment",
                      option: prepDraft.option,
                      front: null,
                    })
                  : undefined
              }
            >
              {draftPartyMembers.slice(0, 3).map((member, index) => {
                const servant = member.servant;
                return (
                  <ServantFaceButton
                    key={index}
                    servant={servant}
                    index={index}
                    faceSrc={servant ? faces[servant.variantKey] : null}
                    isSupport={member.isSupport}
                    onClick={() => prep.finishTarget(prepDraft, `servant_${index + 1}`)}
                  />
                );
              })}
            </SkillTargetChoices>
            {prepDraft.allowNoTarget === true && (
              <Text size="1" color="gray" className="battle-targeting-mode-hint">
                该技能存在可选择目标与无需选择目标两种形态
              </Text>
            )}
          </>}
        </div>
      ) : (
        <div className="battle-choice-row order-change">
          {Array.from(
            { length: 6 },
            (_, index) => draftPartyMembers[index] ?? { servant: null, isSupport: false }
          ).map((member, index) => {
            const servant = member.servant;
            const slot = `servant_${index + 1}` as PartySlot;
            const needsFront = prepDraft.front == null;
            const selectable = Boolean(servant) && (needsFront ? index < 3 : index >= 3);
            return (
              <ServantFaceButton
                key={index}
                servant={servant}
                index={index}
                faceSrc={servant ? faces[servant.variantKey] : null}
                isSupport={member.isSupport}
                disabled={!selectable}
                selected={prepDraft.front === slot}
                onClick={() => {
                  if (!selectable) return;
                  if (needsFront) {
                    setPrepDraft({ ...prepDraft, front: slot });
                  } else {
                    prep.finishOrderChange(prepDraft, slot);
                  }
                }}
              />
            );
          })}
          <Text size="2" weight="medium" className="battle-order-change-hint">
            {prepDraft.front == null ? "选择前排" : "选择后排"}
          </Text>
        </div>
      )}
    </div>
  );

  return (
    <div className="battle-scene-editor">
      {(step == null || step === "prep") && <section className="battle-phase">
        <SimplePreparationPanel usedSkills={usedSkills} actionCount={preparationActions.length} enabled={skillEditorLayout === "simple"} members={currentPartyMembers} faces={faces} skillIcons={skillIcons} mysticCode={mysticCode} gender={mysticCodeGender} disableAutoSkillTargetRecognition={disableAutoSkillTargetRecognition} skillTargetStatus={skillTargetStatus} skillSelection={skillSelection} isSkillLoading={servant => skillTargetStatus.isLoading(servant) || skillSelection.isLoading(servant)} disabled={prepDraft != null} onAction={prep.commit}>
        <div className="battle-action-list">
          {preparationActions.map((action, index) => (
            <Fragment key={action.id}>
            <div className="battle-action-row committed">
              <ActionDeleteButton
                disabled={prepDraft != null}
                onClick={() => prep.remove(index)}
              />
              <ActionRowControls index={index} count={preparationActions.length} disabled={prepDraft != null}
                onEdit={() => prep.edit(action)}
                onMove={direction => prep.move(index, direction)} />
              <PreparationActionSummary
                action={action}
                partyMembers={prep.lineups[index] ?? initialPartyMembers}
                faces={faces}
                skillIcons={skillIcons}
                commandSpellIcons={commandSpellIcons}
                mysticCode={mysticCode} homeMasterCode={homeMasterCode} mysticCodeGender={mysticCodeGender}
              />
            </div>
            {prep.actionId === action.id && preparationDraftEditor}
            </Fragment>
          ))}
          {prep.actionId == null && preparationDraftEditor}
        </div>
        </SimplePreparationPanel>
      </section>}

      {(step == null || step === "enemy") && <EnemyTargetSelector
        value={scene.enemyTarget}
        preparationTarget={lastPreparationTarget(preparationActions)}
        onChange={updateEnemyTarget}
      />}

      {(step == null || step === "attack") && <section className={`battle-phase${turnAttackModesEnabled ? " battle-attack-phase" : ""}`}>
        {turnAttackModesEnabled ? (
          <div className="battle-attack-heading">
            <div className="command-mode-options" role="group" aria-label="攻击模式">
              {([['normal', '普通模式'], ['critical', '暴击模式'], ['advanced', '高级模式']] as const).map(([mode, label]) => <button type="button" key={mode} aria-pressed={attackMode === mode} onClick={() => updateAttackMode(mode)}><i className="command-diamond" />{label}</button>)}
            </div>
            <div className="battle-phase-label">攻击模式</div>
          </div>
        ) : (
          <div className="battle-phase-label">攻击阶段</div>
        )}
        {attackMode === "normal" ? (
          <NormalAttackEditor
            priority={scene.attackPriority}
            members={attackMembers}
            faces={faces}
            onChange={attackPriority => onChange(emptyLegacyFields({ ...scene, attackPriority }))}
          />
        ) : attackMode === "critical" ? (
          <CriticalStrategyEditor
            strategy={scene.criticalStrategy}
            partyMembers={attackMembers}
            faces={faces}
            onChange={(criticalStrategy) =>
              onChange(emptyLegacyFields({ ...scene, criticalStrategy }))
            }
          />
        ) : (
          <GrandCardStrategyPanel
            strategy={{ customRules: scene.advancedCardStrategy?.customRules ?? [] }}
            partyMembers={attackMembers}
            faces={faces}
            allowGrandServant={false}
            embedded
            onChange={(advancedCardStrategy) =>
              onChange(emptyLegacyFields({
                ...scene,
                advancedCardStrategy: {
                  customRules: advancedCardStrategy.customRules ?? [],
                },
              }))
            }
          />
        )}
      </section>}
    </div>
  );
}
