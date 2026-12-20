import type { PartyOrder } from "../../types/command";
import type { PartyMember } from "../team/partyServants";

/** Resolve the original team slots returned by Rust against the active server's catalog. */
export function membersInOrder(members: PartyMember[], order?: PartyOrder): PartyMember[] {
  return order?.map(slot => (slot == null ? null : members[slot]) ?? { servant: null, isSupport: false }) ?? members;
}
