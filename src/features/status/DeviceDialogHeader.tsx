import type { ReactNode } from "react";
import { Button, Flex, Spinner } from "@radix-ui/themes";
import { RefreshCw } from "lucide-react";
import { Dialog } from "../../components/common/MashDialog";

interface DeviceDialogHeaderProps {
  title: string;
  description: string;
  scanning: boolean;
  disabled: boolean;
  onScan: () => void;
  children?: ReactNode;
}

export function DeviceDialogHeader({
  title, description, scanning, disabled, onScan, children,
}: DeviceDialogHeaderProps) {
  return (
    <>
      <Flex align="center" gap="2" wrap="wrap" mb="2">
        <Dialog.Title className="device-dialog-title" mb="0">{title}</Dialog.Title>
        <Dialog.Actions ml="auto">
          {children}
          <Button type="button" variant="ghost" color="gray" disabled={scanning || disabled} onClick={onScan}>
            {scanning ? <Spinner size="1" /> : <RefreshCw size={15} strokeWidth={1.75} aria-hidden="true" />}
            重新扫描
          </Button>
        </Dialog.Actions>
      </Flex>
      <Dialog.Description size="2" color="gray" mb="4">{description}</Dialog.Description>
    </>
  );
}
