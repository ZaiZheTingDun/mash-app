import type { CSSProperties, ReactNode } from "react";
import { RadioGroup, Text } from "@radix-ui/themes";

export interface OptionCardRadioOption {
  value: string;
  title: ReactNode;
  ariaLabel?: string;
  description?: ReactNode;
  accessory?: ReactNode;
  className?: string;
  style?: CSSProperties;
  /**
   * Optional extra action for cards that need to initialize related
   * state before the selected value is committed.
   */
  onSelect?: () => void;
}

interface OptionCardRadioGroupProps {
  value: string;
  options: OptionCardRadioOption[];
  disabled?: boolean;
  indicator?: "round" | "diamond";
  className?: string;
  onValueChange: (value: string) => void;
}

export function OptionCardRadioGroup({
  value,
  options,
  disabled = false,
  indicator = "round",
  className,
  onValueChange,
}: OptionCardRadioGroupProps) {
  function select(next: string) {
    if (disabled || next === value) return;
    options.find((option) => option.value === next)?.onSelect?.();
    onValueChange(next);
  }

  return (
    <RadioGroup.Root
      value={value}
      className={`option-card-radio-group${indicator === "diamond" ? " mash-diamond-options" : ""}${className ? ` ${className}` : ""}`}
      disabled={disabled}
      onValueChange={select}
    >
      {options.map((option) => {
        const selected = value === option.value;
        return (
          <div
            key={option.value}
            aria-disabled={disabled}
            aria-pressed={selected}
            className={`option-card-radio-item${selected ? " is-selected" : ""}${option.className ? ` ${option.className}` : ""}`}
            style={option.style}
            onClick={() => select(option.value)}
          >
            <RadioGroup.Item
              value={option.value}
              onClick={(event) => event.stopPropagation()}
              className="option-card-radio-control"
              aria-label={option.ariaLabel ?? (typeof option.title === "string" ? option.title : undefined)}
            />
            <div className="option-card-radio-content">
              <Text size="3" weight="bold">
                {option.title}
              </Text>
              {option.description ? (
                <Text size="2" color="gray">
                  {option.description}
                </Text>
              ) : null}
            </div>
            {option.accessory}
          </div>
        );
      })}
    </RadioGroup.Root>
  );
}
