import { DUPLICATE_OWNED_SERVANT, type ProjectPatch } from "../../types/project";

// Each run-settings edit replaces one field group. Limits are edited per item,
// so saving a gold fruit cap must not acknowledge a failed quartz cap.
export function projectPatchKey(patch: ProjectPatch): string {
  return Object.keys(patch)
    .flatMap(key => key === "apRecoveryLimits"
      ? Object.keys(patch.apRecoveryLimits ?? {}).map(item => `apRecoveryLimits.${item}`)
      : key)
    .sort()
    .join(",");
}

/** Transient IPC coordination only; persisted state remains backend-owned. */
export class PendingProjectWrites {
  private pending = new Map<string, Promise<void>>();
  private failures = new Map<string, Set<string>>();

  track<T>(projectId: string, operation: string, action: () => Promise<T>): Promise<T> {
    // A project response is a full snapshot. Keep its writes in input order,
    // without delaying another project or a run started with explicit overrides.
    const previous = this.pending.get(projectId) ?? Promise.resolve();
    const task = previous.then(action);
    const settled = task.then(
      () => { this.failures.get(projectId)?.delete(operation); },
      (error: unknown) => {
        // A refused pick neither changes the saved team nor retries an
        // earlier failed save. Keep the project's failure set unchanged.
        if (error === DUPLICATE_OWNED_SERVANT) return;
        const failures = this.failures.get(projectId) ?? new Set<string>();
        failures.add(operation);
        this.failures.set(projectId, failures);
      },
    );
    this.pending.set(projectId, settled);
    void settled.then(() => {
      if (this.pending.get(projectId) === settled) this.pending.delete(projectId);
    });
    return task;
  }

  async wait(projectId: string): Promise<void> {
    while (this.pending.has(projectId)) await this.pending.get(projectId);
    if (this.failures.get(projectId)?.size) {
      throw new Error("编队尚有保存失败的修改，请重新编辑保存后再分享。");
    }
  }
}
