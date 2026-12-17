import { useEffect, useLayoutEffect, useRef } from "react";
import { listen } from "../../tauri";

interface WindowMenuActions {
  checkForUpdates: (manual: boolean) => Promise<void>;
  runSelfCheck: () => Promise<void>;
  openResourceManager: () => void;
  saveDeviceScreenshot: () => Promise<void>;
  setDeviceResolutionOpen: (open: boolean) => void;
  handleOpenPacketCapture: () => void;
}

export function useWindowMenu(actions: WindowMenuActions) {
  // A capability update can change handlers while a Tauri subscription is
  // still resolving. Keep one subscription per window and call the latest handler.
  const handlers = useRef(actions);
  useLayoutEffect(() => { handlers.current = actions; }, [actions]);
  useEffect(() => {
    const subscriptions = [
      listen("updater-check-requested", () => void handlers.current.checkForUpdates(true)),
      listen("self-check-requested", () => void handlers.current.runSelfCheck()),
      listen("resource-manager-requested", () => handlers.current.openResourceManager()),
      listen("save-adb-screenshot-requested", () => void handlers.current.saveDeviceScreenshot()),
      listen("device-resolution-requested", () => handlers.current.setDeviceResolutionOpen(true)),
      listen("packet-capture-requested", () => handlers.current.handleOpenPacketCapture()),
    ];
    return () => {
      for (const subscription of subscriptions) void subscription.then((stop) => stop());
    };
  }, []);
}
