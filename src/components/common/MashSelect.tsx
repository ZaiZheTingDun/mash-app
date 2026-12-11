import { Select } from "@radix-ui/themes";
import type { ComponentProps } from "react";

interface MashSelectProps extends ComponentProps<typeof Select.Root> {
  label: string;
  placeholder?: string;
}

export function MashSelect({ label, placeholder, children, ...props }: MashSelectProps) {
  return (
    <Select.Root {...props}>
      <Select.Trigger aria-label={label} placeholder={placeholder} className="mash-select" />
      <Select.Content position="popper" className="settings-select-menu">
        {children}
      </Select.Content>
    </Select.Root>
  );
}

MashSelect.Item = Select.Item;
