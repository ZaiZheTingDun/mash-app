import { useEffect, useMemo, useState } from "react";
import { invoke } from "../../tauri";
import type { Servant } from "../../types/servant";

// Keep the picker's original literal search available if the IPC request fails.
function matchesText(servant: Servant, text: string) {
  const names = [
    servant.name_cn, servant.name_cn_server, servant.nameTW, servant.name_jp,
    servant.name_en, servant.name_other, servant.noblePhantasmName,
    ...(servant.searchNames ?? []),
  ];
  return names.some(name => name?.toLowerCase().includes(text))
    || servant.overWriteServantNames?.some(alias =>
      [alias.nameCn, alias.nameJp, alias.nameTw].some(name => name?.toLowerCase().includes(text))
    );
}

interface SearchResponse {
  request: { query: string; revision: string };
  keys: string[] | null;
}

export function useServantSearch(open: boolean, search: string, candidates: Servant[], revision: string) {
  // A new identity also invalidates the first response when A -> B -> A
  // happens before B resolves, or when the picker reopens with the same text.
  const request = useMemo(() => open && search.trim() ? { query: search, revision } : null,
    [open, search, revision]);
  const [response, setResponse] = useState<SearchResponse | null>(null);

  useEffect(() => {
    if (!request) return;
    let active = true;
    invoke<string[]>("search_servants", { query: request.query })
      .then(keys => {
        if (active) setResponse({ request, keys });
      })
      .catch(() => {
        if (active) setResponse({ request, keys: null });
      });
    return () => { active = false; };
  }, [request]);

  const keys = response?.request === request ? response.keys : undefined;
  const results = useMemo(() => {
    if (!request) return candidates;
    if (keys === undefined) return [];
    if (keys === null) {
      const text = request.query.trim().toLowerCase();
      return candidates.filter(servant => matchesText(servant, text));
    }

    // Rust ranks the whole catalog. Intersect in that order with this slot's
    // current choices so a filter change doesn't need another IPC round trip.
    const available = new Map(candidates.map(servant => [servant.variantKey, servant]));
    const ordered: Servant[] = [];
    for (const key of keys) {
      const servant = available.get(key);
      if (servant) {
        ordered.push(servant);
        available.delete(key);
      }
    }
    return ordered;
  }, [candidates, request, keys]);

  return { results, loading: request !== null && keys === undefined, failed: keys === null };
}
