import { useContext, useEffect, useMemo, useState } from "react";
import type { Servant } from "../../types/servant";
import { CatalogRevision } from "../catalogRevision";

export type SkillRequest = { servantId: number; variantKey: string };

/** A variant key can identify different skills after a server switch or asset update. */
export function useServantSkillData<T>(
  servants: (Servant | null)[],
  load: (request: SkillRequest) => Promise<T>,
): Record<string, T> {
  const revision = useContext(CatalogRevision);
  const [cache, setCache] = useState<{ revision: string; entries: Record<string, T> }>();
  const entries = useMemo(() => cache?.revision === revision ? cache.entries : {}, [cache, revision]);
  const requestKey = useMemo(() => {
    const requests = new Map<string, SkillRequest>();
    for (const servant of servants) {
      if (!servant) continue;
      const { id, variantKey } = servant;
      requests.set(variantKey, { servantId: id, variantKey });
    }
    return JSON.stringify([...requests.values()].sort((a, b) => a.variantKey.localeCompare(b.variantKey)));
  }, [servants]);

  useEffect(() => {
    const requests = JSON.parse(requestKey) as SkillRequest[];
    const missing = requests.filter(({ variantKey }) => !(variantKey in entries));
    if (!missing.length) return;
    let cancelled = false;
    void Promise.all(missing.map(async (request) => [request.variantKey, await load(request)] as const))
      .then((results) => {
        if (!cancelled) setCache({ revision, entries: { ...entries, ...Object.fromEntries(results) } });
      });
    return () => { cancelled = true; };
  }, [requestKey, revision, entries, load]);

  return entries;
}
