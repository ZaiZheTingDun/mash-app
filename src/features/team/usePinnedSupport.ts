import { useEffect, useRef, useState } from "react";
import { invoke } from "../../tauri";
import type { PinnedSupport } from "../../types/pinnedSupport";
import type { Project } from "../../types/project";

interface ConfirmedPin {
  projectId: string;
  target: PinnedSupport | null;
}

// These are snapshots of the active project's Rust state, never project edits.
// A slow initial read must not undo a subsequent pin or unpin.
export function usePinnedSupport(project: Project | null) {
  const projectId = project?.id;
  const configuredId = project?.supportServantId;
  const configuredVariant = project?.supportServantVariantKey;
  const [confirmed, setConfirmed] = useState<ConfirmedPin | null>(null);
  const [failure, setFailure] = useState<{ projectId: string; message: string } | null>(null);
  const [picker, setPicker] = useState<{ projectId: string; opener: HTMLElement } | null>(null);
  const revision = useRef(0);

  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (!projectId) return;
    const id = ++revision.current;
    void invoke<PinnedSupport | null>("get_pinned_support", { projectId }).then(target => {
      if (revision.current !== id) return;
      setConfirmed({ projectId, target });
      setFailure(null);
    }).catch(error => {
      if (revision.current === id) setFailure({ projectId, message: `读取固定助战失败，${String(error)}` });
    });
    return () => { revision.current += 1; };
  }, [projectId, configuredId, configuredVariant, attempt]);

  if (!projectId) return null;
  // Only an explicit null from Rust (or a successful unpin) exposes the
  // ordinary filters. An initial read that is pending or failed is unknown.
  const target = confirmed?.projectId === projectId ? confirmed.target : undefined;
  return {
    projectId,
    target,
    error: failure?.projectId === projectId ? failure.message : null,
    retry: () => setAttempt(n => n + 1),
    opener: picker?.projectId === projectId ? picker.opener : null,
    open: (opener: HTMLElement) => setPicker({ projectId, opener }),
    close: () => setPicker(null),
    selected(value: PinnedSupport) {
      revision.current += 1;
      setConfirmed({ projectId, target: value });
      setFailure(null);
      setPicker(null);
    },
    async unpin() {
      const id = ++revision.current;
      try {
        await invoke("unpin_support", { projectId });
        if (revision.current !== id) return;
        setConfirmed({ projectId, target: null });
        setFailure(null);
      } catch (error) {
        if (revision.current === id) setFailure({ projectId, message: `解除固定失败，${String(error)}` });
      }
    },
  };
}
