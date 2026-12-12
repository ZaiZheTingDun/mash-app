import type { Update } from "@tauri-apps/plugin-updater";
import { UpdateLogPanel } from "./UpdateLogPanel";
import { useState, useEffect, useCallback, useMemo, useRef } from "react";
import { Avatar, Box, Flex, Text, Popover, Button, Spinner, Checkbox, IconButton, Dialog, DropdownMenu, TextField } from "@radix-ui/themes";
import {
  HamburgerMenuIcon,
  Link2Icon,
  DesktopIcon,
  MagnifyingGlassIcon,
  MoonIcon,
  PersonIcon,
  SunIcon,
  Cross1Icon,
  ClockIcon,
  ReaderIcon,
} from "@radix-ui/react-icons";
import { convertFileSrc, invoke, listen } from "../../tauri";
import type {
  ActionLogMeta,
  OperationLogEntry,
  AttackLogMeta,
  CommandCodeLog,
} from "../../operationLog";
import {
  useServantSkillIcons,
  type SkillIcons,
} from "../team/useServantSkillIcons";
import { SERVERS, SERVER_LABELS, isServer, type Server } from "../../types/server";
import type { Servant } from "../../types/servant";
import type { AppTheme, AppThemePreference } from "../../types/theme";
import { isAutomationRunning, type AutomationStatus } from "../../types/automation";
import type {
  BattleDailyStatistics,
  BattleRunStatus,
} from "../../types/battleRunStatus";
import { BattleRunStatusPanel } from "./BattleRunStatusPanel";
import { RecognitionDiagnosticActions } from "./RecognitionDiagnosticActions";
import { EmulatorSelector } from "./EmulatorSelector";
import { SupportAuthorDialog } from "./SupportAuthorDialog";
import { ProfileMenu } from "../profiles/ProfileMenu";

type LogLevel = "info" | "warn" | "debug" | "localDebug";

interface AdbStatus {
  connected: boolean;
  deviceName: string | null;
}

interface AdbDevicePreview {
  serial: string;
  description: string;
  previewPath: string;
  selected: boolean;
  selectedMumu: boolean;
}

interface AdbResetResult {
  serial: string;
  ok: boolean;
  message: string;
}

interface AutomationStatusEvent {
  state: string;
  status: AutomationStatus;
}

const POLL_INTERVAL_MS = 3000;
const COMMAND_CARD_LABELS = ["指令卡一", "指令卡二", "指令卡三", "指令卡四", "指令卡五"];

function useOperationLogFaces(
  operationLogs: OperationLogEntry[],
  servantById: Map<number, Servant>
): Record<number, string | null> {
  const [faces, setFaces] = useState<Record<number, string | null>>({});
  const requests = useMemo(() => {
    const ids = new Set<number>();
    for (const entry of operationLogs) {
      const attack = entry.attack;
      if (attack) {
        attack.frontServantIds.forEach((id) => {
          if (id != null) ids.add(id);
        });
        attack.candidateServantIds?.forEach((id) => ids.add(id));
        attack.commandCards?.forEach((card) => {
          if (card.servantId != null) ids.add(card.servantId);
        });
        if (attack.selectedPick?.servantId != null) ids.add(attack.selectedPick.servantId);
      }
      const action = entry.action;
      if (!action) continue;
      if (action.kind === "servantSkill" && action.servantId != null) {
        ids.add(action.servantId);
      }
      if (
        (action.kind === "servantSkill"
          || action.kind === "equipmentSkill"
          || action.kind === "commandSpell")
        && action.targetServantId != null
      ) {
        ids.add(action.targetServantId);
      }
      if (action.kind === "orderChange") {
        if (action.frontServantId != null) ids.add(action.frontServantId);
        if (action.backServantId != null) ids.add(action.backServantId);
      }
      if (action.kind === "skippedAction" && action.servantId != null) {
        ids.add(action.servantId);
      }
    }
    return Array.from(ids)
      .map((servantId) => {
        const servant = servantById.get(servantId);
        return {
          servantId,
          faceId: servant?.faceId ?? null,
        };
      })
      .sort((a, b) => a.servantId - b.servantId);
  }, [operationLogs, servantById]);
  const key = JSON.stringify(requests);

  useEffect(() => {
    const parsed = JSON.parse(key) as typeof requests;
    const missing = parsed.filter(({ servantId }) => !(servantId in faces));
    if (missing.length === 0) return;
    let cancelled = false;
    Promise.all(
      missing.map((request) =>
        invoke<string | null>("get_servant_face_path", {
          servantId: request.servantId,
          faceId: request.faceId,
        })
          .then((path) => [request.servantId, path ? convertFileSrc(path) : null] as const)
          .catch(() => [request.servantId, null] as const)
      )
    ).then((results) => {
      if (cancelled) return;
      setFaces((prev) => {
        const next = { ...prev };
        for (const [servantId, src] of results) next[servantId] = src;
        return next;
      });
    });
    return () => {
      cancelled = true;
    };
    // Keep this effect keyed by the request set; including `faces`
    // would refetch after every cache fill.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  return faces;
}

function servantName(servantById: Map<number, Servant>, servantId: number | null | undefined): string {
  if (servantId == null) return "未识别从者";
  const servant = servantById.get(servantId);
  return servant?.name_cn_server || servant?.name_cn || `从者 ${servantId}`;
}

function OperationLogFace({
  servantId,
  servantById,
  faceSrcByServantId,
  muted = false,
  highlighted = false,
  stunned = false,
}: {
  servantId: number | null | undefined;
  servantById: Map<number, Servant>;
  faceSrcByServantId: Record<number, string | null>;
  muted?: boolean;
  highlighted?: boolean;
  stunned?: boolean;
}) {
  const name = servantName(servantById, servantId);
  const label = stunned ? `无法行动：${name}` : name;
  const src = servantId != null ? faceSrcByServantId[servantId] : null;
  return (
    <span
      className={[
        "operation-log-face",
        muted ? "operation-log-face--muted" : "",
        highlighted ? "operation-log-face--highlighted" : "",
        stunned ? "operation-log-face--stunned" : "",
      ].filter(Boolean).join(" ")}
      aria-label={label}
      title={label}
    >
      <Avatar
        src={src ?? undefined}
        alt=""
        fallback={<PersonIcon width={13} height={13} aria-hidden />}
        radius="none"
        size="1"
        draggable={false}
      />
    </span>
  );
}

function SuitDot({ suit }: { suit: string | null | undefined }) {
  const normalized = suit === "a" || suit === "b" || suit === "q" ? suit : "unknown";
  return (
    <span
      className={`operation-log-suit-dot operation-log-suit-dot--${normalized}`}
      aria-label={suitLabel(suit)}
      title={suitLabel(suit)}
    />
  );
}

function suitLabel(suit: string | null | undefined): string {
  if (suit === "q") return "Quick";
  if (suit === "a") return "Arts";
  if (suit === "b") return "Buster";
  return "未知色卡";
}

function CommandCodeLogIcon({ code }: { code: CommandCodeLog }) {
  const [failedPath, setFailedPath] = useState<string>();
  const label = code.name?.trim() || `目标纹章 #${code.id}`;
  return <span className="operation-log-command-code" data-outcome={code.outcome} title={label}>
    {code.iconPath && failedPath !== code.iconPath
      ? <img src={convertFileSrc(code.iconPath)} alt={label} onError={() => setFailedPath(code.iconPath ?? undefined)} />
      : <span aria-label={label}>#{code.id}</span>}
  </span>;
}

function OperationLogMessage({
  entry,
  servantById,
  faceSrcByServantId,
  skillIcons,
}: {
  entry: OperationLogEntry;
  servantById: Map<number, Servant>;
  faceSrcByServantId: Record<number, string | null>;
  skillIcons: Record<string, SkillIcons>;
}) {
  if (entry.action) {
    return (
      <ActionLogMessage
        action={entry.action}
        message={entry.message}
        servantById={servantById}
        faceSrcByServantId={faceSrcByServantId}
        skillIcons={skillIcons}
      />
    );
  }
  const attack = entry.attack;
  if (!attack) return <>{entry.message}</>;
  if (attack.commandCode?.outcome === "strictSkip") {
    return <span className="operation-log-rich">
      <SuitDot suit={attack.commandCode.suit} /><CommandCodeLogIcon code={attack.commandCode} />
      <span>{entry.message}</span>
    </span>;
  }
  if (attack.selectedPick) {
    return (
      <SelectedPickLogMessage
        attack={attack}
        servantById={servantById}
        faceSrcByServantId={faceSrcByServantId}
      />
    );
  }
  if (attack.readyNpSlots) {
    return (
      <ReadyNpLogMessage
        attack={attack}
        servantById={servantById}
        faceSrcByServantId={faceSrcByServantId}
      />
    );
  }
  if (attack.commandCards) {
    return (
      <CommandCardsLogMessage
        attack={attack}
        servantById={servantById}
        faceSrcByServantId={faceSrcByServantId}
      />
    );
  }
  if (attack.candidateServantIds) {
    return (
      <span className="operation-log-rich">
        <span>指令卡候选从者:</span>
        <span className="operation-log-face-row">
          {attack.candidateServantIds.map((servantId, index) => (
            <OperationLogFace
              key={`${servantId}-${index}`}
              servantId={servantId}
              servantById={servantById}
              faceSrcByServantId={faceSrcByServantId}
            />
          ))}
        </span>
      </span>
    );
  }
  return <>{entry.message}</>;
}

function ActionLogMessage({
  action,
  message,
  servantById,
  faceSrcByServantId,
  skillIcons,
}: {
  action: ActionLogMeta;
  message: string;
  servantById: Map<number, Servant>;
  faceSrcByServantId: Record<number, string | null>;
  skillIcons: Record<string, SkillIcons>;
}) {
  if (action.kind === "servantSkill") {
    return (
      <span className="operation-log-rich">
        <span>从者技能:</span>
        <OperationLogFace
          servantId={action.servantId}
          servantById={servantById}
          faceSrcByServantId={faceSrcByServantId}
        />
        <OperationLogSkillIcon
          servantId={action.servantId}
          skillIndex={action.skillIndex}
          servantById={servantById}
          skillIcons={skillIcons}
        />
        <ActionTarget
          servantId={action.targetServantId}
          servantById={servantById}
          faceSrcByServantId={faceSrcByServantId}
        />
      </span>
    );
  }
  if (action.kind === "equipmentSkill") {
    return (
      <span className="operation-log-rich">
        <span>御主技能:</span>
        <span
          className="operation-log-skill-icon operation-log-skill-icon--fallback"
          aria-label={`御主技能 ${action.skillIndex + 1}`}
          title={`御主技能 ${action.skillIndex + 1}`}
        >
          御{action.skillIndex + 1}
        </span>
        <ActionTarget
          servantId={action.targetServantId}
          servantById={servantById}
          faceSrcByServantId={faceSrcByServantId}
        />
      </span>
    );
  }
  if (action.kind === "commandSpell") {
    return (
      <span className="operation-log-rich">
        <span>令咒:</span>
        <span className="operation-log-skill-icon operation-log-skill-icon--command">
          令
        </span>
        <span>{action.spell === "np_release" ? "宝具解放" : "灵基复原"}</span>
        <ActionTarget
          servantId={action.targetServantId}
          servantById={servantById}
          faceSrcByServantId={faceSrcByServantId}
        />
      </span>
    );
  }
  if (action.kind === "orderChange") {
    return (
      <span className="operation-log-rich">
        <span>Order Change:</span>
        <OperationLogFace
          servantId={action.frontServantId}
          servantById={servantById}
          faceSrcByServantId={faceSrcByServantId}
        />
        <span>↔</span>
        <OperationLogFace
          servantId={action.backServantId}
          servantById={servantById}
          faceSrcByServantId={faceSrcByServantId}
        />
      </span>
    );
  }
  return (
    <span className="operation-log-rich">
      <span>{message}</span>
      <OperationLogFace
        servantId={action.servantId}
        servantById={servantById}
        faceSrcByServantId={faceSrcByServantId}
      />
    </span>
  );
}

function OperationLogSkillIcon({
  servantId,
  skillIndex,
  servantById,
  skillIcons,
}: {
  servantId: number | null;
  skillIndex: number;
  servantById: Map<number, Servant>;
  skillIcons: Record<string, SkillIcons>;
}) {
  const servant = servantId == null ? null : servantById.get(servantId) ?? null;
  const entry = servant ? skillIcons[servant.variantKey]?.[skillIndex] : null;
  const label = entry?.name || `技能 ${skillIndex + 1}`;
  return (
    <span className="operation-log-skill-icon" aria-label={label} title={label}>
      <Avatar
        src={entry?.src ?? undefined}
        alt=""
        fallback={String(skillIndex + 1)}
        radius="small"
        size="1"
        draggable={false}
      />
    </span>
  );
}

function ActionTarget({
  servantId,
  servantById,
  faceSrcByServantId,
}: {
  servantId: number | null;
  servantById: Map<number, Servant>;
  faceSrcByServantId: Record<number, string | null>;
}) {
  if (servantId == null) return null;
  return (
    <>
      <span>→</span>
      <OperationLogFace
        servantId={servantId}
        servantById={servantById}
        faceSrcByServantId={faceSrcByServantId}
      />
    </>
  );
}

function CommandCardsLogMessage({
  attack,
  servantById,
  faceSrcByServantId,
}: {
  attack: AttackLogMeta;
  servantById: Map<number, Servant>;
  faceSrcByServantId: Record<number, string | null>;
}) {
  return (
    <span className="operation-log-rich">
      <span>指令卡:</span>
      <span className="operation-log-card-list">
        {attack.commandCards?.map((card, index) => (
          <span className="operation-log-card-item" key={`${card.slot}-${index}`}>
            <OperationLogFace
              servantId={card.servantId}
              servantById={servantById}
              faceSrcByServantId={faceSrcByServantId}
              stunned={card.isStunned}
            />
            <SuitDot suit={card.suit} />
          </span>
        ))}
      </span>
    </span>
  );
}

function ReadyNpLogMessage({
  attack,
  servantById,
  faceSrcByServantId,
}: {
  attack: AttackLogMeta;
  servantById: Map<number, Servant>;
  faceSrcByServantId: Record<number, string | null>;
}) {
  const ready = new Set(attack.readyNpSlots ?? []);
  return (
    <span className="operation-log-rich">
      <span>宝具就绪:</span>
      <span className="operation-log-face-row">
        {attack.frontServantIds.map((servantId, index) => (
          <OperationLogFace
            key={index}
            servantId={servantId}
            servantById={servantById}
            faceSrcByServantId={faceSrcByServantId}
            muted={!ready.has(index)}
            highlighted={ready.has(index)}
          />
        ))}
      </span>
    </span>
  );
}

function SelectedPickLogMessage({
  attack,
  servantById,
  faceSrcByServantId,
}: {
  attack: AttackLogMeta;
  servantById: Map<number, Servant>;
  faceSrcByServantId: Record<number, string | null>;
}) {
  const pick = attack.selectedPick;
  if (!pick) return null;
  const servantId = pick.servantId ?? attack.frontServantIds[pick.slot] ?? null;
  return (
    <span className="operation-log-rich">
      <span>{pick.step}/{pick.total} 选择</span>
      <PrioritySource
        value={pick.fromPriority}
        attack={attack}
        servantById={servantById}
        faceSrcByServantId={faceSrcByServantId}
      />
      <span>→</span>
      {pick.kind === "np" ? (
        <span className="operation-log-pick-result">
          <span>宝具</span>
          <OperationLogFace
            servantId={servantId}
            servantById={servantById}
            faceSrcByServantId={faceSrcByServantId}
          />
        </span>
      ) : (
        <span className="operation-log-pick-result">
          <span>{COMMAND_CARD_LABELS[pick.slot] ?? `指令卡${pick.slot + 1}`}</span>
          <OperationLogFace
            servantId={servantId}
            servantById={servantById}
            faceSrcByServantId={faceSrcByServantId}
          />
          <SuitDot suit={pick.suit} />
          {attack.commandCode && <CommandCodeLogIcon code={attack.commandCode} />}
          {attack.commandCode?.outcome === "colorFallback" && <span>按颜色补选</span>}
        </span>
      )}
    </span>
  );
}

function PrioritySource({
  value,
  attack,
  servantById,
  faceSrcByServantId,
}: {
  value: string | null;
  attack: AttackLogMeta;
  servantById: Map<number, Servant>;
  faceSrcByServantId: Record<number, string | null>;
}) {
  const match = value?.match(/^servant_(\d+)_(np|buster|arts|quick|all)$/);
  if (!match) return <span>{value ?? "补位"}</span>;
  const slot = Number(match[1]) - 1;
  const kind = match[2];
  const suit = kind === "buster" ? "b" : kind === "arts" ? "a" : kind === "quick" ? "q" : null;
  return (
    <span className="operation-log-pick-result">
      <OperationLogFace
        servantId={attack.frontServantIds[slot] ?? null}
        servantById={servantById}
        faceSrcByServantId={faceSrcByServantId}
      />
      {kind === "np" ? <span>宝具</span> : suit ? <SuitDot suit={suit} /> : <span>任意卡</span>}
    </span>
  );
}

interface StatusBarProps {
  navigationDisabled?: boolean;
  onOpenSettings?: () => void;
  /** Wired by `App.tsx` to switch the main view to the CV debug page.
   * Optional so existing tests (and any callers that don't need the
   * shortcut) can still mount `<StatusBar />` with no props. */
  onOpenDebug?: () => void;
  theme?: AppTheme;
  themePreference?: AppThemePreference;
  onThemeChange?: (theme: AppThemePreference) => void;
  onServerChange?: (server: Server) => void;
  operationLogs?: OperationLogEntry[];
  servants?: Servant[];
  operationLogOpen?: boolean;
  onOperationLogOpenChange?: (open: boolean) => void;
  battleRunStatus?: BattleRunStatus | null;
  battleDailyStatistics?: BattleDailyStatistics | null;
  battleRunStatusOpen?: boolean;
  onBattleRunStatusOpenChange?: (open: boolean) => void;
  onStopBattle?: () => void;
  availableUpdate?: Pick<Update, "version" | "currentVersion" | "body"> | null;
  updateLogOpen?: boolean;
  onUpdateLogOpenChange?: (open: boolean) => void;
  updateInstallError?: string | null;
  updateChecking?: boolean;
  updateInstalling?: boolean;
  updateProgressText?: string | null;
  onInstallUpdate?: () => void;
  onShowUpdateRestart?: () => void;
  onLogEntry?: (message: string, level?: LogLevel) => void;
}

export function StatusBar({
  navigationDisabled = false,
  onOpenSettings,
  onOpenDebug,
  theme,
  themePreference,
  onThemeChange,
  onServerChange,
  operationLogs = [],
  servants = [],
  operationLogOpen = false,
  onOperationLogOpenChange,
  battleRunStatus = null,
  battleDailyStatistics = null,
  battleRunStatusOpen = false,
  onBattleRunStatusOpenChange,
  onStopBattle,
  availableUpdate,
  updateLogOpen = false,
  onUpdateLogOpenChange,
  updateInstallError,
  updateChecking = false,
  updateInstalling = false,
  updateProgressText,
  onInstallUpdate,
  onShowUpdateRestart,
  onLogEntry,
}: StatusBarProps = {}) {
  const [status, setStatus] = useState<AdbStatus>({ connected: false, deviceName: null });
  const [checking, setChecking] = useState(false);
  const [resettingAdb, setResettingAdb] = useState(false);
  const [deviceDialogOpen, setDeviceDialogOpen] = useState(false);
  const [emulatorDialogOpen, setEmulatorDialogOpen] = useState(false);
  const [emulatorSupported, setEmulatorSupported] = useState(false);
  const [deviceScanState, setDeviceScanState] = useState<"idle" | "loading" | "ready" | "empty" | "error">("idle");
  const [deviceScanError, setDeviceScanError] = useState<string | null>(null);
  const [devicePreviews, setDevicePreviews] = useState<AdbDevicePreview[]>([]);
  const [selectingSerial, setSelectingSerial] = useState<string | null>(null);
  const [manualDeviceOpen, setManualDeviceOpen] = useState(false);
  const [manualHost, setManualHost] = useState("127.0.0.1");
  const [manualPort, setManualPort] = useState("5555");
  const [manualDeviceBusy, setManualDeviceBusy] = useState(false);
  const [manualDeviceError, setManualDeviceError] = useState<string | null>(null);
  const manualDeviceDismissedRef = useRef(false);
  const [server, setServer] = useState<Server>("JP");
  // The server selector must be locked while the runner is mid-run: the
  // sidecar already pinned templates / OCR for the previous server when
  // it spawned, so flipping the global setting now would silently
  // desync. Every automation runner pins server-specific OCR/templates,
  // so any active runner should lock the selector until it exits.
  const [battleRunnerRunning, setBattleRunnerRunning] = useState(false);
  const [enhancementRunnerRunning, setEnhancementRunnerRunning] = useState(false);
  const [ceEnhancementRunnerRunning, setCeEnhancementRunnerRunning] = useState(false);
  const [friendPointSummonRunnerRunning, setFriendPointSummonRunnerRunning] =
    useState(false);
  // Debug entries (CV anchor positions, swipe distances, …) are
  // hidden by default to keep the operation log readable during a
  // normal run; flip this toggle to surface them for triage.
  const [showDebugLogs, setShowDebugLogs] = useState(false);
  const logEndRef = useRef<HTMLDivElement>(null);
  const adbPollRef = useRef<Promise<void> | null>(null);
  const adbStatusRevisionRef = useRef(0);
  const runnerRunning =
    battleRunnerRunning ||
    enhancementRunnerRunning ||
    ceEnhancementRunnerRunning ||
    friendPointSummonRunnerRunning;
  const servantById = useMemo(() => {
    const byId = new Map<number, Servant>();
    for (const servant of servants) {
      if (!byId.has(servant.id)) byId.set(servant.id, servant);
    }
    return byId;
  }, [servants]);
  const operationLogFaces = useOperationLogFaces(operationLogs, servantById);
  const operationLogSkillServants = useMemo(() => {
    const ids = new Set<number>();
    for (const entry of operationLogs) {
      if (entry.action?.kind === "servantSkill" && entry.action.servantId != null) {
        ids.add(entry.action.servantId);
      }
    }
    return Array.from(ids)
      .map((id) => servantById.get(id) ?? null)
      .filter((servant): servant is Servant => servant != null);
  }, [operationLogs, servantById]);
  const operationLogSkillIcons = useServantSkillIcons(operationLogSkillServants);

  const visibleOperationLogs = useMemo(
    () => {
      const localDebugVisible = import.meta.env.DEV;
      return operationLogs.filter((entry) => {
        if (entry.level === "localDebug") return showDebugLogs && localDebugVisible;
        if (entry.level === "debug") return showDebugLogs;
        return true;
      });
    },
    [operationLogs, showDebugLogs],
  );
  useEffect(() => {
    invoke<Server>("get_server").then((value) => {
      setServer(value);
      onServerChange?.(value);
    }).catch(() => {});
  }, [onServerChange]);

  const pollAdb = useCallback(() => {
    if (adbPollRef.current) return adbPollRef.current;
    const revision = adbStatusRevisionRef.current;
    const request = invoke<AdbStatus | null>("check_adb")
      .then((nextStatus) => {
        if (nextStatus && revision === adbStatusRevisionRef.current) setStatus(nextStatus);
      })
      .catch(() => {
        if (revision === adbStatusRevisionRef.current) {
          setStatus({ connected: false, deviceName: null });
        }
      })
      .finally(() => { adbPollRef.current = null; });
    adbPollRef.current = request;
    return request;
  }, []);

  useEffect(() => {
    pollAdb();
    const id = setInterval(pollAdb, POLL_INTERVAL_MS);
    return () => clearInterval(id);
  }, [pollAdb]);

  useEffect(() => {
    const unlistenBattle = listen<AutomationStatusEvent>(
      "automation-status",
      (event) => {
        setBattleRunnerRunning(isAutomationRunning(event.payload));
      }
    );
    const unlistenEnhancement = listen<AutomationStatusEvent>(
      "enhancement-automation-status",
      (event) => {
        setEnhancementRunnerRunning(isAutomationRunning(event.payload));
      }
    );
    const unlistenCeEnhancement = listen<AutomationStatusEvent>(
      "craft-essence-enhancement-automation-status",
      (event) => {
        setCeEnhancementRunnerRunning(isAutomationRunning(event.payload));
      }
    );
    const unlistenFriendPointSummon = listen<AutomationStatusEvent>(
      "friend-point-summon-automation-status",
      (event) => {
        setFriendPointSummonRunnerRunning(isAutomationRunning(event.payload));
      }
    );
    return () => {
      unlistenBattle.then((fn) => fn());
      unlistenEnhancement.then((fn) => fn());
      unlistenCeEnhancement.then((fn) => fn());
      unlistenFriendPointSummon.then((fn) => fn());
    };
  }, []);

  useEffect(() => {
    const unlisten = listen<string>("adb-reset-status", (event) => {
      onLogEntry?.(event.payload);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [onLogEntry]);

  const handleConnect = useCallback(() => {
    setChecking(true);
    pollAdb()
      .finally(() => setChecking(false));
  }, [pollAdb]);

  const refreshDevicePreviews = useCallback(() => {
    setDeviceScanState("loading");
    setDeviceScanError(null);
    setDevicePreviews([]);
    invoke<AdbDevicePreview[]>("refresh_adb_devices_with_previews")
      .then((devices) => {
        setDevicePreviews(devices);
        setDeviceScanState(devices.length > 0 ? "ready" : "empty");
        const selected = devices.find((device) => device.selected);
        if (selected) {
          adbStatusRevisionRef.current += 1;
          setStatus({ connected: true, deviceName: selected.serial });
        }
      })
      .catch((err) => {
        setDeviceScanError(String(err));
        setDeviceScanState("error");
      });
  }, []);

  const handleSelectDevice = useCallback((serial: string) => {
    setSelectingSerial(serial);
    invoke<AdbStatus>("select_adb_device", { serial })
      .then((nextStatus) => {
        adbStatusRevisionRef.current += 1;
        setStatus(nextStatus);
        setDeviceDialogOpen(false);
      })
      .catch((err) => {
        setDeviceScanError(String(err));
        setDeviceScanState("error");
      })
      .finally(() => setSelectingSerial(null));
  }, []);

  const handleManualDeviceOpenChange = useCallback((open: boolean) => {
    if (!open) manualDeviceDismissedRef.current = true;
    setManualDeviceOpen(open);
  }, []);

  const handleManualAddDevice = useCallback(() => {
    if (manualDeviceBusy) return;
    manualDeviceDismissedRef.current = false;
    setManualDeviceBusy(true);
    setManualDeviceError(null);
    invoke<string>("connect_adb_device", { host: manualHost, port: manualPort })
      .then(() => {
        if (manualDeviceDismissedRef.current) return;
        setManualDeviceOpen(false);
        refreshDevicePreviews();
      })
      .catch((err) => {
        if (!manualDeviceDismissedRef.current) setManualDeviceError(String(err));
      })
      .finally(() => setManualDeviceBusy(false));
  }, [manualDeviceBusy, manualHost, manualPort, refreshDevicePreviews]);

  const handleResetAdb = useCallback(() => {
    const revision = adbStatusRevisionRef.current;
    setResettingAdb(true);
    onOperationLogOpenChange?.(true);
    invoke<AdbResetResult>("reset_adb_connection")
      .then(({ message }) => {
        onLogEntry?.(message);
        if (revision === adbStatusRevisionRef.current) pollAdb();
      })
      .catch((err) => {
        onLogEntry?.(`ADB 连接重置失败：${String(err)}`);
      })
      .finally(() => setResettingAdb(false));
  }, [onLogEntry, onOperationLogOpenChange, pollAdb]);

  const handleServerChange = useCallback((value: string) => {
    if (!isServer(value) || value === server) return;
    invoke("set_server", { value }).then(() => {
      setServer(value);
      onServerChange?.(value);
    }).catch((err) => {
      console.error("set_server failed", err);
    });
  }, [onServerChange, server]);

  const handleThemeToggle = useCallback(() => {
    if (!theme || !onThemeChange) return;
    const currentPreference = themePreference ?? theme;
    const nextPreference =
      currentPreference === "light"
        ? "dark"
        : currentPreference === "dark"
          ? "system"
          : "light";
    onThemeChange(nextPreference);
  }, [theme, themePreference, onThemeChange]);

  useEffect(() => {
    if (!operationLogOpen) return;
    logEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [visibleOperationLogs, operationLogOpen]);

  return (
    <>
      <EmulatorSelector
        disabled={runnerRunning}
        open={emulatorDialogOpen}
        onOpenChange={setEmulatorDialogOpen}
        onSupportChange={setEmulatorSupported}
      />
      <Dialog.Root open={deviceDialogOpen} onOpenChange={setDeviceDialogOpen}>
        <Dialog.Content maxWidth="720px" className="adb-device-dialog">
          <Flex align="center" justify="between" gap="3" mb="3">
            <Box>
              <Dialog.Title>选择 ADB 设备</Dialog.Title>
              <Dialog.Description size="2" color="gray">
                选择后会保存该连接，下次优先使用。
              </Dialog.Description>
            </Box>
            <Flex align="center" gap="2">
              <Button
                size="1"
                variant="soft"
                color="gray"
                disabled={deviceScanState === "loading" || selectingSerial != null || manualDeviceBusy}
                onClick={() => {
                  setManualDeviceOpen(true);
                  setManualDeviceError(null);
                }}
              >
                <Link2Icon width={14} height={14} />
                手动添加
              </Button>
              <Button
                size="1"
                variant="soft"
                color="gray"
                disabled={deviceScanState === "loading" || selectingSerial != null}
                onClick={refreshDevicePreviews}
              >
                {deviceScanState === "loading" ? <Spinner size="1" /> : <Link2Icon width={14} height={14} />}
                重新扫描
              </Button>
            </Flex>
          </Flex>

          {deviceScanState === "loading" && (
            <Flex direction="column" align="center" justify="center" gap="3" className="adb-device-dialog-state">
              <Spinner size="3" />
              <Text size="2" color="gray">正在读取现有 ADB 设备…</Text>
            </Flex>
          )}

          {deviceScanState === "empty" && (
            <Flex direction="column" align="center" justify="center" gap="3" className="adb-device-dialog-state">
              <DesktopIcon width={28} height={28} style={{ color: "var(--gray-9)" }} />
              <Text size="2" color="gray">未检测到可用 ADB 设备</Text>
              <Button size="1" variant="soft" onClick={refreshDevicePreviews}>重新扫描</Button>
            </Flex>
          )}

          {deviceScanState === "error" && (
            <Flex direction="column" align="center" justify="center" gap="3" className="adb-device-dialog-state">
              <Text size="2" color="red">{deviceScanError ?? "读取 ADB 设备失败"}</Text>
              <Button size="1" variant="soft" onClick={refreshDevicePreviews}>重新扫描</Button>
            </Flex>
          )}

          {deviceScanState === "ready" && (
            <Box>
              {devicePreviews.length === 1 && devicePreviews[0].selected && (
                <Text size="2" color="gray" as="p" mb="2">
                  已自动选择：{devicePreviews[0].serial}
                </Text>
              )}
              <div className="adb-device-grid">
                {devicePreviews.map((device) => (
                  <button
                    key={device.serial}
                    type="button"
                    className={`adb-device-card ${device.selected ? "adb-device-card--selected" : ""}`}
                    disabled={selectingSerial != null}
                    onClick={() => handleSelectDevice(device.serial)}
                  >
                    <span className="adb-device-preview">
                      <img src={convertFileSrc(device.previewPath)} alt={`${device.serial} 截图`} />
                    </span>
                    <span className="adb-device-meta">
                      <span className="adb-device-serial">{device.serial}</span>
                      {device.description && (
                        <span className="adb-device-description">{device.description}</span>
                      )}
                      {device.selectedMumu && <span className="adb-device-mumu">所选 MuMu 设备</span>}
                      {device.selected && <span className="adb-device-selected">当前选择</span>}
                    </span>
                    {selectingSerial === device.serial && (
                      <span className="adb-device-card-spinner"><Spinner size="1" /></span>
                    )}
                  </button>
                ))}
              </div>
            </Box>
          )}
        </Dialog.Content>
      </Dialog.Root>

      <Dialog.Root open={manualDeviceOpen} onOpenChange={handleManualDeviceOpenChange}>
        <Dialog.Content maxWidth="360px">
          <Dialog.Title>手动添加 ADB 设备</Dialog.Title>
          <Dialog.Description size="2" color="gray">
            输入设备的 IP 地址或主机名及 ADB 端口。
          </Dialog.Description>
          <form onSubmit={(event) => {
            event.preventDefault();
            handleManualAddDevice();
          }}>
            <Flex gap="2" mt="3">
              <Flex direction="column" gap="1" flexGrow="1" minWidth="0">
                <Text as="label" htmlFor="manual-adb-host" size="2">地址</Text>
                <TextField.Root
                  id="manual-adb-host"
                  size="2"
                  value={manualHost}
                  autoCapitalize="none"
                  spellCheck={false}
                  disabled={manualDeviceBusy}
                  onChange={(event) => setManualHost(event.target.value)}
                />
              </Flex>
              <Flex direction="column" gap="1" width="88px" flexShrink="0">
                <Text as="label" htmlFor="manual-adb-port" size="2">端口</Text>
                <TextField.Root
                  id="manual-adb-port"
                  size="2"
                  value={manualPort}
                  inputMode="numeric"
                  disabled={manualDeviceBusy}
                  onChange={(event) => setManualPort(event.target.value)}
                />
              </Flex>
            </Flex>
            {manualDeviceError && (
              <Text size="1" color="red" as="p" mt="2" role="alert">{manualDeviceError}</Text>
            )}
            <Flex justify="end" gap="2" mt="4">
              <Dialog.Close>
                <Button type="button" size="2" variant="soft" color="gray">
                  {manualDeviceBusy ? "关闭" : "取消"}
                </Button>
              </Dialog.Close>
              <Button type="submit" size="2" disabled={manualDeviceBusy}>
                {manualDeviceBusy ? <Spinner size="1" /> : null}
                添加
              </Button>
            </Flex>
          </form>
        </Dialog.Content>
      </Dialog.Root>

      {operationLogOpen && (
        <Box className="operation-log-panel">
          <Flex align="center" justify="between" className="operation-log-header">
            <Text size="1" weight="bold">操作日志</Text>
            <Flex align="center" gap="2">
              <RecognitionDiagnosticActions />
              <label className="operation-log-debug-toggle">
                <Checkbox
                  size="1"
                  checked={showDebugLogs}
                  onCheckedChange={(checked) => setShowDebugLogs(checked === true)}
                />
                <Text size="1">显示调试</Text>
              </label>
              <IconButton
                variant="ghost"
                color="gray"
                aria-label="关闭操作日志"
                onClick={() => onOperationLogOpenChange?.(false)}
              >
                <Cross1Icon width={15} height={15} />
              </IconButton>
            </Flex>
          </Flex>
          <Box className="operation-log-list">
            {visibleOperationLogs.length === 0 && (
              <Text size="2" className="operation-log-placeholder">
                {operationLogs.length === 0 ? "等待启动…" : "没有可见日志（开启显示调试查看更多）"}
              </Text>
            )}
            {visibleOperationLogs.map((entry, index) => (
              <div
                key={index}
                className={[
                  "operation-log-entry",
                  entry.level === "warn" ? "operation-log-entry--warn" : "",
                  entry.level === "debug" || entry.level === "localDebug"
                    ? "operation-log-entry--debug"
                    : "",
                ].filter(Boolean).join(" ")}
              >
                <span className="operation-log-time">{entry.time}</span>
                <span className="operation-log-msg">
                  <OperationLogMessage
                    entry={entry}
                    servantById={servantById}
                    faceSrcByServantId={operationLogFaces}
                    skillIcons={operationLogSkillIcons}
                  />
                </span>
              </div>
            ))}
            <div ref={logEndRef} />
          </Box>
        </Box>
      )}
      {battleRunStatusOpen && (
        <BattleRunStatusPanel
          status={battleRunStatus}
          dailyStatistics={battleDailyStatistics}
          onStop={onStopBattle}
          onClose={() => onBattleRunStatusOpenChange?.(false)}
        />
      )}
      {availableUpdate && updateLogOpen && (
        <UpdateLogPanel
          version={availableUpdate.version}
          currentVersion={availableUpdate.currentVersion}
          notes={availableUpdate.body}
          error={updateInstallError}
          onClose={() => onUpdateLogOpenChange?.(false)}
        />
      )}
      <Flex className="status-bar" align="center" justify="between">
        <Flex align="center">
          <ProfileMenu onOpenSettings={onOpenSettings} settingsDisabled={navigationDisabled} />
          <Button
            type="button"
            size="1"
            variant="solid"
            color="gray"
            className="status-log-btn"
            aria-pressed={operationLogOpen}
            onClick={() => onOperationLogOpenChange?.(!operationLogOpen)}
          >
            <HamburgerMenuIcon width={14} height={14} />
            <Text size="1">操作日志</Text>
          </Button>
          <Button
            type="button"
            size="1"
            variant="solid"
            color="gray"
            className="status-run-btn"
            aria-pressed={battleRunStatusOpen}
            onClick={() => onBattleRunStatusOpenChange?.(!battleRunStatusOpen)}
          >
            <ClockIcon width={14} height={14} />
            <Text size="1">
              运行状态
              {battleRunStatus != null
                ? `（${battleRunStatus.completedRuns}${
                    battleRunStatus.maxRuns != null ? `/${battleRunStatus.maxRuns}` : ""
                  } 次）`
                : ""}
            </Text>
          </Button>
          {availableUpdate && (
            <Button
              type="button"
              size="1"
              variant="solid"
              color="gray"
              className="status-log-btn"
              aria-pressed={updateLogOpen}
              onClick={() => onUpdateLogOpenChange?.(!updateLogOpen)}
            >
              <ReaderIcon width={14} height={14} />
              <Text size="1">更新日志</Text>
            </Button>
          )}
        </Flex>

        <Flex align="center" justify="end" gap="1">
          {availableUpdate && (
            <Button
              type="button"
              size="1"
              variant="solid"
              className="status-update-btn"
              disabled={updateInstalling || updateChecking}
              onClick={onInstallUpdate}
            >
              {updateInstalling || updateChecking ? <Spinner size="1" /> : null}
              <Text size="1">
                {updateInstalling
                  ? updateProgressText ?? "更新中…"
                  : updateChecking
                    ? "检测中…"
                  : "更新"}
              </Text>
            </Button>
          )}
          {onShowUpdateRestart && (
            <Button type="button" size="1" className="status-update-btn" onClick={onShowUpdateRestart}>
              <Text size="1">重启生效</Text>
            </Button>
          )}
          <SupportAuthorDialog />
          {onOpenDebug && (
            <Button
              type="button"
              size="1"
              variant="solid"
              color="gray"
              className="status-debug-btn"
              disabled={navigationDisabled}
              onClick={onOpenDebug}
            >
              <MagnifyingGlassIcon width={12} height={12} />
              <Text size="1">CV 调试</Text>
            </Button>
          )}
          {theme && onThemeChange && (
            <Button
              type="button"
              size="1"
              variant="solid"
              color="gray"
              className="status-theme-btn"
              aria-label={`切换主题模式，当前${
                themePreference === "system"
                  ? "跟随系统"
                  : theme === "dark"
                    ? "深色"
                    : "浅色"
              }`}
              onClick={handleThemeToggle}
            >
              {themePreference === "system" ? (
                <DesktopIcon width={12} height={12} />
              ) : theme === "dark" ? (
                <MoonIcon width={12} height={12} />
              ) : (
                <SunIcon width={12} height={12} />
              )}
              <Text size="1">
                {themePreference === "system"
                  ? "系统"
                  : theme === "dark"
                    ? "深色"
                  : "浅色"}
              </Text>
            </Button>
          )}
          <DropdownMenu.Root>
            <DropdownMenu.Trigger>
              <Button
                type="button"
                size="1"
                variant="solid"
                color="gray"
                className="status-server-btn"
                disabled={runnerRunning}
              >
                <Text size="1">{SERVER_LABELS[server]}</Text>
              </Button>
            </DropdownMenu.Trigger>
            <DropdownMenu.Content>
              <DropdownMenu.RadioGroup value={server} onValueChange={handleServerChange}>
                {SERVERS.map((option) => (
                  <DropdownMenu.RadioItem key={option} value={option}>
                    {SERVER_LABELS[option]}
                  </DropdownMenu.RadioItem>
                ))}
              </DropdownMenu.RadioGroup>
            </DropdownMenu.Content>
          </DropdownMenu.Root>
          <Popover.Root>
            <Popover.Trigger>
              <Button type="button" size="1" variant="solid" color="gray" className="status-trigger">
                <span
                  className={`status-dot ${status.connected ? "connected" : "disconnected"}`}
                />
                <Text size="1" className="status-label">
                  {status.connected ? "游戏已连接" : "游戏未连接"}
                </Text>
              </Button>
            </Popover.Trigger>
            <Popover.Content side="top" align="end" size="1" className="status-popover">
              <Flex direction="column" gap="3">
                <Button
                  size="1"
                  variant="soft"
                  disabled={deviceScanState === "loading"}
                  onClick={() => {
                    setDeviceDialogOpen(true);
                    refreshDevicePreviews();
                  }}
                >
                  {deviceScanState === "loading" ? <Spinner size="1" /> : <DesktopIcon width={14} height={14} />}
                  选择设备
                </Button>

                {emulatorSupported && (
                  <Button size="1" variant="soft" disabled={runnerRunning}
                    onClick={() => setEmulatorDialogOpen(true)}>
                    <DesktopIcon width={14} height={14} />选择模拟器
                  </Button>
                )}

                <Button
                  size="1"
                  variant="soft"
                  color="gray"
                  disabled={resettingAdb}
                  onClick={handleResetAdb}
                >
                  {resettingAdb ? <Spinner size="1" /> : <Link2Icon width={14} height={14} />}
                  {resettingAdb ? "重置中…" : "重置 ADB"}
                </Button>

                {status.connected ? (
                  <Flex align="center" gap="2">
                    <DesktopIcon width={14} height={14} style={{ color: "var(--gray-10)", flexShrink: 0 }} />
                    <Text size="2" weight="medium">{status.deviceName}</Text>
                  </Flex>
                ) : (
                  <Flex direction="column" gap="2">
                    <Text size="2" color="gray">未检测到游戏设备</Text>
                    <Button
                      size="1"
                      variant="soft"
                      disabled={checking}
                      onClick={handleConnect}
                    >
                      {checking ? (
                        <Spinner size="1" />
                      ) : (
                        <Link2Icon width={14} height={14} />
                      )}
                      {checking ? "检测中…" : "连接"}
                    </Button>
                  </Flex>
                )}
              </Flex>
            </Popover.Content>
          </Popover.Root>
        </Flex>
      </Flex>
    </>
  );
}
