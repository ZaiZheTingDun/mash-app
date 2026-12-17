import { AlertDialog } from "../../components/common/MashDialog";
import { PageHeader } from "../../components/common/PageHeader";
import { FooterNote } from "../../components/common/FooterNote";
import { TaskActionButton } from "../../components/common/TaskActionButton";
import { StopAfterRoundButton } from "../../components/common/StopAfterRoundButton";
import { useCallback, useState } from "react";
import {
  Box,
  Button,
  CheckboxCards,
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
import { HelpTooltip } from "../../components/common/HelpTooltip";
import goldFruitImage from "../../../src-tauri/resources/images/item_fruit_golden.png";
import silverFruitImage from "../../../src-tauri/resources/images/item_fruit_silver.png";
import bronzeFruitImage from "../../../src-tauri/resources/images/item_fruit_bronzed_cobalt.png";
import copperFruitImage from "../../../src-tauri/resources/images/item_fruit_bronze.png";
import saintQuartzImage from "../../../src-tauri/resources/images/item_saint_quartz.png";
import type {
  BattleApRecoveryItem,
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
import { isBattleRunActive, type BattleRunStatus } from "../../types/battleRunStatus";
import type { RunSettingsSaveError } from "./usePendingRunSettings";

const AP_RECOVERY_OPTIONS: {
  value: BattleApRecoveryItem;
  label: string;
  recoveryLabel: string;
  imageSrc: string;
}[] = [
    {
      value: "gold",
      label: "黄金果实",
      recoveryLabel: "+100% 行动力",
      imageSrc: goldFruitImage,
    },
    {
      value: "silver",
      label: "白银果实",
      recoveryLabel: "+50% 行动力",
      imageSrc: silverFruitImage,
    },
    {
      value: "bronze",
      label: "青铜果实",
      recoveryLabel: "+40 行动力",
      imageSrc: bronzeFruitImage,
    },
    {
      value: "copper",
      label: "赤铜果实",
      recoveryLabel: "+10 行动力",
      imageSrc: copperFruitImage,
    },
    {
      value: "rainbow",
      label: "圣晶石",
      recoveryLabel: "+100% 行动力",
      imageSrc: saintQuartzImage,
    },
  ];
const MAX_AP_RECOVERY_LIMIT = 4_294_967_295;
const AP_RECOVERY_HELP_TEXT =
  "选中恢复道具后默认为无限使用；点击无限图标可设置本次运行的使用数量。某种道具达到上限后会继续尝试其他已选道具，全部达到上限后停止。";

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
  onAutomationStart?: (maxRuns: number | null) => void;
  onAutomationStartFailed?: () => void;
  onLogEntry?: (message: string) => void;
  battleRunStatus?: BattleRunStatus | null;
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
  onAutomationStart,
  onAutomationStartFailed,
  onLogEntry,
  battleRunStatus = null,
}: BattlePageProps) {
  const running = isBattleRunActive(battleRunStatus);
  const [pendingStart, setPendingStart] = useState<BattleStartRequest | null>(null);
  const [stopAfterCurrentRun, setStopAfterCurrentRun] = useState<number | null>(null);
  const activeRunStartedAt = battleRunStatus?.startedAtMs;
  const stopAfterCurrentRequested = running && stopAfterCurrentRun === activeRunStartedAt;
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
    const { repeatMode, repeatCount } = request.overrides;
    onAutomationStart?.(repeatMode === "count" ? repeatCount : null);
    invoke("start_automation", request).catch((err) => {
      onLogEntry?.(`启动失败: ${String(err)}`);
      onAutomationStartFailed?.();
    });
  };

  const handleStart = () => {
    if (!selectedProject || !validateGrandServants()) return;
    // A project refresh or save response while the dialog is open must not
    // change the run the user is confirming.
    const request = {
      projectId: selectedProject.id,
      overrides: { repeatMode, repeatCount, apRecoveryItems, apRecoveryLimits },
    };
    if (apRecoveryItems.includes("rainbow")) setPendingStart(request);
    else startAutomation(request);
  };

  const handleStop = useCallback(() => {
    invoke("stop_automation")
      .then(() => {
        onLogEntry?.("已请求停止自动化");
      })
      .catch(console.error);
  }, [onLogEntry]);

  const handleStopAfterCurrent = useCallback(() => {
    if (activeRunStartedAt == null) return;
    invoke("stop_automation_after_current")
      .then(() => {
        setStopAfterCurrentRun(activeRunStartedAt);
        onLogEntry?.("已设置：运行完当前轮次后停止");
      })
      .catch(console.error);
  }, [activeRunStartedAt, onLogEntry]);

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

  const setApRecoveryLimit = (item: BattleApRecoveryItem, limit: number | null) => {
    const normalized = limit == null
      ? null
      : Math.min(MAX_AP_RECOVERY_LIMIT, Math.max(1, Math.floor(limit)));
    updateSelectedProject({ apRecoveryLimits: { [item]: normalized } });
  };

  const displayedRepeatCount = repeatCount ?? 1;
  const runProgressText =
    running && repeatMode === "count"
      ? `${battleRunStatus?.completedRuns ?? 0}/${battleRunStatus?.maxRuns ?? displayedRepeatCount}`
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

        <Box className="battle-panel">
          <SectionHeading rail stacked english="AP RECOVERY"
            accessory={
              <HelpTooltip
                ariaLabel="行动力恢复说明"
                content={AP_RECOVERY_HELP_TEXT}
              />
            }
          >
            行动力恢复
          </SectionHeading>
          <CheckboxCards.Root
            value={apRecoveryItems}
            className="battle-recovery-cards"
            disabled={running || !selectedProject}
            onValueChange={(items) => updateSelectedProject({ apRecoveryItems: items as BattleApRecoveryItem[] })}
          >
            {AP_RECOVERY_OPTIONS.map((option) => {
              const checked = apRecoveryItems.includes(option.value);
              const limit = apRecoveryLimits[option.value];
              return (
                <div
                  className={`battle-recovery-option ${checked ? "is-selected" : ""} ${
                    checked && limit != null ? "is-limited" : ""
                  }`}
                  key={option.value}
                >
                  <CheckboxCards.Item
                    value={option.value}
                    className="battle-recovery-card"
                    aria-label={`${option.label} ${option.recoveryLabel}`}
                  >
                    <img src={option.imageSrc} alt="" className="battle-recovery-image" />
                    <Text size="3" weight="bold">{option.label}</Text>
                    <Text size="2" weight="bold" className="battle-recovery-amount">
                      {option.recoveryLabel}
                    </Text>
                  </CheckboxCards.Item>
                  {checked && (
                    <div className="battle-recovery-limit" aria-label={`${option.label}使用限制`}>
                      <div className="battle-recovery-limit-modes">
                        <button type="button" className={`battle-recovery-infinity ${limit == null ? "is-active" : ""}`} disabled={running || !selectedProject}
                          aria-pressed={limit == null}
                          aria-label={limit == null ? `${option.label}无限使用` : `${option.label}当前限量使用，点击改为无限`}
                          onClick={() => {if(limit != null) setApRecoveryLimit(option.value,null);}}>∞ 无限</button>
                        <button type="button" className={`battle-recovery-infinity ${limit != null ? "is-active" : ""}`} disabled={running || !selectedProject}
                          aria-pressed={limit != null}
                          aria-label={limit == null ? `${option.label}当前无限使用，点击设置数量` : `${option.label}数量使用`}
                          onClick={() => {if(limit == null) setApRecoveryLimit(option.value,1);}}>数量</button>
                      </div>
                      {limit != null && (
                        <div className="battle-recovery-counter">
                          <Button
                            color="indigo"
                            disabled={running || !selectedProject || limit <= 1}
                            aria-label={`减少${option.label}使用数量`}
                            onClick={() => setApRecoveryLimit(option.value, limit - 1)}
                          >
                            <MinusIcon width={15} height={15} />
                          </Button>
                          <TextField.Root
                            className="battle-recovery-counter-value"
                            type="number"
                            min="1"
                            max={String(MAX_AP_RECOVERY_LIMIT)}
                            step="1"
                            variant="soft"
                            radius="none"
                            inputMode="numeric"
                            aria-label={`${option.label}使用数量`}
                            value={limit}
                            disabled={running || !selectedProject}
                            onChange={(event) => {
                              const parsed = Number(event.target.value);
                              if (Number.isInteger(parsed) && parsed > 0) {
                                setApRecoveryLimit(option.value, parsed);
                              }
                            }}
                          />
                          <Button
                            color="indigo"
                            disabled={
                              running ||
                              !selectedProject ||
                              limit >= MAX_AP_RECOVERY_LIMIT
                            }
                            aria-label={`增加${option.label}使用数量`}
                            onClick={() => setApRecoveryLimit(option.value, limit + 1)}
                          >
                            <PlusIcon width={15} height={15} />
                          </Button>
                        </div>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </CheckboxCards.Root>
        </Box>
      </Flex>

      <Flex justify="end" align="center" className="battle-footer" gap="3">
        {!pendingStart && saveErrorNotice}
        <Flex align="center" justify="end" className="battle-task-actions">
          {running && (
            <>
              <StopAfterRoundButton selected={stopAfterCurrentRequested} onClick={handleStopAfterCurrent} />
              <span className="battle-task-action-divider" aria-hidden="true" />
            </>
          )}
          <TaskActionButton running={running} disabled={!running && !selectedProject} onClick={running ? handleStop : handleStart} />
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
