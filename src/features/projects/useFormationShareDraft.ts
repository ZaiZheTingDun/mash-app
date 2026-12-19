import { useCallback, useEffect, useRef, useState } from "react";
import type { FormationSharePreview } from "../../types/formationShare";
import type { GrandClass } from "../../types/project";
import { formationShareApi } from "./formationShareApi";

function discard(token: string | null) {
  if (token) void formationShareApi.discard(token).catch(console.error);
}

/** A preview token belongs to exactly one revision of the input draft. */
export function useFormationShareDraft(onPreview: (preview: FormationSharePreview) => void) {
  const [attempt, setAttempt] = useState(0);
  const [text, setText] = useState("");
  const [preview, setPreview] = useState<FormationSharePreview | null>(null);
  const [busy, setBusy] = useState<"preview" | "import" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [supportSlot, setSupportSlot] = useState<number>();
  const [newWaves, setNewWaves] = useState<boolean[]>([]);
  const [lineupOnly, setLineupOnly] = useState(false);
  const revision = useRef(0);
  const token = useRef<string | null>(null);
  const importing = useRef(false);

  const updateText = useCallback((value: string, slot?: number) => {
    setSupportSlot(slot);
    if (slot === undefined) {
      setLineupOnly(false);
      setNewWaves([]);
    }
    revision.current += 1;
    discard(token.current);
    token.current = null;
    setPreview(null);
    setError(null);
    setText(value);
    setBusy(value.trim() ? "preview" : null);
  }, []);

  useEffect(() => {
    if (!text.trim()) return;
    const current = revision.current;
    const timer = window.setTimeout(() => {
      void formationShareApi.preview(text, supportSlot).then((result) => {
        if (current !== revision.current) {
          discard(result.token);
          return;
        }
        token.current = result.token;
        const turns = result.chaldea?.turns;
        if (turns) setNewWaves(old => old.length === turns.length ? old : turns.map(() => true));
        setPreview(result);
        onPreview(result);
        setBusy(null);
      }).catch((error) => {
        if (current === revision.current) {
          setError(String(error));
          setBusy(null);
        }
      });
    }, /^\d+$/.test(text.trim()) ? 750 : 300);
    return () => window.clearTimeout(timer);
  }, [text, attempt, onPreview, supportSlot]);

  useEffect(() => () => {
    revision.current += 1;
    discard(token.current);
  }, []);

  const importProject = async (name: string, groupId: string | null, grandClass?: GrandClass) => {
    if (!preview || preview.token !== token.current || !name.trim() || importing.current || busy !== null) return null;
    importing.current = true;
    setBusy("import");
    setError(null);
    try {
      const project = await formationShareApi.import(preview.token, name, groupId,
        preview.chaldea ? { newWaves: lineupOnly ? [] : grandClass ? undefined : newWaves, grandClass } : undefined);
      token.current = null;
      return project;
    } catch (error) {
      setError(String(error));
      return null;
    } finally {
      importing.current = false;
      setBusy(null);
    }
  };

  const retry = () => {
    updateText(text, supportSlot);
    setAttempt((value) => value + 1);
  };

  return {
    text, preview, busy, error, updateText, importProject, retry,
    chaldeaDraft: {
      newWaves, setNewWaves, lineupOnly, setLineupOnly,
      changeSupport: (slot: number) => updateText(text, slot),
    },
  };
}
