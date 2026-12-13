import { AlertDialog } from "../../components/common/MashDialog";
import { useEffect, useState } from "react";
import { Button, Checkbox, Flex, Heading, Text } from "@radix-ui/themes";
import { ReloadIcon, TrashIcon } from "@radix-ui/react-icons";
import { invoke } from "../../tauri";
import { FooterNote } from "../../components/common/FooterNote";
import { SettingsResourceAction } from "./SettingsResourceRow";
import { SettingsRow } from "./SettingsRow";
import { formatStorageBytes } from "./formatStorageBytes";
import type { CleanupCategory, CleanupEstimate, CleanupResult, CleanupScope, CleanupTargets } from "../../types/storageManagement";

const labels: Record<CleanupCategory, string> = {
  assetDownloads: "素材下载包",
  runtimeDownloads: "CV 运行库下载包",
  oldRuntimes: "旧版 CV 运行库",
  assetBackups: "迁移前的素材副本",
  captureBackups: "迁移前的抓包副本",
  screenshots: "历史调试截图",
};

interface StorageCleanupPanelProps {
  busy: boolean;
  setBusy: (busy: boolean) => void;
  revision: number;
  onStorageChanged: () => void;
}

function scopeKey(scope: CleanupScope) {
  return scope.kind === "category" ? scope.category : `legacy:${scope.id}`;
}

function missingSize(estimate: CleanupEstimate | null | undefined) {
  return estimate === undefined ? "正在统计大小…" : "大小暂不可用";
}

interface CleanupScan {
  key: string;
  targets?: CleanupTargets;
  estimates: Partial<Record<string, CleanupEstimate | null>>;
  error?: string;
}

interface CleanupConfirmation {
  selections: { category: CleanupCategory; fingerprint?: string }[];
  totals: { files: number; bytes: number } | null;
}

export function StorageCleanupPanel({ busy, setBusy, revision, onStorageChanged }: StorageCleanupPanelProps) {
  const [scanRevision, setScanRevision] = useState(0);
  const [scan, setScan] = useState<CleanupScan | null>(null);
  const [selected, setSelected] = useState<CleanupCategory[]>([]);
  const [confirmation, setConfirmation] = useState<CleanupConfirmation | null>(null);
  const [result, setResult] = useState<CleanupResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const scanKey = `${revision}:${scanRevision}`;
  const currentScan = scan?.key === scanKey ? scan : null;
  const targets = currentScan?.targets;
  const groups = targets?.groups.map((target) => ({
    ...target,
    estimate: currentScan?.estimates[target.category],
  })).filter((group) => group.estimate?.files !== 0) ?? [];
  const selections = groups.filter((group) => selected.includes(group.category));
  const totals = selections.reduce<{ files: number; bytes: number } | null>((sum, group) => (
    sum && group.estimate ? { files: sum.files + group.estimate.files, bytes: sum.bytes + group.estimate.bytes } : null
  ), { files: 0, bytes: 0 });
  const pending = selections.some((group) => group.estimate === undefined);

  useEffect(() => {
    let cancelled = false;

    function receive(target: CleanupScope, estimate: CleanupEstimate | null) {
      if (cancelled) return;
      setScan((current) => current?.key === scanKey
        ? { ...current, estimates: { ...current.estimates, [scopeKey(target)]: estimate } }
        : current);
    }

    void invoke<CleanupTargets>("list_storage_cleanup").then(
      (next) => {
        if (cancelled) return;
        setScan({ key: scanKey, targets: next, estimates: {} });
        setSelected(next.groups.filter((group) => group.recommended).map((group) => group.category));
        const scopes: CleanupScope[] = [
          ...next.groups.map(({ category }) => ({ kind: "category" as const, category })),
          ...next.legacyDirectories.map(({ id }) => ({ kind: "legacy" as const, id })),
        ];
        for (const target of scopes) {
          void invoke<CleanupEstimate>("preview_storage_cleanup", { target }).then(
            (estimate) => receive(target, estimate),
            () => receive(target, null),
          );
        }
      },
      (reason) => { if (!cancelled) setScan({ key: scanKey, estimates: {}, error: String(reason) }); },
    );
    return () => { cancelled = true; };
  }, [scanKey]);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  function openConfirmation(open: boolean) {
    setConfirmation(open ? {
      selections: selections.map(({ category, estimate }) => (
        estimate ? { category, fingerprint: estimate.fingerprint } : { category }
      )),
      totals,
    } : null);
  }

  async function clean(confirmed: CleanupConfirmation) {
    const next = await invoke<CleanupResult>("clean_storage", { selections: confirmed.selections });
    setResult(next);
    onStorageChanged();
  }

  async function cleanLegacy(id: number, fingerprint?: string) {
    const next = await invoke<CleanupResult>("clean_legacy_storage", { id, expectedFingerprint: fingerprint ?? null });
    setResult(next);
    onStorageChanged();
  }

  return (
    <>
      <section className="settings-basic-group" aria-labelledby="storage-cleanup-heading">
        <Heading id="storage-cleanup-heading" as="h3" size="3" className="settings-basic-group-title">清理数据</Heading>
        {!currentScan && <Text size="2" role="status" color="gray">正在扫描…</Text>}
        {groups.length > 0 && (
          <Flex direction="column" gap="4" className="settings-storage-cleanup-categories">
            {groups.map((group) => (
              <SettingsRow key={group.category} label={labels[group.category]}>
                <Text as="label" size="1">
                  <Flex as="span" align="center" gap="2">
                    {group.estimate
                      ? `${group.estimate.files} 个文件 · ${formatStorageBytes(group.estimate.bytes)}`
                      : missingSize(group.estimate)}
                    <Checkbox aria-label={labels[group.category]} checked={selected.includes(group.category)} disabled={busy}
                      onCheckedChange={(checked) => {
                        setSelected((previous) => checked === true
                          ? [...previous, group.category]
                          : previous.filter((category) => category !== group.category));
                      }} />
                  </Flex>
                </Text>
              </SettingsRow>
            ))}
          </Flex>
        )}
        {targets && groups.length === 0 && <Text size="2" color="gray">当前没有可批量清理的数据。</Text>}
        <Flex justify="between" align="center" gap="3" wrap="wrap">
          <Flex direction="column" gap="2">
            {selections.length > 0 && <FooterNote role="status">
              {totals ? `已选 ${totals.files} 个文件，预计释放 ${formatStorageBytes(totals.bytes)}`
                : `已选 ${selections.length} 项 · ${pending ? "正在统计大小…" : "大小暂不可用"}`}
            </FooterNote>}
            {result && <FooterNote role="status">已清理 {result.files} 个文件，共 {formatStorageBytes(result.bytes)}。</FooterNote>}
          </Flex>
          <Flex gap="2" ml="auto">
            <SettingsResourceAction disabled={busy} onClick={() => setScanRevision((value) => value + 1)}>
              <ReloadIcon aria-hidden />重新扫描
            </SettingsResourceAction>
            <AlertDialog.Root open={confirmation !== null} onOpenChange={openConfirmation}>
              <AlertDialog.Trigger>
                <SettingsResourceAction color="red" disabled={busy || selections.length === 0}>
                  <TrashIcon aria-hidden />清理所选数据
                </SettingsResourceAction>
              </AlertDialog.Trigger>
              <AlertDialog.Content maxWidth="430px">
                <AlertDialog.Title>清理所选数据</AlertDialog.Title>
                <AlertDialog.Description size="2">
                  {confirmation?.totals
                    ? `将删除 ${confirmation.totals.files} 个文件，预计释放 ${formatStorageBytes(confirmation.totals.bytes)}。`
                    : "将清理所选类别中符合条件的文件。"}
                  删除后无法从 Mash 恢复。
                </AlertDialog.Description>
                <AlertDialog.Actions mt="4">
                  <AlertDialog.Cancel><Button variant="soft" color="gray">取消</Button></AlertDialog.Cancel>
                  <AlertDialog.Action>
                    <Button color="red" disabled={busy || !confirmation} onClick={() => {
                      if (confirmation) void run(() => clean(confirmation));
                    }}>确认清理</Button>
                  </AlertDialog.Action>
                </AlertDialog.Actions>
              </AlertDialog.Content>
            </AlertDialog.Root>
          </Flex>
        </Flex>
      </section>
      {!!targets?.legacyDirectories.length && (
        <section className="settings-basic-group" aria-labelledby="legacy-storage-heading">
          <Heading id="legacy-storage-heading" as="h3" size="3" className="settings-basic-group-title">旧应用数据</Heading>
          {targets.legacyDirectories.map((directory) => {
            const estimate = currentScan?.estimates[scopeKey({ kind: "legacy", id: directory.id })];
            return (
              <SettingsRow key={directory.id} label="旧版数据目录"
                description={<span className="settings-storage-path">{directory.path}</span>}
              >
                <Text size="1" color="gray">{estimate ? `可清理 ${formatStorageBytes(estimate.bytes)}` : missingSize(estimate)}</Text>
                <AlertDialog.Root>
                  <AlertDialog.Trigger>
                    <SettingsResourceAction color="red" disabled={busy || estimate?.files === 0}>
                      <TrashIcon aria-hidden />清理
                    </SettingsResourceAction>
                  </AlertDialog.Trigger>
                  <AlertDialog.Content maxWidth="430px">
                    <AlertDialog.Title>清理旧版数据目录</AlertDialog.Title>
                    <span className="settings-storage-path">{directory.path}</span>
                    <AlertDialog.Description size="2">
                      {estimate ? `将删除 ${estimate.files} 个文件，预计释放 ${formatStorageBytes(estimate.bytes)}。`
                        : "将清理此目录中符合条件的文件。"}
                      旧版项目和设置可能一并删除，抓包记录会保留。删除后无法从 Mash 恢复。
                    </AlertDialog.Description>
                    <AlertDialog.Actions mt="4">
                      <AlertDialog.Cancel><Button variant="soft" color="gray">取消</Button></AlertDialog.Cancel>
                      <AlertDialog.Action><Button color="red" disabled={busy || estimate?.files === 0}
                          onClick={() => void run(() => cleanLegacy(directory.id, estimate?.fingerprint))}>确认清理</Button></AlertDialog.Action>
                    </AlertDialog.Actions>
                  </AlertDialog.Content>
                </AlertDialog.Root>
              </SettingsRow>
            );
          })}
        </section>
      )}
      {(error || currentScan?.error) && <FooterNote role="alert">{error || currentScan?.error}</FooterNote>}
      {result?.warnings.map((warning, index) => (
        <FooterNote key={`${index}-${warning}`} role="alert">{warning}</FooterNote>
      ))}
    </>
  );
}
