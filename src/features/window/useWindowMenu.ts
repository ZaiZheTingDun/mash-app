import { useEffect } from "react";
import { listen } from "../../tauri";

interface WindowMenuActions {
  checkForUpdates: (manual: boolean) => Promise<void>;
  runSelfCheck: () => Promise<void>;
  openResourceManager: () => void;
  saveAdbScreenshot: () => Promise<void>;
  setDeviceResolutionOpen: (open: boolean) => void;
  handleOpenPacketCapture: () => void;
}

export function useWindowMenu({
  checkForUpdates, runSelfCheck, openResourceManager, saveAdbScreenshot,
  setDeviceResolutionOpen, handleOpenPacketCapture,
}: WindowMenuActions) {
  useEffect(() => {
    const subscriptions = [
      listen("updater-check-requested", () => void checkForUpdates(true)),
      listen("self-check-requested", () => void runSelfCheck()),
      listen("resource-manager-requested", openResourceManager),
      listen("save-adb-screenshot-requested", () => void saveAdbScreenshot()),
      listen("device-resolution-requested", () => setDeviceResolutionOpen(true)),
      listen("packet-capture-requested", handleOpenPacketCapture),
    ];
    return () => {
      for (const subscription of subscriptions) void subscription.then((stop) => stop());
    };
  }, [checkForUpdates, runSelfCheck, openResourceManager, saveAdbScreenshot,
    setDeviceResolutionOpen, handleOpenPacketCapture]);
}
