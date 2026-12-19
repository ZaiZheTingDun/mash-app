import { useCallback, useEffect, useState } from "react";
import { invoke, listen } from "../../tauri";

export type Backend = "adb" | "mumu";
export interface DeviceConnection {
  backend: Backend;
  choices: Backend[];
  revision: number;
  installPath: string | null;
  vmIndex: number | null;
  mumuWindowFallback: boolean;
  capabilities: {
    manualConnect: boolean;
    resetConnection: boolean;
    touchSettings: boolean;
    resolution: boolean;
    installations: boolean;
    packetCapture: boolean;
    captureNotice: string | null;
  };
}

export function useDeviceConnection() {
  const [connection, setConnection] = useState<DeviceConnection | null>(null);
  const [error, setError] = useState<string | null>(null);
  const receive = useCallback((next: DeviceConnection) => {
    if (!next?.capabilities || !Number.isSafeInteger(next.revision)) {
      setError("无法读取设备连接设置");
      return;
    }
    setConnection(current => current && current.revision >= next.revision ? current : next);
    setError(null);
  }, []);

  useEffect(() => {
    let active = true;
    const unlisten = listen<DeviceConnection>("device-connection-changed", event => {
      if (active) receive(event.payload);
    });
    void unlisten.then(() => invoke<DeviceConnection>("get_device_connection"))
      .then(next => { if (active) receive(next); })
      .catch(cause => { if (active) setError(String(cause)); });
    return () => { active = false; void unlisten.then(dispose => dispose()); };
  }, [receive]);

  return { connection, receive, error };
}
