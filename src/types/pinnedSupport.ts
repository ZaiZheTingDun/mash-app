export interface SupportNames {
  masterName: string;
  servantName: string;
}

export interface PinnedSupport extends SupportNames {
  servantId: number | null;
  variantKey: string | null;
  avatarPng: string;
  warning: string | null;
}

export interface SupportCandidate extends SupportNames {
  candidateId: string;
  previewPng: string;
  selectable: boolean;
}

export interface SupportCapture {
  captureId: string;
  rows: SupportCandidate[];
}

export interface PinnedSupportPause extends SupportNames {
  runId: string;
  checkId: number;
  projectId: string;
  reason: string;
  refreshCount: number;
}
