import { Button } from "@radix-ui/themes";

const actions = {
  暂停任务: { caption: "PAUSE", icon: "M6 4h4v18H6ZM16 4h4v18h-4Z" },
  继续任务: { caption: "RESUME", icon: "M7 3.5 22 13 7 22.5Z" },
};

interface PauseTaskButtonProps {
  label: keyof typeof actions;
  disabled?: boolean;
  pending?: boolean;
  onClick: () => void;
}

export function PauseTaskButton({ label, disabled, pending, onClick }: PauseTaskButtonProps) {
  const { caption, icon } = actions[label];

  return (
    <Button
      type="button"
      variant="ghost"
      color={label === "暂停任务" ? "gray" : "blue"}
      className="stop-after-round-button pause-task-button"
      aria-label={label}
      aria-busy={pending}
      loading={pending}
      disabled={disabled || pending}
      onClick={onClick}
    >
      <svg className="stop-after-round-diamond" viewBox="0 0 26 26" aria-hidden="true">
        <path d={icon} />
      </svg>
      <span className="stop-after-round-copy">
        <small>{caption}</small>
        <span>{label}</span>
      </span>
    </Button>
  );
}
