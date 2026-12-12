import { useEffect, useMemo, useRef, useState } from "react";
import { Avatar, Box, Checkbox, Flex, IconButton, Text } from "@radix-ui/themes";
import { Cross1Icon, PersonIcon } from "@radix-ui/react-icons";
import { convertFileSrc, invoke } from "../../tauri";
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
import type { Servant } from "../../types/servant";
import { RecognitionDiagnosticActions } from "./RecognitionDiagnosticActions";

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

interface OperationLogPanelProps {
  operationLogs: OperationLogEntry[];
  servants: Servant[];
  operationLogOpen: boolean;
  onOperationLogOpenChange?: (open: boolean) => void;
}

export function OperationLogPanel({
  operationLogs, servants, operationLogOpen, onOperationLogOpenChange,
}: OperationLogPanelProps) {
  // Debug entries (CV anchor positions, swipe distances, …) are
  // hidden by default to keep the operation log readable during a
  // normal run; flip this toggle to surface them for triage.
  const [showDebugLogs, setShowDebugLogs] = useState(false);
  const logEndRef = useRef<HTMLDivElement>(null);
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
    if (!operationLogOpen) return;
    logEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [visibleOperationLogs, operationLogOpen]);

  if (!operationLogOpen) return null;
  return (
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
  );
}
