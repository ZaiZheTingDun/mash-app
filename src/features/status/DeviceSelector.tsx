import { useCallback, useEffect, useRef, useState } from "react";
import { Box, Button, Dialog, Flex, Popover, Spinner, Text, TextField } from "@radix-ui/themes";
import { DesktopIcon, Link2Icon } from "@radix-ui/react-icons";
import { convertFileSrc, invoke, listen } from "../../tauri";
import { EmulatorSelector } from "./EmulatorSelector";

interface AdbStatus {
  connected: boolean;
  deviceName: string | null;
}

interface AdbDevicePreview {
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
  const [status, setStatus] = useState<AdbStatus>({ connected: false, deviceName: null });
  const [checking, setChecking] = useState(false);
  const [resettingAdb, setResettingAdb] = useState(false);
  const [deviceDialogOpen, setDeviceDialogOpen] = useState(false);
  const [emulatorDialogOpen, setEmulatorDialogOpen] = useState(false);
  const [emulatorSupported, setEmulatorSupported] = useState(false);
  const [deviceScanState, setDeviceScanState] = useState<"idle" | "loading" | "ready" | "empty" | "error">("idle");
  const [deviceScanError, setDeviceScanError] = useState<string | null>(null);
  const [devicePreviews, setDevicePreviews] = useState<AdbDevicePreview[]>([]);
  const [selectingSerial, setSelectingSerial] = useState<string | null>(null);
  const [manualDeviceOpen, setManualDeviceOpen] = useState(false);
  const [manualHost, setManualHost] = useState("127.0.0.1");
  const [manualPort, setManualPort] = useState("5555");
  const [manualDeviceBusy, setManualDeviceBusy] = useState(false);
  const [manualDeviceError, setManualDeviceError] = useState<string | null>(null);
  const manualDeviceDismissedRef = useRef(false);
  const adbPollRef = useRef<Promise<void> | null>(null);
  const adbStatusRevisionRef = useRef(0);

  const pollAdb = useCallback(() => {
    if (adbPollRef.current) return adbPollRef.current;
    const revision = adbStatusRevisionRef.current;
    const request = invoke<AdbStatus | null>("check_adb")
      .then((nextStatus) => {
        if (nextStatus && revision === adbStatusRevisionRef.current) setStatus(nextStatus);
      })
      .catch(() => {
        if (revision === adbStatusRevisionRef.current) {
          setStatus({ connected: false, deviceName: null });
        }
      })
      .finally(() => { adbPollRef.current = null; });
    adbPollRef.current = request;
    return request;
  }, []);

  useEffect(() => {
    pollAdb();
    const id = setInterval(pollAdb, POLL_INTERVAL_MS);
    return () => clearInterval(id);
  }, [pollAdb]);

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
    pollAdb()
      .finally(() => setChecking(false));
  }, [pollAdb]);

  const refreshDevicePreviews = useCallback(() => {
    setDeviceScanState("loading");
    setDeviceScanError(null);
    setDevicePreviews([]);
    invoke<AdbDevicePreview[]>("refresh_adb_devices_with_previews")
      .then((devices) => {
        setDevicePreviews(devices);
        setDeviceScanState(devices.length > 0 ? "ready" : "empty");
        const selected = devices.find((device) => device.selected);
        if (selected) {
          adbStatusRevisionRef.current += 1;
          setStatus({ connected: true, deviceName: selected.serial });
        }
      })
      .catch((err) => {
        setDeviceScanError(String(err));
        setDeviceScanState("error");
      });
  }, []);

  const handleSelectDevice = useCallback((serial: string) => {
    setSelectingSerial(serial);
    invoke<AdbStatus>("select_adb_device", { serial })
      .then((nextStatus) => {
        adbStatusRevisionRef.current += 1;
        setStatus(nextStatus);
        setDeviceDialogOpen(false);
      })
      .catch((err) => {
        setDeviceScanError(String(err));
        setDeviceScanState("error");
      })
      .finally(() => setSelectingSerial(null));
  }, []);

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
    const revision = adbStatusRevisionRef.current;
    setResettingAdb(true);
    onOperationLogOpenChange?.(true);
    invoke<AdbResetResult>("reset_adb_connection")
      .then(({ message }) => {
        onLogEntry?.(message);
        if (revision === adbStatusRevisionRef.current) pollAdb();
      })
      .catch((err) => {
        onLogEntry?.(`ADB 连接重置失败：${String(err)}`);
      })
      .finally(() => setResettingAdb(false));
  }, [onLogEntry, onOperationLogOpenChange, pollAdb]);

  return (
    <>
      <EmulatorSelector
        disabled={runnerRunning}
        open={emulatorDialogOpen}
        onOpenChange={setEmulatorDialogOpen}
        onSupportChange={setEmulatorSupported}
      />
      <Dialog.Root open={deviceDialogOpen} onOpenChange={setDeviceDialogOpen}>
        <Dialog.Content maxWidth="720px" className="adb-device-dialog">
          <Flex align="center" justify="between" gap="3" mb="3">
            <Box>
              <Dialog.Title>选择 ADB 设备</Dialog.Title>
              <Dialog.Description size="2" color="gray">
                选择后会保存该连接，下次优先使用。
              </Dialog.Description>
            </Box>
            <Flex align="center" gap="2">
              <Button
                size="1"
                variant="soft"
                color="gray"
                disabled={deviceScanState === "loading" || selectingSerial != null || manualDeviceBusy}
                onClick={() => {
                  setManualDeviceOpen(true);
                  setManualDeviceError(null);
                }}
              >
                <Link2Icon width={14} height={14} />
                手动添加
              </Button>
              <Button
                size="1"
                variant="soft"
                color="gray"
                disabled={deviceScanState === "loading" || selectingSerial != null}
                onClick={refreshDevicePreviews}
              >
                {deviceScanState === "loading" ? <Spinner size="1" /> : <Link2Icon width={14} height={14} />}
                重新扫描
              </Button>
            </Flex>
          </Flex>

          {deviceScanState === "loading" && (
            <Flex direction="column" align="center" justify="center" gap="3" className="adb-device-dialog-state">
              <Spinner size="3" />
              <Text size="2" color="gray">正在读取现有 ADB 设备…</Text>
            </Flex>
          )}

          {deviceScanState === "empty" && (
            <Flex direction="column" align="center" justify="center" gap="3" className="adb-device-dialog-state">
              <DesktopIcon width={28} height={28} style={{ color: "var(--gray-9)" }} />
              <Text size="2" color="gray">未检测到可用 ADB 设备</Text>
              <Button size="1" variant="soft" onClick={refreshDevicePreviews}>重新扫描</Button>
            </Flex>
          )}

          {deviceScanState === "error" && (
            <Flex direction="column" align="center" justify="center" gap="3" className="adb-device-dialog-state">
              <Text size="2" color="red">{deviceScanError ?? "读取 ADB 设备失败"}</Text>
              <Button size="1" variant="soft" onClick={refreshDevicePreviews}>重新扫描</Button>
            </Flex>
          )}

          {deviceScanState === "ready" && (
            <Box>
              {devicePreviews.length === 1 && devicePreviews[0].selected && (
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
                      <img src={convertFileSrc(device.previewPath)} alt={`${device.serial} 截图`} />
                    </span>
                    <span className="adb-device-meta">
                      <span className="adb-device-serial">{device.serial}</span>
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

      <Dialog.Root open={manualDeviceOpen} onOpenChange={handleManualDeviceOpenChange}>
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
            <Flex justify="end" gap="2" mt="4">
              <Dialog.Close>
                <Button type="button" size="2" variant="soft" color="gray">
                  {manualDeviceBusy ? "关闭" : "取消"}
                </Button>
              </Dialog.Close>
              <Button type="submit" size="2" disabled={manualDeviceBusy}>
                {manualDeviceBusy ? <Spinner size="1" /> : null}
                添加
              </Button>
            </Flex>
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
              {status.connected ? "游戏已连接" : "游戏未连接"}
            </Text>
          </Button>
        </Popover.Trigger>
        <Popover.Content side="top" align="end" size="1" className="status-popover">
          <Flex direction="column" gap="3">
            <Button
              size="1"
              variant="soft"
              disabled={deviceScanState === "loading"}
              onClick={() => {
                setDeviceDialogOpen(true);
                refreshDevicePreviews();
              }}
            >
              {deviceScanState === "loading" ? <Spinner size="1" /> : <DesktopIcon width={14} height={14} />}
              选择设备
            </Button>

            {emulatorSupported && (
              <Button size="1" variant="soft" disabled={runnerRunning}
                onClick={() => setEmulatorDialogOpen(true)}>
                <DesktopIcon width={14} height={14} />选择模拟器
              </Button>
            )}

            <Button
              size="1"
              variant="soft"
              color="gray"
              disabled={resettingAdb}
              onClick={handleResetAdb}
            >
              {resettingAdb ? <Spinner size="1" /> : <Link2Icon width={14} height={14} />}
              {resettingAdb ? "重置中…" : "重置 ADB"}
            </Button>

            {status.connected ? (
              <Flex align="center" gap="2">
                <DesktopIcon width={14} height={14} style={{ color: "var(--gray-10)", flexShrink: 0 }} />
                <Text size="2" weight="medium">{status.deviceName}</Text>
              </Flex>
            ) : (
              <Flex direction="column" gap="2">
                <Text size="2" color="gray">未检测到游戏设备</Text>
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
                  {checking ? "检测中…" : "连接"}
                </Button>
              </Flex>
            )}
          </Flex>
        </Popover.Content>
      </Popover.Root>
    </>
  );
}
