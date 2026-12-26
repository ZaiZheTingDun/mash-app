import { useState, useCallback, useEffect, useMemo, useRef } from "react";
import { invoke, listen } from "../../tauri";
import type { FormationChange, GrandClass, GrandClassDefinition, OwnedGrandSlotChange, Project, ProjectCatalog, ProjectPatch } from "../../types/project";
import { projectThresholdScope, waitForThresholdWrites } from "../settings/recognitionThresholdQueue";
import type { ThresholdKey } from "../settings/recognitionSettingsModel";
import { PendingProjectWrites, projectPatchFields } from "./pendingProjectWrites";

type FormationEdit = FormationChange | { type: "deleteServant"; slotId: string };

function formationWriteFields(change: FormationEdit, supportSlotId?: string) {
  // A failed preset immediately shows the saved value. Queue it before reads,
  // but don't leave a retry requirement after the user fills the empty slot.
  if (change.type === "setEmptyGrandMode") return [];
  if (change.type === "reorder") return "reorder";
  if (change.type !== "swapCraftEssences") return `${change.type}:${change.slotId}`;
  // A swap and the individual pickers write the same saved fields. Either
  // path can retry a failed edit, even when the drag direction is reversed.
  if (change.from.slotId === supportSlotId) {
    return ["supportGrandCraftEssenceIds", "supportGrandCraftEssenceIdLists", "supportGrandCraftEssenceMlbRequired"];
  }
  return [change.from, change.to].map(({ slotId, position }) => position === "first"
    ? `setCraftEssences:${slotId}`
    : `owned-grand:${slotId}:grandCraftEssence`);
}

export function useProjects(startupReady: boolean) {
  const projectWrites = useRef(new PendingProjectWrites());
  const needsProjectFieldRetry = useCallback((id: string, field: string) =>
    projectWrites.current.needsRetry(id, field), []);
  const waitForProjectWrites = useCallback(async (projectId: string, purpose?: "duplicate") => {
    await waitForThresholdWrites(projectThresholdScope(projectId));
    await projectWrites.current.wait(projectId, purpose);
  }, []);
  const [activeProjectId, setActiveProjectId] = useState<string | null>(null);
  const activeProjectIdRef = useRef<string | null>(null);
  // An external import refreshes four independent reads. Do not let an old
  // list replace a project confirmed while its catalog is still in flight.
  const refreshInFlight = useRef<Set<string> | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [projectCatalog, setProjectCatalog] = useState<ProjectCatalog>({
    schemaVersion: 1,
    groups: [],
    ungroupedProjectIds: [],
  });
  const [grandClassDefinitions, setGrandClassDefinitions] = useState<GrandClassDefinition[]>([]);
  const persistActiveProjectId = useCallback((id: string | null) => {
    void invoke("set_active_project_id", { activeProjectId: id }).catch(console.error);
  }, []);

  const handleProjectSelect = useCallback(
    (id: string | null) => {
      activeProjectIdRef.current = id;
      setActiveProjectId(id);
      persistActiveProjectId(id);
    },
    [persistActiveProjectId]
  );

  const refreshProjects = useCallback(async () => {
    const changed = new Set<string>();
    refreshInFlight.current = changed;
    const [list, catalog, savedActiveProjectId, definitions] = await Promise.all([
      invoke<Project[]>("list_projects"),
      invoke<ProjectCatalog>("get_project_catalog"),
      invoke<string | null>("get_active_project_id"),
      invoke<GrandClassDefinition[]>("get_grand_class_definitions"),
    ]).catch((error: unknown) => {
      if (refreshInFlight.current === changed) refreshInFlight.current = null;
      throw error;
    });
    if (refreshInFlight.current !== changed) return;
    refreshInFlight.current = null;
    setProjects((current) => list.map((item) => changed.has(item.id)
      ? current.find((saved) => saved.id === item.id) ?? item
      : item));
    setProjectCatalog(
      catalog ?? {
        schemaVersion: 1,
        groups: [],
        ungroupedProjectIds: list.map((project) => project.id),
      },
    );
    setGrandClassDefinitions(definitions ?? []);
    const currentId = activeProjectIdRef.current;
    if (currentId != null && list.some((project) => project.id === currentId)) return;
    const savedProject = list.find((project) => project.id === savedActiveProjectId);
    const nextId = savedProject?.id ?? list[0]?.id ?? null;
    activeProjectIdRef.current = nextId;
    setActiveProjectId(nextId);
    if (nextId !== savedActiveProjectId) {
      persistActiveProjectId(nextId);
    }
  }, [persistActiveProjectId]);

  // Load the project list at startup so the team-builder can read/write
  // `supportServantId` directly off the active project. The active project id
  // is also backend-owned, so app restarts reopen the last chosen lineup.
  useEffect(() => {
    if (!startupReady) return;
    void invoke("ensure_default_project").then(refreshProjects).catch(console.error);
  }, [refreshProjects, startupReady]);

  useEffect(() => {
    if (!startupReady) return;
    const unlisten = listen("external-projects-updated", () => {
      void refreshProjects().catch(console.error);
    });
    return () => { void unlisten.then((fn) => fn()); };
  }, [refreshProjects, startupReady]);

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  const acceptProject = useCallback((saved: Project) => {
    refreshInFlight.current?.add(saved.id);
    setProjects((current) => current.map((p) => p.id === saved.id ? saved : p));
  }, []);

  const write = useCallback((id: string, operation: string | string[], request: () => Promise<Project>) =>
    projectWrites.current.track(id, operation, async () => {
      acceptProject(await request());
    }), [acceptProject]);

  const handleUpdateProject = useCallback((projectId: string, patch: ProjectPatch) =>
    write(projectId, projectPatchFields(patch), () =>
      invoke<Project>("patch_project", { projectId, patch })), [write]);

  const handleSaveProjectThreshold = useCallback((projectId: string, key: ThresholdKey, value: number | null) =>
    write(projectId, `threshold:${key}`, () =>
      invoke<Project>("set_project_recognition_threshold", { projectId, key, value })), [write]);

  const handleUpdateOwnedGrandSlot = useCallback((
    projectId: string, slotId: string, servantId: number, change: OwnedGrandSlotChange,
  ) => write(projectId, `owned-grand:${slotId}:${change.type}`, () =>
    invoke<Project>("update_owned_grand_slot", { projectId, slotId, servantId, change })), [write]);

  const supportSlotId = activeProject?.slots.find((slot) => slot.type === "support")?.id;
  const handleFormationChange = useCallback((change: FormationEdit) => {
    const projectId = activeProjectId;
    if (!projectId) return Promise.resolve();
    return write(projectId, formationWriteFields(change, supportSlotId), async () => {
      if (change.type === "deleteServant") {
        const { project } = await invoke<{ project: Project }>("delete_slot_servant", {
          projectId, slotId: change.slotId,
        });
        return project;
      }
      return invoke<Project>("mutate_formation", { projectId, change });
    });
  }, [activeProjectId, supportSlotId, write]);

  const refreshProjectCatalog = useCallback(async () => {
    const catalog = await invoke<ProjectCatalog>("get_project_catalog");
    setProjectCatalog(catalog);
  }, []);

  const handleCreateProject = useCallback((
    name: string,
    advancedMode = false,
    grandClass: GrandClass = "saber",
    groupId: string | null = null,
  ) => {
    invoke<Project>("create_project", { name, advancedMode, grandClass, groupId })
      .then((p) => {
        setProjects((prev) => [...prev, p]);
        handleProjectSelect(p.id);
        void refreshProjectCatalog();
      })
      .catch(console.error);
  }, [handleProjectSelect, refreshProjectCatalog]);

  const handleRenameProject = useCallback(
    (id: string, name: string) => {
      void handleUpdateProject(id, { name }).catch(console.error);
    },
    [handleUpdateProject]
  );

  const handleDuplicateProject = useCallback(async (id: string, name: string) => {
    // Rust copies the saved snapshot, including the source team's item caps.
    await waitForProjectWrites(id, "duplicate");
    const copy = await invoke<Project>("duplicate_project", { sourceId: id, name });
    setProjects((prev) => [...prev, copy]);
    handleProjectSelect(copy.id);
    void refreshProjectCatalog().catch(console.error);
  }, [handleProjectSelect, refreshProjectCatalog, waitForProjectWrites]);

  const handleDeleteProject = useCallback(
    (id: string) => {
      invoke("delete_project", { id })
        .then(() => {
          setProjects((prev) => {
            const next = prev.filter((p) => p.id !== id);
            if (activeProjectId === id) {
              const nextActiveProjectId = next.length > 0 ? next[0].id : null;
              handleProjectSelect(nextActiveProjectId);
            }
            return next;
          });
          void refreshProjectCatalog();
        })
        .catch(console.error);
    },
    [activeProjectId, handleProjectSelect, refreshProjectCatalog]
  );

  const handleCreateProjectGroup = useCallback(async (name: string) => {
    const catalog = await invoke<ProjectCatalog>("create_project_group", { name });
    setProjectCatalog(catalog);
  }, []);

  const handleRenameProjectGroup = useCallback(async (groupId: string, name: string) => {
    const catalog = await invoke<ProjectCatalog>("rename_project_group", { groupId, name });
    setProjectCatalog(catalog);
  }, []);

  const handleDeleteProjectGroup = useCallback(async (groupId: string) => {
    const catalog = await invoke<ProjectCatalog>("delete_project_group", { groupId });
    setProjectCatalog(catalog);
  }, []);

  const handleMoveProjectToGroup = useCallback(
    async (projectId: string, groupId: string | null) => {
      const catalog = await invoke<ProjectCatalog>("move_project_to_group", {
        projectId,
        groupId,
      });
      setProjectCatalog(catalog);
    },
    [],
  );

  const handleReorderProjectGroups = useCallback(async (groupIds: string[]) => {
    const catalog = await invoke<ProjectCatalog>("reorder_project_groups", { groupIds });
    setProjectCatalog(catalog);
  }, []);

  const handleReorderProjectsInGroup = useCallback(
    async (groupId: string | null, projectIds: string[]) => {
      const catalog = await invoke<ProjectCatalog>("reorder_projects_in_group", {
        groupId,
        projectIds,
      });
      setProjectCatalog(catalog);
    },
    [],
  );

  const handleProjectsImported = useCallback((importedProjects: Project[]) => {
    void refreshProjects()
      .then(() => {
        const firstImported = importedProjects[0];
        if (firstImported) {
          handleProjectSelect(firstImported.id);
        }
      })
      .catch(console.error);
  }, [handleProjectSelect, refreshProjects]);

  const importFormation = useCallback((project: Project) => {
    setProjects((previous) => [...previous.filter((item) => item.id !== project.id), project]);
    handleProjectSelect(project.id);
    void refreshProjectCatalog().catch(console.error);
  }, [handleProjectSelect, refreshProjectCatalog]);

  return {
    activeProject, handleUpdateProject, handleSaveProjectThreshold, needsProjectFieldRetry,
    handleUpdateOwnedGrandSlot, handleFormationChange, acceptProject,
    handleProjectsImported, importFormation,
    projectProps: {
      projects, projectCatalog, grandClassDefinitions, activeProjectId,
      beforeShare: waitForProjectWrites,
      onProjectSelect: handleProjectSelect,
      onCreateProject: handleCreateProject,
      onRenameProject: handleRenameProject,
      onDuplicateProject: handleDuplicateProject,
      onDeleteProject: handleDeleteProject,
      onCreateProjectGroup: handleCreateProjectGroup,
      onRenameProjectGroup: handleRenameProjectGroup,
      onDeleteProjectGroup: handleDeleteProjectGroup,
      onMoveProjectToGroup: handleMoveProjectToGroup,
      onReorderProjectGroups: handleReorderProjectGroups,
      onReorderProjectsInGroup: handleReorderProjectsInGroup,
    },
  };
}
