import { useEffect, useState } from "react";
import { Badge, Button, Callout, Dialog, Flex, Spinner, Text } from "@radix-ui/themes";
import { BattleActorIcon } from "../../components/common/BattleActorIcon";
import { invoke } from "../../tauri";
import type { AutofillPreview } from "../../types/bondAutofill";
import type { AutofillSource } from "../../types/packetCapture";
import type { Project } from "../../types/project";
import type { CraftEssence } from "../../types/craftEssence";
import type { Servant } from "../../types/servant";
import { SERVER_LABELS, type Server } from "../../types/server";
import { useServantFaceImages } from "../team/useServantFaceImages";
import "./bondAutofill.css";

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
const initialAnswers = () => ({ forms: {} as Record<number, string>, tiers: {} as Record<string, boolean> });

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
  function supportEquipment(slotId: string) {
    const slot = project.slots.find((s) => s.id === slotId);
    const groups = project.supportGrandMode
      ? project.supportGrandCraftEssenceIdLists ?? project.supportGrandCraftEssenceIds?.map((id) => id == null ? [] : [id]) ?? []
      : [slot?.craftEssenceIds ?? (slot?.craftEssenceId == null ? [] : [slot.craftEssenceId])];
    return groups.filter((ids) => ids.length).map((ids) => ids.map(ceName).join(" 或 ")).join(" / ") || "未指定礼装";
  }
  const members = preview?.slots.map((slot) => lookup(slot.servantId, slot.variant)) ?? [];
  const faces = useServantFaceImages(members);
  const busy = loadingSources || computing || applying;

  return <Dialog.Root open onOpenChange={(open) => { if (!open && !applying) close(); }}>
    <Dialog.Content maxWidth="740px">
      <Dialog.Title>自动补全</Dialog.Title>
      <Dialog.Description size="2" color="gray" mb="3">为「{project.name}」的空位选择从者和礼装，优先提高全队牵绊收益。</Dialog.Description>
      {!!sources.length && <label className="bond-field">登录抓包
        <select value={capture} disabled={applying} onChange={(e) => selectRecord(e.target.value)}>
          {sources.map((r) => <option key={r.id} value={r.id}>{SERVER_LABELS[r.server]} · {new Date(r.capturedAt).toLocaleString("zh-CN", { hour12: false })}</option>)}
        </select>
      </label>}
      {(loadingSources || computing) && <Flex align="center" gap="2" my="3" role="status"><Spinner size="1" />{loadingSources ? "正在读取抓包列表…" : "正在计算补全方案…"}</Flex>}
      {!loadingSources && !sources.length && !error && <Flex align="start" direction="column" gap="2">
        <Text>当前账号没有可用的{SERVER_LABELS[server]}登录抓包。</Text>
        <Button variant="soft" onClick={() => { close(); openCapture(); }}>前往数据抓包</Button>
      </Flex>}
      {error && <Callout.Root color="red" my="2"><Callout.Text role="alert">{error}</Callout.Text></Callout.Root>}
      {preview && <>
        <div className="bond-team" aria-label="补全预览">
          {preview.slots.map((slot, i) => <div key={slot.id} className="bond-slot">
            <Text size="1" color="gray">{slot.support ? "助战" : `第 ${i + 1} 位`}</Text>
            <BattleActorIcon kind="servant" size="button" label={name(members[i], slot.servantId)} isSupport={slot.support} src={faces[members[i]?.variantKey ?? ""]} />
            <Text size="2" weight="medium" color={slot.addedMember ? "teal" : undefined}>{name(members[i], slot.servantId)} {slot.addedMember && <Badge color="teal">新增</Badge>}</Text>
            <Text size="1" color={slot.addedCe ? "teal" : "gray"}>{slot.support ? supportEquipment(slot.id) : slot.ceId == null ? "未指定礼装" : ceName(slot.ceId)} {slot.mlb != null && (slot.mlb ? "满破" : "普通")}{slot.addedCe && <Badge color="teal">新增</Badge>}</Text>
          </div>)}
        </div>
        <Flex gap="4" wrap="wrap" my="3">
          <Text size="2">Cost <strong>{preview.beforeCost ?? "待定"} → {preview.afterCost ?? "待定"}</strong> / {preview.cap ?? "待定"}</Text>
          <Text size="2">已确认牵绊收益 <strong>{score(preview.before)} → {score(preview.after)}</strong> {preview.before > 0 && `（+${((preview.after / preview.before - 1) * 100).toLocaleString("zh-CN", { maximumFractionDigits: 2 })}%）`}</Text>
        </Flex>
        {preview.forms.map(({ member, options }) => <label key={member} className="bond-field">
          {name(lookup(member, null), member)}出战形态
          <select value={answers.forms[member] ?? ""} onChange={(e) => setAnswers({ ...answers, forms: { ...answers.forms, [member]: e.target.value } })}>
            <option value="">待确认</option>
            {options.map((o) => <option key={o.variant} value={o.variant}>{member === 1 ? ({ "1:1": "普通", "1:2": "奥特瑙斯", "1:3": "圣骑士" } as Record<string, string>)[o.variant] ?? o.variant : name(lookup(member, o.variant), member)} · Cost {o.cost}</option>)}
          </select>
        </label>)}
        {preview.tiers.map((id) => <label key={id} className="bond-field">第 {preview.slots.findIndex((s) => s.id === id) + 1} 位已有礼装档位
          <select value={String(answers.tiers[id] ?? "")} onChange={(e) => {
            const tiers = { ...answers.tiers };
            if (e.target.value === "") delete tiers[id]; else tiers[id] = e.target.value === "true";
            setAnswers({ ...answers, tiers });
          }}><option value="">待确认</option><option value="false">普通</option><option value="true">满破</option></select>
        </label>)}
        {preview.blockers.map((s) => <Text key={s} as="p" size="2" color="amber">{s}</Text>)}
        <details className="bond-details"><summary>收益明细{preview.warnings.length > 0 && ` · ${preview.warnings.length} 项提示`}</summary>
          <p>1 表示一名可涨绊从者的基础收益，仅计百分比加成及站位效果。</p>
          {preview.slots.map((s, i) => <p key={s.id}>{i + 1}. {name(members[i], s.servantId)} {score(s.before)} → {score(s.after)} {s.note ?? (s.support ? "助战自身不计收益" : "")}</p>)}
          {preview.warnings.map((w) => <p key={w}>{w}</p>)}
        </details>
      </>}
      <Flex justify="end" gap="2" mt="4" wrap="wrap">
        {(error || preview) && <Button variant="ghost" mr="auto" disabled={busy} onClick={() => { setPreview(null); retry((v) => v + 1); }}>重新计算</Button>}
        <Button variant="soft" color="gray" disabled={applying} onClick={close}>取消</Button>
        <Button disabled={!preview?.previewId || busy} onClick={() => void apply()}>{applying ? "应用中…" : "应用补全"}</Button>
      </Flex>
    </Dialog.Content>
  </Dialog.Root>;
}
