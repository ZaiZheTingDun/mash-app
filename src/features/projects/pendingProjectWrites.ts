import { DUPLICATE_OWNED_SERVANT, type ProjectPatch } from "../../types/project";

// A field can be saved on its own or as part of a larger form. The backend
// merges limits and recognition settings by entry and replaces other fields.
export function projectPatchFields(patch: ProjectPatch): string[] {
  return Object.entries(patch).flatMap(([key, value]) => {
    if (value === undefined) return [];
    if (key === "apRecoveryLimits" || key === "recognitionSettings") {
      return Object.entries(value).flatMap(([field, edit]) =>
        edit === undefined ? [] : [`${key}.${field}`]);
    }
    return [key];
  });
}

/** Transient IPC coordination only; persisted state remains backend-owned. */
export class PendingProjectWrites {
  private pending = new Map<string, {
    tail: Promise<void>;
    latestByField: Map<string, Promise<void>>;
  }>();
  private failures = new Map<string, Set<string>>();

  needsRetry(projectId: string, field: string): boolean {
    return this.failures.get(projectId)?.has(field) === true &&
      !this.pending.get(projectId)?.latestByField.has(field);
  }

  track<T>(projectId: string, operation: string | string[], action: () => Promise<T>): Promise<T> {
    // A project response is a full snapshot. Keep its writes in input order,
    // without delaying another project or a run started with explicit overrides.
    const fields = typeof operation === "string" ? [operation] : operation;
    const queue = this.pending.get(projectId) ?? {
      tail: Promise.resolve(), latestByField: new Map<string, Promise<void>>(),
    };
    const task = queue.tail.then(action);
    const settled = task.then(
      () => {
        const failures = this.failures.get(projectId);
        if (!failures) return;
        for (const field of fields) failures.delete(field);
        if (!failures.size) this.failures.delete(projectId);
      },
      (error: unknown) => {
        // A refused pick neither changes the saved team nor retries an
        // earlier failed save. Keep the project's failure set unchanged.
        if (error === DUPLICATE_OWNED_SERVANT) return;
        const failures = this.failures.get(projectId) ?? new Set<string>();
        for (const field of fields) failures.add(field);
        this.failures.set(projectId, failures);
      },
    );
    queue.tail = settled;
    for (const field of fields) queue.latestByField.set(field, settled);
    this.pending.set(projectId, queue);
    void settled.then(() => {
      for (const field of fields) {
        if (queue.latestByField.get(field) === settled) queue.latestByField.delete(field);
      }
      if (queue.tail === settled) this.pending.delete(projectId);
    });
    return task;
  }

  async wait(projectId: string, purpose: "share" | "duplicate" = "share"): Promise<void> {
    while (this.pending.has(projectId)) await this.pending.get(projectId)?.tail;
    const failures = this.failures.get(projectId);
    if (!failures?.size) return;
    if (purpose === "duplicate") {
      // Only run inputs stay visible after a failed save. Copying the saved
      // snapshot would silently replace them, e.g. a fruit cap with unlimited.
      for (const field of failures) {
        if (field === "repeatMode" || field === "repeatCount" ||
            field === "apRecoveryOrder" || field === "apRecoveryItems" || field.startsWith("apRecoveryLimits.")) {
          throw new Error("运行设置保存失败，请返回运行设置重试保存后再复制。");
        }
      }
      return;
    }
    throw new Error("编队尚有保存失败的修改，请重新保存后再试。");
  }
}
