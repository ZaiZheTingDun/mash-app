import { PauseIcon, PlayIcon } from "@radix-ui/react-icons";
import { TaskActionButton } from "./TaskActionButton";

interface PauseTaskButtonProps {
  label: "暂停任务" | "继续任务";
  disabled?: boolean;
  pending?: boolean;
  onClick: () => void;
}

export function PauseTaskButton({ label, ...props }: PauseTaskButtonProps) {
  const pause = label === "暂停任务";
  return (
    <TaskActionButton
      {...props}
      label={label}
      eyebrow={pause ? "PAUSE" : "RESUME"}
      icon={pause ? <PauseIcon /> : <PlayIcon />}
    />
  );
}
