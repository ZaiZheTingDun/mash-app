import { useRef, useState, type MouseEvent, type ReactNode } from "react";
import { Button, Text } from "@radix-ui/themes";
import { PauseTaskButton } from "../../components/common/PauseTaskButton";
import type { AutomationKind } from "../../types/automationControl";
import { ownsBattlePage, taskNames, type BattlePageSource } from "./automationControlView";
import { useTaskStatus } from "./useWindowTasks";

type TaskControlProps =
  | { panel: true }
  | { panel?: false; running: boolean; children?: ReactNode } & (
      | { kind: "battle"; source: BattlePageSource }
      | { kind: Exclude<AutomationKind, "battle"> }
    );

function TaskActions({ stop, toggle, paused }: { stop: ReactNode; toggle: ReactNode; paused: boolean }) {
  // A pause click must not leave the new stop action under the pointer.
  const [hovered, setHovered] = useState<"stop" | "resume">();
  const primary = paused ? "resume" : "stop";
  const clickedResume = useRef(false);
  function handlePrimaryClick(event: MouseEvent) {
    // The WebView can deliver the rest of a double-click to the replacement button.
    if (!paused && clickedResume.current && event.detail > 1) {
      event.stopPropagation();
      return;
    }
    clickedResume.current = paused && event.detail > 0;
  }

  return (
    <div className="task-control task-actions" data-open={hovered === primary} onMouseLeave={() => setHovered(undefined)}>
      <div key={primary} className="task-actions-main" onMouseEnter={() => setHovered(primary)} onClickCapture={handlePrimaryClick}>
        {paused ? toggle : stop}
      </div>
      {toggle && (
        <div key={paused ? "stop" : "pause"} className="task-actions-popup">
          {paused ? stop : toggle}
        </div>
      )}
    </div>
  );
}

export function TaskControl(props: TaskControlProps) {
  const { battle, control } = useTaskStatus();
  const { active, view, pending, stale, error, retry, setPaused } = control;
  const source = !props.panel && props.kind === "battle" ? props.source : undefined;
  if (!props.panel) {
    if (source && (!ownsBattlePage(battle.snapshot, source) || (active && !control.matches))) return props.children;
    if (active && active.kind !== props.kind) return props.children;
  }
  const action = view?.action;
  const submit = () => {
    if (active && action && !stale && !pending) void setPaused(active, action.paused, source);
  };
  const toggle = action && (props.panel || props.kind === "servantEnhancement"
    ? <Button type="button" size={props.panel ? "1" : "2"} variant="soft" aria-label={action.label} aria-busy={pending}
        loading={pending} disabled={stale || pending} onClick={submit}>{action.label}</Button>
    : <PauseTaskButton label={action.label} pending={pending} disabled={stale} onClick={submit} />
  );
  if (!props.panel) {
    if (props.running && props.children) {
      return <TaskActions stop={props.children} toggle={toggle} paused={action?.paused === false} />;
    }
    // The control snapshot can arrive before the page knows it has a stop button.
    return <>{toggle}{props.children}</>;
  }

  const loading = active === undefined && !error;
  if (!view && !loading && !error) return null;
  return (
    <div className="task-control task-control-panel">
      <div className="task-control-info">
        {loading && <Text size="1" role="status">正在读取控制状态…</Text>}
        {view && active && (
          <Text size="2" role="status">
            <strong>{taskNames[active.kind]} · </strong>
            {view.detail}
            {view.deviceHint && <Text as="span" size="1" color="gray" style={{ display: "block" }}>{view.deviceHint}</Text>}
          </Text>
        )}
        {error && (
          <div className="task-control-error">
            <Text size="1" color="red" role="alert">{error}</Text>
            <Button type="button" size="1" variant="soft" onClick={retry}>重新读取</Button>
          </div>
        )}
      </div>
      {toggle}
    </div>
  );
}
