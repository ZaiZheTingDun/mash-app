import { useCallback, useMemo, useState } from "react";
import type { Project, ProjectPatch, RunSettingsPatch } from "../../types/project";
import { projectPatchFields } from "../projects/pendingProjectWrites";

interface PendingEdit {
  projectId: string;
  key: string;
  patch: RunSettingsPatch;
  error?: string;
}

export interface RunSettingsSaveError {
  message: string;
  retry: () => void;
}

// Keep unconfirmed inputs at the window boundary, so navigating away during a
// save doesn't lose a limit or change which items require launch confirmation.
export function usePendingRunSettings(
  projects: Project[],
  save: (projectId: string, patch: ProjectPatch) => Promise<void>,
  activeProjectId: string | null,
) {
  const [pending, setPending] = useState<PendingEdit[]>([]);
  const updateRunSettings = useCallback(async (projectId: string, patch: RunSettingsPatch) => {
    // Every control writes one group (repeat mode + count, selected items or
    // one item limit). Only the latest input in each group can be retried.
    const edit = { projectId, key: projectPatchFields(patch).sort().join(","), patch };
    setPending((entries) => [
      ...entries.filter((entry) => entry.projectId !== projectId || entry.key !== edit.key),
      edit,
    ]);
    try {
      await save(projectId, patch);
      setPending((entries) => entries.filter((entry) => entry !== edit));
    } catch (reason) {
      // A failure must never revert a cap to the project's saved unlimited value.
      setPending((entries) => entries.map((entry) => entry === edit
        ? { ...edit, error: String(reason) }
        : entry));
    }
  }, [save]);

  const runProjects = useMemo(() => {
    if (!pending.length) return projects;
    return projects.map((project) => pending.reduce((current, { projectId, patch }) => {
      if (projectId !== project.id) return current;
      return {
        ...current,
        ...patch,
        apRecoveryLimits: { ...current.apRecoveryLimits, ...patch.apRecoveryLimits },
      };
    }, project));
  }, [pending, projects]);

  const failed = pending.filter((entry) => entry.projectId === activeProjectId && entry.error != null);
  const runSettingsSaveError: RunSettingsSaveError | null = failed.length ? {
    message: [...new Set(failed.map((entry) => entry.error))].join("、"),
    retry: () => {
      for (const { projectId, patch } of failed) void updateRunSettings(projectId, patch);
    },
  } : null;

  return { runProjects, updateRunSettings, runSettingsSaveError };
}
