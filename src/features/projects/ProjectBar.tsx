import { MashSelect } from "../../components/common/MashSelect";
import { AlertDialog, Dialog } from "../../components/common/MashDialog";
import { useCallback, useMemo, useRef, useState } from "react";
import type { FormEvent } from "react";
import {
  Box,
  Button,
  DropdownMenu,
  Flex,
  IconButton,
  Spinner,
  Text,
  TextField,
} from "@radix-ui/themes";
import {
  CopyIcon,
  DotsHorizontalIcon,
  MagicWandIcon,
  Pencil1Icon,
  PlusIcon,
  Share1Icon,
  GearIcon,
  TrashIcon,
} from "@radix-ui/react-icons";
import type {
  GrandClass,
  GrandClassDefinition,
  Project,
  ProjectCatalog,
} from "../../types/project";
import type { FormationSharePreview } from "../../types/formationShare";
import { FormationShareFeedback } from "./FormationShareFeedback";
import { FormationShareInput } from "./FormationShareInput";
import { useFormationShare } from "./useFormationShare";
import { useFormationShareDraft } from "./useFormationShareDraft";
import { BondAutofillDialog, type AutofillContext } from "./BondAutofillDialog";
import { ProjectSelector, type ProjectActionOrigin } from "./ProjectSelector";

interface ProjectBarProps {
  projects: Project[];
  projectCatalog: ProjectCatalog;
  grandClassDefinitions?: GrandClassDefinition[];
  activeProjectId: string | null;
  disabled?: boolean;
  headerStyle?: boolean;
  onProjectSelect: (id: string) => void;
  onCreateProject: (
    name: string,
    advancedMode?: boolean,
    grandClass?: GrandClass,
    groupId?: string | null,
  ) => void;
  onRenameProject: (id: string, name: string) => void;
  onDuplicateProject: (id: string, name: string) => Promise<void>;
  onDeleteProject: (id: string) => void;
  onCreateProjectGroup: (name: string) => Promise<void>;
  onRenameProjectGroup: (groupId: string, name: string) => Promise<void>;
  onDeleteProjectGroup: (groupId: string) => Promise<void>;
  onMoveProjectToGroup: (projectId: string, groupId: string | null) => Promise<void>;
  onReorderProjectGroups: (groupIds: string[]) => Promise<void>;
  onReorderProjectsInGroup: (groupId: string | null, projectIds: string[]) => Promise<void>;
  onOpenProjectSettings: () => void;
  autofill?: AutofillContext;
  beforeShare?: (projectId: string) => Promise<void>;
  onFormationImported?: (project: Project) => void;
  onOpenHome?: () => void;
}

type NameDialogMode = "create" | "rename" | "duplicate";

/**
 * Mimics the FGO formation `~ 1 ~ PARTY` ribbon: a thin banner with two
 * decorative chevrons flanking a centered pill that opens a dropdown
 * listing every project. Management actions live in the adjacent menu.
 *
 * Rendering keeps the bar visible across stages 1–3 so the user can
 * switch project without bouncing back to a sidebar. Project state
 * itself lives in `App.tsx`; this component is purely presentational.
 */
export function ProjectBar({
  projects,
  projectCatalog,
  grandClassDefinitions = [],
  activeProjectId,
  disabled = false,
  headerStyle = false,
  onProjectSelect,
  onCreateProject,
  onRenameProject,
  onDuplicateProject,
  onDeleteProject,
  onCreateProjectGroup,
  onRenameProjectGroup,
  onDeleteProjectGroup,
  onMoveProjectToGroup,
  onReorderProjectGroups,
  onReorderProjectsInGroup,
  onOpenProjectSettings,
  onOpenHome,
  autofill,
  beforeShare,
  onFormationImported,
}: ProjectBarProps) {
  const actionButton = useRef<HTMLButtonElement>(null);
  const managerOrigin = useRef<ProjectActionOrigin | null>(null);
  function focusActions() {
    // Menu items unmount on selection. Restore the row or toolbar that opened the menu.
    const origin = managerOrigin.current;
    managerOrigin.current = null;
    if (document.activeElement !== document.body) return;
    const target = origin?.row?.isConnected ? origin.row : origin?.fallback ?? actionButton.current;
    if (!target?.closest('[aria-hidden="true"]')) target?.focus({ preventScroll: true });
  }

  const [autofillId, setAutofillId] = useState<string | null>(null);
  const [nameDialogMode, setNameDialogMode] = useState<NameDialogMode | null>(null);
  const [duplicating, setDuplicating] = useState(false);
  const [duplicateError, setDuplicateError] = useState<string | null>(null);
  const [draftName, setDraftName] = useState("");
  const [draftAdvancedMode, setDraftAdvancedMode] = useState(false);
  const [draftGrandClass, setDraftGrandClass] = useState<GrandClass>("saber");
  const [draftGroupId, setDraftGroupId] = useState<string | null>(null);
  const [dialogProjectId, setDialogProjectId] = useState<string | null>(null);
  const [deleteProjectId, setDeleteProjectId] = useState<string | null>(null);

  const draftNameEdited = useRef(false);
  const onSharePreview = useCallback((preview: FormationSharePreview) => {
    if (!draftNameEdited.current) setDraftName(preview.targetName);
  }, []);
  const share = useFormationShare(activeProjectId, beforeShare);
  const shareDraft = useFormationShareDraft(onSharePreview);
  const { updateText: updateShareText } = shareDraft;
  const hasShareCode = Boolean(shareDraft.text.trim());
  const canChooseMode = !hasShareCode || Boolean(shareDraft.preview?.chaldea);
  const submitting = duplicating || shareDraft.busy === "import";

  const activeProject =
    projects.find((p) => p.id === activeProjectId) ?? null;
  const dialogProject =
    projects.find((project) => project.id === dialogProjectId) ?? activeProject;
  const deleteProject =
    projects.find((project) => project.id === deleteProjectId) ?? null;
  const activeProjectGroupId =
    projectCatalog.groups.find((group) => group.projectIds.includes(activeProjectId ?? ""))?.id ??
    null;

  const trimmedDraftName = draftName.trim();
  const draftGrandDefinition = grandClassDefinitions.find(
    (definition) => definition.id === draftGrandClass,
  );
  const draftGrandSelection = draftGrandDefinition?.selectionGroup ?? draftGrandClass;
  const grandClassPrimaryOptions = useMemo(() => {
    const seenGroups = new Set<string>();
    return grandClassDefinitions.flatMap((definition) => {
      const group = definition.selectionGroup;
      if (!group) {
        return [{ value: definition.id, label: definition.label }];
      }
      if (seenGroups.has(group)) return [];
      seenGroups.add(group);
      return [{
        value: group,
        label: definition.selectionGroupLabel ?? definition.label,
      }];
    });
  }, [grandClassDefinitions]);
  const grandClassVariantOptions = draftGrandDefinition?.selectionGroup
    ? grandClassDefinitions.filter(
        (definition) => definition.selectionGroup === draftGrandDefinition.selectionGroup,
      )
    : [];

  const openNameDialog = useCallback(
    (mode: NameDialogMode, groupId?: string | null, projectId?: string) => {
      const project = projectId
        ? projects.find((item) => item.id === projectId) ?? null
        : activeProject;
      updateShareText("");
      draftNameEdited.current = false;
      setDuplicateError(null);
      setNameDialogMode(mode);
      setDialogProjectId(project?.id ?? null);
      if (mode === "rename") {
        setDraftName(project?.name ?? "");
      } else if (mode === "duplicate") {
        setDraftName(project ? `${project.name} 副本` : "");
      } else {
        setDraftName(`队伍 ${projects.length + 1}`);
      }
      setDraftAdvancedMode(false);
      setDraftGrandClass(grandClassDefinitions[0]?.id ?? "saber");
      setDraftGroupId(
        mode === "create"
          ? groupId === undefined
            ? activeProjectGroupId
            : groupId
          : null,
      );
    },
    [activeProject, activeProjectGroupId, grandClassDefinitions, projects, updateShareText]
  );

  const handleNameSubmit = useCallback(
    async (event: FormEvent<HTMLFormElement>) => {
      event.preventDefault();
      if (!nameDialogMode || !trimmedDraftName || submitting) return;
      if (nameDialogMode === "create" && hasShareCode) {
        if (!onFormationImported) return;
        const project = await shareDraft.importProject(
          trimmedDraftName, draftGroupId, draftAdvancedMode ? draftGrandClass : undefined,
        );
        if (!project) return;
        onFormationImported(project);
      } else if (nameDialogMode === "create") {
        onCreateProject(trimmedDraftName, draftAdvancedMode, draftGrandClass, draftGroupId);
      } else if (nameDialogMode === "rename" && dialogProject) {
        onRenameProject(dialogProject.id, trimmedDraftName);
      } else if (nameDialogMode === "duplicate" && dialogProject) {
        setDuplicateError(null);
        setDuplicating(true);
        try {
          await onDuplicateProject(dialogProject.id, trimmedDraftName);
        } catch (error) {
          setDuplicateError(error instanceof Error ? error.message : String(error));
          return;
        } finally {
          setDuplicating(false);
        }
      }
      updateShareText("");
      setNameDialogMode(null);
      setDialogProjectId(null);
    },
    [
      dialogProject,
      draftAdvancedMode,
      draftGrandClass,
      draftGroupId,
      nameDialogMode,
      submitting,
      onCreateProject,
      onDuplicateProject,
      onRenameProject,
      trimmedDraftName,
      hasShareCode,
      onFormationImported,
      shareDraft,
      updateShareText,
    ]
  );

  const handleDeleteConfirm = useCallback(() => {
    if (deleteProject) {
      // The row can disappear after the dialog closes when deletion is asynchronous.
      if (managerOrigin.current) managerOrigin.current.row = null;
      onDeleteProject(deleteProject.id);
    }
    setDeleteProjectId(null);
  }, [deleteProject, onDeleteProject]);

  const nameDialogTitle =
    nameDialogMode === "rename"
      ? "重命名队伍"
      : nameDialogMode === "duplicate"
        ? "复制队伍"
        : "新建队伍";
  const nameDialogAction =
    nameDialogMode === "rename"
      ? "保存"
      : nameDialogMode === "duplicate"
        ? "复制"
        : "新建";

  return (
    <Box className={`project-bar${headerStyle ? " is-page-context" : ""}`}>
      {autofill && activeProject && autofillId === activeProject.id && <BondAutofillDialog
        key={activeProject.id + autofill.server} {...autofill} project={activeProject} beforeRead={beforeShare} close={() => setAutofillId(null)}
      />}
      {onOpenHome && !headerStyle && (
        <Button type="button" variant="surface" color="gray" className="project-home-button" disabled={disabled} onClick={onOpenHome}>
          主页
        </Button>
      )}
      <Flex align="center" justify="center" gap="2" className="project-bar-controls">
        <div className="project-context-selector">
        {headerStyle && <span className="project-context-label">PARTY</span>}
        <ProjectSelector
          plainLabel={headerStyle}
          projects={projects}
          projectCatalog={projectCatalog}
          activeProjectId={activeProjectId}
          disabled={disabled}
          onProjectSelect={onProjectSelect}
          onRequestCreate={(groupId) => openNameDialog("create", groupId)}
          onProjectAction={(action, projectId, origin) => {
            managerOrigin.current = origin;
            if (action === "rename") openNameDialog("rename", undefined, projectId);
            else setDeleteProjectId(projectId);
          }}
          onCreateProjectGroup={onCreateProjectGroup}
          onRenameProjectGroup={onRenameProjectGroup}
          onDeleteProjectGroup={onDeleteProjectGroup}
          onMoveProjectToGroup={onMoveProjectToGroup}
          onReorderProjectGroups={onReorderProjectGroups}
          onReorderProjectsInGroup={onReorderProjectsInGroup}
        />
        </div>

        <DropdownMenu.Root>
          <DropdownMenu.Trigger>
            <IconButton
              type="button"
              size="3"
              variant="surface"
              color="gray"
              ref={actionButton}
              aria-label="队伍操作"
              className="project-action-button"
              disabled={disabled}
            >
              <DotsHorizontalIcon width={16} height={16} />
            </IconButton>
          </DropdownMenu.Trigger>
          <DropdownMenu.Content>
            <DropdownMenu.Item
              disabled={disabled || !activeProject}
              onSelect={onOpenProjectSettings}
            >
              <Flex align="center" gap="2">
                <GearIcon width={12} height={12} />
                <Text size="2">队伍设置</Text>
              </Flex>
            </DropdownMenu.Item>
            {autofill && <DropdownMenu.Item disabled={disabled || !activeProject} onSelect={() => setAutofillId(activeProjectId)}>
              <Flex align="center" gap="2">
                <MagicWandIcon width={12} height={12} aria-hidden="true" />
                <Text size="2">自动补全</Text>
              </Flex>
            </DropdownMenu.Item>}
            <DropdownMenu.Item
              disabled={disabled || share.busy || !activeProject}
              onSelect={() => void share.share()}
            >
              <Flex align="center" gap="2">
                {share.busy ? <Spinner size="1" /> : <Share1Icon width={12} height={12} />}
                <Text size="2">分享编队</Text>
              </Flex>
            </DropdownMenu.Item>
            <DropdownMenu.Separator />
            <DropdownMenu.Item
              disabled={disabled || !activeProject}
              onSelect={() => openNameDialog("rename")}
            >
              <Flex align="center" gap="2">
                <Pencil1Icon width={12} height={12} />
                <Text size="2">重命名当前队伍</Text>
              </Flex>
            </DropdownMenu.Item>
            <DropdownMenu.Item
              disabled={disabled || !activeProject}
              onSelect={() => openNameDialog("duplicate")}
            >
              <Flex align="center" gap="2">
                <CopyIcon width={12} height={12} />
                <Text size="2">复制当前队伍</Text>
              </Flex>
            </DropdownMenu.Item>
            <DropdownMenu.Item
              color="red"
              disabled={disabled || !activeProject}
              onSelect={() => setDeleteProjectId(activeProject?.id ?? null)}
            >
              <Flex align="center" gap="2">
                <TrashIcon width={12} height={12} />
                <Text size="2">删除当前队伍</Text>
              </Flex>
            </DropdownMenu.Item>
            <DropdownMenu.Separator />
            <DropdownMenu.Item disabled={disabled} onSelect={() => openNameDialog("create")}>
              <Flex align="center" gap="2">
                <PlusIcon width={12} height={12} />
                <Text size="2">新建队伍</Text>
              </Flex>
            </DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Root>
      </Flex>
      <FormationShareFeedback {...share} />

      <Dialog.Root
        open={nameDialogMode !== null}
        onOpenChange={(open) => {
          if (!open && !submitting) {
            updateShareText("");
            setNameDialogMode(null);
            setDialogProjectId(null);
          }
        }}
      >
        <Dialog.Content
          maxWidth={shareDraft.preview?.chaldea ? "560px" : "420px"}
          className={shareDraft.preview?.chaldea ? "chaldea-dialog" : undefined}
          aria-describedby={undefined}
          onCloseAutoFocus={focusActions}
        >
          <Dialog.Title size="4">{nameDialogTitle}</Dialog.Title>
          <form className="project-form" onSubmit={(event) => void handleNameSubmit(event)}>
            <Flex direction="column" gap={hasShareCode ? "3" : "4"}>
              <Flex className="project-draft-fields" direction="column" gap={hasShareCode ? "3" : "4"}>
                <Box asChild flexGrow="1">
                  <label>
                    <Text as="div" size="2" mb="2" weight="medium">
                      队伍名称
                    </Text>
                    <TextField.Root
                      value={draftName}
                      disabled={submitting}
                      onChange={(event) => { draftNameEdited.current = true; setDraftName(event.target.value); }}
                      placeholder="输入队伍名称"
                      autoFocus
                    />
                  </label>
                </Box>
                {nameDialogMode === "create" && (
                  <>
                    <div className="project-fields">
                      <Box>
                        <Text as="div" size="2" mb="2" weight="medium">
                          所属分组
                        </Text>
                        <MashSelect label="所属分组"
                          disabled={shareDraft.busy === "import"}
                          value={draftGroupId ?? "__ungrouped__"}
                          onValueChange={(value) =>
                            setDraftGroupId(value === "__ungrouped__" ? null : value)
                          }
                        >
                          <MashSelect.Item value="__ungrouped__">未分组</MashSelect.Item>
                          {projectCatalog.groups.map((group) => (
                            <MashSelect.Item key={group.id} value={group.id}>
                              {group.name}
                            </MashSelect.Item>
                          ))}
                        </MashSelect>
                      </Box>
                      {canChooseMode && (
                        <Box>
                          <Text as="div" size="2" mb="2" weight="medium">
                            队伍模式
                          </Text>
                          <MashSelect label="队伍模式"
                            disabled={submitting}
                            value={draftAdvancedMode ? "grand" : "normal"}
                            onValueChange={(value) => setDraftAdvancedMode(value === "grand")}
                          >
                            <MashSelect.Item value="normal">普通模式</MashSelect.Item>
                            <MashSelect.Item value="grand">戴冠战模式</MashSelect.Item>
                          </MashSelect>
                        </Box>
                      )}
                    </div>
                    {canChooseMode && draftAdvancedMode && (
                      <Box>
                        <Text as="div" size="2" mb="2" weight="medium">
                          冠位职阶
                        </Text>
                        <div className="project-fields">
                          <MashSelect label="冠位职阶"
                            disabled={submitting}
                            value={draftGrandSelection}
                            onValueChange={(value) => {
                              const direct = grandClassDefinitions.find(
                                (definition) => definition.id === value,
                              );
                              const grouped = grandClassDefinitions.find(
                                (definition) => definition.selectionGroup === value,
                              );
                              setDraftGrandClass((direct ?? grouped)?.id ?? value);
                            }}
                          >
                            {grandClassPrimaryOptions.map((option) => (
                              <MashSelect.Item key={option.value} value={option.value}>
                                {option.label}
                              </MashSelect.Item>
                            ))}
                          </MashSelect>
                          {grandClassVariantOptions.length > 0 && (
                            <MashSelect label="副本属性"
                              disabled={submitting}
                              key={draftGrandDefinition?.selectionGroup}
                              value={draftGrandClass}
                              onValueChange={(value) => setDraftGrandClass(value as GrandClass)}
                            >
                              {grandClassVariantOptions.map((definition) => (
                                <MashSelect.Item key={definition.id} value={definition.id}>
                                  {definition.selectionOptionLabel ?? definition.label}
                                </MashSelect.Item>
                              ))}
                            </MashSelect>
                          )}
                        </div>
                        {shareDraft.preview?.chaldea && (
                          <Text as="div" size="1" color="gray" mt="2">
                            按站位分配已标记的冠位从者。导入后请在指令设置中核对冠位分工。
                          </Text>
                        )}
                      </Box>
                    )}
                    {onFormationImported && <FormationShareInput
                      grandMode={draftAdvancedMode}
                      chaldeaDraft={shareDraft.chaldeaDraft}
                      text={shareDraft.text}
                      preview={shareDraft.preview}
                      busy={shareDraft.busy}
                      error={shareDraft.error}
                      onChange={updateShareText}
                      onRetry={shareDraft.retry}
                    />}
                  </>
                )}
                {duplicateError && <Text role="alert" size="2" color="red">{duplicateError}</Text>}
              </Flex>
              <Dialog.Actions>
                <Dialog.Close>
                  <Button type="button" variant="soft" color="gray" disabled={submitting}>
                    取消
                  </Button>
                </Dialog.Close>
                <Button type="submit" disabled={submitting || !trimmedDraftName || (hasShareCode && (!shareDraft.preview || shareDraft.busy !== null))}>
                  {submitting && <Spinner size="1" />}
                  {nameDialogAction}
                </Button>
              </Dialog.Actions>
            </Flex>
          </form>
        </Dialog.Content>
      </Dialog.Root>

      <AlertDialog.Root
        open={deleteProjectId !== null}
        onOpenChange={(open) => {
          if (!open) setDeleteProjectId(null);
        }}
      >
        <AlertDialog.Content maxWidth="420px" className="project-delete-dialog" onCloseAutoFocus={focusActions}>
          <AlertDialog.Title>删除队伍</AlertDialog.Title>
          <AlertDialog.Description size="2">
            确定删除队伍<strong>「{deleteProject?.name ?? ""}」</strong>吗？此操作无法撤销。
          </AlertDialog.Description>
          <AlertDialog.Actions mt="4">
            <AlertDialog.Cancel>
              <Button type="button" variant="soft" color="gray">
                取消
              </Button>
            </AlertDialog.Cancel>
            <AlertDialog.Action>
              <Button type="button" color="red" onClick={handleDeleteConfirm}>
                删除
              </Button>
            </AlertDialog.Action>
          </AlertDialog.Actions>
        </AlertDialog.Content>
      </AlertDialog.Root>
    </Box>
  );
}
