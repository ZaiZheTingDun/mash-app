import { useCallback, useContext, useEffect, useMemo, useState } from "react";
import type { PreparationAction } from "../../types/command";
import { CatalogRevision } from "../catalogRevision";
import { createPartyReplay, deriveReplayAfterPreparationActions, type PartyReplay } from "../team/partyServants";
import {
  preparationEditDraft,
  servantSlotIndex,
  type PartySlot,
  type PrepDraft,
  type PrepSource,
} from "./battleSceneModel";
import {
  makeOrderChangeAction,
  makePreparationAction,
  selectPreparationSkillOption,
  startPreparationSkill,
  type PreparationContext,
  type PreparationResult,
  type TargetDraft,
} from "./preparationActions";

interface DraftState {
  actionId: string | null;
  draft: PrepDraft;
  revision: string;
}

const hints: Record<PrepDraft["step"], string> = {
  source: "选择前排从者或御主礼装",
  option: "选择技能",
  target: "选择目标",
  orderChange: "从前排和后排各选择一名从者",
  skillSelection: "选择技能选项",
};

// The caller keys the editor by project, scene, turn and step. Within that
// scope, the action ID follows the row even when its index changes.
export function usePreparationEditor(
  actions: PreparationAction[],
  context: PreparationContext,
  onChange: (actions: PreparationAction[]) => void,
  initialReplay?: PartyReplay,
) {
  const revision = useContext(CatalogRevision);
  const [state, setState] = useState<DraftState | null>(null);
  const actionId = state?.actionId ?? null;
  const index = actionId == null ? null : actions.findIndex(action => action.id === actionId);
  const draft = index === -1 ? null : state?.draft ?? null;

  const scrollToDraft = useCallback((element: HTMLDivElement | null) => {
    if (draft) element?.scrollIntoView({ block: "nearest" });
  }, [draft]);

  // A refresh can remove the edited row without changing the enclosing turn.
  if (index === -1) {
    setState(null);
  } else if (
    state?.revision !== revision &&
    (draft?.step === "skillSelection" || draft?.step === "target") &&
    servantSlotIndex(draft.source) != null
  ) {
    // Options and targeting rules belong to the previous server or asset pack.
    setState({ actionId, revision, draft: { step: "option", source: draft.source } });
  }

  useEffect(() => {
    if (!draft) return;
    const cancel = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (event.target instanceof Element && event.target.closest('[role="alertdialog"]')) return;
      setState(null);
    };
    document.addEventListener("keydown", cancel);
    return () => document.removeEventListener("keydown", cancel);
  }, [draft]);

  const { members } = context;
  const { lineups, currentReplay } = useMemo(() => {
    let currentReplay = initialReplay ?? createPartyReplay(members);
    const lineups = [];
    for (const action of actions) {
      lineups.push(currentReplay.members);
      currentReplay = deriveReplayAfterPreparationActions(currentReplay, [action]);
    }
    return { lineups, currentReplay };
  }, [members, actions, initialReplay]);
  const currentMembers = currentReplay.members;

  const draftMembers = index == null ? currentMembers : lineups[index] ?? members;
  const draftContext = { ...context, members: draftMembers };
  const setDraft = (draft: PrepDraft) => setState({ actionId, draft, revision });
  const commit = (action: PreparationAction) => {
    if (index === -1) return;
    onChange(actionId == null
      ? [...actions, action]
      : actions.map(existing => existing.id === actionId ? { ...action, id: actionId } : existing));
    setState(null);
  };
  const apply = (result: PreparationResult) => {
    if (result.type === "action") commit(result.action);
    else setDraft(result.draft);
  };

  return {
    draft, scrollToDraft, draftMembers, lineups, currentMembers, currentReplay, actionId, commit, setDraft,
    heading: {
      hint: draft ? hints[draft.step] : "",
      onReselect: draft?.step === "option" && draft.source !== "commandSpell"
        ? () => setDraft({ step: "source" }) : undefined,
      onCancel: () => setState(null),
    },
    edit(action: PreparationAction, initial = preparationEditDraft(action)) {
      setState({ actionId: action.id, draft: initial, revision });
    },
    remove(index: number) {
      onChange(actions.filter((_, i) => i !== index));
    },
    move(index: number, direction: -1 | 1) {
      const next = [...actions];
      const other = index + direction;
      [next[index], next[other]] = [next[other], next[index]];
      onChange(next);
    },
    selectSkill(source: PrepSource, skill: string) {
      apply(startPreparationSkill(draftContext, source, skill));
    },
    finishSkillSelection(draft: Extract<PrepDraft, { step: "skillSelection" }>, option: { index: number; label: string }) {
      apply(selectPreparationSkillOption(draftContext, draft, option));
    },
    finishTarget(draft: TargetDraft, target: string | null) {
      commit(makePreparationAction(draft, target, draftMembers));
    },
    finishOrderChange(draft: Extract<PrepDraft, { step: "orderChange" }>, back: PartySlot) {
      const action = makeOrderChangeAction(draft, back, draftMembers);
      if (action) commit(action);
    },
  };
}
