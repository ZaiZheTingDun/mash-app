import {
  convertFileSrc as tauriConvertFileSrc,
  invoke as tauriInvoke,
} from "@tauri-apps/api/core";
import {
  emit as tauriEmit,
  emitTo as tauriEmitTo,
  listen as tauriListen,
  type Event,
  type UnlistenFn,
} from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { invokeDevMock } from "./devMock";
import { openUrl as tauriOpenUrl } from "@tauri-apps/plugin-opener";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

type InvokeArgs = Record<string, unknown>;

function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && window.__TAURI_INTERNALS__ != null;
}

function shouldUseDevMock(): boolean {
  return import.meta.env.DEV && import.meta.env.MODE !== "test" && !hasTauriRuntime();
}

export function invoke<T = unknown>(cmd: string, args?: InvokeArgs): Promise<T> {
  if (shouldUseDevMock()) {
    return invokeDevMock<T>(cmd, args).then(result => {
      if (cmd === "set_device_backend" || cmd === "set_mumu_window_fallback") {
        window.dispatchEvent(new CustomEvent("device-connection-changed", { detail: result }));
      }
      return result;
    });
  }
  if (args === undefined) {
    return tauriInvoke<T>(cmd);
  }
  return tauriInvoke<T>(cmd, args);
}

export function convertFileSrc(filePath: string, protocol?: string): string {
  if (shouldUseDevMock()) {
    return filePath;
  }
  return tauriConvertFileSrc(filePath, protocol);
}

export function openExternalUrl(url: string): Promise<void> {
  if (shouldUseDevMock()) {
    window.open(url, "_blank", "noopener,noreferrer");
    return Promise.resolve();
  }
  return tauriOpenUrl(url);
}

export async function copyTextToClipboard(text: string): Promise<void> {
  if (shouldUseDevMock()) return navigator.clipboard.writeText(text);
  return tauriInvoke<void>("plugin:clipboard-manager|write_text", { text });
}

export function listen<T>(
  event: string,
  handler: (event: Event<T>) => void,
): Promise<UnlistenFn> {
  if (shouldUseDevMock()) {
    if (!["device-connection-changed", "battle-run-started", "battle-run-progress", "automation-status"].includes(event)) {
      return Promise.resolve(() => {});
    }
    const receive = (message: CustomEvent<T>) => handler({ event, id: 0, payload: message.detail });
    window.addEventListener(event, receive as EventListener);
    return Promise.resolve(() => window.removeEventListener(event, receive as EventListener));
  }
  return hasTauriRuntime()
    ? tauriListen<T>(event, handler, { target: currentWindowLabel() })
    : tauriListen<T>(event, handler);
}

export function listenWindowResize(handler: () => void): Promise<UnlistenFn> {
  return hasTauriRuntime()
    ? getCurrentWebviewWindow().onResized(handler)
    : Promise.resolve(() => {});
}

export function emit<T>(event: string, payload?: T): Promise<void> {
  if (shouldUseDevMock()) {
    void event;
    void payload;
    return Promise.resolve();
  }
  return hasTauriRuntime()
    ? tauriEmitTo(currentWindowLabel(), event, payload)
    : tauriEmit(event, payload);
}

export function currentWindowLabel(): string {
  return hasTauriRuntime() ? getCurrentWebviewWindow().label : "main";
}

export function emitToWindow<T>(label: string, event: string, payload: T): Promise<void> {
  return hasTauriRuntime() ? tauriEmitTo(label, event, payload) : emit(event, payload);
}

export type { Event, UnlistenFn };
