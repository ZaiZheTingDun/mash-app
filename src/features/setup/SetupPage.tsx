import { useCallback, useEffect, useRef, useState } from "react";
import { Box, Button, Flex, Spinner, Text } from "@radix-ui/themes";
import { FooterNote } from "../../components/common/FooterNote";
import { AssetBundleButton } from "../settings/AssetBundleButton";
import { RuntimeBundleButton } from "../settings/RuntimeBundleButton";
import { invoke } from "../../tauri";
import type { AssetBundleStatus } from "../../types/assets";
import type { RuntimeStatus } from "../../types/runtime";

interface SetupPageProps {
  mode?: "setup" | "manage";
  onBack?: () => void;
  onReady?: () => void;
  onExitBlockedChange?: (blocked: boolean) => void;
}

interface ResourceManagementPanelProps {
  mode?: "setup" | "manage";
  onBack?: () => void;
  onReady?: () => void;
  onExitBlockedChange?: (blocked: boolean) => void;
  embedded?: boolean;
}

export function ResourceManagementPanel({
  mode = "setup",
  onBack,
  onReady,
  onExitBlockedChange,
  embedded = false,
}: ResourceManagementPanelProps) {
  const [runtimeStatus, setRuntimeStatus] = useState<RuntimeStatus | null>(null);
  const [assetStatus, setAssetStatus] = useState<AssetBundleStatus | null>(null);
  const [checking, setChecking] = useState(true);
  const [runtimeError, setRuntimeError] = useState<string | null>(null);
  const [assetError, setAssetError] = useState<string | null>(null);
  const error = assetError ?? runtimeError;
  const [runtimeBusy, setRuntimeBusy] = useState(false);
  const [assetsBusy, setAssetsBusy] = useState(false);

  const assetRequest = useRef<symbol | null>(null);
  const refreshAssets = useCallback(async () => {
    const request = Symbol();
    assetRequest.current = request;
    try {
      const assets = await invoke<AssetBundleStatus>("get_asset_bundle_status");
      if (request !== assetRequest.current) return;
      setAssetStatus(assets);
      setAssetError(null);
    } catch (err) {
      if (request === assetRequest.current) setAssetError(String(err));
    }
  }, []);

  const [checkVersion, setCheckVersion] = useState(0);
  const refresh = useCallback(() => {
    setChecking(true);
    setCheckVersion((version) => version + 1);
  }, []);

  useEffect(() => {
    let disposed = false;
    const checkResources = async () => {
      const [runtime] = await Promise.allSettled([
        invoke<RuntimeStatus>("get_runtime_status"),
        refreshAssets(),
      ]);
      if (disposed) return;
      if (runtime.status === "fulfilled") {
        setRuntimeStatus(runtime.value);
        setRuntimeError(null);
      } else {
        setRuntimeError(String(runtime.reason));
      }
      setChecking(false);
    };
    void checkResources();
    return () => {
      disposed = true;
      assetRequest.current = null;
    };
  }, [checkVersion, refreshAssets]);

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
  const setupReady = mode === "setup" && !checking && !resourceBusy && !error && runtimeReady && assetsReady;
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
            onImported={refresh}
            onRefresh={refreshAssets}
            onBusyChange={setAssetsBusy}
          />
          {checking && <FooterNote role="status"><Spinner size="1" /> 正在检查本地安装状态…</FooterNote>}
          {error && <FooterNote role="alert">检查失败：{error}</FooterNote>}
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

      {error && (
        <Text size="2" color="red">
          检查失败：{error}
        </Text>
      )}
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
          onImported={refresh}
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
