import { Button } from "@radix-ui/themes";

interface PauseTaskButtonProps {
  paused?: boolean;
  onClick: () => void;
}

export function PauseTaskButton({ paused = false, onClick }: PauseTaskButtonProps) {
  const label = paused ? "继续任务" : "暂停任务";

  return (
    <Button
      type="button"
      variant="ghost"
      color={paused ? "blue" : "gray"}
      className="stop-after-round-button pause-task-button"
      aria-label={label}
      onClick={onClick}
    >
      <svg className="stop-after-round-diamond" viewBox="0 0 26 26" aria-hidden="true">
        <path d={paused ? "M7 3.5 22 13 7 22.5Z" : "M6 4h4v18H6ZM16 4h4v18h-4Z"} />
      </svg>
      <span className="stop-after-round-copy">
        <small>{paused ? "RESUME" : "PAUSE"}</small>
        <span>{label}</span>
      </span>
    </Button>
  );
}
