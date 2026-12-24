export type BondBonus = { rate: number } & (
  | { kind: "equipment"; slot: number; traitLabels?: string[] }
  | { kind: "rewardEquipment"; slot: number; id: number; traitLabels?: string[] }
  | { kind: "guidance"; slot: number }
  | { kind: "borrowed"; ids: number[]; traitLabels?: string[] }
  | { kind: "frontline" | "startingSupport" }
);

export interface AutofillSlot {
  id: string;
  support: boolean;
  servantId: number | null;
  variant: string | null;
  ceId: number | null;
  mlb: boolean | null;
  addedMember: boolean;
  addedGrand: boolean;
  grandNotice: string | null;
  addedCe: boolean;
  reward?: { ceId: number | null; mlb: boolean | null; added: boolean };
  before: number;
  after: number;
  note: string | null;
  bonuses: BondBonus[];
}

export interface AutofillPreview {
  previewId: string | null;
  beforeCost: number | null;
  afterCost: number | null;
  cap: number | null;
  before: number;
  after: number;
  slots: AutofillSlot[];
  warnings: string[];
  blockers: string[];
  forms: { member: number; options: { variant: string; cost: number }[] }[];
  tiers: string[];
  rewardTiers: string[];
}
