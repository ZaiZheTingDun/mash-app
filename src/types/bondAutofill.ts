export interface AutofillSlot {
  id: string;
  support: boolean;
  servantId: number | null;
  variant: string | null;
  ceId: number | null;
  mlb: boolean | null;
  addedMember: boolean;
  addedCe: boolean;
  before: number;
  after: number;
  note: string | null;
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
}
