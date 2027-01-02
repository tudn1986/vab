import { heldEpoch, peekHeld } from "./inboxheld";
import type { InboxRow } from "./modules/Inbox";

let lookup: InboxRow[] = [];
let at = -1;
export interface GdtBridge {
  pack: (r: InboxRow) => Record<string, unknown>;
  read: (text: string) => { invoices: InboxRow[]; company: string };
  detail: (r: InboxRow, note: (s: string) => void) => Promise<unknown>;
}
let bridge: GdtBridge | null = null;
export const addLookup = (rows: InboxRow[]) => { lookup = [...rows, ...(at === heldEpoch() ? lookup : [])]; at = heldEpoch(); };
export const heldRows = (): InboxRow[] => [...(at === heldEpoch() ? lookup : []), ...((peekHeld() as { invoices?: InboxRow[] } | null)?.invoices ?? [])];
export const setBridge = (b: GdtBridge) => { bridge = b; };
export const getBridge = () => bridge;
