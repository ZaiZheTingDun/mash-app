export type LotteryDrawStatus =
  | { status: "idle" | "starting" | "running" | "stopping" | "stopped" }
  | { status: "error"; message: string };

export interface LotteryDrawPosition {
  x: number;
  y: number;
}
