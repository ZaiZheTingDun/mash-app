import { useEffect, useState } from "react";
import { ExclamationTriangleIcon, ImageIcon } from "@radix-ui/react-icons";
import { Button, Flex, IconButton, Spinner, Text, Tooltip } from "@radix-ui/themes";
import { Dialog } from "../../components/common/MashDialog";
import { invoke } from "../../tauri";
import type { PinnedSupport } from "../../types/pinnedSupport";

export function PinnedSupportPortrait({ target, portraitSrc }: {
  target: PinnedSupport;
  portraitSrc: string | null | undefined;
}) {
  const [failedPortrait, setFailedPortrait] = useState<string | null>();
  if (target.servantId == null) {
    return (
      <Tooltip maxWidth="min(400px, 90vw)" content={target.warning}>
        <Flex as="span" role="note" tabIndex={0} direction="column" align="center" justify="center" gap="2"
          className="pinned-support-unknown">
          <ExclamationTriangleIcon width={24} height={24} aria-hidden />
          从者身份未确认
        </Flex>
      </Tooltip>
    );
  }
  return (
    <>
      <img
        className="servant-portrait-img pinned-support-art"
        src={portraitSrc && failedPortrait !== portraitSrc ? portraitSrc : `data:image/png;base64,${target.avatarPng}`}
        alt={target.servantName || "固定助战头像"}
        onError={() => setFailedPortrait(portraitSrc)}
        draggable={false}
      />
      {target.warning && (
        <Tooltip className="pinned-support-hint" content={target.warning}>
          <span role="note" tabIndex={0} className="pinned-support-warning" aria-label="固定助战配置提醒">
            <ExclamationTriangleIcon width={16} height={16} aria-hidden />
          </span>
        </Tooltip>
      )}
    </>
  );
}

// Mounted only while the dialog is open. This reads the selected row kept by
// Rust, even if the device has moved to another screen or disconnected.
function OriginalRow({ projectId }: { projectId: string }) {
  const [image, setImage] = useState("");
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let active = true;
    void invoke<string>("get_pinned_support_preview", { projectId }).then(png => {
      if (!active) return;
      if (png) setImage(png);
      else setError("未找到原始截图");
    }).catch(reason => {
      if (active) setError(String(reason));
    });
    return () => { active = false; };
  }, [projectId, attempt]);

  if (error) return (
    <Flex align="center" gap="2">
      <Text role="alert" color="red" size="2">{error}</Text>
      <Button size="1" variant="soft" onClick={() => {
        setError("");
        setImage("");
        setAttempt(n => n + 1);
      }}>重试</Button>
    </Flex>
  );
  return image
    ? <img className="pinned-support-preview" src={`data:image/png;base64,${image}`} alt="固定时选中的助战行"
        onError={() => setError("无法显示原始截图")} />
    : <Flex role="status" align="center" gap="2"><Spinner />正在读取原始截图…</Flex>;
}

export function PinnedSupportPreview({ projectId }: { projectId: string }) {
  return (
    <Dialog.Root>
      <Dialog.Trigger>
        <IconButton type="button" size="1" variant="ghost" aria-label="查看原始截图" title="查看原始截图"
          className="pinned-support-preview-button">
          <ImageIcon width={16} height={16} aria-hidden />
        </IconButton>
      </Dialog.Trigger>
      <Dialog.Content maxWidth="880px" aria-describedby={undefined}
        onPointerDown={event => event.stopPropagation()} onContextMenu={event => event.stopPropagation()}>
        <Dialog.Title>固定助战原始截图</Dialog.Title>
        <OriginalRow projectId={projectId} />
        <Dialog.Actions mt="3">
          <Dialog.Close><Button type="button">关闭</Button></Dialog.Close>
        </Dialog.Actions>
      </Dialog.Content>
    </Dialog.Root>
  );
}
