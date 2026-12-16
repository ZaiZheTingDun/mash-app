import { useState } from "react";
import { Button, Flex, SegmentedControl, Text } from "@radix-ui/themes";
import { MashSelect } from "../../components/common/MashSelect";
import { invoke } from "../../tauri";
import type { EmulatorOptions } from "../../types/emulator";
import type { Backend, DeviceConnection } from "./useDeviceConnection";

interface Props {
  connection: DeviceConnection;
  disabled: boolean;
  onChange: (value: DeviceConnection) => void;
}

export function BackendPicker({ connection, disabled, onChange }: Props) {
  const [paths, setPaths] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try { await action(); }
    catch (cause) { setError(String(cause)); }
    finally { setBusy(false); }
  }

  async function select(backend: Backend, installPath?: string) {
    onChange(await invoke<DeviceConnection>("set_device_backend", {
      backend, installPath, expectedRevision: connection.revision,
    }));
  }

  async function scan(browse: boolean) {
    const options = await invoke<EmulatorOptions | null>(browse ? "add_mumu_installation" : "get_emulator_options");
    if (!options) return;
    setPaths(options.installations);
    setError(options.scanError ?? (!options.installations.length ? "未发现安装目录，请点击浏览。" : null));
    if (browse && options.selectedPath) await select(connection.backend, options.selectedPath);
  }

  if (connection.choices.length === 1 && connection.choices.includes(connection.backend)) return null;
  return (
    <Flex direction="column" gap="2" maxWidth="250px">
      <Text size="1" color="gray" weight="medium">连接方式</Text>
      <SegmentedControl.Root aria-label="连接方式" size="1" value={connection.backend} disabled={disabled || busy}
        onValueChange={value => void run(() => select(value as Backend))}>
        {connection.choices.map(backend => (
          <SegmentedControl.Item key={backend} value={backend}>{backend === "adb" ? "通用" : "MuMu"}</SegmentedControl.Item>
        ))}
      </SegmentedControl.Root>
      {connection.capabilities.installations && (
        <>
          <Text size="1" color="gray" style={{ overflowWrap: "anywhere", maxWidth: 250 }}>
            {connection.installPath ?? "请选择 MuMu 安装目录"}
          </Text>
          <Flex gap="2">
            <Button size="1" variant="soft" disabled={busy || disabled} onClick={() => void run(() => scan(false))}>发现安装目录</Button>
            <Button size="1" variant="soft" disabled={busy || disabled} onClick={() => void run(() => scan(true))}>浏览…</Button>
          </Flex>
          {paths.length > 0 && (
            <MashSelect value={connection.installPath ?? ""} label="MuMu 安装目录"
              placeholder="选择安装目录" disabled={busy || disabled}
              onValueChange={path => void run(() => select(connection.backend, path))}>
              {paths.map(path => <MashSelect.Item key={path} value={path}>{path}</MashSelect.Item>)}
            </MashSelect>
          )}
        </>
      )}
      {error && <Text size="1" color="red" style={{ maxWidth: 250 }}>{error}</Text>}
    </Flex>
  );
}
