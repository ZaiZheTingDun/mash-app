import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "../../tauri";
import type { AutofillExclusion } from "../../types/bondAutofill";
import type { Server } from "../../types/server";

export function useAutofillExclusions(server: Server, assetRevision: number, revision: number) {
  const [entries, setEntries] = useState<AutofillExclusion[] | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const request = useRef(0);

  const reload = useCallback(async () => {
    const id = ++request.current;
    setLoading(true);
    setError("");
    try {
      const list = await invoke<AutofillExclusion[]>("list_team_autofill_exclusions", { server });
      if (request.current === id) setEntries(list);
    } catch (e) {
      if (request.current === id) setError(String(e));
    } finally {
      if (request.current === id) setLoading(false);
    }
  }, [server]);

  useEffect(() => {
    void reload();
    return () => { request.current += 1; };
  }, [reload, assetRevision, revision]);

  async function update(servantId: number, excluded: boolean) {
    const list = await invoke<AutofillExclusion[]>("set_team_autofill_excluded", { server, servantId, excluded });
    // A read started before this write may still return the old list.
    request.current++;
    setEntries(list);
    setLoading(false);
    setError("");
  }

  return { entries, error, loading, reload, update };
}
