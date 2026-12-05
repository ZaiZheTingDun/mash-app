import { forwardRef, type ButtonHTMLAttributes } from "react";
import { Button } from "@radix-ui/themes";

interface TaskSecondaryActionButtonProps
  extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children"> {
  label: string;
  eyebrow: string;
}

export const TaskSecondaryActionButton = forwardRef<HTMLButtonElement, TaskSecondaryActionButtonProps>(
  function TaskSecondaryActionButton({ label, eyebrow, ...buttonProps }, ref) {
    return (
      <Button
        {...buttonProps}
        ref={ref}
        type="button"
        variant="ghost"
        color="gray"
        className="task-secondary-action-button"
        aria-label={label}
      >
        <span>
          <small aria-hidden="true">{eyebrow}</small>
          <span>{label}</span>
        </span>
      </Button>
    );
  },
);
