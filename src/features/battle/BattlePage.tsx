import { AlertDialog } from "../../components/common/MashDialog";
import { PageHeader } from "../../components/common/PageHeader";
import { FooterNote } from "../../components/common/FooterNote";
import { TaskActionButton } from "../../components/common/TaskActionButton";
import { PauseTaskButton } from "../../components/common/PauseTaskButton";
import { StopAfterRoundButton } from "../../components/common/StopAfterRoundButton";
import { useCallback, useState } from "react";
import {
  Box,
  Button,
  Flex,
  Text,
  TextField,
} from "@radix-ui/themes";
import { invoke } from "../../tauri";
import {
  MinusIcon,
  PlusIcon,
} from "@radix-ui/react-icons";
import { ProjectBar } from "../projects/ProjectBar";
import { OptionCardRadioGroup } from "../../components/common/OptionCardRadioGroup";
import { SectionHeading } from "../../components/common/SectionHeading";
import type {
  RunSettingsPatch,
  BattleRepeatMode,
  GrandClass,
  GrandClassDefinition,
  Project,
  ProjectCatalog,
} from "../../types/project";
import type { Servant } from "../../types/servant";
import {
  grandClassDefinition,
  validateGrandServants as grandServantsAreValid,
} from "../advanced/grandClassModel";
import { usePageTask } from "../status/useWindowTasks";
import { ApRecoveryPanel } from "./ApRecoveryPanel";
import type { RunSettingsSaveError } from "./usePendingRunSettings";

type BattleStartRequest = {
  projectId: string;
  overrides: Required<RunSettingsPatch>;
};

interface BattlePageProps {
  projects: Project[];
  projectCatalog: ProjectCatalog;
  grandClassDefinitions: GrandClassDefinition[];
  servants: Servant[];
  activeProjectId: string | null;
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
  beforeShare?: (projectId: string) => Promise<void>;
  onFormationImported?: (project: Project) => void;
  onUpdateProject: (projectId: string, patch: RunSettingsPatch) => Promise<void>;
  runSettingsSaveError: RunSettingsSaveError | null;
  onBack: () => void;
  onOpenHome?: () => void;
  onLogEntry?: (message: string) => void;
}

export function BattlePage({
  projects,
  projectCatalog,
  grandClassDefinitions,
  activeProjectId,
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
  beforeShare,
  onFormationImported,
  onUpdateProject,
  runSettingsSaveError,
  onBack,
  onOpenHome,
  onLogEntry,
}: BattlePageProps) {
  const { snapshot, busy: running, start, pending, startFailure, readError, retry, refresh, isCurrentRun } = usePageTask("battle");
  const [pendingStart, setPendingStart] = useState<BattleStartRequest | null>(null);
  const [stopAfterCurrentRun, setStopAfterCurrentRun] = useState<string>();
  const activeRunId = running ? snapshot?.runId : undefined;
  const stopAfterCurrentRequested = running && stopAfterCurrentRun === activeRunId;
  const [startError, setStartError] = useState<string | null>(null);
  const selectedProject = projects.find((project) => project.id === activeProjectId) ?? null;
  const repeatMode = selectedProject?.repeatMode ?? "single";
  const repeatCount = selectedProject?.repeatCount ?? null;
  const apRecoveryItems = selectedProject?.apRecoveryItems ?? [];
  const apRecoveryLimits = selectedProject?.apRecoveryLimits ?? {};

  const updateSelectedProject = (patch: RunSettingsPatch) => {
    if (!selectedProject || running) return;
    void onUpdateProject(selectedProject.id, patch);
  };

  const validateGrandServants = () => {
    if (selectedProject?.advancedMode !== true) return true;
    const definition = grandClassDefinition(grandClassDefinitions, selectedProject.grandClass);
    if (!definition || !grandServantsAreValid(selectedProject.grandServants ?? [], definition)) {
      setStartError(definition?.validationMessage ?? "无法读取冠位职阶定义");
      return false;
    }
    return true;
  };

  const startAutomation = (request: BattleStartRequest) => {
    void start("battle", () => invoke<string>("start_automation", request), {
      fromConfirmation: pendingStart != null,
    });
  };

  const handleStart = () => {
    if (!selectedProject || !validateGrandServants()) return;
    // A project refresh or save response while the dialog is open must not
    // change the run the user is confirming.
    const request = {
      projectId: selectedProject.id,
      overrides: { repeatMode, repeatCount, apRecoveryOrder: selectedProject.apRecoveryOrder, apRecoveryItems, apRecoveryLimits },
    };
    if (apRecoveryItems.includes("rainbow")) setPendingStart(request);
    else startAutomation(request);
  };

  const handleStop = useCallback(() => {
    invoke("stop_automation")
      .then(() => {
        if (isCurrentRun()) onLogEntry?.("已请求停止自动化");
      })
      .catch(console.error)
      .finally(refresh);
  }, [isCurrentRun, onLogEntry, refresh]);

  const paused = snapshot?.status === "paused";
  const handlePauseToggle = useCallback(() => {
    invoke("set_automation_paused", { paused: !paused })
      .then(() => {
        if (!paused && isCurrentRun()) onLogEntry?.("已请求暂停，当前操作完成后生效");
      })
      .catch((error) => {
        if (isCurrentRun()) onLogEntry?.(`${paused ? "继续" : "暂停"}失败: ${String(error)}`);
      });
  }, [isCurrentRun, onLogEntry, paused]);

  const handleStopAfterCurrent = useCallback(() => {
    if (activeRunId == null) return;
    invoke("stop_automation_after_current")
      .then(() => {
        if (!isCurrentRun()) return;
        setStopAfterCurrentRun(activeRunId);
        onLogEntry?.("已设置：运行完当前轮次后停止");
      })
      .catch(console.error);
  }, [activeRunId, isCurrentRun, onLogEntry]);

  const handleRepeatModeChange = (nextMode: BattleRepeatMode) => {
    updateSelectedProject({
      repeatMode: nextMode,
      repeatCount: nextMode === "count" ? repeatCount ?? 1 : null,
    });
  };

  const setRepeatCountValue = (nextCount: number) => {
    updateSelectedProject({ repeatMode: "count", repeatCount: Math.max(1, Math.floor(nextCount)) });
  };

  const handleRepeatCountStep = (delta: number) => {
    setRepeatCountValue((repeatCount ?? 1) + delta);
  };

  const handleRepeatCountInput = (value: string) => {
    if (!value.trim()) return;
    const parsed = Number(value);
    if (!Number.isInteger(parsed) || parsed <= 0) return;
    setRepeatCountValue(parsed);
  };

  const displayedRepeatCount = repeatCount ?? 1;
  const runProgressText = running && snapshot?.maxRuns != null
    ? `${snapshot.completedRuns}/${snapshot.maxRuns}`
    : null;

  const saveErrorNotice = runSettingsSaveError && (
    <Flex align="center" gap="2" minWidth="0" mr="auto">
      <FooterNote role="alert">运行设置保存失败，已保留输入。{runSettingsSaveError.message}</FooterNote>
      <Button type="button" size="1" variant="soft" onClick={runSettingsSaveError.retry}>重试保存</Button>
    </Flex>
  );

  return (
    <Flex direction="column" className="battle-page workspace-page">
      <Box className="battle-topbar">
        <PageHeader title="运行设置" english="RUN SETTINGS" onBack={onBack} backDisabled={running}><ProjectBar headerStyle
          beforeShare={beforeShare}
          onFormationImported={onFormationImported}
          projects={projects}
          projectCatalog={projectCatalog}
          grandClassDefinitions={grandClassDefinitions}
          activeProjectId={activeProjectId}
          disabled={running}
          onProjectSelect={onProjectSelect}
          onCreateProject={onCreateProject}
          onRenameProject={onRenameProject}
          onDuplicateProject={onDuplicateProject}
          onDeleteProject={onDeleteProject}
          onCreateProjectGroup={onCreateProjectGroup}
          onRenameProjectGroup={onRenameProjectGroup}
          onDeleteProjectGroup={onDeleteProjectGroup}
          onMoveProjectToGroup={onMoveProjectToGroup}
          onReorderProjectGroups={onReorderProjectGroups}
          onReorderProjectsInGroup={onReorderProjectsInGroup}
          onOpenProjectSettings={onOpenProjectSettings}
          onOpenHome={onOpenHome}
        /></PageHeader>
      </Box>

      <Flex direction="column" className="battle-body battle-body-scroll">
        <Box className="battle-panel">
          <SectionHeading rail stacked english="REPEAT">重复任务</SectionHeading>
          <OptionCardRadioGroup
            indicator="diamond"
            value={repeatMode}
            className="battle-repeat-cards"
            disabled={running || !selectedProject}
            onValueChange={(value) => handleRepeatModeChange(value as BattleRepeatMode)}
            options={[
              {
                value: "single",
                title: "不重复",
                description: "任务执行完毕后停止",
              },
              {
                value: "infinite",
                title: "无限",
                description: "无限重复执行任务",
                accessory: <span className="battle-repeat-symbol">∞</span>,
              },
              {
                value: "count",
                title: "设置次数",
                description: "按指定次数执行任务",
                className: "battle-repeat-card-count",
                accessory: (
                  <div className="battle-repeat-counter" aria-label="重复次数">
                    <Button
                      color="indigo"
                      disabled={running || !selectedProject || displayedRepeatCount <= 1}
                      aria-label="减少重复次数"
                      onClick={(event) => {
                        event.stopPropagation();
                        handleRepeatCountStep(-1);
                      }}
                    >
                      <MinusIcon width={15} height={15} />
                    </Button>
                    {runProgressText != null ? (
                      <Text
                        className="battle-counter-progress"
                        aria-label={`运行进度 ${runProgressText}`}
                      >
                        {runProgressText}
                      </Text>
                    ) : (
                      <TextField.Root
                        className="battle-counter-value"
                        type="number"
                        min="1"
                        step="1"
                        variant="soft"
                        radius="none"
                        inputMode="numeric"
                        aria-label="重复次数"
                        value={displayedRepeatCount}
                        disabled={running || !selectedProject}
                        onClick={(event) => event.stopPropagation()}
                        onChange={(event) => handleRepeatCountInput(event.target.value)}
                      />
                    )}
                    <Button
                      disabled={running || !selectedProject}
                      color="indigo"
                      aria-label="增加重复次数"
                      onClick={(event) => {
                        event.stopPropagation();
                        handleRepeatCountStep(1);
                      }}
                    >
                      <PlusIcon width={15} height={15} />
                    </Button>
                  </div>
                ),
              },
            ]}
          />
        </Box>

        <ApRecoveryPanel
          key={selectedProject?.id}
          order={selectedProject?.apRecoveryOrder}
          items={apRecoveryItems}
          limits={apRecoveryLimits}
          disabled={running || !selectedProject}
          onChange={updateSelectedProject}
        />
      </Flex>

      <Flex justify="end" align="center" className="battle-footer" gap="3">
        {!pendingStart && saveErrorNotice}
        {startFailure?.source === "battle" && <FooterNote role="alert">{startFailure.message}</FooterNote>}
        {readError && (
          <Flex align="center" gap="2">
            <FooterNote role="alert">{readError}</FooterNote>
            <Button size="1" variant="soft" onClick={retry}>重新读取</Button>
          </Flex>
        )}
        <Flex align="center" justify="end" className="battle-task-actions">
          {running && (
            <>
              <PauseTaskButton paused={paused} onClick={handlePauseToggle} />
              <span className="battle-task-action-divider" aria-hidden="true" />
              <StopAfterRoundButton selected={stopAfterCurrentRequested} onClick={handleStopAfterCurrent} />
              <span className="battle-task-action-divider" aria-hidden="true" />
            </>
          )}
          <TaskActionButton running={running} disabled={!running && (!selectedProject || pending === "battle")} onClick={running ? handleStop : handleStart} />
        </Flex>
      </Flex>

      <AlertDialog.Root open={pendingStart != null} onOpenChange={(open) => {
        if (!open) setPendingStart(null);
      }}>
        <AlertDialog.Content maxWidth="420px">
          <AlertDialog.Title>确认开始任务</AlertDialog.Title>
          <AlertDialog.Description size="2">
            当前已勾选圣晶石。开始后若行动力不足，自动化可能会消耗圣晶石补充行动力。确认继续开始吗？
          </AlertDialog.Description>
          {saveErrorNotice}
          <AlertDialog.Actions mt="4">
            <AlertDialog.Cancel>
              <Button type="button" variant="soft" color="gray">
                取消
              </Button>
            </AlertDialog.Cancel>
            <AlertDialog.Action>
              <Button
                type="button"
                color="red"
                onClick={() => { if (pendingStart) startAutomation(pendingStart); }}
              >
                确认开始
              </Button>
            </AlertDialog.Action>
          </AlertDialog.Actions>
        </AlertDialog.Content>
      </AlertDialog.Root>

      <AlertDialog.Root open={startError != null} onOpenChange={(open) => {
        if (!open) setStartError(null);
      }}>
        <AlertDialog.Content maxWidth="420px">
          <AlertDialog.Title>无法开始战斗</AlertDialog.Title>
          <AlertDialog.Description size="2">
            {startError}
          </AlertDialog.Description>
          <AlertDialog.Actions mt="4">
            <AlertDialog.Action>
              <Button type="button" onClick={() => setStartError(null)}>
                知道了
              </Button>
            </AlertDialog.Action>
          </AlertDialog.Actions>
        </AlertDialog.Content>
      </AlertDialog.Root>
    </Flex>
  );
}
