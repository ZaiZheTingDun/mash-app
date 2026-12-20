import type { AdvancedBattleTurn, PartyOrder } from "../../types/command";
import type { GrandCardStrategy } from "../../types/project";
import { NormalAttackEditor } from "../battle/NormalAttackEditor";
import { membersInOrder } from "../battle/partyPreview";
import type { PartyMember } from "../team/partyServants";
import { GrandCardStrategyPanel } from "./AdvancedGrandStrategyPanel";

export function GrandAttackEditor({ turn, grandCardStrategy, members, attackOrder, autoOrderChangeSlot, faces, onChange }: {
  turn: AdvancedBattleTurn;
  grandCardStrategy?: GrandCardStrategy;
  members: PartyMember[];
  attackOrder?: PartyOrder;
  autoOrderChangeSlot?: number | null;
  faces: Record<string, string | null>;
  onChange: (turn: AdvancedBattleTurn) => void;
}) {
  const mode = turn.attackMode ?? "grand";
  const incomingIndex = autoOrderChangeSlot == null || !members[autoOrderChangeSlot]?.servant
    ? -1
    : (attackOrder?.indexOf(autoOrderChangeSlot) ?? autoOrderChangeSlot);
  return (
    <section className="battle-phase battle-attack-phase">
      <div className="battle-attack-heading">
        <div className="command-mode-options" role="group" aria-label="攻击模式">
          {([["grand", "戴冠战策略"], ["normal", "普通出卡"]] as const).map(([attackMode, label]) => (
            <button type="button" key={attackMode} aria-pressed={mode === attackMode}
              onClick={() => onChange({ ...turn, attackMode })}>
              <i className="command-diamond" />{label}
            </button>
          ))}
        </div>
        <div className="battle-phase-label">攻击模式</div>
      </div>
      {mode === "normal" ? (
        <NormalAttackEditor
          bindToMember
          priority={turn.attackPriority}
          members={membersInOrder(members, attackOrder)}
          extraSourceIndex={incomingIndex >= 3 ? incomingIndex : undefined}
          faces={faces}
          onChange={attackPriority => onChange({ ...turn, attackPriority })}
        />
      ) : (
        <GrandCardStrategyPanel
          strategy={turn.grandCardStrategy ?? grandCardStrategy}
          embedded
          partyMembers={members}
          faces={faces}
          onChange={strategy => onChange({ ...turn, grandCardStrategy: strategy })}
        />
      )}
    </section>
  );
}
