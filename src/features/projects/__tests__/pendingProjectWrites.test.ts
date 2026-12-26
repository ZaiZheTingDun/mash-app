import { describe, expect, it } from "vitest";
import { PendingProjectWrites, projectPatchFields } from "../pendingProjectWrites";
import { DUPLICATE_OWNED_SERVANT } from "../../../types/project";

function deferred() {
  let resolve!: () => void;
  const promise = new Promise<void>((done) => { resolve = done; });
  return { promise, resolve };
}

describe("pending project writes", () => {
  it("waits for every write in a formation batch and ignores unrelated projects", async () => {
    const writes = new PendingProjectWrites();
    const project = deferred();
    const scenes = deferred();
    void writes.track("p1", "project", () => project.promise);
    void writes.track("p1", "scenes", () => scenes.promise);
    void writes.track("p2", "project", () => new Promise(() => {}));
    let finished = false;
    const barrier = writes.wait("p1").then(() => { finished = true; });
    project.resolve();
    await Promise.resolve();
    expect(finished).toBe(false);
    scenes.resolve();
    await barrier;
    expect(finished).toBe(true);
  });

  it("runs each team's saves in order and continues after a rejected write", async () => {
    const writes = new PendingProjectWrites();
    const gate = deferred();
    const order: string[] = [];
    const first = writes.track("a", "limit", async () => {
      await gate.promise;
      order.push("limit");
      throw new Error("写入失败");
    });
    const retry = writes.track("a", "limit", async () => { order.push("retry"); });
    await writes.track("b", "repeat", async () => { order.push("other"); });
    expect(order).toEqual(["other"]);
    gate.resolve();
    await expect(first).rejects.toThrow("写入失败");
    await retry;
    await writes.wait("a");
    expect(order).toEqual(["other", "limit", "retry"]);
  });

  it("blocks stale sharing until the failed operation is successfully retried", async () => {
    const writes = new PendingProjectWrites();
    await writes.track("p1", "formation", async () => { throw new Error("disk error"); }).catch(() => {});
    await expect(writes.wait("p1")).rejects.toThrow("保存失败");
    await writes.track("p1", "project", async () => {});
    await expect(writes.wait("p1")).rejects.toThrow("保存失败");
    await writes.track("p1", "formation", async () => {});
    await expect(writes.wait("p1")).resolves.toBeUndefined();
  });

  it("does not mistake a rejected duplicate for a retry of an earlier failed save", async () => {
    const writes = new PendingProjectWrites();
    const pick = (request: () => Promise<void>) => writes.track("p1", "setServant:slot-1", request);
    await expect(pick(() => Promise.reject(new Error("写入失败")))).rejects.toThrow("写入失败");
    await expect(pick(() => Promise.reject(DUPLICATE_OWNED_SERVANT))).rejects.toBe(DUPLICATE_OWNED_SERVANT);
    await expect(writes.wait("p1")).rejects.toThrow("保存失败");
    await pick(() => Promise.resolve());
    await expect(writes.wait("p1")).resolves.toBeUndefined();
  });

  it("only acknowledges the fields that were actually saved, including nested settings", async () => {
    const writes = new PendingProjectWrites();
    const fields = projectPatchFields({
      supportGrandMode: true, supportServantLevelMin: 120,
      recognitionSettings: { verifySkillActivation: null },
    });
    await expect(writes.track("a", fields, async () => { throw new Error("写入失败"); })).rejects.toThrow();
    await writes.track("a", projectPatchFields({
      supportGrandMode: true, recognitionSettings: { enableExtraClassFilter: true },
    }), async () => {});
    await expect(writes.wait("a")).rejects.toThrow("保存失败");
    await writes.track("a", projectPatchFields({ supportServantLevelMin: 120 }), async () => {});
    await expect(writes.wait("a")).rejects.toThrow("保存失败");
    await writes.track("a", projectPatchFields({ recognitionSettings: { verifySkillActivation: null } }), async () => {});
    await expect(writes.wait("a")).resolves.toBeUndefined();
  });

  it("only retries a failed recovery order within its own profile and project", async () => {
    const writes = new PendingProjectWrites();
    const otherProfile = new PendingProjectWrites();
    const order = projectPatchFields({ apRecoveryOrder: ["rainbow", "gold", "silver", "bronze", "copper"] });
    await expect(writes.track("a", order, async () => { throw new Error("写入失败"); })).rejects.toThrow();
    await writes.track("a", "apRecoveryItems", async () => {});
    await expect(otherProfile.wait("a", "duplicate")).resolves.toBeUndefined();
    await expect(writes.wait("b", "duplicate")).resolves.toBeUndefined();
    await expect(writes.wait("a", "duplicate")).rejects.toThrow("运行设置");
    await writes.track("a", order, async () => {});
    await expect(writes.wait("a", "duplicate")).resolves.toBeUndefined();
  });

  it("only holds up copying for run inputs that still differ from the saved team", async () => {
    const writes = new PendingProjectWrites();
    const fail = async () => { throw new Error("写入失败"); };
    await expect(writes.track("a", "name", fail)).rejects.toThrow();
    await expect(writes.wait("a", "duplicate")).resolves.toBeUndefined();
    const gold = projectPatchFields({ apRecoveryLimits: { gold: 1 } });
    await expect(writes.track("a", gold, fail)).rejects.toThrow();
    await writes.track("a", projectPatchFields({ apRecoveryLimits: { rainbow: 1 } }), async () => {});
    await expect(writes.wait("a", "duplicate")).rejects.toThrow("运行设置");
    await writes.track("a", gold, async () => {});
    await expect(writes.wait("a", "duplicate")).resolves.toBeUndefined();
    await expect(writes.wait("a")).rejects.toThrow("保存失败");
  });
});
