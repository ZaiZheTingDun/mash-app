import { Button, Text } from "@radix-ui/themes";
import { PauseTaskButton } from "../../components/common/PauseTaskButton";
import type { AutomationKind } from "../../types/automationControl";
import { ownsBattlePage, taskNames, type BattlePageSource } from "./automationControlView";
import { useTaskStatus } from "./useWindowTasks";

type TaskControlProps =
  | { panel: true }
  | { panel?: false; running: boolean; hideStatus?: boolean } & (
      | { kind: "battle"; source: BattlePageSource }
      | { kind: Exclude<AutomationKind, "battle"> }
    );

export function TaskControl(props: TaskControlProps) {
  const { battle, control } = useTaskStatus();
  const { active, view, pending, stale, error, retry, setPaused } = control;
  const source = !props.panel && props.kind === "battle" ? props.source : undefined;
  if (source && (!ownsBattlePage(battle.snapshot, source) || (active && !control.matches))) return null;
  if (!props.panel) {
    const retryHere = error && control.snapshot?.active?.kind === props.kind;
    if (active ? active.kind !== props.kind : !props.running && !retryHere) return null;
  }
  const action = view?.action;
  const showStatus = view && (props.panel || (!props.hideStatus && (view.holding || view.waiting || view.ending)));
  const loading = props.panel && active === undefined && !error;
  if (!showStatus && !action && !error && !loading) return null;
  const submit = () => {
    if (active && action && !stale && !pending) void setPaused(active, action.paused, source);
  };
  return (
    <div className={props.panel ? "task-control task-control-panel" : "task-control"}>
      {(showStatus || error || loading) && (
        <div className="task-control-info">
          {loading && <Text size="1" role="status">正在读取控制状态…</Text>}
          {showStatus && active && (
            <Text size={props.panel ? "2" : "1"} role="status">
              {props.panel && <strong>{taskNames[active.kind]} · </strong>}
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
      )}
      {action && (props.panel
        ? <Button type="button" size="1" variant="soft" aria-label={action.label} aria-busy={pending}
            loading={pending} disabled={stale || pending} onClick={submit}>{action.label}</Button>
        : <PauseTaskButton label={action.label} pending={pending} disabled={stale} onClick={submit} />
      )}
    </div>
  );
}
