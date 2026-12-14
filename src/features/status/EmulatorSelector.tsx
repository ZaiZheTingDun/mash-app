import { Dialog } from "../../components/common/MashDialog";
import { useCallback, useEffect, useState } from "react";
import { Button, Flex, Text } from "@radix-ui/themes";
import { Plus } from "lucide-react";
import { DeviceDialogHeader } from "./DeviceDialogHeader";
import { OptionCardRadioGroup } from "../../components/common/OptionCardRadioGroup";
import { invoke } from "../../tauri";
import type { EmulatorMode, EmulatorOptions } from "../../types/emulator";

interface EmulatorSelectorProps {
  disabled: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSupportChange: (supported: boolean) => void;
}

/** Windows-only installation picker. Rust owns discovery, validation and selection. */
export function EmulatorSelector({ disabled, open, onOpenChange, onSupportChange }: EmulatorSelectorProps) {
  const [options, setOptions] = useState<EmulatorOptions | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      const result = await invoke<EmulatorOptions>("get_emulator_options");
      onSupportChange(result.supported);
      setOptions(result);
    } catch (cause) {
      setError(String(cause));
    } finally {
      setBusy(false);
    }
  }, [onSupportChange]);

  useEffect(() => {
    invoke<boolean>("supports_emulator_selection").then(onSupportChange).catch(() => {});
  }, [onSupportChange]);
  useEffect(() => { if (open) void load(); }, [open, load]);

  const choose = async (mode: EmulatorMode, path?: string) => {
    setBusy(true);
    setError(null);
    try {
      await invoke("select_emulator", { mode, path: path ?? null });
      setOptions(await invoke<EmulatorOptions>("get_emulator_options"));
    } catch (cause) {
      setError(String(cause));
    } finally {
      setBusy(false);
    }
  };

  const add = async () => {
    setBusy(true);
    setError(null);
    try {
      const result = await invoke<EmulatorOptions | null>("add_mumu_installation");
      if (result) setOptions(result);
    } catch (cause) {
      setError(String(cause));
    } finally {
      setBusy(false);
    }
  };

  const allowOtherOnce = async () => {
    setBusy(true);
    setError(null);
    try {
      await invoke("allow_other_emulator_once");
      setOptions(await invoke<EmulatorOptions>("get_emulator_options"));
    } catch (cause) {
      setError(String(cause));
    } finally {
      setBusy(false);
    }
  };

  const choices = [
    { value: "auto", title: "自动选择", description: "根据当前 ADB 设备识别 MuMu 安装目录" },
    ...(options?.installations.map((path) => ({
      value: `mumu:${path}`,
      title: "MuMu",
      description: <span className="emulator-choice-path">{path}</span>,
      ariaLabel: `MuMu ${path}`,
    })) ?? []),
    { value: "other", title: "其他模拟器", description: "使用普通模拟器画面" },
  ];

  const selectedValue = options?.mode === "mumu" && options.selectedPath
    ? `mumu:${options.selectedPath}`
    : options?.mode ?? "auto";

  const selectChoice = (value: string) => {
    const path = options?.installations.find((candidate) => `mumu:${candidate}` === value);
    if (path) void choose("mumu", path);
    else if (value === "auto" || value === "other") void choose(value);
  };

  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Content maxWidth="620px" className="emulator-dialog">
        <DeviceDialogHeader
          title="选择模拟器"
          description="选择 MuMu 安装目录；首次使用会自动识别。"
          scanning={busy}
          disabled={disabled}
          onScan={() => void load()}
        />
        <Flex direction="column" gap="2">
          {busy && !options && <Text size="2" color="gray">正在扫描模拟器安装目录…</Text>}
          <OptionCardRadioGroup
            value={selectedValue}
            options={choices}
            disabled={busy || disabled || !options}
            className="emulator-choices"
            onValueChange={selectChoice}
          />
          {options?.installations.length === 0 && <Text size="2" color="gray">未自动发现 MuMu 安装目录，可以手动添加。</Text>}
          {options?.mode === "other" && options.otherOverrideReady && (
            <Text size="1" color="gray">已允许下一次启动；请重新启动任务</Text>
          )}
          {options?.scanError && <Text size="1" color="orange">自动扫描失败：{options.scanError}</Text>}
          {error && <Text size="2" color="red">{error}</Text>}
        </Flex>
        <Dialog.Actions mt="4">
          {options?.mode === "other" && (
            <Button type="button" variant="ghost" color="orange" disabled={busy || disabled || options.otherOverrideReady}
              onClick={() => void allowOtherOnce()}>本次跳过 MuMu 检查</Button>
          )}
          <Button type="button" variant="soft" disabled={busy || disabled} onClick={() => void add()}>
            <Plus size={16} strokeWidth={1.75} aria-hidden="true" />添加 MuMu 安装目录
          </Button>
        </Dialog.Actions>
      </Dialog.Content>
    </Dialog.Root>
  );
}
