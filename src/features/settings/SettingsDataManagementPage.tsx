import { Dialog } from "../../components/common/MashDialog";
import { useCallback, useMemo, useState } from "react";
import { Box, Button, Checkbox, Flex, Spinner, Text } from "@radix-ui/themes";
import { SettingsResourceAction } from "./SettingsResourceRow";
import { invoke } from "../../tauri";
import {
  ChevronDownIcon,
  ChevronRightIcon,
  DownloadIcon,
  UploadIcon,
} from "@radix-ui/react-icons";
import { SettingsRow } from "./SettingsRow";
import { RecentBattleProjectSetting } from "./RecentBattleProjectSetting";
import { FooterNote } from "../../components/common/FooterNote";
import type {
  ConfigImportPreview,
  ConfigImportResult,
  ExportableConfigs,
  ExportConfigsResult,
} from "../../types/dataManagement";
import type { Project } from "../../types/project";

function exportSectionKey(groupId: string | null) {
  return groupId === null ? "ungrouped" : `group:${groupId}`;
}

function selectionState(configIds: string[], selectedIds: Set<string>) {
  const selectedCount = configIds.filter((id) => selectedIds.has(id)).length;
  if (selectedCount === 0) return false;
  if (selectedCount === configIds.length) return true;
  return "indeterminate";
}

interface SettingsDataManagementPageProps {
  onProjectsImported?: (projects: Project[]) => void;
}

export function SettingsDataManagementPage({
  onProjectsImported,
}: SettingsDataManagementPageProps) {
  const [exportDialogOpen, setExportDialogOpen] = useState(false);
  const [exportableConfigs, setExportableConfigs] = useState<ExportableConfigs | null>(null);
  const [expandedSectionKeys, setExpandedSectionKeys] = useState<Set<string>>(() => new Set());
  const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
  const [exportLoading, setExportLoading] = useState(false);
  const [exportError, setExportError] = useState<string | null>(null);
  const [exportMessage, setExportMessage] = useState<string | null>(null);

  const [importDialogOpen, setImportDialogOpen] = useState(false);
  const [importFilePath, setImportFilePath] = useState<string | null>(null);
  const [importPreview, setImportPreview] = useState<ConfigImportPreview | null>(null);
  const [selectedImportKeys, setSelectedImportKeys] = useState<Set<string>>(() => new Set());
  const [importLoading, setImportLoading] = useState(false);
  const [importError, setImportError] = useState<string | null>(null);
  const [importMessage, setImportMessage] = useState<string | null>(null);

  const exportSections = useMemo(
    () => exportableConfigs?.sections ?? [],
    [exportableConfigs],
  );
  const allExportableConfigs = useMemo(
    () => exportSections.flatMap((section) => section.configs),
    [exportSections],
  );
  const allImportSelected = useMemo(
    () =>
      importPreview != null &&
      importPreview.validConfigs.length > 0 &&
      selectedImportKeys.size === importPreview.validConfigs.length,
    [importPreview, selectedImportKeys.size],
  );

  const openExportDialog = useCallback(async () => {
    setExportDialogOpen(true);
    setExportLoading(true);
    setExportableConfigs(null);
    setSelectedIds(new Set());
    setExpandedSectionKeys(new Set());
    setExportError(null);
    setExportMessage(null);
    try {
      const configs = await invoke<ExportableConfigs>("list_exportable_configs");
      setExportableConfigs(configs);
      setSelectedIds(new Set(configs.sections.flatMap((section) => section.configs.map((config) => config.id))));
    } catch (err) {
      setExportError(String(err));
    } finally {
      setExportLoading(false);
    }
  }, []);

  const toggleExportConfigs = useCallback((ids: string[], checked: boolean) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      for (const id of ids) {
        if (checked) {
          next.add(id);
        } else {
          next.delete(id);
        }
      }
      return next;
    });
  }, []);

  const toggleAllExportConfigs = useCallback((checked: boolean) => {
    setSelectedIds(checked ? new Set(allExportableConfigs.map((config) => config.id)) : new Set());
  }, [allExportableConfigs]);

  const toggleExportSection = useCallback((sectionKey: string) => {
    setExpandedSectionKeys((current) => {
      const next = new Set(current);
      if (next.has(sectionKey)) next.delete(sectionKey);
      else next.add(sectionKey);
      return next;
    });
  }, []);

  const handleExport = useCallback(async () => {
    setExportLoading(true);
    setExportError(null);
    setExportMessage(null);
    try {
      const result = await invoke<ExportConfigsResult | null>("export_configs", {
        projectIds: allExportableConfigs
          .filter((config) => selectedIds.has(config.id))
          .map((config) => config.id),
      });
      if (result) {
        setExportMessage(`已导出 ${result.exportedCount} 个配置：${result.filePath}`);
      } else {
        setExportMessage("已取消导出");
      }
      setExportDialogOpen(false);
    } catch (err) {
      setExportError(String(err));
    } finally {
      setExportLoading(false);
    }
  }, [allExportableConfigs, selectedIds]);

  const handlePickImportFile = useCallback(async () => {
    setImportLoading(true);
    setImportError(null);
    setImportMessage(null);
    setImportPreview(null);
    setSelectedImportKeys(new Set());
    setImportFilePath(null);
    try {
      const filePath = await invoke<string | null>("pick_config_import_file");
      if (!filePath) {
        setImportMessage("已取消导入");
        return;
      }
      const preview = await invoke<ConfigImportPreview>("preview_config_import", { filePath });
      setImportFilePath(filePath);
      setImportPreview(preview);
      setSelectedImportKeys(new Set(preview.validConfigs.map((config) => config.importKey)));
      setImportDialogOpen(true);
    } catch (err) {
      setImportError(String(err));
    } finally {
      setImportLoading(false);
    }
  }, []);

  const toggleImportConfig = useCallback((importKey: string, checked: boolean) => {
    setSelectedImportKeys((prev) => {
      const next = new Set(prev);
      if (checked) {
        next.add(importKey);
      } else {
        next.delete(importKey);
      }
      return next;
    });
  }, []);

  const toggleAllImportConfigs = useCallback((checked: boolean) => {
    setSelectedImportKeys(
      checked && importPreview
        ? new Set(importPreview.validConfigs.map((config) => config.importKey))
        : new Set(),
    );
  }, [importPreview]);

  const handleImport = useCallback(async () => {
    if (!importFilePath || !importPreview || selectedImportKeys.size === 0) return;
    setImportLoading(true);
    setImportError(null);
    setImportMessage(null);
    try {
      const result = await invoke<ConfigImportResult>("import_configurations", {
        filePath: importFilePath,
        importKeys: Array.from(selectedImportKeys),
      });
      setImportMessage(`已导入 ${result.importedProjects.length} 个配置`);
      onProjectsImported?.(result.importedProjects);
      setImportDialogOpen(false);
    } catch (err) {
      setImportError(String(err));
    } finally {
      setImportLoading(false);
    }
  }, [importFilePath, importPreview, onProjectsImported, selectedImportKeys]);

  return (
    <Flex direction="column" className="settings-section-panel settings-basic settings-with-footer">
      <Flex direction="column" className="recognition-setting-block">
        <RecentBattleProjectSetting />
        <SettingsRow label="导入队伍" description="选择要导入的队伍打包文件">
          <SettingsResourceAction
            onClick={handlePickImportFile} disabled={importLoading}>
            {importLoading && !importDialogOpen ? <Spinner size="1" /> : <UploadIcon />}
            导入队伍
          </SettingsResourceAction>
        </SettingsRow>
        <SettingsRow label="导出队伍" description="将选择的队伍导出到目标文件夹">
          <SettingsResourceAction onClick={openExportDialog}>
            <DownloadIcon />导出队伍
          </SettingsResourceAction>
        </SettingsRow>
      </Flex>

      <Flex direction="column" gap="2" className="settings-footer-note">
        {importError && !importDialogOpen && <FooterNote role="alert">导入失败：{importError}</FooterNote>}
        {importMessage && !importDialogOpen && <FooterNote role="status">{importMessage}</FooterNote>}
        {exportError && !exportDialogOpen && <FooterNote role="alert">导出失败：{exportError}</FooterNote>}
        {exportMessage && !exportDialogOpen && <FooterNote role="status">{exportMessage}</FooterNote>}
      </Flex>

      <Dialog.Root open={exportDialogOpen} onOpenChange={setExportDialogOpen}>
        <Dialog.Content maxWidth="560px" className="settings-export-dialog">
          <Dialog.Title>导出队伍</Dialog.Title>
          <Dialog.Description size="2" color="gray">
            展开分组并勾选要导出的队伍。
          </Dialog.Description>
          <Flex direction="column" gap="3">
            {exportLoading && exportableConfigs === null ? (
              <Flex align="center" gap="2">
                <Spinner size="1" />
                <Text size="2" color="gray">
                  正在读取队伍…
                </Text>
              </Flex>
            ) : exportableConfigs !== null && allExportableConfigs.length === 0 ? (
              <Text size="2" color="gray">
                当前没有可导出的队伍。
              </Text>
            ) : exportableConfigs === null ? null : (
              <>
                {exportableConfigs.catalogWarning && (
                  <Text size="1" color="amber" role="status">
                    {exportableConfigs.catalogWarning}
                  </Text>
                )}
                <label className="settings-data-check-row settings-data-check-row-all">
                  <Checkbox
                    checked={selectionState(allExportableConfigs.map((config) => config.id), selectedIds)}
                    onCheckedChange={(checked) => toggleAllExportConfigs(checked === true)}
                  />
                  <Text size="2" weight="medium">
                    全选
                  </Text>
                </label>
                <Box className="settings-export-sections">
                  {exportSections.map((section) => {
                    const sectionKey = exportSectionKey(section.groupId);
                    const configIds = section.configs.map((config) => config.id);
                    const isExpanded = expandedSectionKeys.has(sectionKey);
                    return (
                      <Box
                        key={sectionKey}
                        className="settings-export-section"
                        data-export-section={sectionKey}
                      >
                        <Flex align="center" gap="1" className="settings-export-section-header">
                          <Checkbox
                            aria-label={`${section.name} 全选`}
                            checked={selectionState(configIds, selectedIds)}
                            disabled={configIds.length === 0}
                            onCheckedChange={(checked) => toggleExportConfigs(configIds, checked === true)}
                          />
                          <Button
                            type="button"
                            variant="ghost"
                            className="settings-export-section-button"
                            aria-label={`${isExpanded ? "折叠" : "展开"} ${section.name}`}
                            aria-expanded={isExpanded}
                            aria-controls={`settings-export-${sectionKey}`}
                            onClick={() => toggleExportSection(sectionKey)}
                          >
                            {isExpanded ? <ChevronDownIcon /> : <ChevronRightIcon />}
                            <Text size="2" weight="medium">{section.name}</Text>
                            <Text size="1" color="gray" className="settings-export-section-count">
                              {section.configs.length}
                            </Text>
                          </Button>
                        </Flex>
                        <Box
                          id={`settings-export-${sectionKey}`}
                          className="settings-export-section-configs"
                          hidden={!isExpanded}
                        >
                          {section.configs.length === 0 ? (
                            <Text size="1" color="gray" className="settings-export-section-empty">
                              暂无队伍
                            </Text>
                          ) : (
                            section.configs.map((config) => (
                              <label key={config.id} className="settings-data-check-row">
                                <Checkbox
                                  aria-label={config.name}
                                  checked={selectedIds.has(config.id)}
                                  onCheckedChange={(checked) =>
                                    toggleExportConfigs([config.id], checked === true)
                                  }
                                />
                                <Text size="2" weight="medium">{config.name}</Text>
                                <Text size="1" color="gray" className="settings-export-team-mode">
                                  {config.advancedMode ? "高级" : "普通"}
                                </Text>
                              </label>
                            ))
                          )}
                        </Box>
                      </Box>
                    );
                  })}
                </Box>
              </>
            )}
            {exportError && (
              <Text size="2" color="red">
                导出失败：{exportError}
              </Text>
            )}
            <Dialog.Actions>
              <Dialog.Close>
                <Button type="button" variant="soft" color="gray">
                  关闭
                </Button>
              </Dialog.Close>
              <Button
                type="button"
                onClick={handleExport}
                disabled={exportLoading || selectedIds.size === 0}
              >
                {exportLoading && exportableConfigs !== null ? <Spinner size="1" /> : null}
                <Text size="2">导出</Text>
              </Button>
            </Dialog.Actions>
          </Flex>
        </Dialog.Content>
      </Dialog.Root>

      <Dialog.Root open={importDialogOpen} onOpenChange={setImportDialogOpen}>
        <Dialog.Content maxWidth="520px">
          <Dialog.Title>导入配置</Dialog.Title>
          <Flex direction="column" gap="3">
            {importPreview && (
              <>
                <Text size="2" color="gray">
                  文件：{importPreview.fileName}
                </Text>
                <Box>
                  <Text size="2" weight="bold">
                    将导入
                  </Text>
                  {importPreview.validConfigs.length === 0 ? (
                    <Text size="2" color="gray" className="settings-data-status">
                      没有可导入的配置。
                    </Text>
                  ) : (
                    <>
                      <label className="settings-data-check-row settings-data-check-row-all">
                        <Checkbox
                          checked={allImportSelected}
                          onCheckedChange={(checked) => toggleAllImportConfigs(checked === true)}
                        />
                        <Text size="2" weight="medium">
                          全选
                        </Text>
                      </label>
                      <Flex direction="column" gap="2" className="settings-data-list">
                        {importPreview.validConfigs.map((config) => (
                          <label key={config.importKey} className="settings-data-check-row">
                            <Checkbox
                              checked={selectedImportKeys.has(config.importKey)}
                              onCheckedChange={(checked) =>
                                toggleImportConfig(config.importKey, checked === true)
                              }
                            />
                            <Box>
                              <Text size="2" weight="medium">
                                {config.sourceName} → {config.targetName}
                              </Text>
                            </Box>
                          </label>
                        ))}
                      </Flex>
                    </>
                  )}
                </Box>
                {importPreview.invalidItems.length > 0 && (
                  <Box>
                    <Text size="2" weight="bold" color="red">
                      无法识别
                    </Text>
                    <Flex direction="column" gap="2" className="settings-data-list">
                      {importPreview.invalidItems.map((item, index) => (
                        <Box key={`${item.label}-${index}`} className="settings-data-invalid-row">
                          <Text size="2" weight="medium">
                            {item.label}
                          </Text>
                          <Text size="1" color="red" className="settings-data-meta">
                            {item.reason}
                          </Text>
                        </Box>
                      ))}
                    </Flex>
                  </Box>
                )}
              </>
            )}
            {importError && (
              <Text size="2" color="red">
                导入失败：{importError}
              </Text>
            )}
            <Dialog.Actions>
              <Dialog.Close>
                <Button type="button" variant="soft" color="gray">
                  关闭
                </Button>
              </Dialog.Close>
              <Button
                type="button"
                onClick={handleImport}
                disabled={
                  importLoading ||
                  !importPreview ||
                  selectedImportKeys.size === 0
                }
              >
                {importLoading && importDialogOpen ? <Spinner size="1" /> : null}
                <Text size="2">导入</Text>
              </Button>
            </Dialog.Actions>
          </Flex>
        </Dialog.Content>
      </Dialog.Root>
    </Flex>
  );
}
