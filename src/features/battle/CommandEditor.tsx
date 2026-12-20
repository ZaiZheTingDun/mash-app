import type { MysticCodeGender, SkillEditorLayout } from "../../types/appUiSettings";
import { useEffect, useState } from "react";
import { Button, Text } from "@radix-ui/themes";
import { AdvancedCommandEditor } from "../advanced/AdvancedCommandEditor";
import { CommandWorkspace, type CommandStep } from "./CommandWorkspace";
import { useCommandDocument } from "./useCommandDocument";
import { BattleSceneBlock } from "./BattleSceneBlock";
import { preparationSkillUsageBeforeTurn } from "./preparationSkillUsage";
import {
  toPartyMembers,
  type PartyMember,
} from "../team/partyServants";
import type { BattleScene, BattleTurn } from "../../types/command";
import type { GrandCardStrategy, GrandClass, GrandClassDefinition, GrandServantConfig } from "../../types/project";
import type { Servant } from "../../types/servant";
import type { MysticCode } from "../../types/mysticCode";

interface CommandEditorProps {
  skillEditorLayout?: SkillEditorLayout;
  projectId: string | null;
  onBusyChange?: (busy: boolean) => void;
  partyLineup: (Servant | null)[];
  partyMembers?: PartyMember[];
  advancedMode?: boolean;
  disableAutoSkillTargetRecognition?: boolean;
  mysticCode?: MysticCode | null;
  homeMasterCode?: MysticCode | null;
  mysticCodeGender?: MysticCodeGender;
  grandServants?: GrandServantConfig[];
  grandClass?: GrandClass;
  grandClassDefinition?: GrandClassDefinition;
  grandCardStrategy?: GrandCardStrategy;
  turnAttackModesEnabled?: boolean;
  onGrandServantsChange?: (grandServants: GrandServantConfig[]) => void;
}

export function CommandEditor({
  skillEditorLayout = "guided",
  projectId,
  onBusyChange,
  partyLineup,
  partyMembers,
  advancedMode = false,
  disableAutoSkillTargetRecognition = false,
  mysticCode = null,
  homeMasterCode = null,
  mysticCodeGender = "female",
  grandServants = [],
  grandClassDefinition,
  grandCardStrategy,
  turnAttackModesEnabled = false,
  onGrandServantsChange,
}: CommandEditorProps) {
  const [step, setStep] = useState<CommandStep>("prep");
  const initialPartyMembers = partyMembers ?? toPartyMembers(partyLineup);
  const editor = useCommandDocument<BattleScene>(advancedMode ? null : projectId, false, initialPartyMembers);
  useEffect(() => {
    if (advancedMode) return;
    onBusyChange?.(Boolean(projectId) && (editor.busy || (!editor.document && !editor.error)));
    return () => onBusyChange?.(false);
  }, [advancedMode, projectId, editor.busy, editor.document, editor.error, onBusyChange]);

  if (advancedMode) {
    return (
      <AdvancedCommandEditor
        skillEditorLayout={skillEditorLayout}
        onBusyChange={onBusyChange}
        projectId={projectId}
        partyLineup={partyLineup}
        partyMembers={initialPartyMembers}
        disableAutoSkillTargetRecognition={disableAutoSkillTargetRecognition}
        mysticCode={mysticCode} homeMasterCode={homeMasterCode} mysticCodeGender={mysticCodeGender}
        grandServants={grandServants}
        grandClassDefinition={grandClassDefinition}
        grandCardStrategy={grandCardStrategy}
        onGrandServantsChange={onGrandServantsChange}
      />
    );
  }

  const document = editor.document;
  if (!document) return editor.error
    ? <Text color="red" role="alert">{editor.error} <Button onClick={editor.retry}>重试</Button></Text>
    : <Text color="gray">{projectId ? "加载指令…" : "请先选择队伍"}</Text>;
  const { scenes, wave: activeIndex, turn: activeTurnIndex } = document;
  const activeScene = scenes[activeIndex];
  const activeTurn = activeScene.turns[activeTurnIndex];
  const configured = (turn: BattleTurn) => Boolean(turn.preparationActions?.length || turn.enemyTarget || turn.attackPriority.some(card => card.card) || turn.attackMode !== "normal");
  return <CommandWorkspace
    wave={activeIndex} waveCount={scenes.length} turn={activeTurnIndex} turns={activeScene.turns}
    fixedPreparation={skillEditorLayout === "simple" && step === "prep"}
    step={step} onStep={setStep} busy={editor.busy} error={editor.error}
    onWave={wave => editor.navigate(wave, 0)} onTurn={turn => editor.navigate(activeIndex, turn)}
    onAddWave={() => void editor.mutate({ type: "addWave" })} onDeleteWave={() => void editor.mutate({ type: "deleteWave" })}
    onAddTurn={() => void editor.mutate({ type: "addTurn" })} onDeleteTurn={() => void editor.mutate({ type: "deleteTurn" })}
    configuredWave={activeScene.turns.some(configured)} configuredTurn={configured(activeTurn)}
  >
    <BattleSceneBlock key={`${projectId}:${activeScene.id}:${activeTurn.id}:${step}`} scene={activeTurn}
      previousSkillUsage={skillEditorLayout === "simple" ? preparationSkillUsageBeforeTurn(initialPartyMembers, scenes, activeIndex, activeTurnIndex, document.partyPreview) : undefined}
      partyServants={partyLineup} partyMembers={initialPartyMembers}
      preview={document.partyPreview[activeIndex]?.turns[activeTurnIndex]}
      disableAutoSkillTargetRecognition={disableAutoSkillTargetRecognition} mysticCode={mysticCode} homeMasterCode={homeMasterCode} mysticCodeGender={mysticCodeGender}
      skillEditorLayout={skillEditorLayout}
      turnAttackModesEnabled={turnAttackModesEnabled} step={step}
      onChange={turn => void editor.mutate({ type: "updateTurn", turn })} />
  </CommandWorkspace>;
}
