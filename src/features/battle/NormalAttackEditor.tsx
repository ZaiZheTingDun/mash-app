import { useEffect, useMemo, useState } from "react";
import { Text } from "@radix-ui/themes";
import { Cross2Icon } from "@radix-ui/react-icons";
import { AddRowTrigger } from "../../components/common/AddRowTrigger";
import { BattleActorIcon } from "../../components/common/BattleActorIcon";
import { servantLabel } from "../../components/common/battleActorLabels";
import type { AttackCard } from "../../types/command";
import { memberRefAt, resolveMemberRefIndex, type PartyMember } from "../team/partyServants";
import {
  CARD_LABELS, FIXED_ATTACK_CARD_COUNT, createId, normalizeAttackPriority,
  type AttackDraft, type AttackSource,
} from "./battleSceneModel";
import { CommandCodeSelect } from "./CommandCodeSelect";
import { AttackCommandDraft } from "./AttackCommandDraft";

// All fixed and fallback cards use one hand, before any NP takes effect.
export function NormalAttackEditor({ priority, members, faces, bindToMember = false, extraSourceIndex, onChange }: {
  priority?: AttackCard[];
  members: PartyMember[];
  faces: Record<string, string | null>;
  bindToMember?: boolean;
  extraSourceIndex?: number;
  onChange: (priority: AttackCard[]) => void;
}) {
  const [attackDraft, setAttackDraft] = useState<AttackDraft | null>(null);
  useEffect(() => {
    if (!attackDraft) return;
    document.querySelector(".command-content .command-attack-draft")?.scrollIntoView({ block: "nearest" });
    const cancel = (event: KeyboardEvent) => {
      if (event.key === "Escape") setAttackDraft(null);
    };
    document.addEventListener("keydown", cancel);
    return () => document.removeEventListener("keydown", cancel);
  }, [attackDraft]);
  const attackPriority = useMemo(
    () => normalizeAttackPriority(priority ?? []),
    [priority]
  );
  const displaySlot = (card: AttackCard, slot: number) => {
    if (!bindToMember || (card.memberId == null && card.servantId == null)) return slot < 3 ? slot : -1;
    const index = card.memberId != null
      ? members.findIndex(member => member.memberId === card.memberId)
      : resolveMemberRefIndex(members, null, null, card.servantId, card.isSupport);
    return index != null && (index < 3 || index === extraSourceIndex) ? index : -1;
  };
  const finishAttackAction = (source: AttackSource, option: string, commandCodeId: number | null) => {
    const next = [...attackPriority];
    const card = `${source}_${option}`;
    const ref = memberRefAt(members, source);
    const patch = {
      commandCodeId,
      card,
      memberId: ref.memberId,
      servantId: ref.servantId,
      isSupport: ref.isSupport,
    };
    if (attackDraft?.targetIndex != null) {
      next[attackDraft.targetIndex] = {
        ...(next[attackDraft.targetIndex] ?? { id: createId("atk") }),
        ...patch,
      };
    } else {
      next.push({ id: createId("atk"), ...patch });
    }
    onChange(next);
    setAttackDraft(null);
  };

  const clearAttackAction = (index: number) => {
    const next = [...attackPriority];
    if (!next[index]) return;
    next[index] = {
      ...next[index], card: null, commandCodeId: undefined, memberId: null, servantId: null, isSupport: false,
    };
    onChange(next);
  };

  const renderAttackDraft = (draft: AttackDraft) => (
    <AttackCommandDraft key={`attack-draft-${draft.targetIndex ?? "new"}`} draft={draft}
      initialCode={draft.targetIndex == null ? null : attackPriority[draft.targetIndex]?.commandCodeId}
      members={members} extraSourceIndex={extraSourceIndex} faces={faces} onDraftChange={setAttackDraft}
      onSelect={finishAttackAction} onCancel={() => setAttackDraft(null)} />
  );

  return (
    <div className="battle-action-list">
      {attackPriority.map((card, index) => {
        const rowDraft = attackDraft?.targetIndex === index ? attackDraft : null;
        if (rowDraft) return renderAttackDraft(rowDraft);
        const match = card.card?.match(/^servant_([1-6])_(np|buster|arts|quick|all)$/);
        const source = match ? displaySlot(card, Number(match[1]) - 1) : -1;
        const member = members[source];
        const servant = member?.servant;
        const name = source < 0 && match ? "从者不在场" : servantLabel(source, servant ?? null);
        const label = match ? CARD_LABELS[match[2]] : null;
        const edit = () => setAttackDraft({ step: "source", targetIndex: index });
        const fixed = index < FIXED_ATTACK_CARD_COUNT;
        return (
          <div className="battle-action-row committed command-attack-row" key={card.id}>
            {fixed && !card.card ? (
              <span className="battle-action-delete-placeholder" aria-hidden />
            ) : (
              <button
                type="button"
                className={fixed ? "battle-action-clear" : "battle-action-delete"}
                aria-label={fixed ? "清除指令卡" : "删除行动"}
                onClick={() => fixed ? clearAttackAction(index) : onChange(attackPriority.filter((_, i) => i !== index))}
              >
                <Cross2Icon width={13} height={13} />
              </button>
            )}
            {fixed && <span className="battle-attack-slot-label">指令卡{["一", "二", "三"][index]}</span>}
            {match ? (
              <button type="button" className="command-attack-source" aria-label={`重新选择${name}`} title="重新选择从者" onClick={edit}>
                <BattleActorIcon kind="servant" size="inline" label={name}
                  src={servant ? faces[servant.variantKey] : null} isSupport={member?.isSupport} />
                <Text className="battle-action-name">{name}</Text>
              </button>
            ) : (
              <button type="button" className="command-attack-source command-attack-source-placeholder" onClick={edit}>请选择从者</button>
            )}
            <button type="button" className="battle-attack-edit" aria-label={label ? `${name} ${label}` : "未设置攻击"} onClick={edit}>
              <Text size="2" weight="medium">{label ?? "设置攻击"}</Text>
            </button>
            {card.card && !card.card.endsWith("_np") && <CommandCodeSelect value={card.commandCodeId}
              onChange={commandCodeId => onChange(attackPriority.map((entry, pos) =>
                pos === index ? { ...entry, commandCodeId } : entry))} />}
          </div>
        );
      })}
      {attackDraft?.targetIndex === null ? renderAttackDraft(attackDraft) : (
        <div className="battle-add-row">
          <AddRowTrigger iconSize={16} transparentIconBackground
            onClick={() => setAttackDraft({ step: "source", targetIndex: null })}
          >添加一项新的行动</AddRowTrigger>
        </div>
      )}
    </div>
  );
}
