import type { GrandCardRuleConfig, GrandCardStrategy } from "./project";

export type SkillSelectionType =
  | "SelectAddInfo"
  | "selectTreasureDeviceInfo"
  | "commandTypeSelfTreasureDevice";

export interface SkillSelection {
  type: SkillSelectionType;
  index: number;
  optionCount?: number | null;
  label?: string | null;
}

export interface ServantAction {
  type: "servant";
  id: string;
  servant: string | null;
  servantMemberId?: string | null;
  servantId?: number | null;
  servantIsSupport?: boolean;
  skill: string | null;
  skillFormId?: number | null;
  skillSelection?: SkillSelection | null;
  target: string | null;
  targetMemberId?: string | null;
  targetServantId?: number | null;
  targetIsSupport?: boolean;
}

export interface OrderChangeSelection {
  front: string | null;
  frontMemberId?: string | null;
  frontServantId?: number | null;
  frontIsSupport?: boolean;
  back: string | null;
  backMemberId?: string | null;
  backServantId?: number | null;
  backIsSupport?: boolean;
}

export interface EquipmentAction {
  type: "equipment";
  id: string;
  skill: string | null;
  target: string | null;
  targetMemberId?: string | null;
  targetServantId?: number | null;
  targetIsSupport?: boolean;
  orderChange?: OrderChangeSelection | null;
}

export type CommandSpell = "np_release" | "restore";

export interface CommandSpellAction {
  type: "commandSpell";
  id: string;
  spell: CommandSpell | null;
  target: string | null;
  targetMemberId?: string | null;
  targetServantId?: number | null;
  targetIsSupport?: boolean;
}

export interface EnemyTargetAction {
  type: "enemyTarget";
  id: string;
  target: string | null;
}

export type PreparationAction =
  | ServantAction
  | EquipmentAction
  | CommandSpellAction
  | EnemyTargetAction;

export interface AttackCard {
  commandCodeId?: number | null;
  id: string;
  card: string | null;
  memberId?: string | null;
  servantId?: number | null;
  isSupport?: boolean;
}

export type AttackMode = "normal" | "critical" | "advanced";
export type CriticalChainType = "mighty" | "buster" | "arts" | "quick";

export interface AttackMemberPriorityItem {
  memberId?: string | null;
  slotIndex: number;
  servantId?: number | null;
  isSupport?: boolean;
}

export interface CriticalAttackStrategy {
  memberPriority: AttackMemberPriorityItem[];
  chainPriority: CriticalChainType[];
}

export interface AdvancedCardStrategy {
  customRules: GrandCardRuleConfig[];
}

export interface BattleTurn {
  id: string;
  preparationActions: PreparationAction[];
  servantActions: ServantAction[];
  equipmentActions: EquipmentAction[];
  commandSpellActions: CommandSpellAction[];
  enemyTarget?: string | null;
  attackPriority: AttackCard[];
  attackMode?: AttackMode;
  criticalStrategy?: CriticalAttackStrategy;
  advancedCardStrategy?: AdvancedCardStrategy;
}

export interface BattleScene {
  id: string;
  turns: BattleTurn[];
  preparationActions?: PreparationAction[];
  servantActions?: ServantAction[];
  equipmentActions?: EquipmentAction[];
  commandSpellActions?: CommandSpellAction[];
  enemyTarget?: string | null;
  attackPriority?: AttackCard[];
}

export interface AdvancedNpSlotCondition {
  servant: "servant_1" | "servant_2" | "servant_3";
  memberId?: string | null;
  servantId?: number | null;
  isSupport?: boolean;
  ready: boolean;
}

export interface AdvancedNpConditionGroup {
  id: string;
  slots: AdvancedNpSlotCondition[];
}

export interface AdvancedCommandCardCondition {
  slot: number;
  servant: "servant_1" | "servant_2" | "servant_3" | "any";
  memberId?: string | null;
  servantId?: number | null;
  isSupport?: boolean;
  suit: "buster" | "arts" | "quick" | "any";
  minCritChance: number | null;
}

export interface AdvancedCommandConditionGroup {
  id: string;
  cards: AdvancedCommandCardCondition[];
}

export interface AdvancedAttackAction {
  type: "attack";
  id: string;
  card: string | null;
  memberId?: string | null;
  servantId?: number | null;
  isSupport?: boolean;
}

export type AdvancedAction = PreparationAction | AdvancedAttackAction;

export interface AdvancedRule {
  id: string;
  npConditionGroups: AdvancedNpConditionGroup[];
  commandConditionGroups: AdvancedCommandConditionGroup[];
  actions: AdvancedAction[];
}

export type AdvancedOutputType = "np" | "critical";

export interface AdvancedMainOutput {
  memberId?: string | null;
  servant: "servant_1" | "servant_2" | "servant_3" | null;
  servantId?: number | null;
  isSupport?: boolean;
  outputType: AdvancedOutputType | null;
  npCard?: "auto" | "buster" | "arts" | "quick" | null;
}

export interface AdvancedBattleTurn {
  id: string;
  actions: PreparationAction[];
  /** Omitted for the original Grand Battle strategy. */
  attackMode?: "grand" | "normal";
  attackPriority?: AttackCard[];
  grandCardStrategy?: GrandCardStrategy;
}

/** Original slot indexes in display order. A null slot is vacant. */
export type PartyOrder = (number | null)[];

export interface TurnPartyPreview {
  start: PartyOrder;
  /** Before each action, plus one final entry for appending an action. */
  actions: PartyOrder[];
  attack: PartyOrder;
  controlCount: number;
}

export interface ScenePartyPreview {
  controls: PartyOrder[];
  turns: TurnPartyPreview[];
}

export interface AdvancedBattleScene {
  id: string;
  enemyTarget?: string | null;
  mainOutput?: AdvancedMainOutput | null;
  grandAutoOrderChange?: boolean | null;
  commandConditions?: AdvancedCommandCardCondition[];
  controlActions?: PreparationAction[];
  turns?: AdvancedBattleTurn[];
  /** Legacy single-turn field. Normalization migrates it to turns[0]. */
  startupActions?: PreparationAction[];
  rules: AdvancedRule[];
}
