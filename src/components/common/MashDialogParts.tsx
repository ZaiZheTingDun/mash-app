import { forwardRef, useRef, type ComponentPropsWithoutRef, type ReactNode } from "react";
import { AlertDialog as Alert, Button, Dialog as Modal, Flex, IconButton } from "@radix-ui/themes";
import { X } from "lucide-react";

const classes = (base: string, extra?: string) => extra ? `${base} ${extra}` : base;

// Controlled dialogs often open from a handler without a Radix Trigger.
// Leave focus alone if a caller or the next overlay already took it.
function useReturnFocus({ onOpenAutoFocus, onCloseAutoFocus }: ComponentPropsWithoutRef<typeof Modal.Content>) {
  const opener = useRef<HTMLElement | null>(null);
  return {
    onOpenAutoFocus(event: Event) {
      const current = document.activeElement;
      opener.current = current instanceof HTMLElement && current !== document.body ? current : null;
      onOpenAutoFocus?.(event);
    },
    onCloseAutoFocus(event: Event) {
      onCloseAutoFocus?.(event);
      const target = opener.current;
      if (event.defaultPrevented || !target?.isConnected || document.activeElement !== document.body) return;
      target.focus({ preventScroll: true });
      if (document.activeElement === target) event.preventDefault();
    },
  };
}

// Keep Radix's distinct focus, dismissal and ARIA behavior for both kinds of modal.
export const ModalContent = forwardRef<HTMLDivElement, ComponentPropsWithoutRef<typeof Modal.Content>>(
  function ModalContent({ className, ...props }, ref) {
    const focus = useReturnFocus(props);
    return <Modal.Content ref={ref} className={classes("mash-dialog", className)} {...props} {...focus} />;
  },
);
export const AlertContent = forwardRef<HTMLDivElement, ComponentPropsWithoutRef<typeof Alert.Content>>(
  function AlertContent({ className, ...props }, ref) {
    const focus = useReturnFocus(props);
    return <Alert.Content ref={ref} className={classes("mash-dialog", className)} {...props} {...focus} />;
  },
);

export function Actions({ className, ...props }: ComponentPropsWithoutRef<typeof Flex>) {
  return <Flex justify="end" align="center" gap="2" wrap="wrap" className={classes("mash-dialog-actions", className)} {...props} />;
}

export const Title = forwardRef<HTMLHeadingElement, ComponentPropsWithoutRef<typeof Modal.Title>>(
  function Title({ className, ...props }, ref) {
    return <Modal.Title trim="normal" ref={ref} className={classes("mash-dialog-title", className)} {...props} />;
  },
);
export const AlertTitle = forwardRef<HTMLHeadingElement, ComponentPropsWithoutRef<typeof Alert.Title>>(
  function AlertTitle({ className, ...props }, ref) {
    return <Alert.Title trim="normal" ref={ref} className={classes("mash-dialog-title", className)} {...props} />;
  },
);

export function PickerHeader({ title, count }: { title: string; count?: string }) {
  return (
    <header className="mash-picker-header">
      <Title mb="0">{title}</Title>
      {count && <span className="mash-picker-count">{count}</span>}
      <Modal.Close>
        <IconButton type="button" aria-label="关闭" variant="ghost" color="gray">
          <X size={16} strokeWidth={1.75} aria-hidden="true" />
        </IconButton>
      </Modal.Close>
    </header>
  );
}

interface ConfirmationProps {
  open: boolean;
  title: string;
  children: ReactNode;
  action: string;
  destructive?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}

export function ConfirmationDialog({ open, title, children, action, destructive, onCancel, onConfirm }: ConfirmationProps) {
  return (
    <Alert.Root open={open} onOpenChange={next => { if (!next) onCancel(); }}>
      <AlertContent maxWidth="420px">
        <AlertTitle>{title}</AlertTitle>
        <Alert.Description>{children}</Alert.Description>
        <Actions mt="5">
          <Alert.Cancel>
            <Button type="button" variant="ghost" color="gray">取消</Button>
          </Alert.Cancel>
          <Button type="button" color={destructive ? "red" : undefined} onClick={onConfirm}>{action}</Button>
        </Actions>
      </AlertContent>
    </Alert.Root>
  );
}
