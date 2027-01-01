import { hasWorkingRange, setWorkingRange, workingRange } from "./listing";
import { onePeriod } from "./period";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Account } from "./types";
import type { Range } from "./components/RangeBar";
import type { RangeKey } from "./format";

export type Params = Record<string, string>;

export function parseHash(hash: string): { mod: string; tab: string; params: Params } {
  const h = hash.replace(/^#/, "");
  const q = h.indexOf("?");
  const path = q < 0 ? h : h.slice(0, q);
  const [, mod = "", tab = ""] = path.split("/");
  const params: Params = {};
  if (q >= 0) new URLSearchParams(h.slice(q + 1)).forEach((v, k) => { params[k] = v; });
  return { mod, tab, params };
}

export const hashQuery = () => parseHash(typeof location === "undefined" ? "" : location.hash).params.q ?? "";

export function buildHash(mod: string, tab: string, params: Params = {}): string {
  const s = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== null && v !== "") s.set(k, v);
  const t = s.toString();
  return `#/${mod}/${tab}${t ? "?" + t : ""}`;
}

export const HASH_EVENT = "vab:hash";
export function replaceHash(hash: string) {
  history.replaceState(history.state, "", hash);
  window.dispatchEvent(new CustomEvent(HASH_EVENT, { detail: hash }));
}
const NAV = ["back", "view", "so", "sl", "fx_doc"];

const store = (key: string) => `vab.rp.${key}`;

function remembered(key: string): Params {
  try { return JSON.parse(sessionStorage.getItem(store(key)) || "{}") as Params; } catch { return {}; }
}

export function useReportParams(key: string): [Params, (patch: Params) => void] {
  const own = useRef(parseHash(typeof location === "undefined" ? "" : location.hash));
  const [params, setParams] = useState<Params>(() => {
    const p = parseHash(location.hash).params;
    const given = Object.keys(p).some((k) => !NAV.includes(k));
    if (given) return p;
    const old = remembered(key);
    if (onePeriod() && hasWorkingRange()) { delete old.from; delete old.to; delete old.rk; }
    return { ...old, ...p };
  });
  useEffect(() => {
    const f = () => {
      const h = parseHash(location.hash);
      if (h.mod !== own.current.mod || (h.tab && own.current.tab && h.tab !== own.current.tab)) return;
      if (Object.keys(h.params).length) setParams(h.params);
    };
    window.addEventListener("hashchange", f);
    return () => window.removeEventListener("hashchange", f);
  }, []);
  const set = useCallback((patch: Params) => {
    if (patch.from && patch.to && onePeriod()) setWorkingRange({ key: (patch.rk as RangeKey) || "custom", from: patch.from, to: patch.to });
    setParams((old) => {
      const next: Params = { ...old };
      delete next.so;
      delete next.sl;
      for (const [k, v] of Object.entries(patch)) { if (v === "" || v === undefined || v === null) delete next[k]; else next[k] = v; }
      const h = parseHash(location.hash);
      if (h.mod && h.tab) replaceHash(buildHash(h.mod, h.tab, next));
      const keep = { ...next };
      for (const k of NAV) delete keep[k];
      try { sessionStorage.setItem(store(key), JSON.stringify(keep)); } catch {  }
      return next;
    });
  }, [key]);
  return [params, set];
}

export function useSubView(mod: string, tab: string, fallback: string): [string, (v: string) => void] {
  const read = () => { const h = parseHash(location.hash); return h.mod === mod && h.tab === tab ? h.params.view : undefined; };
  const [view, setView] = useState(() => read() ?? fallback);
  useEffect(() => {
    const f = () => { const v = read(); if (v) setView(v); };
    window.addEventListener("hashchange", f);
    return () => window.removeEventListener("hashchange", f);
  }, [mod, tab]); // eslint-disable-line react-hooks/exhaustive-deps
  return [view, (v) => { replaceHash(buildHash(mod, tab, { view: v })); setView(v); }];
}

export function rangeFrom(p: Params, fallback: Range): Range {
  if (p.from && p.to && /^\d{4}-\d{2}-\d{2}$/.test(p.from) && /^\d{4}-\d{2}-\d{2}$/.test(p.to)) {
    const key = (p.rk as RangeKey) || "custom";
    return { key, from: p.from, to: p.to };
  }
  if (onePeriod() && hasWorkingRange()) return workingRange();
  return fallback;
}
export const rangeParams = (r: Range): Params => ({ from: r.from, to: r.to, rk: r.key });

const SOURCES = "vab.drill";
type Sources = Record<string, string>;
const readSources = (): Sources => { try { return JSON.parse(sessionStorage.getItem(SOURCES) || "{}") as Sources; } catch { return {}; } };
const sourceKey = (mod: string, tab: string, back: string) => `${mod}/${tab}|${back}`;

export function drillTo(mod: string, tab: string, params: Params, backLabel: string) {
  try { sessionStorage.setItem(SOURCES, JSON.stringify({ ...readSources(), [sourceKey(mod, tab, backLabel)]: location.hash })); } catch {  }
  location.hash = buildHash(mod, tab, { ...params, back: backLabel });
}

export function goBack() {
  const h = parseHash(location.hash);
  const src = readSources()[sourceKey(h.mod, h.tab, h.params.back ?? "")];
  if (src && src !== location.hash) location.hash = src;
  else history.back();
}

export const NONE = "chưa gắn";
export const orNone = (code: string | null | undefined) => code || NONE;

export const SCREEN_FUNC: Record<string, string> = {
  "sell/s31": "debt_reports", "buy/s31": "debt_reports", "sell/debt": "debt_reports", "buy/debt": "debt_reports", "sell/debtinv": "debt_reports", "buy/debtinv": "debt_reports",
  "reports/lines": "reports", "reports/ledger": "reports", "reports/detail": "reports", "reports/tb": "reports", "reports/dims": "reports", "reports/mgmt": "reports", "reports/fs": "financial_statements",
  "reports/cash": "cash_books", "reports/bank": "cash_books", "reports/cashlines": "cash_books", "cash/book": "cash_books", "bank/book": "cash_books",
  "stock/card": "stock", "stock/s10": "stock", "stock/summary": "stock", "stock/stockreports": "stock", "stock/costing": "stock",
  "assets/fixed": "assets", "assets/prepaid": "assets", "assets/recon": "assets", "payroll/runs": "payroll", "tax/input": "tax_reports", "tax/output": "tax_reports", "tax/edit": "tax_returns",
  "buy/reports": "reports", "reports/purchase": "reports", "tax/cit": "period_closing", "sell/list": "sale", "buy/list": "purchase",
};
export function canScreen(me: { is_admin: boolean; grants: { function: string; actions: number }[] }, mod: string, tab: string): boolean {
  const f = SCREEN_FUNC[`${mod}/${tab}`];
  return !f || me.is_admin || !me.grants || me.grants.some((g) => g.function === f && (g.actions & 1) === 1);
}

export function bookFor(code: string, accounts: Account[]): "detail" | "ledger" {
  const a = accounts.find((x) => x.code === code);
  if (!a) return "ledger";
  const hasChild = accounts.some((x) => x.parent === a.id && x.active);
  return a.object_kind && !hasChild ? "detail" : "ledger";
}

export interface TraceSource { kind: string; func?: string; account?: string; exclude?: string[]; only?: string[]; code?: string; values: number[] }

export function traceLabel(t: TraceSource): string {
  if (t.kind === "ref") return `Chỉ tiêu mã ${t.code}`;
  const acc = t.account ?? "";
  const tail = (t.only?.length ? `, đối ứng ${t.only.join(", ")}` : "") + (t.exclude?.length ? `, trừ đối ứng ${t.exclude.join(", ")}` : "");
  const name: Record<string, string> = {
    DuNo: `Số dư Nợ TK ${acc}`, DuCo: `Số dư Có TK ${acc}`,
    DuNoChiTiet: `Số dư Nợ chi tiết theo đối tượng TK ${acc}`, DuCoChiTiet: `Số dư Có chi tiết theo đối tượng TK ${acc}`,
    DuNoChiTietDH: `Số dư Nợ dài hạn theo đối tượng TK ${acc}`, DuCoChiTietDH: `Số dư Có dài hạn theo đối tượng TK ${acc}`,
    DuNoTDT: `Số dư Nợ tương đương tiền TK ${acc}`,
    PsNo: `Phát sinh Nợ TK ${acc}`, PsCo: `Phát sinh Có TK ${acc}`,
    PsNoDGTG: `Phát sinh Nợ đánh giá lại ngoại tệ TK ${acc}`, PsCoDGTG: `Phát sinh Có đánh giá lại ngoại tệ TK ${acc}`,
    PsNoTL: `Phát sinh Nợ thanh lý tài sản TK ${acc}`, PsCoTL: `Phát sinh Có thanh lý tài sản TK ${acc}`,
    MucThuChi: `Tiền thuần của chứng từ gắn mục thu chi ${acc}`,
    KqChuaKetChuyen: "Kết quả kinh doanh chưa kết chuyển",
  };
  return (name[t.func ?? ""] ?? `${t.func} ${acc}`) + tail;
}

export function traceTarget(t: TraceSource, from: string, to: string, accounts: Account[]): { tab: string; params: Params } | null {
  if (t.kind !== "call" || !t.account || t.func === "MucThuChi" || t.func === "KqChuaKetChuyen") return null;
  const balance = (t.func ?? "").startsWith("Du");
  const yearStart = `${to.slice(0, 4)}-01-01`;
  const range = balance ? { from: yearStart < from ? yearStart : from, to } : { from, to };
  const detail = (t.func ?? "").includes("ChiTiet");
  const tab = detail ? "detail" : bookFor(t.account, accounts) === "detail" ? "detail" : "ledger";
  const leaf = !accounts.some((x) => x.active && x.parent === accounts.find((a) => a.code === t.account)?.id);
  const finalTab = tab === "detail" && !leaf ? "ledger" : tab;
  return { tab: finalTab, params: { account: t.account, from: range.from, to: range.to, rk: "custom" } };
}
