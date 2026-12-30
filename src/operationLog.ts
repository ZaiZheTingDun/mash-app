export type LogLevel = "info" | "warn" | "debug" | "localDebug";

export interface OperationLogEvent {
  message: string;
  level: LogLevel;
}

export interface AttackLogCommandCard {
  slot: number;
  suit: string | null;
  servantId: number | null;
  isSupport: boolean;
  isStunned: boolean;
}

export interface AttackLogSelectedPick {
  step: number;
  total: number;
  fromPriority: string | null;
  kind: "np" | "card";
  slot: number;
  suit?: string | null;
  servantId?: number | null;
}

export interface CommandCodeLog {
  id: number;
  name?: string | null;
  outcome: "matched" | "colorFallback" | "strictSkip";
  iconPath?: string | null;
  suit?: string | null;
}

export interface AttackLogMeta {
  commandCode?: CommandCodeLog | null;
  frontServantIds: [number | null, number | null, number | null];
  candidateServantIds?: number[] | null;
  commandCards?: AttackLogCommandCard[] | null;
  readyNpSlots?: number[] | null;
  selectedPick?: AttackLogSelectedPick | null;
}

export type ActionLogMeta =
  | {
      kind: "servantSkill";
      servantId: number | null;
      skillIndex: number;
      targetServantId: number | null;
    }
  | {
      kind: "equipmentSkill";
      skillIndex: number;
      targetServantId: number | null;
    }
  | {
      kind: "commandSpell";
      spell: string;
      targetServantId: number | null;
    }
  | {
      kind: "orderChange";
      frontServantId: number | null;
      backServantId: number | null;
    }
  | {
      kind: "skippedAction";
      servantId: number | null;
    };

export interface OperationLogEntry {
  runId?: string;
  battleRevision?: number;
  time: string;
  message: string;
  level: LogLevel;
  attack?: AttackLogMeta | null;
  action?: ActionLogMeta | null;
}

export const MAX_OPERATION_LOG_ENTRIES = 500;

const PROGRESS_LOG_RE = /^(.*(?:…|\.{3}))\s+\((\d+)\/(\d+)\)$/;

function operationLogCoalesceKey(message: string): string | null {
  const match = message.match(PROGRESS_LOG_RE);
  if (match) return `progress:${match[1]}:${match[3]}`;
  if (message.endsWith("…")) return `waiting:${message}`;
  return null;
}

// A late message can split progress that was already merged for display.
// Retain the recent inputs and compact older messages to preserve the row cap
// even when hundreds of updates only change a single visible row.
interface OperationLog {
  older: OperationLogEntry[];
  olderRevision: number;
  recent: OperationLogEntry[];
  entries: OperationLogEntry[];
}

export const EMPTY_OPERATION_LOG: OperationLog = {
  older: [], olderRevision: 0, recent: [], entries: [],
};

export function startBattleLog(log: OperationLog, runId: string): OperationLog {
  // The matching desktop response can arrive after this run's first logs.
  const belongsToRun = (entry: OperationLogEntry) => entry.runId === runId;
  const older = log.older.filter(belongsToRun);
  const recent = log.recent.filter(belongsToRun);
  return { older, olderRevision: log.olderRevision, recent, entries: coalesce(older, recent) };
}

export function appendOperationLogEntry(log: OperationLog, entry: OperationLogEntry): OperationLog {
  let { older, olderRevision } = log;
  let before = log.recent.length;
  const revision = entry.battleRevision;
  if (revision !== undefined) {
    if (revision <= olderRevision) return log;
    for (let i = before - 1; i >= 0; i--) {
      const current = log.recent[i].battleRevision;
      if (current === undefined) continue;
      if (current === revision) return log;
      if (current < revision) break;
      before = i;
    }
  }

  const recent = log.recent.slice();
  recent.splice(before, 0, entry);
  if (recent.length > MAX_OPERATION_LOG_ENTRIES) {
    const oldest = recent.shift()!;
    older = coalesce(older, [oldest]);
    olderRevision = oldest.battleRevision ?? olderRevision;
  }
  const entries = before === log.recent.length
    ? coalesce(log.entries, [entry])
    : coalesce(older, recent);
  return { older, olderRevision, recent, entries };
}

function coalesce(base: OperationLogEntry[], updates: OperationLogEntry[]): OperationLogEntry[] {
  const rows = base.slice();
  const last: Partial<Record<LogLevel, number>> = {};
  rows.forEach(({ level }, index) => { last[level] = index; });
  for (const entry of updates) {
    const previous = rows[rows.length - 1];
    if (previous && operationLogEntriesEqual(previous, entry)) continue;

    const index = last[entry.level];
    const key = operationLogCoalesceKey(entry.message);
    if (
      key && index !== undefined && index >= rows.length - MAX_OPERATION_LOG_ENTRIES &&
      rows[index].runId === entry.runId && operationLogCoalesceKey(rows[index].message) === key
    ) {
      rows[index] = entry;
    } else {
      last[entry.level] = rows.length;
      rows.push(entry);
    }
  }
  return trimOperationLogs(rows);
}

function operationLogEntriesEqual(
  left: OperationLogEntry,
  right: OperationLogEntry,
): boolean {
  return (
    left.runId === right.runId &&
    left.time === right.time &&
    left.message === right.message &&
    left.level === right.level &&
    JSON.stringify(left.attack ?? null) === JSON.stringify(right.attack ?? null) &&
    JSON.stringify(left.action ?? null) === JSON.stringify(right.action ?? null)
  );
}

function trimOperationLogs(logs: OperationLogEntry[]): OperationLogEntry[] {
  if (logs.length <= MAX_OPERATION_LOG_ENTRIES) return logs;
  return logs.slice(logs.length - MAX_OPERATION_LOG_ENTRIES);
}
