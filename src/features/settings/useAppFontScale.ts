import { createContext, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke, listen, type UnlistenFn } from "../../tauri";
import { isAppFontScale, type AppFontScale } from "../../types/theme";

export const AppFontScaleContext = createContext<ReturnType<typeof useAppFontScale> | null>(null);

export function useAppFontScale(isDebugCanvas: boolean) {
  const [value, setValue] = useState<AppFontScale>();
  const [pending, setPending] = useState(true);
  const [error, setError] = useState<string>();
  const activeRequest = useRef<symbol | null>(null);

  const request = useCallback(async (next?: AppFontScale) => {
    const id = Symbol();
    activeRequest.current = id;
    setPending(true);
    setError(undefined);
    try {
      const saved = next === undefined
        ? await invoke<AppFontScale>("get_app_font_scale")
        : await invoke<AppFontScale>("set_app_font_scale", { value: next });
      if (!isAppFontScale(saved)) throw new Error("无效的字号");
      if (id === activeRequest.current) setValue(saved);
    } catch (reason) {
      if (id !== activeRequest.current) return;
      console.error("Failed to load or save app font scale", reason);
      setError(next === undefined ? "字号读取失败，请重试。" : "字号保存失败，请重新选择。");
    } finally {
      if (id === activeRequest.current) setPending(false);
    }
  }, []);

  useEffect(() => {
    let active = true;
    let unlisten: UnlistenFn | undefined;
    async function initialize() {
      if (isDebugCanvas) {
        // Subscribe before reading so a change during startup wins over a stale snapshot.
        try {
          unlisten = await listen<AppFontScale>("app-font-scale-changed", ({ payload }) => {
            if (!active || !isAppFontScale(payload)) return;
            activeRequest.current = null;
            setValue(payload);
            setPending(false);
            setError(undefined);
          });
        } catch (reason) {
          console.error("Failed to listen for font scale changes", reason);
        }
      }
      if (!active) return unlisten?.();
      await request();
    }
    void initialize();
    return () => {
      active = false;
      activeRequest.current = null;
      unlisten?.();
    };
  }, [isDebugCanvas, request]);

  useLayoutEffect(() => {
    if (value === undefined) return;
    // Radix portals sit outside the window shell, so scale the document tokens once.
    const style = document.documentElement.style;
    style.setProperty("--mash-font-scale", String(value / 100));
    return () => { style.removeProperty("--mash-font-scale"); };
  }, [value]);

  return { value, pending, error, request };
}
