import { AlertDialog } from "../../components/common/MashDialog";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Button, IconButton } from "@radix-ui/themes";
import { ChevronLeftIcon, ChevronRightIcon, PlusIcon, TrashIcon } from "@radix-ui/react-icons";
import { SectionRailIcon } from "../../components/common/SectionRailIcon";
import { TurnHelpTooltip } from "../../components/common/TurnHelpTooltip";

export type CommandStep = "basic" | "prep" | "enemy" | "control" | "attack";
const STEPS = [
  { id: "basic", label: "基础配置", english: "BASIC SETTINGS", description: "配置冠位从者与战斗启动条件。" },
  { id: "prep", label: "准备阶段", english: "PREPARATION", description: "配置从者在本阶段需要释放的技能。" },
  { id: "enemy", label: "敌方目标", english: "TARGET", description: "选择本回合需要锁定的敌方目标。" },
  { id: "control", label: "控制行动", english: "CONTROL ACTIONS", description: "配置战斗启动时需要执行的控制行动。" },
  { id: "attack", label: "攻击阶段", english: "ATTACK", description: "配置本回合的指令卡与出卡策略。" },
] as const;

interface CommandWorkspaceProps {
  wave: number; waveCount: number; turn: number; turns: { id: string }[];
  fixedPreparation?: boolean;
  step: CommandStep; advanced?: boolean; busy?: boolean;
  onStep: (step: CommandStep) => void; onWave?: (wave: number) => void; onTurn: (turn: number) => void;
  onAddWave?: () => void; onDeleteWave?: () => void; onAddTurn: () => void; onDeleteTurn: () => void;
  configuredWave?: boolean; configuredTurn?: boolean; error?: string | null; children: ReactNode;
}

export function CommandWorkspace({ fixedPreparation = false, wave, waveCount, turn, turns, step, advanced = false, busy = false, onStep, onWave, onTurn, onAddWave, onDeleteWave, onAddTurn, onDeleteTurn, configuredWave = false, configuredTurn = false, error, children }: CommandWorkspaceProps) {
  const [deleting, setDeleting] = useState<"wave" | "turn" | null>(null);
  const scroll = useRef<HTMLDivElement>(null);
  const visibleSteps = STEPS.filter(item =>
    item.id === "basic" || item.id === "control" ? advanced && turn === 0 : true)
    .map((item, index) => ({ ...item, number: String(index + 1).padStart(2, "0") }));
  const phase = visibleSteps.find(item => item.id === step)!;
  const turnLabel = `TURN ${String(turn + 1).padStart(2, "0")}`;
  const phaseLocation = advanced ? turnLabel : `WAVE ${String(wave + 1).padStart(2, "0")} / ${turnLabel}`;
  useEffect(() => { if (scroll.current) scroll.current.scrollTop = 0; }, [wave, turn, step]);
  const remove = (kind: "wave" | "turn") => {
    if (kind === "wave" ? configuredWave : configuredTurn) setDeleting(kind);
    else (kind === "wave" ? onDeleteWave : onDeleteTurn)?.();
  };
  return <div className={`command-workspace${advanced ? " is-grand" : ""}${fixedPreparation ? " has-simple-preparation" : ""}`}>
    <aside className="command-sidebar" aria-label="指令导航">
      {!advanced && <>
        <div className="command-rail-label"><SectionRailIcon /><span>WAVE</span>{onDeleteWave && <IconButton variant="ghost" color="gray" aria-label="删除当前 Battle" disabled={busy || waveCount <= 1} onClick={() => remove("wave")}><TrashIcon /></IconButton>}</div>
        <div className="command-scene-controls" role="group" aria-label={`第 ${wave + 1}/${waveCount} 面`}><strong>{String(wave + 1).padStart(2, "0")}</strong><span>/ {String(waveCount).padStart(2, "0")}</span>
          <IconButton variant="ghost" color="gray" aria-label="上一场战斗" disabled={busy || wave === 0} onClick={() => onWave?.(wave - 1)}><ChevronLeftIcon /></IconButton>
          <IconButton variant="ghost" color="gray" aria-label="下一场战斗" disabled={busy || wave + 1 === waveCount} onClick={() => onWave?.(wave + 1)}><ChevronRightIcon /></IconButton>
          {onAddWave && <IconButton variant="ghost" aria-label="添加 Battle" disabled={busy} onClick={onAddWave}><PlusIcon /></IconButton>}
        </div>
      </>}
      <div className="command-rail-label"><SectionRailIcon /><span>TURN</span><TurnHelpTooltip advanced={advanced} /><IconButton variant="ghost" color="gray" aria-label="删除当前 Turn" disabled={busy || turns.length <= 1} onClick={() => remove("turn")}><TrashIcon /></IconButton></div>
      <div className="command-scene-controls command-turn-controls" role="group" aria-label={`第 ${turn + 1}/${turns.length} 回合`}>
        <strong>{String(turn + 1).padStart(2, "0")}</strong><span>/ {String(turns.length).padStart(2, "0")}</span>
        <IconButton variant="ghost" color="gray" aria-label="上一回合" disabled={busy || turn === 0} onClick={() => onTurn(turn - 1)}><ChevronLeftIcon /></IconButton>
        <IconButton variant="ghost" color="gray" aria-label="下一回合" disabled={busy || turn + 1 >= turns.length} onClick={() => onTurn(turn + 1)}><ChevronRightIcon /></IconButton>
        <IconButton variant="ghost" aria-label="添加 Turn" disabled={busy} onClick={onAddTurn}><PlusIcon /></IconButton>
      </div>
      <div className="command-rail-label"><SectionRailIcon /><span>STEPS</span></div>
      <nav className="command-step-list">{visibleSteps.map(item => <button type="button" key={item.id} aria-pressed={step === item.id} disabled={busy} onClick={() => onStep(item.id)}><span className="command-step-node"><span>{item.number}</span></span><span className="command-step-copy"><b>{item.label}</b><small>{item.english}</small></span></button>)}</nav>
    </aside>
    <section className="command-content"><div className="command-phase-header" data-step={step}><small>{phaseLocation}</small><div><strong>{phase.number}</strong><span className="command-phase-title"><h2>{phase.label}</h2><small>{phase.english}</small></span><p>{phase.description}</p></div></div>
      {error && <div role="alert" className="command-error">{error}</div>}
      <div className="command-scroll-region" ref={scroll}><fieldset className="command-edit-surface" disabled={busy}>{children}</fieldset></div>
    </section>
    <AlertDialog.Root open={deleting != null} onOpenChange={open => { if (!open) setDeleting(null); }}><AlertDialog.Content maxWidth="440px"><AlertDialog.Title>删除当前{deleting === "wave" ? "面" : "回合"}？</AlertDialog.Title><AlertDialog.Description>该场景已有配置。删除后后续回合将按新顺序显示。</AlertDialog.Description><AlertDialog.Actions mt="4"><AlertDialog.Cancel><Button variant="soft" color="gray">取消</Button></AlertDialog.Cancel><AlertDialog.Action><Button color="red" disabled={busy} onClick={() => { (deleting === "wave" ? onDeleteWave : onDeleteTurn)?.(); setDeleting(null); }}>确认删除</Button></AlertDialog.Action></AlertDialog.Actions></AlertDialog.Content></AlertDialog.Root>
  </div>;
}
