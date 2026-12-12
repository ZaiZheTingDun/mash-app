import { describe, expect, it } from "vitest";
import { PendingProjectWrites } from "../pendingProjectWrites";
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
});
