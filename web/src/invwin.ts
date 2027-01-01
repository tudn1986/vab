import type { InboxRow } from "./modules/Inbox";
import { openPdfWindow } from "./session";

const NAME = "vab-invoice";
const MAX_KEPT = 24;

export type InvState =
  | { kind: "loading" }
  | { kind: "ready"; row: InboxRow }
  | { kind: "nodetail"; row: InboxRow; error: string };

type Msg =
  | { t: "inv-ask"; id: string; data: string; key: string }
  | { t: "inv-give"; to: string; data: string; key: string; state: InvState }
  | { t: "inv-push"; data: string; key: string; state: InvState };

let chan: BroadcastChannel | null = null;
let active = "";
const kept = new Map<string, { data: string; state: InvState }>();
const watchers = new Set<(m: Msg) => void>();

function ch(): BroadcastChannel | null {
  if (typeof BroadcastChannel === "undefined") return null;
  if (!chan) {
    chan = new BroadcastChannel(NAME);
    chan.addEventListener("message", (e: MessageEvent) => {
      const m = e.data as Msg | null;
      if (!m || typeof m !== "object") return;
      if (m.t === "inv-ask") {
        const k = kept.get(m.key);
        if (k && active && k.data === active && m.data === active) chan?.postMessage({ t: "inv-give", to: m.id, data: active, key: m.key, state: k.state } satisfies Msg);
      } else for (const f of [...watchers]) f(m);
    });
  }
  return chan;
}

function randomKey(): string {
  const b = new Uint8Array(12);
  if (typeof crypto !== "undefined" && crypto.getRandomValues) crypto.getRandomValues(b);
  else for (let i = 0; i < b.length; i++) b[i] = Math.floor(Math.random() * 256);
  return Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
}

export function setActiveData(data: string) {
  if (data !== active) kept.clear();
  active = data;
  if (data) ch();
}

export const keptCount = () => kept.size;

export interface InvHandle {
  key: string;
  set: (s: InvState) => void;
}

export function openInvoiceWindow(state: InvState): InvHandle | null {
  const c = ch();
  if (!c || !active) return null;
  const data = active, key = randomKey();
  kept.set(key, { data, state });
  while (kept.size > MAX_KEPT) kept.delete(kept.keys().next().value as string);
  if (!openPdfWindow(data, key)) { kept.delete(key); return null; }
  return {
    key,
    set: (s) => {
      const k = kept.get(key);
      if (!k || k.data !== active) return;
      k.state = s;
      c.postMessage({ t: "inv-push", data, key, state: s } satisfies Msg);
    },
  };
}

export function askInvoice(data: string, key: string, ms = 1500): Promise<InvState | null> {
  const c = ch();
  if (!c || !data || !key) return Promise.resolve(null);
  const id = randomKey();
  return new Promise((resolve) => {
    const done = (s: InvState | null) => { clearTimeout(timer); watchers.delete(f); resolve(s); };
    const f = (m: Msg) => { if (m.t === "inv-give" && m.to === id && m.data === data && m.key === key) done(m.state); };
    const timer = setTimeout(() => done(null), ms);
    watchers.add(f);
    c.postMessage({ t: "inv-ask", id, data, key } satisfies Msg);
  });
}

export function watchInvoice(data: string, key: string, fn: (s: InvState) => void): () => void {
  ch();
  const f = (m: Msg) => { if (m.t === "inv-push" && m.data === data && m.key === key) fn(m.state); };
  watchers.add(f);
  return () => { watchers.delete(f); };
}
