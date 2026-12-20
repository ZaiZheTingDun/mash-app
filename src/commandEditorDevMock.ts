// Browser-only emulation of the editor IPC. Production state is owned by Rust.
import type { AdvancedBattleScene, BattleScene, BattleTurn, ScenePartyPreview } from "./types/command";
import type { CommandDocument, CommandMutation } from "./features/battle/useCommandDocument";
import { normalizeAttackPriority } from "./features/battle/battleSceneModel";
import { createDefaultAdvancedTurn, createDefaultScene, normalizeScene } from "./features/advanced/advancedCommandModel";

type DocumentScene = BattleScene | AdvancedBattleScene;
type Bridge = (command: string, args: Record<string, unknown>) => Promise<unknown>;
function normalScene(): BattleScene {
  return {id:crypto.randomUUID(),turns:[{id:crypto.randomUUID(),preparationActions:[],servantActions:[],equipmentActions:[],commandSpellActions:[],enemyTarget:null,attackPriority:Array.from({length:3},()=>({id:crypto.randomUUID(),card:null})),attackMode:"normal",criticalStrategy:{memberPriority:[],chainPriority:["mighty","buster","arts","quick"]},advancedCardStrategy:{customRules:[]}}]};
}
function normalize(scenes: DocumentScene[], advanced: boolean): DocumentScene[] {
  if(advanced)return (scenes.length ? scenes : [createDefaultScene()]).map(scene=>normalizeScene(scene as AdvancedBattleScene));
  return (scenes.length ? scenes : [normalScene()]).map(value=>{
    const scene=value as BattleScene;
    return {id:scene.id,turns:(scene.turns?.length ? scene.turns : [{...scene,id:`${scene.id}_turn_1`} as BattleTurn]).map(turn=>{
      const cards=[...(turn.attackPriority??[])];while(cards.length<3)cards.push({id:crypto.randomUUID(),card:null});
      return {...turn,preparationActions:turn.preparationActions ?? [...(turn.servantActions??[]),...(turn.equipmentActions??[]),...(turn.commandSpellActions??[])],servantActions:[],equipmentActions:[],commandSpellActions:[],attackPriority:cards,attackMode:turn.attackMode??"normal"};
    })};
  });
}

// Browser fixtures have no Rust runner. Supply the IPC shape without replaying battle rules.
function preview(scenes: DocumentScene[]): ScenePartyPreview[] {
  const initial = [0, 1, 2, 3, 4, 5];
  return scenes.map(scene => {
    const controls = (scene as AdvancedBattleScene).controlActions ?? [];
    return {
      controls: Array(controls.length + 1).fill(initial),
      turns: (scene.turns ?? []).map(turn => {
        const actions = "actions" in turn ? turn.actions : turn.preparationActions ?? [];
        return {
          start: initial, attack: initial, controlCount: controls.length,
          actions: Array(actions.length + 1).fill(initial),
        };
      }),
    };
  });
}

function normalizeGrandCards(scenes: DocumentScene[]) {
  for (const { turns } of scenes as AdvancedBattleScene[]) {
    for (const turn of turns ?? []) {
      if (turn.attackMode === "normal") turn.attackPriority = normalizeAttackPriority(turn.attackPriority ?? []);
    }
  }
}

export function commandEditorDevBridge(bridge: Bridge): Bridge {
  const documents=new Map<string,DocumentScene[]>();
  return async(command,args)=>{
    if(command!=="load_command_editor"&&command!=="mutate_command_editor")return bridge(command,args);
    const advanced=args.advanced===true,key=`${args.projectId}:${advanced}`;
    const load=advanced?"load_advanced_battle_scenes":"load_battle_scenes",save=advanced?"save_advanced_battle_scenes":"save_battle_scenes";
    if(command==="load_command_editor"){
      const scenes=normalize((await bridge(load,{projectId:args.projectId}) as DocumentScene[] | null) ?? [],advanced);
      if (advanced) normalizeGrandCards(scenes);
      documents.set(key,scenes);
      return { scenes, wave: 0, turn: 0, partyPreview: preview(scenes) } satisfies CommandDocument<DocumentScene>;
    }
    const before=documents.get(key);if(!before)throw Error("请先加载指令");
    const scenes=structuredClone(before);
    let wave=Number(args.wave),turn=Number(args.turn);
    const mutation=args.mutation as CommandMutation;
    if(mutation.type==="addWave"){if(advanced)throw Error("冠位模式只支持一面");scenes.push(normalScene());wave=scenes.length-1;turn=0;}
    else if(mutation.type==="deleteWave"){if(scenes.length<=1)throw Error("至少保留一面");scenes.splice(wave,1);wave=Math.min(wave,scenes.length-1);turn=0;}
    else if (mutation.type === "addTurn") {
      const scene = scenes[wave];
      if (advanced) {
        (scene as AdvancedBattleScene).turns!.push({
          ...createDefaultAdvancedTurn(),
          grandCardStrategy: { customRules: [] },
        });
      } else {
        (scene as BattleScene).turns.push(normalScene().turns[0]);
      }
      turn = scene.turns!.length - 1;
    }
    else if(mutation.type==="deleteTurn"){const turns=scenes[wave].turns!;if(turns.length<=1)throw Error("至少保留一个回合");turns.splice(turn,1);turn=Math.min(turn,turns.length-1);}
    else if(mutation.type==="updateScene")scenes[wave]=mutation.scene;
    else if(mutation.type==="updateTurn")scenes[wave].turns![turn]=mutation.turn;
    else throw Error("未知指令修改类型");
    if (advanced) normalizeGrandCards(scenes);
    await bridge(save,{projectId:args.projectId,scenes});documents.set(key,scenes);
    return { scenes, wave, turn, partyPreview: preview(scenes) } satisfies CommandDocument<DocumentScene>;
  };
}
