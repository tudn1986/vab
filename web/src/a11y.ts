import { createContext, useCallback, useContext, useEffect, useRef, useState, type KeyboardEvent, type RefObject } from "react";

export interface PaneInfo { uid: string; active: boolean; activeRef: { current: boolean } }
export const PaneCtx = createContext<PaneInfo | null>(null);

const stack: { fn: () => void }[] = [];
let bound = false;
function onKey(e: globalThis.KeyboardEvent) {
  if (e.key !== "Escape" || !stack.length || e.defaultPrevented) return;
  e.preventDefault();
  stack[stack.length - 1].fn();
}
export function useEscape(fn: () => void, on = true): () => boolean {
  const ref = useRef(fn);
  ref.current = fn;
  const mine = useRef<{ fn: () => void } | null>(null);
  const pane = useContext(PaneCtx);
  const live = on && (pane ? pane.active : true);
  useEffect(() => {
    if (!live) return;
    const h = { fn: () => ref.current() };
    mine.current = h;
    stack.push(h);
    if (!bound && typeof window !== "undefined") { window.addEventListener("keydown", onKey); bound = true; }
    return () => { const i = stack.indexOf(h); if (i >= 0) stack.splice(i, 1); if (mine.current === h) mine.current = null; };
  }, [live]);
  return useCallback(() => {
    if (!mine.current || stack[stack.length - 1] !== mine.current) return false;
    return typeof document === "undefined" || !document.querySelector(".overlay.ask");
  }, []);
}

export function useDismiss(open: boolean, close: () => void, box: RefObject<HTMLElement | null>) {
  useEscape(close, open);
  const ref = useRef(close);
  ref.current = close;
  useEffect(() => {
    if (!open) return;
    const f = (e: MouseEvent) => { if (box.current && !box.current.contains(e.target as Node)) ref.current(); };
    document.addEventListener("mousedown", f);
    return () => document.removeEventListener("mousedown", f);
  }, [open, box]);
}

export const isAiKey = (e: { altKey: boolean; ctrlKey: boolean; shiftKey: boolean; metaKey: boolean; code: string }) => e.altKey && !e.ctrlKey && !e.shiftKey && !e.metaKey && e.code === "KeyT";

export function linkKey(e: KeyboardEvent<HTMLElement>) {
  if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.currentTarget.click(); }
}

export function useLeaveGuard(on: boolean) {
  useEffect(() => {
    if (!on) return;
    const f = (e: BeforeUnloadEvent) => { e.preventDefault(); e.returnValue = ""; };
    window.addEventListener("beforeunload", f);
    return () => window.removeEventListener("beforeunload", f);
  }, [on]);
}

export function flagErrorRow(err: string) {
  if (typeof document === "undefined") return;
  document.querySelectorAll(".vform tr.errrow").forEach((r) => r.classList.remove("errrow"));
  if (!err) return;
  const m = /Dòng (\d+)/.exec(err);
  const grid = Array.from(document.querySelectorAll<HTMLElement>(".vform .vgrid")).find((g) => g.style.display !== "none");
  const row = m && grid ? (grid.querySelectorAll("tbody tr")[Number(m[1]) - 1] as HTMLElement | undefined) : undefined;
  if (row) {
    row.classList.add("errrow");
    row.scrollIntoView?.({ block: "nearest" });
    (row.querySelector<HTMLElement>("input.invalid, input[aria-invalid='true']") ?? row.querySelector<HTMLElement>("input:not([readonly]):not([tabindex='-1'])"))?.focus();
  } else document.querySelector(".vform .alert.err")?.scrollIntoView?.({ block: "nearest" });
}

export function focusNewRow(k: string, cell?: (tr: HTMLElement) => HTMLElement | null | undefined) {
  setTimeout(() => {
    if (typeof document === "undefined") return;
    const tr = Array.from(document.querySelectorAll<HTMLElement>("tr[data-k]")).find((r) => r.dataset.k === k && !r.closest("[hidden]") && r.closest<HTMLElement>(".vgrid")?.style.display !== "none");
    if (!tr) return;
    (cell?.(tr) ?? tr.querySelector<HTMLElement>("input:not([readonly]):not([tabindex='-1'])"))?.focus();
    tr.scrollIntoView?.({ block: "nearest" });
  }, 0);
}

export const BIGFONT_KEY = "vab.bigfont";
export function applyFontPref() {
  try { document.documentElement.classList.toggle("bigfont", localStorage.getItem(BIGFONT_KEY) === "1"); } catch {  }
}

const navGuards: { check: () => boolean; msg: string; uid?: string }[] = [];
export function useNavGuard(check: () => boolean, msg: string) {
  const ref = useRef(check);
  ref.current = check;
  const uid = useContext(PaneCtx)?.uid;
  useEffect(() => {
    const g = { check: () => ref.current(), msg, uid };
    navGuards.push(g);
    return () => { const i = navGuards.indexOf(g); if (i >= 0) navGuards.splice(i, 1); };
  }, [msg, uid]);
}
export function navBlocked(uid?: string): string | null {
  for (const g of navGuards) if ((uid === undefined || g.uid === uid) && g.check()) return g.msg;
  return null;
}

const titles: { t: string }[] = [];
let baseTitle = "VAB Kế toán";
function applyTitle() {
  if (typeof document !== "undefined") document.title = titles.length ? titles[titles.length - 1].t : baseTitle;
}
export function setBaseTitle(t: string) {
  baseTitle = t;
  applyTitle();
}
export function useDocTitle(title: string | null) {
  const pane = useContext(PaneCtx);
  const t = pane && !pane.active ? null : title;
  useEffect(() => {
    if (!t) return;
    const h = { t };
    titles.push(h);
    applyTitle();
    return () => { const i = titles.indexOf(h); if (i >= 0) titles.splice(i, 1); applyTitle(); };
  }, [t]);
}

const SHORT = "(max-height: 799px)";
export function useShortScreen(): boolean {
  const get = () => typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia(SHORT).matches;
  const [on, setOn] = useState(get);
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return;
    const m = window.matchMedia(SHORT), f = () => setOn(m.matches);
    m.addEventListener?.("change", f);
    return () => m.removeEventListener?.("change", f);
  }, []);
  return on;
}
