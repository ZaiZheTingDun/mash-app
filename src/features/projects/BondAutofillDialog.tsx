import { useEffect, useState } from "react";
import { Badge, Button, Callout, Dialog, Flex, Spinner, Text } from "@radix-ui/themes";
import { ReloadIcon } from "@radix-ui/react-icons";
import { BondFormationPreview } from "./BondFormationPreview";
import { invoke } from "../../tauri";
import type { AutofillPreview } from "../../types/bondAutofill";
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
  const [preview, setPreview] = useState<AutofillPreview | null>(null);
  const [loadingSources, setLoadingSources] = useState(true);
  const [computing, setComputing] = useState(false);
  const [applying, setApplying] = useState(false);
  const [error, setError] = useState("");
  const [revision, retry] = useState(0);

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
    if (!capture || loadingSources) return;
    let current = true;
    setComputing(true);
    setPreview(null);
    setError("");
    void Promise.resolve(beforeRead?.(project.id)).then(() => current
      ? invoke<AutofillPreview>("preview_team_autofill", { projectId: project.id, captureId: capture, confirmations: answers })
      : null).then((next) => { if (current) setPreview(next); })
      .catch((e) => { if (current) setError(String(e)); })
      .finally(() => { if (current) setComputing(false); });
    return () => { current = false; };
  }, [capture, answers, project.id, beforeRead, assetRevision, loadingSources, revision]);

  function selectRecord(id: string) {
    setPreview(null);
    setAnswers(initialAnswers());
    setCapture(id);
  }

  async function apply() {
    if (!preview?.previewId || applying) return;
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
    const groups = supportGrandGroups?.slice(0, 2)
      ?? [slot?.craftEssenceIds ?? (slot?.craftEssenceId == null ? [] : [slot.craftEssenceId])];
    const firstGroup = groups.findIndex((ids) => ids.length > 0);
    const mlb = project.supportGrandMode
      ? project.supportGrandCraftEssenceMlbRequired?.[firstGroup] ?? true
      : slot?.craftEssenceMlbRequired ?? true;
    return { ids: groups.flat(), mlb, label: groups.filter((ids) => ids.length).map((ids) => ids.map(ceName).join(" 或 ")).join(" / ") || "未指定礼装" };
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
  const busy = loadingSources || computing || applying;

  return <Dialog.Root open onOpenChange={(open) => { if (!open && !applying) close(); }}>
    <Dialog.Content className="bond-dialog" maxWidth="910px">
      <header className="bond-header">
        <Dialog.Title size="5" mb="0">自动补全</Dialog.Title>
        <Dialog.Description className="sr-only">{project.name}</Dialog.Description>
        {!!sources.length && <label className="bond-field bond-source">游戏数据
          <select value={capture} disabled={applying} onChange={(e) => selectRecord(e.target.value)}>
            {sources.map((r) => <option key={r.id} value={r.id}>{SERVER_LABELS[r.server]} · {new Date(r.capturedAt).toLocaleString("zh-CN", { hour12: false })}</option>)}
          </select>
        </label>}
      </header>
      <div className="bond-body">
      {(loadingSources || computing) && <Flex align="center" gap="2" my="3" role="status"><Spinner size="1" />{loadingSources ? "正在读取抓包列表…" : "正在计算补全方案…"}</Flex>}
      {!loadingSources && !sources.length && !error && <Flex align="start" direction="column" gap="2">
        <Text>当前账号没有可用的{SERVER_LABELS[server]}登录抓包。</Text>
        <Button variant="soft" onClick={() => { close(); openCapture(); }}>前往数据抓包</Button>
      </Flex>}
      {error && <Callout.Root color="red" my="2"><Callout.Text role="alert">{error}</Callout.Text></Callout.Root>}
      {preview && <>
        <BondFormationPreview key={assetRevision} slots={preview.slots} members={members} names={names} equipment={equipment} rewards={rewards} ceName={ceName}
          applying={applying} onConfirmMashPaladin={() => {
            setPreview(null);
            setAnswers((prev) => ({ ...prev, forms: { ...prev.forms, 1: "1:3" } }));
          }} />
        <dl className="bond-metrics">
          <div><dt>队伍 Cost</dt><dd><strong>{preview.beforeCost ?? "待定"} → {preview.afterCost ?? "待定"}</strong><small> / {preview.cap ?? "待定"}</small></dd></div>
          <div><dt>已确认牵绊收益</dt><dd><strong>{score(preview.before)} → {score(preview.after)}</strong>
            {preview.before > 0 && <Badge variant="soft">+{((preview.after / preview.before - 1) * 100).toLocaleString("zh-CN", { maximumFractionDigits: 2 })}%</Badge>}
          </dd></div>
        </dl>
        {preview.forms.map(({ member, options }) => <label key={member} className="bond-field">
          {name(lookup(member, null), member)}出战形态
          <select value={answers.forms[member] ?? ""} onChange={(e) => setAnswers({ ...answers, forms: { ...answers.forms, [member]: e.target.value } })}>
            <option value="">待确认</option>
            {options.map((o) => <option key={o.variant} value={o.variant}>{name(lookup(member, o.variant), member)} · Cost {o.cost}</option>)}
          </select>
        </label>)}
        {tierFields.flatMap(({ key, ids, name }) => ids.map((id) => <label key={`${key}:${id}`} className="bond-field">第 {preview.slots.findIndex((s) => s.id === id) + 1} 位{name}
          <select value={String(answers[key][id] ?? "")} onChange={(e) => {
            const tiers = { ...answers[key] };
            if (e.target.value === "") delete tiers[id]; else tiers[id] = e.target.value === "true";
            setAnswers({ ...answers, [key]: tiers });
          }}><option value="">待确认</option><option value="false">普通</option><option value="true">满破</option></select>
        </label>))}
        {preview.blockers.map((s) => <Callout.Root key={s} size="1" color="amber"><Callout.Text>{s}</Callout.Text></Callout.Root>)}
      </>}
      </div>
      <footer className="bond-footer">
        {(error || preview) && <Button variant="ghost" size="2" disabled={busy} onClick={() => { setPreview(null); retry((v) => v + 1); }}><ReloadIcon />重新计算</Button>}
        <Flex gap="2" ml="auto">
          <Button variant="soft" color="gray" disabled={applying} onClick={close}>取消</Button>
          <Button disabled={!preview?.previewId || busy} onClick={() => void apply()}>{applying ? "应用中…" : "应用补全"}</Button>
        </Flex>
      </footer>
    </Dialog.Content>
  </Dialog.Root>;
}
