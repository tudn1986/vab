import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, ApiError, watchGets } from "./api";
import { isChildWindow } from "./session";
import type { Account, AccObject, Me, TradeDraft } from "./types";
import type { InboxRow } from "./modules/Inbox";
import { askChoice } from "./components/Ask";
import { toast } from "./components/Toast";
import { navBlocked, PaneCtx } from "./a11y";
import { heldUnsaved } from "./inboxheld";
import { HASH_EVENT, parseHash } from "./drill";

export type Slot = "voucher" | "trade";

export interface VoucherTarget { type: string; id?: string; preset?: { debit?: string; credit?: string; memo?: string }; _n?: number;  copyFrom?: string }
export interface TradeTarget { kind: "purchase" | "sale"; id?: string;  copyFrom?: string; draft?: TradeDraft; _n?: number;  docType?: string;  source?: InboxRow }

export interface WorkTab { uid: string; key: string; kind: "page" | "voucher" | "trade"; hash: string; mod?: string; voucher?: VoucherTarget; trade?: TradeTarget; label?: string; dirty?: boolean;  opener?: string }
export const MAX_TABS = 10;

export type Route = { kind: "page"; mod: string; tab: string } | { kind: "voucher"; type: string; id: string } | { kind: "trade"; tkind: "purchase" | "sale"; id: string };

export function parseRoute(hash: string, pageOf: (h: string) => [string, string]): Route {
  const s = hash.replace(/^#/, "").split("?")[0].split("/");
  if (s[1] === "v" && s[2] && s[3]) return { kind: "voucher", type: s[2], id: decodeURIComponent(s[3]) };
  if (s[1] === "t" && (s[2] === "purchase" || s[2] === "sale") && s[3]) return { kind: "trade", tkind: s[2], id: decodeURIComponent(s[3]) };
  const [mod, tab] = pageOf(hash);
  return { kind: "page", mod, tab };
}
const isNewId = (id: string) => id.startsWith("new-");
const newId = () => `new-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
const voucherHash = (type: string, id: string) => `#/v/${type}/${encodeURIComponent(id)}`;
const tradeHash = (kind: string, id: string) => `#/t/${kind}/${encodeURIComponent(id)}`;
const defaultPageOf = (h: string): [string, string] => {
  const [, m = "dashboard", t = ""] = h.replace(/^#/, "").split("?")[0].split("/");
  return [m || "dashboard", t];
};

interface Guard { fn: () => boolean; draft?: () => Promise<boolean> }

export interface Work {
  tabs: WorkTab[];
  active: string;
  show: (uid: string) => void;
  close: (uid: string, asked?: boolean) => Promise<void>;
  openModule: (mod: string, hash: string) => void;
  move: (d: number) => void;
  reopen: () => void;
  closedCount: number;
  guard: (uid: string, fn: () => boolean, draft?: () => Promise<boolean>) => () => void;
  setDirty: (uid: string, dirty: boolean) => void;
  identify: (uid: string, id: string, label?: string) => void;
  canDraft: () => boolean;
  saveDrafts: () => Promise<boolean>;
  settle: () => void;
}

interface Ctx {
  me: Me;
  company: string;
  accounts: Account[];
  leafAccounts: Account[];
  accByCode: Map<string, Account>;
  accById: Map<string, Account>;
  objects: AccObject[];
  objById: Map<string, AccObject>;
  reloadCatalog: () => Promise<void>;
  catalogError: string;
  dataRev: number;
  bump: () => void;
  openVoucher: (t: VoucherTarget | null) => void;
  openTrade: (t: TradeTarget | null) => void;
  logout: () => void;
  setGuard: (slot: Slot, fn: () => boolean, draft?: () => Promise<boolean>) => () => void;
  unsaved: () => string | null;
  work: Work;
  remote: { rev: number; at: string } | null;
  remoteRev: number;
  refresh: () => Promise<string | null>;
}

const C = createContext<Ctx | null>(null);
export const AppCtx = C;
export const useApp = () => {
  const c = useContext(C);
  if (!c) throw new Error("useApp ngoài AppProvider");
  return c;
};

export function AppProvider({ me, company, onLogout, children, pageOf = defaultPageOf }: { me: Me; company: string; onLogout: () => void; children: ReactNode; pageOf?: (h: string) => [string, string] }) {
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [objects, setObjects] = useState<AccObject[]>([]);
  const [catalogError, setCatalogError] = useState("");
  const [dataRev, setRev] = useState(0);

  const reloadCatalog = useCallback(async () => {
    let bad = "";
    const fail = (e: unknown) => { if (!(e instanceof ApiError && (e.status === 403 || e.status === 404))) bad ||= e instanceof Error ? e.message : String(e); return null; };
    const [a, o] = await Promise.all([api.get<Account[]>("/accounts").catch(fail), api.get<AccObject[]>("/objects").catch(fail)]);
    setCatalogError(bad);
    if (a) setAccounts(a.sort((x, y) => x.code.localeCompare(y.code)));
    if (o) setObjects(o.sort((x, y) => x.code.localeCompare(y.code)));
  }, []);
  useEffect(() => {
    void reloadCatalog();
  }, [reloadCatalog]);

  const chan = useRef<BroadcastChannel | null>(null);
  useEffect(() => {
    if (typeof BroadcastChannel === "undefined") return;
    const c = new BroadcastChannel(`vab-data:${company}`);
    c.onmessage = () => { setRev((r) => r + 1); syncRev.current(); };
    chan.current = c;
    return () => { c.close(); chan.current = null; };
  }, [company]);
  const [remote, setRemote] = useState<{ rev: number; at: string } | null>(null);
  const [remoteRev, setRemoteRev] = useState(0);
  const lastRev = useRef<number | null>(null);
  const own = useRef(0);
  const syncRev = useRef<() => void>(() => undefined);
  useEffect(() => {
    let live = true;
    let off = false;
    lastRev.current = null;
    const read = async (): Promise<number | null> => {
      if (off) return null;
      try {
        return (await api.peek<{ rev: number }>("/data-rev")).rev;
      } catch (e) {
        if (e instanceof ApiError && (e.status === 403 || e.status === 404)) off = true;
        return null;
      }
    };
    const tick = async () => {
      if (typeof document !== "undefined" && document.hidden) return;
      const mine = own.current;
      const rev = await read();
      if (!live || rev === null || mine !== own.current) return;
      if (lastRev.current !== null && rev > lastRev.current) {
        setRemote({ rev, at: new Date().toISOString() });
        setRemoteRev((x) => x + 1);
      }
      lastRev.current = Math.max(lastRev.current ?? 0, rev);
    };
    syncRev.current = () => {
      own.current++;
      void read().then((rev) => { if (live && rev !== null) lastRev.current = Math.max(lastRev.current ?? 0, rev); });
    };
    const now = () => void tick();
    now();
    const t = setInterval(now, 30000);
    window.addEventListener("focus", now);
    document.addEventListener("visibilitychange", now);
    return () => { live = false; clearInterval(t); window.removeEventListener("focus", now); document.removeEventListener("visibilitychange", now); };
  }, [company]);
  const bump = useCallback(() => {
    setRev((r) => r + 1);
    syncRev.current();
    try { chan.current?.postMessage("changed"); } catch {  }
  }, []);
  const refresh = useCallback(async () => {
    const w = watchGets();
    syncRev.current();
    await reloadCatalog();
    setRev((r) => r + 1);
    const e = await w.done();
    if (!e) setRemote(null);
    return e ? e.message : null;
  }, [reloadCatalog]);

  const [tabs, setTabsState] = useState<WorkTab[]>([]);
  const [active, setActiveState] = useState("");
  const tabsRef = useRef<WorkTab[]>([]);
  const activeRef = useRef("");
  const guards = useRef(new Map<string, Guard>());
  const closed = useRef<WorkTab[]>([]);
  const [closedCount, setClosedCount] = useState(0);
  const skip = useRef(false);
  const pageOfRef = useRef(pageOf);
  pageOfRef.current = pageOf;
  const storeKey = `vab.tabs.${company}`;

  const ops = useRef<Work & { route: (h: string) => void; keepHash: (uid: string, hash: string) => void; openTarget: (kind: "voucher" | "trade", t: VoucherTarget | TradeTarget) => void }>(null!);
  if (!ops.current) {
    const uidOf = () => `w${Date.now().toString(36)}${Math.random().toString(36).slice(2, 7)}`;
    const find = (key: string) => tabsRef.current.find((t) => t.key === key);
    const byUid = (uid: string) => tabsRef.current.find((t) => t.uid === uid);
    const save = () => {
      try {
        sessionStorage.setItem(storeKey, JSON.stringify(tabsRef.current.filter((t) => !t.key.includes(":new-") && !t.trade?.draft).map((t) => t.hash)));
      } catch {  }
    };
    const commit = (next: WorkTab[], act?: string) => {
      tabsRef.current = next;
      setTabsState(next);
      if (act !== undefined) { activeRef.current = act; setActiveState(act); }
      save();
    };
    const full = () => {
      if (tabsRef.current.length < MAX_TABS) return false;
      toast(`Đang mở ${MAX_TABS} thẻ. Đóng bớt một thẻ rồi mở tiếp.`, "info");
      return true;
    };
    const back = () => { const a = byUid(activeRef.current); if (a) history.replaceState(history.state, "", a.hash); };
    const navigate = (hash: string) => {
      if (location.hash === hash || (!location.hash && hash === "#")) ops.current.route(hash);
      else location.hash = hash;
    };
    const make = (hash: string): WorkTab | null => {
      const r = parseRoute(hash, pageOfRef.current);
      if (r.kind === "page") return { uid: uidOf(), key: `p:${r.mod}`, kind: "page", mod: r.mod, hash: hash || `#/${r.mod}` };
      if (r.kind === "voucher") return { uid: uidOf(), key: `v:${r.id}`, kind: "voucher", hash, voucher: { type: r.type, id: isNewId(r.id) ? undefined : r.id, _n: Date.now() } };
      return { uid: uidOf(), key: `t:${r.id}`, kind: "trade", hash, trade: { kind: r.tkind, id: isNewId(r.id) ? undefined : r.id, _n: Date.now() } };
    };
    const unsavedOf = (uid: string): string | null => {
      const g = guards.current.get(uid);
      if (g?.fn()) return "Chứng từ đang mở có phần nhập chưa được cất.";
      return navBlocked(uid);
    };
    const dirtyGuards = () => [...guards.current.values()].filter((g) => g.fn());
    ops.current = {
      tabs: [],
      active: "",
      closedCount: 0,
      route(hash) {
        const r = parseRoute(hash, pageOfRef.current);
        if (r.kind === "page") {
          const key = `p:${r.mod}`;
          const t = find(key);
          if (t) {
            const [, oldTab] = pageOfRef.current(t.hash);
            const msg = !skip.current && activeRef.current === t.uid && oldTab !== r.tab ? navBlocked(t.uid) : null;
            skip.current = false;
            if (msg) {
              history.replaceState(history.state, "", t.hash);
              void askChoice("Rời trang khi chưa ghi?", msg, { ok: "Rời trang, bỏ phần đang nhập", cancel: "Ở lại", danger: true }).then((ok) => {
                if (!ok) return;
                skip.current = true;
                location.hash = hash;
              });
              return;
            }
            commit(tabsRef.current.map((x) => (x.uid === t.uid ? { ...x, hash: hash || x.hash } : x)), t.uid);
            return;
          }
        } else {
          const t = find((r.kind === "voucher" ? "v:" : "t:") + r.id);
          if (t) { commit(tabsRef.current, t.uid); return; }
        }
        if (full()) { back(); return; }
        const n = make(hash);
        if (n) commit([...tabsRef.current, n], n.uid);
      },
      openTarget(kind, t) {
        const id = t.id ?? newId();
        const key = (kind === "voucher" ? "v:" : "t:") + id;
        const hash = kind === "voucher" ? voucherHash((t as VoucherTarget).type, id) : tradeHash((t as TradeTarget).kind, id);
        if (!find(key)) {
          if (full()) return;
          const n: WorkTab = { uid: uidOf(), key, kind, hash, opener: activeRef.current || undefined, ...(kind === "voucher" ? { voucher: { ...(t as VoucherTarget), _n: Date.now() } } : { trade: { ...(t as TradeTarget), _n: Date.now() } }) };
          commit([...tabsRef.current, n]);
        }
        navigate(hash);
      },
      keepHash(uid, hash) { commit(tabsRef.current.map((x) => (x.uid === uid ? { ...x, hash } : x))); },
      show(uid) { const t = byUid(uid); if (t) navigate(t.hash); },
      async close(uid, asked = false) {
        const t = byUid(uid);
        if (!t) return;
        const msg = asked ? null : unsavedOf(uid);
        if (msg) {
          const g = guards.current.get(uid);
          const r = await askChoice("Đóng thẻ chưa cất?", `${msg} Đóng thẻ thì phần này sẽ mất.`, { ok: "Không cất", alt: g?.draft ? "Cất nháp" : undefined, cancel: "Ở lại", danger: true });
          if (r === null) return;
          if (r === "alt" && g?.draft && !(await g.draft())) return;
        }
        const i = tabsRef.current.findIndex((x) => x.uid === uid);
        if (i < 0) return;
        const rest = tabsRef.current.filter((x) => x.uid !== uid);
        guards.current.delete(uid);
        if (!t.key.includes(":new-")) { closed.current = [...closed.current.slice(-9), t]; setClosedCount(closed.current.length); }
        if (activeRef.current !== uid) { commit(rest); return; }
        let next = rest.find((x) => x.uid === t.opener) ?? rest[i] ?? rest[i - 1];
        if (!next) { next = make("#/dashboard")!; rest.push(next); }
        commit(rest, next.uid);
        history.replaceState(history.state, "", next.hash);
      },
      openModule(mod, hash) {
        const t = find(`p:${mod}`);
        navigate(t ? t.hash : hash);
      },
      move(d) {
        const l = tabsRef.current;
        const i = l.findIndex((x) => x.uid === activeRef.current);
        if (l.length < 2 || i < 0) return;
        navigate(l[(i + d + l.length) % l.length].hash);
      },
      reopen() {
        const t = closed.current.pop();
        setClosedCount(closed.current.length);
        if (t) navigate(t.hash);
      },
      guard(uid, fn, draft) {
        const g = { fn, draft };
        guards.current.set(uid, g);
        return () => { if (guards.current.get(uid) === g) guards.current.delete(uid); };
      },
      setDirty(uid, dirty) {
        const t = byUid(uid);
        if (!t || !!t.dirty === dirty) return;
        commit(tabsRef.current.map((x) => (x.uid === uid ? { ...x, dirty } : x)));
      },
      identify(uid, id, label) {
        const t = byUid(uid);
        if (!t || t.kind === "page") return;
        const key = (t.kind === "voucher" ? "v:" : "t:") + id;
        if (t.key === key && t.label === label) return;
        const other = find(key);
        if (other && other.uid !== uid) return;
        const hash = t.kind === "voucher" ? voucherHash(t.voucher!.type, id) : tradeHash(t.trade!.kind, id);
        commit(tabsRef.current.map((x) => (x.uid === uid ? { ...x, key, hash, label: label ?? x.label } : x)));
        if (activeRef.current === uid && location.hash !== hash) history.replaceState(history.state, "", hash);
      },
      canDraft() { const g = dirtyGuards(); return g.length > 0 && g.every((x) => !!x.draft) && !navBlocked() && !heldUnsaved(); },
      async saveDrafts() {
        for (const g of dirtyGuards()) if (!(await g.draft!())) return false;
        return true;
      },
      settle() {
        commit(tabsRef.current.map((t) => {
          const n = t.kind === "page" || t.key.includes(":new-") ? null : make(t.hash);
          return n ? { ...n, uid: t.uid, label: t.label, opener: t.opener } : { ...t, dirty: false };
        }));
      },
    };
    try {
      let fresh = false;
      if (isChildWindow() && !sessionStorage.getItem("vab.win.own")) { sessionStorage.setItem("vab.win.own", "1"); fresh = true; }
      const saved = (fresh ? [] : JSON.parse(sessionStorage.getItem(storeKey) || "[]")) as string[];
      const restored: WorkTab[] = [];
      for (const h of saved.slice(0, MAX_TABS)) {
        const n = make(h);
        if (n && !restored.some((x) => x.key === n.key)) restored.push(n);
      }
      tabsRef.current = restored;
    } catch { tabsRef.current = []; }
  }

  useEffect(() => {
    setTabsState(tabsRef.current);
    const f = () => ops.current.route(location.hash);
    const g = (e: Event) => {
      const hash = (e as CustomEvent<string>).detail;
      const mod = parseHash(hash).mod;
      const t = tabsRef.current.find((x) => x.kind === "page" && x.mod === mod);
      if (t && t.uid === activeRef.current && t.hash !== hash) ops.current.keepHash(t.uid, hash);
    };
    window.addEventListener("hashchange", f);
    window.addEventListener(HASH_EVENT, g);
    ops.current.route(location.hash);
    return () => { window.removeEventListener("hashchange", f); window.removeEventListener(HASH_EVENT, g); };
  }, []);

  const openVoucher = useCallback((t: VoucherTarget | null) => {
    if (t) { ops.current.openTarget("voucher", t); return; }
    const a = tabsRef.current.find((x) => x.uid === activeRef.current);
    if (a?.kind === "voucher") void ops.current.close(a.uid, true);
  }, []);
  const openTrade = useCallback((t: TradeTarget | null) => {
    if (t) { ops.current.openTarget("trade", t); return; }
    const a = tabsRef.current.find((x) => x.uid === activeRef.current);
    if (a?.kind === "trade") void ops.current.close(a.uid, true);
  }, []);
  const setGuard = useCallback((slot: Slot, fn: () => boolean, draft?: () => Promise<boolean>) => ops.current.guard(`global:${slot}`, fn, draft), []);
  const unsaved = useCallback((): string | null => {
    for (const g of guards.current.values()) if (g.fn()) return "Chứng từ đang mở có phần nhập chưa được cất.";
    return navBlocked() ?? heldUnsaved();
  }, []);

  const work = useMemo<Work>(() => ({ ...ops.current, tabs, active, closedCount }), [tabs, active, closedCount]);

  const value = useMemo<Ctx>(() => {
    const parents = new Set(accounts.filter((a) => a.active).map((a) => a.parent).filter(Boolean) as string[]);
    return {
      me,
      company,
      accounts,
      leafAccounts: accounts.filter((a) => a.active && !parents.has(a.id)),
      accByCode: new Map(accounts.map((a) => [a.code, a])),
      accById: new Map(accounts.map((a) => [a.id, a])),
      objects,
      objById: new Map(objects.map((o) => [o.id, o])),
      reloadCatalog,
      catalogError,
      dataRev,
      bump,
      openVoucher,
      openTrade,
      logout: onLogout,
      setGuard,
      unsaved,
      work,
      remote,
      remoteRev,
      refresh,
    };
  }, [me, company, accounts, objects, reloadCatalog, catalogError, dataRev, bump, onLogout, openVoucher, openTrade, setGuard, unsaved, work, remote, remoteRev, refresh]);
  return <C.Provider value={value}>{children}</C.Provider>;
}

export function PaneScope({ tab, active, children }: { tab: WorkTab; active: boolean; children: ReactNode }) {
  const app = useApp();
  const activeRef = useRef(active);
  activeRef.current = active;
  const pane = useMemo(() => ({ uid: tab.uid, active, activeRef }), [tab.uid, active]);
  const form = tab.kind !== "page";
  const value = useMemo<Ctx>(() => ({
    ...app,
    openVoucher: form ? (t) => { if (t) app.openVoucher(t); else void app.work.close(tab.uid, true); } : app.openVoucher,
    openTrade: form ? (t) => { if (t) app.openTrade(t); else void app.work.close(tab.uid, true); } : app.openTrade,
    setGuard: (_slot, fn, draft) => app.work.guard(tab.uid, fn, draft),
  }), [app, form, tab.uid]);
  return <PaneCtx.Provider value={pane}><C.Provider value={value}>{children}</C.Provider></PaneCtx.Provider>;
}

export function usePane(): { uid: string; key: string; active: boolean; setDirty: (d: boolean) => void; identify: (id: string, label?: string) => void } | null {
  const p = useContext(PaneCtx);
  const c = useContext(C);
  const key = p && c ? c.work.tabs.find((t) => t.uid === p.uid)?.key ?? "" : "";
  return useMemo(() => {
    if (!p || !c) return null;
    const w = c.work;
    return { uid: p.uid, key, active: p.active, setDirty: (d: boolean) => w.setDirty(p.uid, d), identify: (id: string, label?: string) => w.identify(p.uid, id, label) };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p?.uid, p?.active, key, c?.work.setDirty]);
}

export function useLoad<T>(fn: () => Promise<T>, deps: unknown[]): { data: T | null; error: string; loading: boolean; reload: () => void } {
  const { dataRev } = useApp();
  const [state, setState] = useState<{ data: T | null; error: string; loading: boolean }>({ data: null, error: "", loading: true });
  const [n, setN] = useState(0);
  useEffect(() => {
    let live = true;
    setState((s) => ({ ...s, loading: true, error: "" }));
    fn().then(
      (data) => live && setState({ data, error: "", loading: false }),
      (e: unknown) => live && setState({ data: null, error: e instanceof Error ? e.message : String(e), loading: false }),
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, dataRev, n]);
  return { ...state, reload: () => setN((x) => x + 1) };
}

export const VOUCHER_TYPES: Record<string, { name: string; side?: "debit" | "credit"; cash?: string; counter?: string; person: string; reason: string; module: string }> = {
  PT: { name: "Phiếu thu", side: "debit", cash: "111", counter: "131", person: "Người nộp", reason: "Lý do nộp", module: "cash" },
  PC: { name: "Phiếu chi", side: "credit", cash: "111", counter: "331", person: "Người nhận", reason: "Lý do chi", module: "cash" },
  BC: { name: "Thu tiền gửi (Giấy báo có)", side: "debit", cash: "112", counter: "131", person: "Người nộp", reason: "Lý do thu", module: "bank" },
  BN: { name: "Chi tiền gửi (Giấy báo nợ)", side: "credit", cash: "112", counter: "331", person: "Người nhận", reason: "Nội dung thanh toán", module: "bank" },
  PKT: { name: "Chứng từ nghiệp vụ khác", person: "", reason: "Diễn giải", module: "general" },
};
