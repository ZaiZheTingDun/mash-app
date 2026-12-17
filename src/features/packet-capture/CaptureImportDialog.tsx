import { MashSelect } from "../../components/common/MashSelect";
import { Dialog } from "../../components/common/MashDialog";
import { ClipboardCopyIcon, FileIcon, UploadIcon } from "@radix-ui/react-icons";
import { Button, Callout, Flex, Text } from "@radix-ui/themes";
import { useCallback, useEffect, useRef, useState } from "react";
import type { CaptureImportPreview, CaptureImportResult, CaptureImportSource } from "../../types/packetCapture";
import { SERVER_LABELS, type Server } from "../../types/server";
import { CaptureInventory } from "./CaptureInventory";
import { beginPacketCaptureImport, cancelPacketCaptureImport, confirmPacketCaptureImport, previewPacketCaptureImport } from "./packetCaptureApi";

function forgetPreview(id: string) {
  void cancelPacketCaptureImport(id).catch(() => undefined);
}

export function CaptureImportDialog({ disabled, onImported }: {
  disabled: boolean;
  onImported: (result: CaptureImportResult) => void;
}) {
  const [open, setOpen] = useState(false);
  const [preview, setPreview] = useState<CaptureImportPreview | null>(null);
  const [server, setServer] = useState<Server | null>(null);
  const [pending, setPending] = useState<"read" | "save" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const previewId = useRef<string | null>(null);
  const mounted = useRef(false);
  const readGeneration = useRef(0);
  const releasePreview = useCallback(() => {
    readGeneration.current++;
    if (previewId.current) forgetPreview(previewId.current);
    previewId.current = null;
  }, []);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      releasePreview();
    };
  }, [releasePreview]);

  const reset = () => {
    releasePreview();
    setPreview(null);
    setServer(null);
    setError(null);
    setPending(null);
  };

  const read = async (source: CaptureImportSource) => {
    const generation = ++readGeneration.current;
    const isCurrent = () => mounted.current && generation === readGeneration.current;
    setPending("read");
    setError(null);
    try {
      const id = await beginPacketCaptureImport();
      if (!isCurrent()) { forgetPreview(id); return; }
      previewId.current = id;
      const result = await previewPacketCaptureImport(source, id);
      if (!isCurrent()) return;
      if (result === null) previewId.current = null;
      setPreview(result);
    } catch (error) {
      if (isCurrent()) setError(String(error));
    } finally {
      if (isCurrent()) setPending(null);
    }
  };

  const confirm = async () => {
    if (!preview) return;
    setPending("save");
    setError(null);
    try {
      const result = await confirmPacketCaptureImport(preview.id, server);
      if (!mounted.current) return;
      previewId.current = null;
      onImported(result);
      reset();
      setOpen(false);
    } catch (error) {
      if (mounted.current) setError(String(error));
    } finally {
      if (mounted.current) setPending(null);
    }
  };

  return <Dialog.Root open={open} onOpenChange={next => {
    if (pending === "save") return;
    if (!next) reset();
    setOpen(next);
  }}>
    <Dialog.Trigger><Button variant="ghost" size="1" disabled={disabled}><UploadIcon />导入</Button></Dialog.Trigger>
    <Dialog.Content maxWidth={preview ? "520px" : "370px"} aria-busy={pending !== null} aria-describedby={undefined}>
      <Dialog.Title>{preview ? "导入预览" : "手动导入"}</Dialog.Title>
      {!preview ? <Flex className="capture-import-sources" direction="column" gap="2">
        <Button variant="soft" color="gray" disabled={pending !== null} onClick={() => void read("clipboard")}><ClipboardCopyIcon />从剪贴板导入</Button>
        <Button variant="soft" color="gray" disabled={pending !== null} onClick={() => void read("file")}><FileIcon />从文件导入</Button>
      </Flex> : <Flex className="capture-import-preview" direction="column" gap="3">
        <Flex justify="between" gap="3" align="center" wrap="wrap">
          <Text size="2">账号配置 · {preview.profileName}</Text>
          {preview.server ? <Text size="2">服区 · {SERVER_LABELS[preview.server]}</Text> : <MashSelect label="选择服区" placeholder="选择服区" value={server ?? ""} onValueChange={value => setServer(value === "CN" ? "CN" : "JP")} disabled={pending !== null}>
            <MashSelect.Item value="CN">国服</MashSelect.Item><MashSelect.Item value="JP">日服</MashSelect.Item>
          </MashSelect>}
        </Flex>
        <Text size="2" color="gray">{preview.loginAt === null ? "保存后显示导入时间" : `登录时间 · ${new Date(preview.loginAt).toLocaleString("zh-CN", { hour12: false })}`}</Text>
        {preview.items.length ? <CaptureInventory items={preview.items} /> : <Text size="2" color="gray">暂无可预览的常用物品</Text>}
      </Flex>}
      {pending === "read" && <Text as="p" size="2" color="gray" mt="3" role="status">正在读取登录响应…</Text>}
      {error && <Callout.Root role="alert" color="red" size="1" mt="3"><Callout.Text>{error}</Callout.Text></Callout.Root>}
      <Dialog.Actions mt="4">
        <Dialog.Close><Button variant="soft" color="gray" disabled={pending === "save"}>取消</Button></Dialog.Close>
        {preview && <Button disabled={pending !== null || (!preview.server && !server)} onClick={() => void confirm()}>{pending === "save" ? "正在导入…" : "确认"}</Button>}
      </Dialog.Actions>
    </Dialog.Content>
  </Dialog.Root>;
}
