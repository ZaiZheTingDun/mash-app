import { createContext, useCallback, useEffect, useRef, useState } from "react";
import { invoke, listen } from "../../tauri";
import type { AssetBundleStatus } from "../../types/assets";
import type { RuntimeStatus } from "../../types/runtime";

export const ResourceStatusContext = createContext<ReturnType<typeof useResourceStatus> | null>(null);

/** One status owner per window. Asset recovery must remain visible even if the
 * runtime check fails, and only the latest read of each resource can publish. */
export function useResourceStatus() {
  const [runtimeStatus, setRuntimeStatus] = useState<RuntimeStatus | null>(null);
  const [assetStatus, setAssetStatus] = useState<AssetBundleStatus | null>(null);
  const [runtimeError, setRuntimeError] = useState<string | null>(null);
  const [assetError, setAssetError] = useState<string | null>(null);
  const [checking, setChecking] = useState(true);
  const [assetsRefreshKey, setAssetsRefreshKey] = useState(0);
  const runtimeRequest = useRef<symbol | null>(null);
  const assetRequest = useRef<symbol | null>(null);
  const runtimeFailed = useRef(false);
  const catalogPending = useRef(false);
  const assetOperation = useRef(false);
  const [assetsBusy, setBusy] = useState(false);

  const setAssetsBusy = useCallback((busy: boolean) => {
    assetOperation.current = busy;
    setBusy(busy);
  }, []);

  const refreshAssets = useCallback(async () => {
    const id = Symbol();
    assetRequest.current = id;
    try {
      const assets = await invoke<AssetBundleStatus>("get_asset_bundle_status");
      if (assetRequest.current !== id) return;
      setAssetStatus(assets);
      setAssetError(null);
      if (catalogPending.current) {
        catalogPending.current = false;
        setAssetsRefreshKey((key) => key + 1);
      }
    } catch (reason) {
      if (assetRequest.current === id) setAssetError(String(reason));
    }
  }, []);

  const refresh = useCallback(async (assetsChanged = false) => {
    catalogPending.current ||= assetsChanged;
    const id = Symbol();
    runtimeRequest.current = id;
    setChecking(true);
    const [runtime] = await Promise.allSettled([
      invoke<RuntimeStatus>("get_runtime_status"),
      refreshAssets(),
    ]);
    if (runtimeRequest.current !== id) return;
    runtimeFailed.current = runtime.status === "rejected";
    if (runtime.status === "fulfilled") {
      setRuntimeStatus(runtime.value);
      setRuntimeError(null);
    } else {
      setRuntimeError(String(runtime.reason));
    }
    setChecking(false);
  }, [refreshAssets]);

  useEffect(() => {
    const catalogs = listen("catalogs-updated", () => {
      catalogPending.current = true;
      // The local operation reads its final state even after a failure or cancellation.
      if (assetOperation.current) return;
      if (runtimeFailed.current) void refreshAssets();
      else void refresh();
    });
    const runtime = listen("runtime-updated", () => void refresh());
    void refresh();
    return () => {
      runtimeRequest.current = null;
      assetRequest.current = null;
      void catalogs.then((stop) => stop());
      void runtime.then((stop) => stop());
    };
  }, [refresh, refreshAssets]);

  return {
    runtimeStatus, assetStatus, checking,
    error: assetError ?? runtimeError, refresh, refreshAssets, assetsRefreshKey,
    assetsBusy, setAssetsBusy,
    ready: Boolean(runtimeStatus?.installed && assetStatus?.installed),
  };
}
