import { useCallback, useContext, useEffect, useState } from "react";
import { Box, Button, Flex, Spinner, Text } from "@radix-ui/themes";
import { FooterNote } from "../../components/common/FooterNote";
import { AssetBundleButton } from "../settings/AssetBundleButton";
import { RuntimeBundleButton } from "../settings/RuntimeBundleButton";
import { invoke } from "../../tauri";
import { ResourceStatusContext, useResourceStatus } from "./useResourceStatus";
import { SettingsResourceAction } from "../settings/SettingsResourceRow";

interface SetupPageProps {
  mode?: "setup" | "manage";
  onBack?: () => void;
  onReady?: () => void;
  onExitBlockedChange?: (blocked: boolean) => void;
}

interface ResourceManagementPanelProps extends SetupPageProps {
  embedded?: boolean;
}

export function ResourceManagementPanel(props: ResourceManagementPanelProps) {
  const shared = useContext(ResourceStatusContext);
  return shared
    ? <ResourcePanel {...props} status={shared} shared />
    : <StandalonePanel {...props} />;
}

function StandalonePanel(props: ResourceManagementPanelProps) {
  const status = useResourceStatus();
  return <ResourcePanel {...props} status={status} />;
}

function ResourcePanel({
  mode = "setup", onBack, onReady, onExitBlockedChange, embedded = false, status, shared,
}: ResourceManagementPanelProps & { status: ReturnType<typeof useResourceStatus>; shared?: boolean }) {
  const {
    runtimeStatus, assetStatus, checking, error, refresh, refreshAssets, ready,
    assetsBusy, setAssetsBusy,
  } = status;
  const [runtimeBusy, setRuntimeBusy] = useState(false);

  useEffect(() => {
    if (shared && mode === "manage") void refresh();
  }, [mode, refresh, shared]);

  const retry = error && (
    <Flex align="center" gap="2">
      <FooterNote role="alert">检查失败：{error}</FooterNote>
      <SettingsResourceAction onClick={() => void refresh()}>重新检查</SettingsResourceAction>
    </Flex>
  );

  const handleCancel = useCallback(async () => {
    await invoke("cancel_resource_downloads").catch((err) => {
      console.error("cancel_resource_downloads failed", err);
    });
    onBack?.();
  }, [onBack]);

  const handleDone = useCallback(() => {
    onBack?.();
  }, [onBack]);

  const runtimeReady = runtimeStatus?.installed ?? false;
  const assetsReady = assetStatus?.installed ?? false;
  const resourceBusy = runtimeBusy || assetsBusy;
  const setupReady = mode === "setup" && !checking && !resourceBusy && !error && ready;
  const exitBlocked = checking || resourceBusy || assetStatus?.updateAvailable === true;

  useEffect(() => {
    if (setupReady) onReady?.();
  }, [setupReady, onReady]);

  useEffect(() => {
    onExitBlockedChange?.(exitBlocked);
  }, [exitBlocked, onExitBlockedChange]);

  useEffect(() => () => onExitBlockedChange?.(false), [onExitBlockedChange]);

  if (embedded) {
    return (
      <Flex direction="column" className="settings-section-panel settings-basic settings-resources">
        <Flex direction="column" className="recognition-setting-block">
          <RuntimeBundleButton
            layout="settings"
            status={runtimeStatus}
            onInstalled={refresh}
            onBusyChange={setRuntimeBusy}
          />
          <AssetBundleButton
            layout="settings"
            status={assetStatus}
            onImported={() => void refresh(true)}
            onRefresh={refreshAssets}
            onBusyChange={setAssetsBusy}
          />
          {checking && <FooterNote role="status"><Spinner size="1" /> 正在检查本地安装状态…</FooterNote>}
          {retry}
        </Flex>
      </Flex>
    );
  }

  const statusFeedback = (
    <>
      {checking && (
        <Flex align="center" gap="2">
          <Spinner size="1" />
          <Text size="2" color="gray">
            正在检查本地安装状态…
          </Text>
        </Flex>
      )}

      {retry}
    </>
  );

  return (
    <Flex direction="column" gap="4">
      <Flex align="start" justify="between" gap="3">
        <Box>
          <Text size="6" weight="bold">
            资源管理
          </Text>
        </Box>
        {mode === "manage" && onBack && (
          <Flex align="center" gap="2">
            <Button
              type="button"
              variant="soft"
              color="gray"
              onClick={handleCancel}
              disabled={exitBlocked}
            >
              取消
            </Button>
            <Button type="button" onClick={handleDone} disabled={exitBlocked}>
              完成
            </Button>
          </Flex>
        )}
      </Flex>
      {statusFeedback}
      <Box className={`setup-requirement ${runtimeReady ? "ready" : "missing"}`}>
        <Text size="3" weight="bold">
          CV 运行时
        </Text>
        <Text size="2" color="gray">
          {runtimeReady ? "CV 运行时已安装" : "需要安装 CV 运行时"}
        </Text>
        <RuntimeBundleButton
          status={runtimeStatus}
          onInstalled={refresh}
          onBusyChange={setRuntimeBusy}
        />
      </Box>

      <Box className={`setup-requirement ${assetsReady ? "ready" : "missing"}`}>
        <Text size="3" weight="bold">
          素材包
        </Text>
        <Text size="2" color="gray">
          {assetsReady
            ? `已导入从者 ${assetStatus?.servantFiles ?? 0} 个文件，礼装 ${
                assetStatus?.craftEssenceFiles ?? 0
              } 个文件`
            : assetStatus?.updatePlan === "force-base"
              ? "需要重新安装完整素材包"
              : assetStatus?.updateAvailable && assetStatus.targetVersion != null
                ? `需要更新素材包 v${assetStatus.currentVersion} → v${assetStatus.targetVersion}`
                : "需要下载包含 assets/servants 和 assets/ces 的素材包"}
        </Text>
        <AssetBundleButton
          status={assetStatus}
          onImported={() => void refresh(true)}
          onRefresh={refreshAssets}
          onBusyChange={setAssetsBusy}
        />
      </Box>
    </Flex>
  );
}

export function SetupPage({ mode = "setup", onBack, onReady, onExitBlockedChange }: SetupPageProps) {
  return (
    <Flex direction="column" className="setup-page">
      <Box className="setup-panel">
        <ResourceManagementPanel mode={mode} onBack={onBack} onReady={onReady} onExitBlockedChange={onExitBlockedChange} />
      </Box>
    </Flex>
  );
}
