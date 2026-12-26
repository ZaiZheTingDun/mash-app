import { MashSelect } from "../../components/common/MashSelect";
import { Dialog } from "../../components/common/MashDialog";
import { useEffect, useRef, useState } from "react";
import { Badge, Button, Callout, Flex, Spinner, Text } from "@radix-ui/themes";
import { ReloadIcon } from "@radix-ui/react-icons";
import { BondFormationPreview } from "./BondFormationPreview";
import { BondExclusionsDialog } from "./BondExclusionsDialog";
import { useAutofillExclusions } from "./useAutofillExclusions";
import { invoke } from "../../tauri";
import type { AutofillPreview, PriorityMember } from "../../types/bondAutofill";
import type { AutofillSource } from "../../types/packetCapture";
import type { Project } from "../../types/project";
import type { CraftEssence } from "../../types/craftEssence";
import type { Servant } from "../../types/servant";
import { SERVER_LABELS, type Server } from "../../types/server";

export interface AutofillContext {
  server: Server;
  assetRevision: number;
  servants: Servant[];
  craftEssences: CraftEssence[];
  openCapture: () => void;
  applied: (project: Project) => void;
}

interface Props extends AutofillContext {
  project: Project;
  close: () => void;
  beforeRead?: (id: string) => Promise<void>;
}

const score = (value: number) => (value / 1_000_000).toLocaleString("zh-CN", { maximumFractionDigits: 4 });
const initialAnswers = () => ({
  forms: {} as Record<number, string>,
  tiers: {} as Record<string, boolean>,
  rewardTiers: {} as Record<string, boolean>,
});

export function BondAutofillDialog({ project, server, assetRevision, servants, craftEssences, openCapture, applied, close, beforeRead }: Props) {
  const [sources, setSources] = useState<AutofillSource[]>([]);
  const [capture, setCapture] = useState("");
  const [answers, setAnswers] = useState(initialAnswers);
  const [priorityMembers, setPriorityMembers] = useState<PriorityMember[]>([]);
  const [preview, setPreview] = useState<AutofillPreview | null>(null);
  const [notice, setNotice] = useState<{ message: string; undoId?: number } | null>(null);
  const [saveError, setSaveError] = useState("");
  const [loadingSources, setLoadingSources] = useState(true);
  const [computing, setComputing] = useState(false);
  const [saving, setSaving] = useState(false);
  const [applying, setApplying] = useState(false);
  const [error, setError] = useState("");
  const [revision, retry] = useState(0);
  const exclusions = useAutofillExclusions(server, assetRevision, revision);
  const [preferenceRevision, refresh] = useState(0);
  const exclusionsButton = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    let current = true;
    setLoadingSources(true);
    setError("");
    void invoke<AutofillSource[]>("list_team_autofill_sources").then((records) => {
      if (!current) return;
      setSources(records);
      setCapture((previous) => records.some((r) => r.id === previous) ? previous : records[0]?.id ?? "");
    }).catch((e) => { if (current) { setError(String(e)); setSources([]); setCapture(""); } })
      .finally(() => { if (current) setLoadingSources(false); });
    return () => { current = false; };
  }, [server, revision]);

  useEffect(() => {
    if (!capture || loadingSources) {
      setComputing(false);
      return;
    }
    let current = true;
    setComputing(true);
    setError("");
    const confirmations = priorityMembers.length ? { ...answers, priorityMembers } : answers;
    void Promise.resolve(beforeRead?.(project.id)).then(() => current
      ? invoke<AutofillPreview>("preview_team_autofill", { projectId: project.id, captureId: capture, confirmations })
      : null).then((next) => {
        if (!current || !next) return;
        setPreview(next);
      })
      .catch((e) => { if (current) { setPreview(null); setError(String(e)); } })
      .finally(() => { if (current) setComputing(false); });
    return () => { current = false; };
  }, [capture, answers, priorityMembers, project.id, beforeRead, assetRevision, loadingSources, preferenceRevision]);

  function selectRecord(id: string) {
    setPreview(null);
    setSaveError("");
    setNotice(null);
    setAnswers(initialAnswers());
    setCapture(id);
  }

  function recalculate() {
    setLoadingSources(true);
    setPreview(null);
    setSaveError("");
    retry(v => v + 1);
  }

  function togglePriority(member: PriorityMember) {
    setPriorityMembers(previous => {
      const others = previous.filter(p => p.slotId !== member.slotId);
      return previous.some(p => p.slotId === member.slotId && p.servantId === member.servantId)
        ? others : [...others, member];
    });
  }

  async function savePreference(write: () => Promise<void>, message: string, undoId?: number) {
    setSaving(true);
    setSaveError("");
    try {
      await write();
      setNotice({ message, undoId });
      if (capture && !loadingSources) setComputing(true);
      refresh(v => v + 1);
    } finally {
      setSaving(false);
    }
  }

  function setExcluded(servantId: number, excluded: boolean) {
    const label = name(lookup(servantId, null), servantId);
    return savePreference(() => exclusions.update(servantId, excluded),
      `${excluded ? "已排除" : "已解除排除"} · ${label}`, excluded ? servantId : undefined);
  }

  function saveRank(servantId: number, rank: number | null) {
    const label = name(lookup(servantId, null), servantId);
    return savePreference(() => invoke<void>("set_team_autofill_bond_rank", { server, captureId: capture, servantId, rank }),
      rank == null ? `${label}已恢复抓包等级` : `${label}的牵绊等级已更新为 ${rank}`);
  }

  async function apply() {
    if (!preview?.previewId || busy) return;
    setApplying(true);
    try {
      await beforeRead?.(project.id);
      const saved = await invoke<Project>("apply_team_autofill", { previewId: preview.previewId });
      applied(saved);
      close();
    } catch (e) {
      setError(String(e));
      setPreview(null);
    } finally { setApplying(false); }
  }

  const lookup = (id: number | null, variant: string | null) =>
    servants.find((s) => s.id === id && s.variantKey === variant) ?? servants.find((s) => s.id === id) ?? null;
  const name = (s: Servant | null, id: number | null) => s?.name_cn || s?.name_jp || (id == null ? "空位" : `从者 #${id}`);
  const ceName = (id: number) => craftEssences.find((ce) => ce.id === id)?.name ?? `礼装 #${id}`;
  const supportGrandGroups = project.supportGrandMode
    ? project.supportGrandCraftEssenceIdLists ?? project.supportGrandCraftEssenceIds?.map((id) => id == null ? [] : [id]) ?? []
    : null;
  function supportEquipment(slotId: string) {
    const slot = project.slots.find((s) => s.id === slotId);
    const ids = supportGrandGroups
      ? supportGrandGroups[0] ?? []
      : slot?.craftEssenceIds ?? (slot?.craftEssenceId == null ? [] : [slot.craftEssenceId]);
    const mlb = supportGrandGroups
      ? project.supportGrandCraftEssenceMlbRequired?.[0] ?? true
      : slot?.craftEssenceMlbRequired ?? true;
    return { ids, mlb, label: ids.map(ceName).join(" 或 ") || "未指定礼装" };
  }
  const members = preview?.slots.map((slot) => lookup(slot.servantId, slot.variant)) ?? [];
  const names = preview?.slots.map((slot, i) => name(members[i], slot.servantId)) ?? [];
  const equipment = preview?.slots.map((slot) => slot.support ? supportEquipment(slot.id) : {
    ids: slot.ceId == null ? [] : [slot.ceId],
    label: slot.ceId == null ? "无礼装" : ceName(slot.ceId),
    mlb: slot.mlb === true,
  }) ?? [];
  const rewards = preview?.slots.map((slot) => {
    if (slot.support && supportGrandGroups) {
      const ids = supportGrandGroups[2] ?? [];
      return { ids, label: ids.map(ceName).join(" 或 ") || "未指定礼装", mlb: project.supportGrandCraftEssenceMlbRequired?.[2] ?? true };
    }
    if (!slot.reward) return null;
    const { ceId, mlb, added } = slot.reward;
    return { ids: ceId == null ? [] : [ceId], label: ceId == null ? "无礼装" : ceName(ceId), mlb: mlb === true, added };
  }) ?? [];
  const tierFields = preview ? [
    { key: "tiers", ids: preview.tiers, name: "已有礼装档位" },
    { key: "rewardTiers", ids: preview.rewardTiers ?? [], name: "已有报酬提升礼装档位" },
  ] as const : [];
  const busy = loadingSources || computing || saving || applying;
  const undoId = notice?.undoId;
  const slots = preview?.slots.map(slot => computing && !slot.support && !slot.addedMember
    ? { ...slot, priority: priorityMembers.some(p => p.slotId === slot.id && p.servantId === slot.servantId) }
    : slot) ?? [];
  const unscored = slots.flatMap((slot, i) => slot.priority && slot.bond && slot.bond.state !== "earning"
    ? [`${names[i]}${slot.bond.state === "capped" ? "已达上限" : "上限待定"}`] : []);

  return <Dialog.Root open onOpenChange={(open) => { if (!open && !applying && !saving) close(); }}>
    <Dialog.Content className="bond-dialog" maxWidth="910px">
      <header className="bond-header">
        <Dialog.Title size="5" mb="0">自动补全</Dialog.Title>
        <Dialog.Description className="sr-only">{project.name}</Dialog.Description>
        <Flex align="center" wrap="wrap" gap="2" ml="auto">
          <BondExclusionsDialog triggerRef={exclusionsButton} server={server} servants={servants} exclusions={exclusions.entries}
            error={exclusions.error} saving={saving} applying={applying} loading={exclusions.loading}
            onRemove={id => setExcluded(id, false)} onRetry={exclusions.reload} />
          {sources.length > 0 && <label className="bond-field">游戏数据
            <MashSelect label="游戏数据" value={capture} disabled={applying || saving} onValueChange={selectRecord}>
              {sources.map((r) => <MashSelect.Item key={r.id} value={r.id}>{SERVER_LABELS[r.server]} · {new Date(r.capturedAt).toLocaleString("zh-CN", { hour12: false })}</MashSelect.Item>)}
            </MashSelect>
          </label>}
        </Flex>
      </header>
      <div className="bond-body">
      {(loadingSources || (computing && !preview)) && <Flex align="center" gap="2" my="3" role="status"><Spinner size="1" />{loadingSources ? "正在读取抓包列表…" : "正在计算补全方案…"}</Flex>}
      {!loadingSources && !sources.length && !error && <Flex align="start" direction="column" gap="2">
        <Text>当前账号没有可用的{SERVER_LABELS[server]}登录抓包。</Text>
        <Button variant="soft" onClick={() => { close(); openCapture(); }}>前往数据抓包</Button>
      </Flex>}
      {error && <Callout.Root color="red" my="2"><Callout.Text role="alert">{error}</Callout.Text></Callout.Root>}
      {saveError && <Text color="red" size="2" role="alert">{saveError}</Text>}
      {preview && <>
        <BondFormationPreview key={assetRevision} slots={slots} members={members} names={names} equipment={equipment} rewards={rewards} ceName={ceName}
          busy={busy} computing={computing} onPriorityChange={togglePriority} onSaveRank={saveRank}
          focusExclusions={() => exclusionsButton.current?.focus({ preventScroll: true })}
          onExclude={id => void setExcluded(id, true).catch(e => setSaveError(String(e)))}
          onConfirmMashPaladin={() => {
            setPreview(null);
            setAnswers((prev) => ({ ...prev, forms: { ...prev.forms, 1: "1:3" } }));
          }} />
        {computing ? <Flex align="center" gap="2" role="status"><Spinner size="1" />正在计算补全方案…</Flex> : <dl className="bond-metrics">
          <div><dt>队伍 Cost</dt><dd><strong>{preview.beforeCost ?? "待定"} → {preview.afterCost ?? "待定"}</strong><small> / {preview.cap ?? "待定"}</small></dd></div>
          {preview.priorityCount > 0 && <div className="bond-priority"><dt>优先收益 · {preview.priorityCount} 人</dt>
            <dd><strong>{score(preview.priorityBefore)} → {score(preview.priorityAfter)}</strong></dd></div>}
          <div><dt>已确认牵绊收益</dt><dd><strong>{score(preview.before)} → {score(preview.after)}</strong>
            {preview.before > 0 && <Badge variant="soft">+{((preview.after / preview.before - 1) * 100).toLocaleString("zh-CN", { maximumFractionDigits: 2 })}%</Badge>}
          </dd></div>
        </dl>}
        {!computing && unscored.length > 0 && <Text color="amber" size="2">{unscored.join("，")}，个人收益暂计 0。</Text>}
        {preview.forms.map(({ member, options }) => {
          const label = name(lookup(member, null), member) + "出战形态";
          return <label key={member} className="bond-field">{label}
            <MashSelect label={label} disabled={saving || applying} value={answers.forms[member] || "pending"} onValueChange={value => {
              setAnswers({ ...answers, forms: { ...answers.forms, [member]: value === "pending" ? "" : value } });
            }}>
              <MashSelect.Item value="pending">待确认</MashSelect.Item>
              {options.map(o => <MashSelect.Item key={o.variant} value={o.variant}>{name(lookup(member, o.variant), member)} · Cost {o.cost}</MashSelect.Item>)}
            </MashSelect>
          </label>;
        })}
        {tierFields.flatMap(({ key, ids, name }) => ids.map(id => {
          const label = `第 ${preview.slots.findIndex(s => s.id === id) + 1} 位${name}`;
          return <label key={`${key}:${id}`} className="bond-field">{label}
            <MashSelect label={label} disabled={saving || applying} value={String(answers[key][id] ?? "pending")} onValueChange={value => {
              const tiers = { ...answers[key] };
              if (value === "pending") delete tiers[id]; else tiers[id] = value === "true";
              setAnswers({ ...answers, [key]: tiers });
            }}>
              <MashSelect.Item value="pending">待确认</MashSelect.Item>
              <MashSelect.Item value="false">普通</MashSelect.Item>
              <MashSelect.Item value="true">满破</MashSelect.Item>
            </MashSelect>
          </label>;
        }))}
        {preview.blockers.map((s) => <Callout.Root key={s} size="1" color="amber"><Callout.Text>{s}</Callout.Text></Callout.Root>)}
      </>}
      {notice && <Flex align="center" wrap="wrap" role="status" gap="3">
        <Text size="2" color="gray">{notice.message}</Text>
        {undoId != null && <Button size="2" variant="ghost" disabled={busy}
          onClick={() => void setExcluded(undoId, false).catch(e => setSaveError(String(e)))}>撤销</Button>}
      </Flex>}
      </div>
      <footer className="bond-footer">
        {(error || preview) && <Button variant="ghost" size="2" disabled={busy} onClick={recalculate}><ReloadIcon />重新计算</Button>}
        <Dialog.Actions ml="auto">
          <Button variant="soft" color="gray" disabled={applying || saving} onClick={close}>取消</Button>
          <Button disabled={!preview?.previewId || busy} onClick={() => void apply()}>{applying ? "应用中…" : "应用补全"}</Button>
        </Dialog.Actions>
      </footer>
    </Dialog.Content>
  </Dialog.Root>;
}
