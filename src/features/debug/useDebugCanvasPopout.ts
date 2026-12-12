import { useCallback, useEffect, useRef, useState } from "react";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { currentWindowLabel, emitToWindow, invoke, listen } from "../../tauri";
import type { DebugCanvasState } from "./DebugCanvas";
import { canvasLabel, DEBUG_CANVAS_REQUEST_EVENT, DEBUG_CANVAS_STATE_EVENT } from "./debugCanvasEvents";
import type { DebugLog } from "./debugTypes";

export function useDebugCanvasPopout(canvasState: DebugCanvasState, log: DebugLog) {
  const canvasWindow = canvasLabel(currentWindowLabel());
  const [popout, setPopout] = useState<WebviewWindow | null>(null);
  const canvasStateRef = useRef(canvasState);

  useEffect(() => {
    canvasStateRef.current = canvasState;
    if (popout) {
      void emitToWindow(canvasWindow, DEBUG_CANVAS_STATE_EVENT, canvasState).catch(console.warn);
    }
  }, [canvasState, canvasWindow, popout]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen(DEBUG_CANVAS_REQUEST_EVENT, () => {
      if (active) {
        void emitToWindow(canvasWindow, DEBUG_CANVAS_STATE_EVENT, canvasStateRef.current).catch(console.warn);
      }
    }).then((release) => {
      if (active) unlisten = release;
      else release();
    }).catch(console.warn);

    // Reattach if the user left the popout open while navigating elsewhere.
    void WebviewWindow.getByLabel(canvasWindow).then((existing) => {
      if (active && existing) setPopout(existing);
    }).catch(() => {});
    return () => {
      active = false;
      unlisten?.();
    };
  }, [canvasWindow]);

  useEffect(() => {
    if (!popout) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void popout.once("tauri://destroyed", () => {
      if (!active) return;
      setPopout(null);
      log("弹出画面已关闭");
    }).then((release) => {
      if (active) unlisten = release;
      else release();
    }).catch(console.warn);
    return () => {
      active = false;
      unlisten?.();
    };
  }, [popout, log]);

  const openPopout = useCallback(async () => {
    try {
      await invoke("open_debug_canvas");
      if (popout) {
        log("已聚焦弹出画面");
        return;
      }
      const win = await WebviewWindow.getByLabel(canvasWindow);
      if (!win) return;
      setPopout(win);
      log("弹出画面已打开");
    } catch (err) {
      log(`弹出画面失败: ${err}`, "error");
    }
  }, [canvasWindow, log, popout]);

  return { popoutOpen: popout != null, openPopout };
}
