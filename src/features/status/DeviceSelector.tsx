import { BackendPicker } from "./BackendPicker";
import { useDeviceConnection } from "./useDeviceConnection";
import { Dialog } from "../../components/common/MashDialog";
import { useCallback, useEffect, useRef, useState } from "react";
import { Box, Button, Flex, Popover, Spinner, Text, TextField } from "@radix-ui/themes";
import { DesktopIcon, Link2Icon } from "@radix-ui/react-icons";
import { Plus } from "lucide-react";
import { convertFileSrc, invoke, listen } from "../../tauri";
import { DeviceDialogHeader } from "./DeviceDialogHeader";
import { EmulatorSelector } from "./EmulatorSelector";

interface DeviceStatus {
  connected: boolean;
  deviceName: string | null;
}

interface DevicePreview {
  serial: string;
  description: string;
  previewPath: string;
  selected: boolean;
  selectedMumu: boolean;
}

interface AdbResetResult {
  serial: string;
  ok: boolean;
  message: string;
}

const POLL_INTERVAL_MS = 3000;

interface DeviceSelectorProps {
  runnerRunning: boolean;
  onOperationLogOpenChange?: (open: boolean) => void;
  onLogEntry?: (message: string) => void;
}

export function DeviceSelector({
  runnerRunning, onOperationLogOpenChange, onLogEntry,
}: DeviceSelectorProps) {
  const { connection, receive, error } = useDeviceConnection();
  const native = connection?.backend === "mumu";
  const capabilities = connection?.capabilities;
  const [pollError, setPollError] = useState<string | null>(null);
  const [status, setStatus] = useState<DeviceStatus>({ connected: false, deviceName: null });
  const [checking, setChecking] = useState(false);
  const [resettingAdb, setResettingAdb] = useState(false);
  const [deviceDialogOpen, setDeviceDialogOpen] = useState(false);
  const [emulatorDialogOpen, setEmulatorDialogOpen] = useState(false);
  const [emulatorSupported, setEmulatorSupported] = useState(false);
  const [deviceScanState, setDeviceScanState] = useState<"idle" | "loading" | "ready" | "empty" | "error">("idle");
  const [deviceScanError, setDeviceScanError] = useState<string | null>(null);
  const [devicePreviews, setDevicePreviews] = useState<DevicePreview[]>([]);
  const [selectingSerial, setSelectingSerial] = useState<string | null>(null);
  const [manualDeviceOpen, setManualDeviceOpen] = useState(false);
  const [manualHost, setManualHost] = useState("127.0.0.1");
  const [manualPort, setManualPort] = useState("5555");
  const [manualDeviceBusy, setManualDeviceBusy] = useState(false);
  const [manualDeviceError, setManualDeviceError] = useState<string | null>(null);
  const manualDeviceDismissedRef = useRef(false);
  const devicePollRef = useRef<Promise<void> | null>(null);
  const statusRevisionRef = useRef(0);

  const pollDevice = useCallback(() => {
    if (devicePollRef.current) return devicePollRef.current;
    const revision = statusRevisionRef.current;
    const request = invoke<DeviceStatus | null>("check_device")
      .then((nextStatus) => {
        if (revision === statusRevisionRef.current) setPollError(null);
        if (nextStatus && revision === statusRevisionRef.current) setStatus(nextStatus);
      })
      .catch((cause) => {
        if (revision === statusRevisionRef.current) {
          setPollError(String(cause));
          setStatus({ connected: false, deviceName: null });
        }
      })
      .finally(() => { if (devicePollRef.current === request) devicePollRef.current = null; });
    devicePollRef.current = request;
    return request;
  }, []);

  useEffect(() => {
    if (!connection) return;
    statusRevisionRef.current += 1;
    devicePollRef.current = null;
    void pollDevice();
    const id = setInterval(pollDevice, POLL_INTERVAL_MS);
    return () => clearInterval(id);
  }, [connection, pollDevice]);

  useEffect(() => {
    const unlisten = listen<string>("adb-reset-status", (event) => {
      onLogEntry?.(event.payload);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [onLogEntry]);

  const handleConnect = useCallback(() => {
    setChecking(true);
    pollDevice()
      .finally(() => setChecking(false));
  }, [pollDevice]);

  const refreshDevicePreviews = useCallback(() => {
    if (!connection) return;
    setDeviceScanState("loading");
    setDeviceScanError(null);
    setDevicePreviews([]);
    invoke<DevicePreview[]>("refresh_devices", { expectedRevision: connection.revision })
      .then((devices) => {
        setDevicePreviews(devices);
        setDeviceScanState(devices.length > 0 ? "ready" : "empty");
        const selected = devices.find((device) => device.selected);
        if (selected && !native) {
          statusRevisionRef.current += 1;
          setStatus({ connected: true, deviceName: selected.serial });
        }
      })
      .catch((err) => {
        setDeviceScanError(String(err));
        setDeviceScanState("error");
      });
  }, [connection, native]);

  const handleSelectDevice = useCallback((serial: string) => {
    if (!connection) return;
    setSelectingSerial(serial);
    invoke<DeviceStatus>("select_device", { serial, expectedRevision: connection.revision })
      .then((nextStatus) => {
        statusRevisionRef.current += 1;
        setStatus(nextStatus);
        setDeviceDialogOpen(false);
      })
      .catch((err) => {
        setDeviceScanError(String(err));
        setDeviceScanState("error");
      })
      .finally(() => setSelectingSerial(null));
  }, [connection]);

  const handleManualDeviceOpenChange = useCallback((open: boolean) => {
    if (!open) manualDeviceDismissedRef.current = true;
    setManualDeviceOpen(open);
  }, []);

  const handleManualAddDevice = useCallback(() => {
    if (manualDeviceBusy) return;
    manualDeviceDismissedRef.current = false;
    setManualDeviceBusy(true);
    setManualDeviceError(null);
    invoke<string>("connect_adb_device", { host: manualHost, port: manualPort })
      .then(() => {
        if (manualDeviceDismissedRef.current) return;
        setManualDeviceOpen(false);
        refreshDevicePreviews();
      })
      .catch((err) => {
        if (!manualDeviceDismissedRef.current) setManualDeviceError(String(err));
      })
      .finally(() => setManualDeviceBusy(false));
  }, [manualDeviceBusy, manualHost, manualPort, refreshDevicePreviews]);

  const handleResetAdb = useCallback(() => {
    const revision = statusRevisionRef.current;
    setResettingAdb(true);
    onOperationLogOpenChange?.(true);
    invoke<AdbResetResult>("reset_adb_connection")
      .then(({ message }) => {
        onLogEntry?.(message);
        if (revision === statusRevisionRef.current) pollDevice();
      })
      .catch((err) => {
        onLogEntry?.(`ADB 连接重置失败：${String(err)}`);
      })
      .finally(() => setResettingAdb(false));
  }, [onLogEntry, onOperationLogOpenChange, pollDevice]);

  return (
    <>
      {connection?.backend === "adb" && <EmulatorSelector
        disabled={runnerRunning}
        open={emulatorDialogOpen}
        onOpenChange={setEmulatorDialogOpen}
        onSupportChange={setEmulatorSupported}
      />}
      <Dialog.Root open={deviceDialogOpen} onOpenChange={setDeviceDialogOpen}>
        <Dialog.Content maxWidth="720px" className="adb-device-dialog">
          <DeviceDialogHeader
            title={native ? "选择 MuMu 实例" : "选择 ADB 设备"}
            description="选择后会保存该连接，下次优先使用。"
            scanning={deviceScanState === "loading"}
            disabled={selectingSerial != null}
            onScan={refreshDevicePreviews}
          >
            {capabilities?.manualConnect && <Button
              type="button"
              variant="soft"
              disabled={deviceScanState === "loading" || selectingSerial != null || manualDeviceBusy}
              onClick={() => {
                setManualDeviceOpen(true);
                setManualDeviceError(null);
              }}
            >
              <Plus size={16} strokeWidth={1.75} aria-hidden="true" />
              手动添加
            </Button>}
          </DeviceDialogHeader>

          {deviceScanState === "loading" && (
            <Flex direction="column" align="center" justify="center" gap="4" className="adb-device-dialog-state">
              <Spinner size="3" />
              <Text size="2" color="gray">{native ? "正在读取 MuMu 实例…" : "正在读取现有 ADB 设备…"}</Text>
            </Flex>
          )}

          {deviceScanState === "empty" && (
            <Flex direction="column" align="center" justify="center" gap="4" className="adb-device-dialog-state">
              <DesktopIcon width={28} height={28} style={{ color: "var(--gray-9)" }} />
              <Text size="2" color="gray">{native ? "没有找到 MuMu 实例" : "未检测到可用 ADB 设备"}</Text>
            </Flex>
          )}

          {deviceScanState === "error" && (
            <Flex direction="column" align="center" justify="center" gap="4" className="adb-device-dialog-state">
              <Text size="2" color="red">{deviceScanError ?? "读取设备失败"}</Text>
            </Flex>
          )}

          {deviceScanState === "ready" && (
            <Box>
              {!native && devicePreviews.length === 1 && devicePreviews[0].selected && (
                <Text size="2" color="gray" as="p" mb="2">
                  已自动选择：{devicePreviews[0].serial}
                </Text>
              )}
              <div className="adb-device-grid">
                {devicePreviews.map((device) => (
                  <button
                    key={device.serial}
                    type="button"
                    className={`adb-device-card ${device.selected ? "adb-device-card--selected" : ""}`}
                    disabled={selectingSerial != null}
                    onClick={() => handleSelectDevice(device.serial)}
                  >
                    <span className="adb-device-preview">
                      {device.previewPath ? <img src={native ? device.previewPath : convertFileSrc(device.previewPath)} alt={`${device.serial} 截图`} /> : <DesktopIcon aria-label="暂无预览" />}
                    </span>
                    <span className="adb-device-meta">
                      <span className="adb-device-serial">{native ? "实例 #" : ""}{device.serial}</span>
                      {device.description && (
                        <span className="adb-device-description">{device.description}</span>
                      )}
                      {device.selectedMumu && <span className="adb-device-mumu">所选 MuMu 设备</span>}
                      {device.selected && <span className="adb-device-selected">当前选择</span>}
                    </span>
                    {selectingSerial === device.serial && (
                      <span className="adb-device-card-spinner"><Spinner size="1" /></span>
                    )}
                  </button>
                ))}
              </div>
            </Box>
          )}
        </Dialog.Content>
      </Dialog.Root>

      <Dialog.Root open={!!capabilities?.manualConnect && manualDeviceOpen} onOpenChange={handleManualDeviceOpenChange}>
        <Dialog.Content maxWidth="360px">
          <Dialog.Title>手动添加 ADB 设备</Dialog.Title>
          <Dialog.Description size="2" color="gray">
            输入设备的 IP 地址或主机名及 ADB 端口。
          </Dialog.Description>
          <form onSubmit={(event) => {
            event.preventDefault();
            handleManualAddDevice();
          }}>
            <Flex gap="2" mt="3">
              <Flex direction="column" gap="1" flexGrow="1" minWidth="0">
                <Text as="label" htmlFor="manual-adb-host" size="2">地址</Text>
                <TextField.Root
                  id="manual-adb-host"
                  size="2"
                  value={manualHost}
                  autoCapitalize="none"
                  spellCheck={false}
                  disabled={manualDeviceBusy}
                  onChange={(event) => setManualHost(event.target.value)}
                />
              </Flex>
              <Flex direction="column" gap="1" width="88px" flexShrink="0">
                <Text as="label" htmlFor="manual-adb-port" size="2">端口</Text>
                <TextField.Root
                  id="manual-adb-port"
                  size="2"
                  value={manualPort}
                  inputMode="numeric"
                  disabled={manualDeviceBusy}
                  onChange={(event) => setManualPort(event.target.value)}
                />
              </Flex>
            </Flex>
            {manualDeviceError && (
              <Text size="1" color="red" as="p" mt="2" role="alert">{manualDeviceError}</Text>
            )}
            <Dialog.Actions mt="4">
              <Dialog.Close>
                <Button type="button" size="2" variant="soft" color="gray">
                  {manualDeviceBusy ? "关闭" : "取消"}
                </Button>
              </Dialog.Close>
              <Button type="submit" size="2" disabled={manualDeviceBusy}>
                {manualDeviceBusy ? <Spinner size="1" /> : null}
                添加
              </Button>
            </Dialog.Actions>
          </form>
        </Dialog.Content>
      </Dialog.Root>

      <Popover.Root>
        <Popover.Trigger>
          <Button type="button" size="1" variant="solid" color="gray" className="status-trigger">
            <span
              className={`status-dot ${status.connected ? "connected" : "disconnected"}`}
            />
            <Text size="1" className="status-label">
              {native
                ? (status.connected ? "MuMu · 实例 #" + connection.vmIndex : "MuMu · 未连接")
                : (status.connected ? "游戏已连接" : "游戏未连接")}
            </Text>
          </Button>
        </Popover.Trigger>
        <Popover.Content side="top" align="end" size="1" className="status-popover">
          <Flex direction="column" gap="3">
            {connection && <BackendPicker connection={connection} disabled={runnerRunning || resettingAdb || deviceDialogOpen} onChange={next => {
              setStatus({ connected: false, deviceName: null });
              setPollError(null);
              receive(next);
            }} />}
            {error && <Text color="red" size="1" role="alert">{error}</Text>}
            <Button
              size="1"
              variant="soft"
              disabled={!connection || runnerRunning || deviceScanState === "loading"}
              onClick={() => {
                setDeviceDialogOpen(true);
                refreshDevicePreviews();
              }}
            >
              {deviceScanState === "loading" ? <Spinner size="1" /> : <DesktopIcon width={14} height={14} />}
              选择设备
            </Button>

            {!native && emulatorSupported && (
              <Button size="1" variant="soft" disabled={runnerRunning}
                onClick={() => setEmulatorDialogOpen(true)}>
                <DesktopIcon width={14} height={14} />选择模拟器
              </Button>
            )}

            {capabilities?.resetConnection && <Button
              size="1"
              variant="soft"
              color="gray"
              disabled={resettingAdb}
              onClick={handleResetAdb}
            >
              {resettingAdb ? <Spinner size="1" /> : <Link2Icon width={14} height={14} />}
              {resettingAdb ? "重置中…" : "重置 ADB"}
            </Button>}

            {status.connected ? (
              <Flex align="center" gap="2">
                <DesktopIcon width={14} height={14} style={{ color: "var(--gray-10)", flexShrink: 0 }} />
                <Text size="2" weight="medium">{status.deviceName}</Text>
              </Flex>
            ) : (
              <Flex direction="column" gap="2">
                <Text size="2" color="gray">{native ? pollError ?? status.deviceName ?? "未检测到 MuMu 实例" : "未检测到游戏设备"}</Text>
                <Button
                  size="1"
                  variant="soft"
                  disabled={checking}
                  onClick={handleConnect}
                >
                  {checking ? (
                    <Spinner size="1" />
                  ) : (
                    <Link2Icon width={14} height={14} />
                  )}
                  {checking ? "检测中…" : native ? "重新连接" : "连接"}
                </Button>
              </Flex>
            )}
          </Flex>
        </Popover.Content>
      </Popover.Root>
    </>
  );
}
