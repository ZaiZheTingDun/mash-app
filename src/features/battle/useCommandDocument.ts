import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "../../tauri";
import type { BattleTurn, AdvancedBattleScene, AdvancedBattleTurn, BattleScene, ScenePartyPreview } from "../../types/command";
import type { GrandServantConfig } from "../../types/project";
import type { PartyMember } from "../team/partyServants";

export interface CommandDocument<T> {
  scenes: T[];
  wave: number;
  turn: number;
  partyPreview: ScenePartyPreview[];
}
export type CommandMutation = { type: "addWave" | "deleteWave" | "addTurn" | "deleteTurn" } | { type: "updateTurn"; turn: BattleTurn | AdvancedBattleTurn } | { type: "updateScene"; scene: BattleScene | AdvancedBattleScene };

export function useCommandDocument<T extends BattleScene | AdvancedBattleScene>(
  projectId: string | null,
  advanced: boolean,
  members: PartyMember[],
  grandServants?: GrandServantConfig[],
  grandClass?: string,
) {
  // Only lineup changes affect the preview. Saving NP color or card priority
  // must leave the document and the open Grand settings dialog mounted.
  const source = JSON.stringify([
    projectId, advanced, grandClass,
    grandServants?.map(({ memberId, slotIndex, servantId, isSupport, role }) => [memberId, slotIndex, servantId, isSupport, role]),
    members.map(({ memberId, servant, isSupport }) => [memberId, servant?.id, servant?.variantKey, isSupport]),
  ]);
  const [loaded, setLoaded] = useState<{ source: string; document: CommandDocument<T> } | null>(null);
  const document = loaded?.source === source ? loaded.document : null;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [retryCount, setRetryCount] = useState(0);
  const request = useRef(0);
  const pending = useRef(false);
  const position = useRef({ projectId, advanced, wave: 0, turn: 0 });

  useEffect(() => {
    const token = ++request.current;
    setLoaded(null);
    setError(null);
    setBusy(false);
    pending.current = false;
    if (position.current.projectId !== projectId || position.current.advanced !== advanced) {
      position.current = { projectId, advanced, wave: 0, turn: 0 };
    }
    if (!projectId) return;
    invoke<CommandDocument<T>>("load_command_editor", { projectId, advanced }).then(result => {
      if (token !== request.current) return;
      const wave = Math.min(position.current.wave, result.scenes.length - 1);
      const turn = Math.min(position.current.turn, (result.scenes[wave].turns?.length ?? 1) - 1);
      setLoaded({ source, document: { ...result, wave, turn } });
    }).catch(reason => {
      if (token === request.current) setError(String(reason));
    });
    return () => { request.current = token + 1; };
  }, [projectId, advanced, source, retryCount]);

  const mutate = useCallback(async (mutation: CommandMutation) => {
    if (!projectId || !document || pending.current) return;
    pending.current = true;
    setBusy(true);
    setError(null);
    const token = request.current;
    try {
      const result = await invoke<CommandDocument<T>>("mutate_command_editor", {
        projectId, advanced, mutation, wave: document.wave, turn: document.turn,
      });
      if (token === request.current) {
        position.current = { projectId, advanced, wave: result.wave, turn: result.turn };
        setLoaded({ source, document: result });
      }
    } catch (reason) {
      if (token === request.current) setError(String(reason));
    } finally {
      if (token === request.current) {
        pending.current = false;
        setBusy(false);
      }
    }
  }, [projectId, advanced, document, source]);

  const navigate = useCallback((wave: number, turn: number) => {
    position.current = { projectId, advanced, wave, turn };
    setLoaded(previous => previous ? { ...previous, document: { ...previous.document, wave, turn } } : previous);
  }, [projectId, advanced]);
  return { document, busy, error, mutate, navigate, retry: () => setRetryCount(count => count + 1) };
}
