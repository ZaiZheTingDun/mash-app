export interface FormationShareCode {
  code: string;
  characters: number;
  copied: boolean;
}

export interface FormationShareMember {
  position: number;
  name: string;
  servantId: number | null;
  servantVariantKey: string | null;
  faceId: number | null;
  isSupport: boolean;
}

export interface ChaldeaPreview {
  teamId: number | null;
  questId: number | null;
  supportSlot: number;
  supportChoices: number[];
  warnings: string[];
  turns: string[];
}

export interface FormationSharePreview {
  chaldea?: ChaldeaPreview;
  token: string;
  targetName: string;
  members: FormationShareMember[];
}
