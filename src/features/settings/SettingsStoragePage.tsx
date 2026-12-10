import { useEffect, useId, useRef, useState } from "react";
import { Flex, Heading, Text } from "@radix-ui/themes";
import { Pencil1Icon, ReloadIcon } from "@radix-ui/react-icons";
import { invoke, listen } from "../../tauri";
import { FooterNote } from "../../components/common/FooterNote";
import { SettingsResourceAction } from "./SettingsResourceRow";
import { SettingsRow } from "./SettingsRow";
import { StorageCleanupPanel } from "./StorageCleanupPanel";
import { formatStorageBytes } from "./formatStorageBytes";
import type { StorageDirectories, StorageKind, StorageMigrationProgress } from "../../types/storageManagement";

const directories = [
  { kind: "assets", title: "素材目录" },
  { kind: "captures", title: "抓包记录目录" },
] as const;

const migrationLabels: Record<StorageMigrationProgress["phase"], string> = {
  preparing: "正在扫描原目录…",
  copying: "正在复制文件…",
  verifying: "正在校验文件…",
  switching: "正在切换存储位置…",
};

function formatRemainingTime(seconds: number) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds / 60) % 60;
  if (hours > 0) return `${hours} 小时 ${minutes} 分钟`;
  if (minutes > 0) return `${minutes} 分 ${seconds % 60} 秒`;
  return `${seconds} 秒`;
}

export function SettingsStoragePage() {
  const [storage, setStorage] = useState<StorageDirectories | null>(null);
  const [busy, setBusy] = useState(false);
  const [revision, setRevision] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [progress, setProgress] = useState<StorageMigrationProgress | null>(null);
  const migrationPrefix = useId();
  const migrationSequence = useRef(0);
  const activeMigration = useRef<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void invoke<StorageDirectories>("get_storage_directories").then(
      (directories) => { if (!cancelled) setStorage(directories); },
      (reason) => { if (!cancelled) setError(String(reason)); },
    );
    return () => { cancelled = true; };
  }, [revision]);

  useEffect(() => {
    const subscription = listen("storage-directories-changed", () => {
      setRevision((value) => value + 1);
    });
    return () => { void subscription.then((unlisten) => unlisten(), () => {}); };
  }, []);

  useEffect(() => {
    const subscription = listen<StorageMigrationProgress>("storage-migration-progress", ({ payload }) => {
      if (payload.migrationId === activeMigration.current) setProgress(payload);
    }).catch(() => undefined);
    return () => { void subscription.then((unlisten) => unlisten?.()); };
  }, []);

  function refresh() {
    setError(null);
    setRevision((value) => value + 1);
  }

  async function move(kind: StorageKind) {
    const migrationId = `${migrationPrefix}-${++migrationSequence.current}`;
    activeMigration.current = migrationId;
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const updated = await invoke<StorageDirectories | null>("move_storage_directory", { kind, migrationId });
      if (updated) {
        setStorage(updated);
        setStatus("目录已更新，旧副本仍可在原位置找到。");
        refresh();
      }
    } catch (reason) {
      setError(String(reason));
    } finally {
      activeMigration.current = null;
      setProgress(null);
      setBusy(false);
    }
  }

  return (
    <Flex direction="column" className="settings-section-panel settings-basic">
      <Flex direction="column" className="recognition-setting-block">
        <section className="settings-basic-group" aria-labelledby="storage-locations-heading">
          <Heading id="storage-locations-heading" as="h3" size="3" className="settings-basic-group-title">存储位置</Heading>
          {directories.map(({ kind, title }) => {
            const directory = storage?.[kind];
            const usage = !directory
              ? (error ? "无法读取" : "正在读取…")
              : directory.usedBytes === null ? "无法读取" : formatStorageBytes(directory.usedBytes);
            return (
              <div key={kind} role="group" aria-label={title}>
                <SettingsRow
                  label={title}
                  description={directory?.path && <span className="settings-storage-path">{directory.path}</span>}
                  help={directory?.unavailable && <Text role="alert" size="1" color="red">{directory.unavailable}</Text>}
                >
                  <Text size="1" color="gray">当前占用 {usage}</Text>
                  <SettingsResourceAction
                    disabled={busy || !directory || !!directory.unavailable}
                    onClick={() => void move(kind)}
                  >
                    <Pencil1Icon aria-hidden />更改位置
                  </SettingsResourceAction>
                </SettingsRow>
              </div>
            );
          })}
          {(error || storage?.assets.unavailable || storage?.captures.unavailable) && (
            <Flex>
              <SettingsResourceAction disabled={busy} onClick={refresh}>
                <ReloadIcon aria-hidden />重新检查目录
              </SettingsResourceAction>
            </Flex>
          )}
          {progress ? (
            <Flex direction="column" gap="1" className="settings-resource-progress">
              <Flex gap="2" align="center">
                <progress aria-label="存储位置迁移进度" className="runtime-progress-bar"
                  max={100} value={progress.percent ?? undefined} />
                {progress.percent !== null && (
                  <Text size="1" color="gray" className="settings-resource-percent">{progress.percent}%</Text>
                )}
              </Flex>
              <FooterNote role="status">
                {migrationLabels[progress.phase]}
                {progress.etaSeconds != null && ` · 本阶段预计还需 ${formatRemainingTime(progress.etaSeconds)}`}
              </FooterNote>
            </Flex>
          ) : busy && <FooterNote role="status">正在处理存储数据…</FooterNote>}
          {status && <FooterNote role="status">{status}</FooterNote>}
          {error && <FooterNote role="alert">{error}</FooterNote>}
        </section>
        <StorageCleanupPanel busy={busy} setBusy={setBusy} revision={revision} onStorageChanged={refresh} />
      </Flex>
    </Flex>
  );
}
