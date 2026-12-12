import { createContext, useCallback, useEffect, useRef, useState } from "react";
import { invoke, listen } from "../../tauri";
import type { AssetBundleStatus } from "../../types/assets";
import type { RuntimeStatus } from "../../types/runtime";

type Installation = { runtimeStatus: RuntimeStatus; assetStatus: AssetBundleStatus };

export const ResourceStatusContext = createContext<ReturnType<typeof useResourceStatus> | null>(null);

/** One confirmed installation snapshot per window. A newer runtime read must
 * also deliver any catalog invalidation still waiting on an earlier read. */
export function useResourceStatus() {
  const [installation, setInstallation] = useState<Installation>();
  const [checking, setChecking] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [assetsRefreshKey, setAssetsRefreshKey] = useState(0);
  const request = useRef<symbol | null>(null);
  const catalogPending = useRef(false);

  const refresh = useCallback(async (assetsChanged = false) => {
    catalogPending.current ||= assetsChanged;
    const id = Symbol();
    request.current = id;
    setChecking(true);
    setError(null);
    try {
      const [runtimeStatus, assetStatus] = await Promise.all([
        invoke<RuntimeStatus>("get_runtime_status"),
        invoke<AssetBundleStatus>("get_asset_bundle_status"),
      ]);
      if (request.current !== id) return;
      setInstallation({ runtimeStatus, assetStatus });
      if (catalogPending.current) {
        catalogPending.current = false;
        setAssetsRefreshKey((key) => key + 1);
      }
    } catch (reason) {
      if (request.current === id) setError(String(reason));
    } finally {
      if (request.current === id) setChecking(false);
    }
  }, []);

  useEffect(() => {
    const catalogs = listen("catalogs-updated", () => void refresh(true));
    const runtime = listen("runtime-updated", () => void refresh());
    void refresh();
    return () => {
      request.current = null;
      void catalogs.then((stop) => stop());
      void runtime.then((stop) => stop());
    };
  }, [refresh]);

  return {
    runtimeStatus: installation?.runtimeStatus ?? null,
    assetStatus: installation?.assetStatus ?? null,
    checking, error, refresh, assetsRefreshKey,
    ready: Boolean(installation?.runtimeStatus.installed && installation.assetStatus.installed),
  };
}
