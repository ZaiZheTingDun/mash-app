import { useEffect, useRef, useState } from "react";
import { Button, Flex, Spinner, Text } from "@radix-ui/themes";
import { ReloadIcon } from "@radix-ui/react-icons";
import { Dialog } from "../../components/common/MashDialog";
import { invoke } from "../../tauri";
import type { PinnedSupport, SupportCapture } from "../../types/pinnedSupport";

interface PickerProps {
  projectId: string;
  opener: HTMLElement;
  replacing: boolean;
  onClose: () => void;
  onSelected: (value: PinnedSupport) => void;
}

export function PinnedSupportPicker({ projectId, opener, replacing, onClose, onSelected }: PickerProps) {
  const [attempt, setAttempt] = useState(0);
  const [capture, setCapture] = useState<SupportCapture | null>(null);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const request = useRef<string | null>(null);
  const submitting = useRef(false);

  useEffect(() => {
    const requestId = crypto.randomUUID();
    request.current = requestId;
    // In StrictMode an effect can be cleaned up before it has begun capturing.
    let started = false;
    void Promise.resolve().then(async () => {
      if (request.current !== requestId) return;
      started = true;
      try {
        const result = await invoke<SupportCapture>("capture_support_candidates", { projectId, requestId });
        if (request.current === requestId) setCapture(result);
      } catch (reason) {
        if (request.current === requestId) setError(String(reason));
      }
    });
    return () => {
      if (started && request.current === requestId) {
        void invoke("discard_support_capture", { projectId, requestId }).catch(console.warn);
      }
      request.current = null;
    };
  }, [attempt, projectId]);

  async function select(candidateId: string) {
    if (!capture || submitting.current) return;
    const requestId = request.current;
    submitting.current = true;
    setSaving(true);
    setError("");
    try {
      const selected = await invoke<PinnedSupport>("pin_support_candidate", {
        projectId, captureId: capture.captureId, candidateId,
      });
      if (request.current !== requestId) return;
      // A successful submission already consumed this batch in Rust.
      request.current = null;
      onSelected(selected);
    } catch (reason) {
      if (request.current !== requestId) return;
      submitting.current = false;
      setSaving(false);
      setError(`固定失败，${String(reason)}`);
    }
  }

  return (
    <Dialog.Root open onOpenChange={open => { if (!open && !submitting.current) onClose(); }}>
      <Dialog.Content className="support-capture-dialog" maxWidth="740px"
        onCloseAutoFocus={event => {
          if (opener.isConnected) {
            event.preventDefault();
            opener.focus({ preventScroll: true });
          }
        }}>
        <Dialog.Title>{replacing ? "重新选择助战" : "固定助战"}</Dialog.Title>
        <Dialog.Description size="2">点击一行即可固定。游戏列表有变化时，请重新截图。</Dialog.Description>
        {!capture && !error && <Flex role="status" my="4" align="center" gap="2"><Spinner />正在读取游戏画面…</Flex>}
        {capture && (capture.rows.length ? (
          <div className="support-capture-rows">
            {capture.rows.map(({ candidateId, masterName, servantName, previewPng, selectable }) => (
              <button type="button" className="support-capture-row" key={candidateId}
                disabled={!selectable || saving} onClick={() => void select(candidateId)}>
                <img src={`data:image/png;base64,${previewPng}`} alt="" draggable={false} />
                <span className="support-capture-names">
                  <span><small>御主</small>{masterName || "未识别"}</span>
                  <span><small>从者</small>{servantName || "未识别"}</span>
                </span>
                {!selectable && <span className="support-capture-hint">请将这一行完整滚入游戏画面后重新截图</span>}
              </button>
            ))}
          </div>
        ) : <Text as="p" role="status">未找到可见的助战，请打开游戏的助战选择页后重新截图。</Text>)}
        {error && <Text as="p" role="alert" color="red">{error}</Text>}
        <Dialog.Actions mt="3">
          {saving && <Text role="status" size="2">正在固定…</Text>}
          <Dialog.Close><Button variant="ghost" color="gray" disabled={saving}>取消</Button></Dialog.Close>
          <Button variant="soft" disabled={saving || (!capture && !error)} onClick={() => {
            setCapture(null);
            setError("");
            setAttempt(value => value + 1);
          }}><ReloadIcon />重新截图</Button>
        </Dialog.Actions>
      </Dialog.Content>
    </Dialog.Root>
  );
}
