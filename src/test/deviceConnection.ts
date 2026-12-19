import type { DeviceConnection } from "../features/status/useDeviceConnection";

export const generalConnection: DeviceConnection = {
  backend: "adb", choices: ["adb", "mumu"], revision: 0, installPath: null, vmIndex: null,
  mumuWindowFallback: false,
  capabilities: {
    manualConnect: true, resetConnection: true, touchSettings: true, resolution: true,
    installations: false, packetCapture: true, captureNotice: null,
  },
};

export const nativeConnection: DeviceConnection = {
  backend: "mumu", choices: ["adb", "mumu"], revision: 1, installPath: "MuMu", vmIndex: 0,
  mumuWindowFallback: false,
  capabilities: {
    manualConnect: false, resetConnection: false, touchSettings: false, resolution: false,
    installations: true, packetCapture: false, captureNotice: "MuMu 原生连接暂不支持抓包，抓包功能很快会上线。",
  },
};
