import { Callout, Button, Flex, IconButton, Link, Skeleton } from "@radix-ui/themes";
import { CopyIcon, DownloadIcon, TrashIcon } from "@radix-ui/react-icons";
import { Fragment, useEffect, useState, type ReactNode } from "react";
import { PageHeader } from "../../components/common/PageHeader";
import { SectionHeading } from "../../components/common/SectionHeading";
import { TaskActionButton } from "../../components/common/TaskActionButton";
import { TaskSecondaryActionButton } from "../../components/common/TaskSecondaryActionButton";
import { FooterNote } from "../../components/common/FooterNote";
import type { CaptureHistoryEntry } from "../../types/packetCapture";
import { SERVER_LABELS, type Server } from "../../types/server";
import { CaptureAuthorization } from "./CaptureAuthorization";
import { CaptureClientPicker } from "./CaptureClientPicker";
import { CaptureImportDialog } from "./CaptureImportDialog";
import { CaptureInventory, CaptureInventorySkeleton } from "./CaptureInventory";
import { usePacketCapture } from "./usePacketCapture";
import { copyTextToClipboard, openExternalUrl } from "../../tauri";

function dateLabel(timestamp: number) {
  return new Date(timestamp).toLocaleDateString("sv-SE").replace(/-/g, ".");
}
function timeLabel(timestamp: number) {
  return new Date(timestamp).toLocaleTimeString("zh-CN", { hour12: false });
}

const API_SERVICE_GUIDE = "https://docs.mash.xiaotongx.com/guides/package-capture/#api-%E6%9C%8D%E5%8A%A1";
const INSTALL_GUIDE = "https://docs.mash.xiaotongx.com/guides/package-capture/#%E5%BF%85%E8%A6%81%E6%9D%A1%E4%BB%B6";

function GuideCopyPrompt({ url }: { url: string }) {
  const [result, setResult] = useState<"copied" | "failed" | null>(null);
  const copy = async () => {
    try {
      await copyTextToClipboard(url);
      setResult("copied");
    } catch {
      setResult("failed");
    }
  };
  return <span role="alert">
    {result === "failed" ? "复制失败，请再次点击" : "无法打开浏览器，请点击"}
    <Link asChild underline="always"><button type="button" onClick={copy}>复制链接</button></Link>
    {result === "copied" && "（已复制）"}
  </span>;
}

function CaptureStatusMessage({ message, manualEntry }: { message: string; manualEntry?: ReactNode }) {
  const [failedGuide, setFailedGuide] = useState<{ message: string; url: string } | null>(null);
  const guideLink = (label: string, url: string) =>
    <a href={url} target="_blank" rel="noopener noreferrer" onClick={event => {
      // Avoid a second open from the opener plugin's document-level anchor listener.
      event.preventDefault();
      setFailedGuide(null);
      void openExternalUrl(url).catch(() => setFailedGuide({ message, url }));
    }}>{label}</a>;
  const parts = message.split(/(请先安装 Reqable|开启 API 服务|创建 API key|复制生成的 API key|手动输入(?: Reqable API key| API key)?)/g);
  return <>
    {parts.map((part, index) => {
      if (part === "请先安装 Reqable") return <Fragment key={index}>请先{guideLink("安装 Reqable", INSTALL_GUIDE)}</Fragment>;
      if (part.startsWith("手动输入") && manualEntry) return <Fragment key={index}>{manualEntry}</Fragment>;
      if (part === "开启 API 服务" || part === "创建 API key" || part === "复制生成的 API key") {
        return <Fragment key={index}>{guideLink(part, API_SERVICE_GUIDE)}</Fragment>;
      }
      return part;
    })}
    {manualEntry && !message.includes("手动输入") && <> {manualEntry}</>}
    {failedGuide?.message === message && <> <GuideCopyPrompt url={failedGuide.url} /></>}
  </>;
}

function CaptureEmpty({ title, detail, loading = false }: { title: string; detail?: string; loading?: boolean }) {
  return <div className={`capture-empty${loading ? " is-loading" : ""}`}>
    <span className="capture-empty-diamonds" aria-hidden="true"><i /><i /></span>
    <span>{title}</span>{detail && <small>{detail}</small>}
  </div>;
}

export function PacketCapturePage({ server, onBack, onNavigationLockChange }: { server?: Server | null; onBack: () => void; onNavigationLockChange?: (locked: boolean) => void }) {
  const captureSupported = server !== "TW";
  const capture = usePacketCapture(captureSupported);
  const [authorizationDialogId, setAuthorizationDialogId] = useState<string | null>(null);
  useEffect(() => {
    onNavigationLockChange?.(capture.navigationLocked);
  }, [capture.navigationLocked, onNavigationLockChange]);
  useEffect(() => () => onNavigationLockChange?.(false), [onNavigationLockChange]);
  const authorization = capture.authorization;
  const history = capture.history;
  const selected = capture.selected;
  const selectedEntry = history?.records.find(entry => entry.id === capture.selectedId);
  const response = selected?.response;
  const loading = capture.initialLoading || capture.recordLoading;
  // Date grouping is presentation only; ordering and selection come from Rust.
  const groups = new Map<string, CaptureHistoryEntry[]>();
  for (const entry of history?.records ?? []) {
    const day = dateLabel(entry.capturedAt);
    groups.set(day, [...groups.get(day) ?? [], entry]);
  }
  return <main className="main-content-inner workspace-page packet-capture-page" aria-label="抓包">
    <PageHeader title="数据抓包" english="PACKET CAPTURE" onBack={onBack} backDisabled={capture.navigationLocked}>{captureSupported && <CaptureClientPicker capture={capture} />}</PageHeader>
    <div className="capture-body">
      <aside className="capture-history" aria-label="抓包历史记录">
        <header className="capture-history-header">
          <div><small>HISTORY</small><h2>历史记录</h2></div>
          <Flex className="capture-history-actions" gap="2" align="end">
            <CaptureImportDialog disabled={capture.busy} onImported={capture.acceptImport} />
            <Button variant="ghost" color="gray" size="1" disabled={capture.busy || !history?.records.length} onClick={() => void capture.remove(null)}><TrashIcon />清空</Button>
          </Flex>
        </header>
        <div className="capture-history-scroll">
          {capture.initialLoading && <div className="capture-history-skeleton" role="status" aria-label="正在加载抓包历史">
            <Skeleton width="90px" height="12px" />
            {Array.from({ length: 4 }, (_, index) => <Skeleton key={index} width="100%" height="40px" />)}
          </div>}
          {Array.from(groups, ([day, entries]) => <section className="capture-history-day" key={day} aria-label={day}>
            <h3>{day}</h3>
            {entries.map(entry => <div className={`capture-history-row${capture.selectedId === entry.id ? " is-selected" : ""}`} key={entry.id}>
              <button type="button" className="capture-history-select" disabled={capture.busy} aria-pressed={capture.selectedId === entry.id} aria-label={`查看 ${day} ${timeLabel(entry.capturedAt)}`} onClick={() => void capture.select(entry.id)}>
                <i className="capture-diamond" aria-hidden="true" /><time dateTime={new Date(entry.capturedAt).toISOString()}>{timeLabel(entry.capturedAt)}</time>
                {history?.records[0]?.id === entry.id && <small>最新</small>}
              </button>
              <IconButton variant="ghost" color="gray" size="1" aria-label={`删除 ${day} ${timeLabel(entry.capturedAt)}`} disabled={capture.busy} onClick={() => void capture.remove(entry.id)}><TrashIcon /></IconButton>
            </div>)}
          </section>)}
          {!capture.initialLoading && !history?.records.length && <CaptureEmpty title="暂无历史记录" detail="可手动导入，完成抓包后也会自动保存" />}
        </div>
      </aside>
      <div className="capture-detail">
        <section aria-label="抓包结果" aria-busy={loading}>
          <header className="capture-section-header">
            <SectionHeading rail stacked english="RESPONSE">抓包结果</SectionHeading>
            {selectedEntry && <time dateTime={new Date(selectedEntry.capturedAt).toISOString()}>
              {selectedEntry.imported && (selectedEntry.imported.loginAt === null ? "导入时间 · " : "登录时间 · ")}
              {dateLabel(selectedEntry.capturedAt)} {timeLabel(selectedEntry.capturedAt)}
            </time>}
          </header>
          <div className="capture-response-row">
            {loading ? <Skeleton className="capture-response-skeleton" height="14px" /> : <input aria-label="抓包原始响应" readOnly value={response?.body ?? ""} placeholder={capture.capturing ? "正在等待游戏响应…" : "等待抓包结果…"} />}
            <Button variant="ghost" className="capture-copy" size="2" aria-label="复制抓包结果" disabled={capture.busy || loading || !response} onClick={() => void capture.copy()}><CopyIcon />{capture.copied ? "已复制" : "复制"}</Button>
            <Button variant="ghost" className="capture-copy" size="2" aria-label="导出抓包结果" disabled={capture.busy || loading || !response} onClick={() => void capture.exportResponse()}><DownloadIcon />{capture.operation === "export" ? "导出中…" : capture.exported ? "已导出" : "导出"}</Button>
          </div>
        </section>
        <section className="capture-preview" aria-label="数据预览" aria-busy={loading}>
          <header className="capture-section-header">
            <SectionHeading rail stacked english="INVENTORY">数据预览</SectionHeading><span>账户物品</span>
          </header>
          {loading ? <CaptureInventorySkeleton /> : capture.recordError ? <CaptureEmpty title="数据加载失败" detail="点击左侧记录重试" /> : response?.items.length ? <CaptureInventory items={response.items} /> : <CaptureEmpty
            loading={capture.capturing && !response}
            title={response ? "暂无可预览的常用物品" : capture.capturing ? "正在等待游戏数据" : "尚无账户物品"}
            detail={response ? undefined : capture.capturing ? "取得响应后，将自动保存并展示结果" : captureSupported ? "点击下方开始，抓包完成后在此预览" : undefined}
          />}
        </section>
      </div>
    </div>
    {authorization && <CaptureAuthorization key={authorization.requestId} prompt={authorization} submit={capture.submitApiKey}
      open={authorizationDialogId === authorization.requestId} onOpenChange={open => setAuthorizationDialogId(open ? authorization.requestId : null)} />}
    {!!capture.warnings?.length && <Callout.Root color="amber" size="1" aria-label="抓包提醒">
      <Callout.Text>{capture.warnings.map(warning => <span key={warning} style={{ display: "block" }}>{warning}</span>)}</Callout.Text>
    </Callout.Root>}
    <Flex className="page-footer capture-footer" gap="5">
      <FooterNote className="capture-status" role={capture.error ? "alert" : "status"}>
        {(capture.error || capture.message) && <CaptureStatusMessage message={capture.error || capture.message} manualEntry={authorization && <Link asChild>
          <button type="button" onClick={() => setAuthorizationDialogId(authorization.requestId)}>手动输入</button>
        </Link>} />}
        {!captureSupported && <>{(capture.error || capture.message) && " "}{SERVER_LABELS.TW}暂不支持抓包</>}
      </FooterNote>
      <TaskSecondaryActionButton
        label="环境配置"
        eyebrow="SETUP"
        title="设备需已安装 Reqable 并具备 root 权限；设备重启后需重新配置"
        disabled={!captureSupported || capture.busy || capture.canStop}
        onClick={() => void capture.setup()}
      />
      <TaskActionButton label={capture.canStop ? "停止" : "开始"} running={capture.canStop} disabled={capture.operation === "stop" || (!capture.canStop && (!captureSupported || capture.busy))} onClick={() => void (capture.canStop ? capture.stop() : capture.start())} />
    </Flex>
  </main>;
}
