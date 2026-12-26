export type NoblePhantasmDetectionMode = "card" | "gauge" | "gaugeBeforeAttack";

export type CommandCodeMode = "strict" | "prefer";

export interface RecognitionSettings {
  commandCodeMode: CommandCodeMode;
  autoFriendRequest: boolean;
  noblePhantasmDetectionMode: NoblePhantasmDetectionMode;
  supportCeThreshold: number;
  supportCeFullGateThreshold: number;
  supportMlbIconThreshold: number;
  supportBondIconThreshold: number;
  stopOnBondLevelUp: boolean;
  stopOnBondMaxLevel: boolean;
  autoCaptureBondLevelUp: boolean;
  verifySkillActivation: boolean;
  enableExtraClassFilter: boolean;
  supportFullListOcrFallback: boolean;
  unknownScreenTimeoutCount: number;
  apRecoveryConfirmWaitMs: number;
}

export type SupportClassFilterMode = "correspondingClass" | "allClasses" | "both";

export interface ProjectRecognitionSettings {
  supportClassFilterMode?: SupportClassFilterMode;
  maxSupportScrolls?: number | null;
  supportCeThreshold?: number;
  supportCeFullGateThreshold?: number;
  supportMlbIconThreshold?: number;
  supportBondIconThreshold?: number;
  verifySkillActivation?: boolean;
  enableExtraClassFilter?: boolean;
  stopOnFiveStarCeDrop?: boolean;
  fiveStarCeDropTargetCount?: number;
}
