export interface FlowToolCallDto {
  name: string;
  label: string;
  durationMs: number;
  status: string;
}

export interface FlowStepDto {
  index: number;
  name: string;
  kind: string;
  startedAtMs: number;
  durationMs: number;
  status: string;
  tools: FlowToolCallDto[];
}

export interface FlowTraceSnapshotDto {
  enabled: boolean;
  totalMs: number;
  steps: FlowStepDto[];
  currentStep?: number | null;
}

/** Debug flow-test boundary for the CN enhancement task (serde camelCase). */
export type ServantEnhancementFlowStage =
  | "full"
  | "selectServant"
  | "enhanceToCap"
  | "ascensionOrGrail";

export const SERVANT_ENHANCEMENT_FLOW_STAGE_LABELS: Record<
  ServantEnhancementFlowStage,
  string
> = {
  full: "全部（选择从者 → 满级 → 转临）",
  selectServant: "仅选择从者",
  enhanceToCap: "仅强化到满级",
  ascensionOrGrail: "仅灵基再临/圣杯降临",
};
