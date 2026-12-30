import { expect, expectTypeOf, it } from "vitest";
import type { invoke } from "../../tauri";
import type {
  AutomationControlError,
  AutomationControlSnapshot,
  SetAutomationRunPausedRequest,
} from "../automationControl";
import samples from "./automationControl.json";

it("matches the Rust control snapshots and targets the same run on resume", () => {
  const idle: AutomationControlSnapshot = { revision: 0, active: null };
  const paused = {
    revision: 18,
    active: {
      kind: "friendPointSummon",
      runId: samples.paused.active.runId,
      phase: "paused",
      manualPause: true,
      device: "awaitingResume",
    },
  } satisfies AutomationControlSnapshot;
  const { kind, runId } = paused.active;
  const resume: SetAutomationRunPausedRequest = { kind, runId, paused: false };
  expectTypeOf(resume).toExtend<Parameters<typeof invoke>[1]>();
  expect({ idle, paused, resume }).toStrictEqual(samples);
});

it("keeps all wire fields required and only the active run nullable", () => {
  type Kind = "battle" | "lotteryDraw" | "servantEnhancement" | "craftEssenceEnhancement" | "friendPointSummon";
  expectTypeOf<AutomationControlSnapshot>().toEqualTypeOf<{
    revision: number;
    active: {
      kind: Kind;
      runId: string;
      phase: "starting" | "running" | "pausing" | "paused" | "awaitingDecision" | "stopping" | "finishing";
      manualPause: boolean;
      device: "available" | "unavailable" | "awaitingResume";
    } | null;
  }>();
  expectTypeOf<SetAutomationRunPausedRequest>().toEqualTypeOf<{
    kind: Kind;
    runId: string;
    paused: boolean;
  }>();
  expectTypeOf<AutomationControlError>().toEqualTypeOf<{
    code: "noActiveRun" | "runMismatch" | "decisionRequired" | "deviceUnavailable" | "stopping" | "finishing";
    message: string;
  }>();
});
