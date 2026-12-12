import type { CraftEssence } from "../../types/craftEssence";
import type { Servant } from "../../types/servant";

// A saved support CE can be absent from the current server's catalog.
export type EquippedCraftEssence = Pick<CraftEssence, "id" | "name"> & { unavailable?: true };

// Keep the single visible CE's quick-clear action distinct from clearing all alternatives.
export function singleCraftEssenceToClear(items: EquippedCraftEssence[]) {
  if (items.length === 1) return items[0];
  const visible = items.filter(item => !item.unavailable);
  return visible.length === 1 ? visible[0] : null;
}

export interface SlotItem {
  id: string;
  type: "servant" | "support";
  servant: Servant | null;
  /**
   * Pinned craft essence for this slot. Persisted on the project but
   * only consumed by the runner for the support slot today.
   */
  craftEssence: CraftEssence | null;
  craftEssences?: CraftEssence[];
  craftEssenceMultiSelect?: boolean;
  craftEssenceMlbRequired?: boolean;
}
