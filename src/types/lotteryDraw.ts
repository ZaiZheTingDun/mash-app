export type LotteryDrawStatus =
  | { status: "idle" | "starting" | "running" | "stopping" | "stopped" }
  | { status: "error"; message: string };
