import { useState } from "react";
import { Button } from "@radix-ui/themes";
import { AlertDialog } from "../../components/common/MashDialog";
import { FooterNote } from "../../components/common/FooterNote";
import { invoke } from "../../tauri";

interface Props {
  version: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function UpdateRestartDialog({ version, open, onOpenChange }: Props) {
  const [error, setError] = useState<string | null>(null);
  const restart = async () => {
    try {
      await invoke("restart_after_update");
      setError(null);
      onOpenChange(false);
    } catch (err) {
      setError(`重启失败：${String(err)}`);
    }
  };

  return (
    <AlertDialog.Root open={open} onOpenChange={(next) => {
      setError(null);
      onOpenChange(next);
    }}>
      <AlertDialog.Content maxWidth="420px">
        <AlertDialog.Title>更新安装完成</AlertDialog.Title>
        <AlertDialog.Description>
          重启后即可使用 Mash {version}。立即重启会停止正在运行的任务并关闭所有账号窗口。
        </AlertDialog.Description>
        {error && <FooterNote role="alert">{error}</FooterNote>}
        <AlertDialog.Actions mt="5">
          <AlertDialog.Cancel>
            <Button type="button" variant="ghost" color="gray">稍后重启</Button>
          </AlertDialog.Cancel>
          <Button type="button" onClick={() => void restart()}>立即重启</Button>
        </AlertDialog.Actions>
      </AlertDialog.Content>
    </AlertDialog.Root>
  );
}
