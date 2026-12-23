import { DropdownMenu } from "@radix-ui/themes";
import type { SyntheticEvent } from "react";

const TARGETS = [11, 12, 13, 14, 15];

export interface BondLimitTargetMenuProps {
  target: number | null;
  onChange: (target: number | null) => void;
}

/** Portal events still bubble through React to the card behind the menu. */
const stop = (event: SyntheticEvent) => event.stopPropagation();

export function BondLimitTargetMenu({ target, onChange }: BondLimitTargetMenuProps) {
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger>
        <button
          type="button"
          className={`support-grand-toggle bond-limit-toggle${target != null ? " active" : ""}`}
          aria-label={target != null ? `自动喂梦火：到 ${target} 级` : "自动喂梦火：关闭"}
          title="羁绊达到当前上限时，自动使用 1 个梦火，直到开放到所选等级"
          onClick={stop}
          onContextMenu={stop}
        >
          {target != null ? `梦火 ${target}` : "梦火"}
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Content
        size="1"
        align="end"
        onClick={stop}
        onPointerDown={stop}
        onKeyDown={stop}
        onContextMenu={stop}
      >
        <DropdownMenu.Label>自动喂梦火到</DropdownMenu.Label>
        <DropdownMenu.RadioGroup
          value={String(target ?? "off")}
          onValueChange={(value) => onChange(value === "off" ? null : Number(value))}
        >
          <DropdownMenu.RadioItem value="off">关闭</DropdownMenu.RadioItem>
          {TARGETS.map((level) => (
            <DropdownMenu.RadioItem key={level} value={String(level)}>{level} 级</DropdownMenu.RadioItem>
          ))}
        </DropdownMenu.RadioGroup>
      </DropdownMenu.Content>
    </DropdownMenu.Root>
  );
}
