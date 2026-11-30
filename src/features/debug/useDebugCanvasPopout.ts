import { useCallback, useEffect, useRef, useState } from "react";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { currentWindowLabel, emitToWindow, invoke, listen } from "../../tauri";
import type { DebugCanvasState } from "./DebugCanvas";
import {
  DEBUG_CANVAS_REQUEST_EVENT,
  DEBUG_CANVAS_STATE_EVENT,
} from "./DebugCanvasWindow";

type DebugLog = (message: string, level?: "info" | "warn" | "error") => void;

/**
 * Keeps the standalone debug canvas window in sync with DebugPage state.
 * The popout renders only the canvas route and asks the host page for a
 * state snapshot over Tauri events when it mounts.
 */
export function useDebugCanvasPopout(
  canvasState: DebugCanvasState,
  log: DebugLog
) {
  const accountWindow = currentWindowLabel();
  const canvasWindow = accountWindow === "main" ? "debug-canvas" : `debug-canvas-${accountWindow}`;
  const [popoutOpen, setPopoutOpen] = useState(false);
  const canvasStateRef = useRef(canvasState);

  useEffect(() => {
    canvasStateRef.current = canvasState;
    if (popoutOpen) {
      emitToWindow(canvasWindow, DEBUG_CANVAS_STATE_EVENT, canvasState).catch((err) => {
        console.warn("[DebugPage] emit canvas state failed", err);
      });
    }
  }, [canvasState, canvasWindow, popoutOpen]);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    listen(DEBUG_CANVAS_REQUEST_EVENT, () => {
      emitToWindow(canvasWindow, DEBUG_CANVAS_STATE_EVENT, canvasStateRef.current).catch(() => {});
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch((err) => {
        console.warn("[DebugPage] listen canvas request failed", err);
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, [canvasWindow]);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    (async () => {
      const win = await WebviewWindow.getByLabel(canvasWindow);
      if (!win) return;
      setPopoutOpen(true);
      unlisten = await win.once("tauri://destroyed", () => {
        setPopoutOpen(false);
      });
    })().catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  }, [canvasWindow]);

  const openPopout = useCallback(async () => {
    try {
      const existing = await WebviewWindow.getByLabel(canvasWindow);
      await invoke("open_debug_canvas");
      if (existing) {
        log("已聚焦弹出画面");
        return;
      }
      const win = await WebviewWindow.getByLabel(canvasWindow);
      if (!win) return;
      setPopoutOpen(true);
      await win.once("tauri://destroyed", () => {
        setPopoutOpen(false);
        log("弹出画面已关闭");
      });
      await emitToWindow(canvasWindow, DEBUG_CANVAS_STATE_EVENT, canvasStateRef.current);
      log("弹出画面已打开");
    } catch (err) {
      log(`弹出画面失败: ${err}`, "error");
    }
  }, [canvasWindow, log]);

  return { popoutOpen, openPopout };
}
