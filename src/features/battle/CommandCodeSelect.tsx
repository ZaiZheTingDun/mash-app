import { Dialog } from "../../components/common/MashDialog";
import { useContext, useEffect, useState } from "react";
import { Button, TextField, Tooltip } from "@radix-ui/themes";
import { Search } from "lucide-react";
import { convertFileSrc, invoke } from "../../tauri";
import type { CommandCodeCatalog, CommandCodeCatalogEntry } from "../debug/debugTypes";
import { CommandCodeCatalogRevision } from "./commandCodeCatalogRevision";

function CodeIcon({ entry, revision }: { entry?: CommandCodeCatalogEntry; revision: string }) {
  const iconUrl = entry?.iconPath ? convertFileSrc(entry.iconPath) : null;
  const src = iconUrl && revision && !iconUrl.startsWith("data:")
    ? iconUrl + "?v=" + encodeURIComponent(revision) : iconUrl;
  const [failed, setFailed] = useState<string>();
  return src && failed !== src
    ? <img className="command-code-icon" alt="" src={src} loading="lazy" onError={() => setFailed(src)} />
    : <svg className="command-code-seal" width="18" height="18" viewBox="0 0 24 24" fill="none"
        stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path d="M11 20H5.5A1.5 1.5 0 0 1 4 18.5v-15A1.5 1.5 0 0 1 5.5 2h10A1.5 1.5 0 0 1 17 3.5V8M7.5 6h5" />
        <path d="m16 10 5 5.5-5 5.5-5-5.5Z" />
        <path fill="currentColor" stroke="none" d="m16 13 1.9 2.5L16 18l-1.9-2.5Z" />
      </svg>;
}

export function CommandCodeSelect({ value, onChange, compact = false }: {
  value?: number | null;
  onChange: (id: number | null) => void;
  compact?: boolean;
}) {
  const revision = useContext(CommandCodeCatalogRevision);
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [result, setResult] = useState<{ revision: string; catalog: CommandCodeCatalog }>();
  const [retry, setRetry] = useState(0);
  const load = open || value != null;
  useEffect(() => {
    if (!load) return;
    let active = true;
    const update = (catalog: CommandCodeCatalog) => {
      if (active) setResult({ revision, catalog });
    };
    void invoke<CommandCodeCatalog>("get_command_codes")
      .then(catalog => update(catalog ?? { status: "ipcError" }))
      .catch(() => update({ status: "ipcError" }));
    return () => { active = false; };
  }, [revision, load, retry]);
  const catalog = result?.revision === revision ? result.catalog : undefined;
  const entries = catalog?.status === "ready" ? catalog.entries : [];
  const selected = entries.find(entry => entry.id === value);
  const label = selected?.name ?? (value != null ? `#${value}` : "选择纹章");
  const search = query.trim().normalize("NFKC").toLowerCase();
  const matches = entries.filter(entry =>
    entry.name.normalize("NFKC").toLowerCase().includes(search)
    || String(entry.collectionNo).padStart(3, "0").includes(search)
    || String(entry.id) === search
  );
  const choose = (id: number | null) => {
    onChange(id);
    setOpen(false);
  };
  const handleOpenChange = (next: boolean) => {
    if (next && catalog && catalog.status !== "ready") {
      setResult(undefined);
      setRetry(attempt => attempt + 1);
    }
    setOpen(next);
    setQuery("");
  };
  const trigger = (
    <Dialog.Trigger>
      <button type="button" className={`command-code-trigger${compact ? " compact" : ""}`}
        data-has-code={value != null || undefined}
        title={compact ? undefined : label} aria-label={value == null ? "选择纹章" : `更换纹章，${label}`}
        onFocus={event => {
          // Keep the dialog's restored focus without reopening the tooltip after a mouse click.
          if (compact && !event.currentTarget.matches(":focus-visible")) event.preventDefault();
        }}
        onPointerDown={event => event.stopPropagation()} onKeyDown={event => event.stopPropagation()}>
        <CodeIcon entry={selected} revision={revision} /><span>{compact && value == null ? "纹章" : label}</span>
      </button>
    </Dialog.Trigger>
  );
  return <Dialog.Root open={open} onOpenChange={handleOpenChange}>
    {compact ? <Tooltip content={label}>{trigger}</Tooltip> : trigger}
    <Dialog.Content maxWidth="580px" aria-describedby={undefined} onPointerDown={event => event.stopPropagation()}
      onEscapeKeyDown={event => { event.preventDefault(); event.stopPropagation(); setOpen(false); }}
      onKeyDown={event => {
        event.stopPropagation();
        // Focus can reach the search field before the tooltip and dialog finish switching layers.
        if (compact && event.key === "Escape" && !event.nativeEvent.isComposing) {
          event.preventDefault();
          setOpen(false);
        }
      }}>
      <Dialog.Title mb="4">选择纹章</Dialog.Title>
      <TextField.Root aria-label="搜索纹章" placeholder="按编号或名称搜索" value={query} onChange={event => setQuery(event.target.value)}>
        <TextField.Slot><Search size={16} strokeWidth={1.75} aria-hidden="true" /></TextField.Slot>
      </TextField.Root>
      <div className="command-code-results">
        {matches.map(entry => <button key={entry.id} type="button" aria-pressed={entry.id === value}
          className="command-code-option" onClick={() => choose(entry.id)}>
          <CodeIcon entry={entry} revision={revision} /><span><small>No.{entry.collectionNo}</small>{entry.name}</span>
        </button>)}
        {!matches.length && <p role="status">{!catalog ? "正在加载纹章…" : catalog.status !== "ready" ? "纹章目录不可用" : "没有匹配的纹章"}</p>}
      </div>
      <Dialog.Actions justify="between" mt="4">
        <Button type="button" variant="ghost" onClick={() => choose(null)}>不限纹章</Button>
        <Dialog.Close><Button type="button" variant="ghost" color="gray">关闭</Button></Dialog.Close>
      </Dialog.Actions>
    </Dialog.Content>
  </Dialog.Root>;
}
