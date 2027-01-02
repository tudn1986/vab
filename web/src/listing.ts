import { rangeOf, type RangeKey } from "./format";
import type { Range } from "./components/RangeBar";
import type { Params } from "./drill";

export type ColKind = "account" | "category" | "amount" | "date" | "text";
export type CondValue = string | number | (string | number)[];
export interface GridCond { field: string; op: string; value?: CondValue }
export interface GridTotals {
  posted_receipt: number; posted_payment: number; posted_other: number;
  unposted_receipt: number; unposted_payment: number; unposted_other: number;
  unposted_count: number; cancelled_count: number; sums?: Record<string, number>;
}
export interface GridPage<R> { rows: R[]; total: number; vouchers: number; lines: number; totals: GridTotals; status_counts: Record<string, number> }
export type SortKey = [string, boolean];

export const OPS: Record<ColKind, [string, string][]> = {
  account: [["prefix", "bắt đầu bằng"], ["in", "là một trong"], ["not_in", "khác"], ["empty", "trống"], ["not_empty", "không trống"]],
  category: [["in", "là một trong"], ["not_in", "khác"], ["empty", "trống"], ["not_empty", "không trống"]],
  amount: [["gte", "từ"], ["lte", "đến"], ["between", "trong khoảng"], ["eq", "bằng"], ["zero", "bằng 0"], ["nonzero", "khác 0"]],
  date: [["between", "trong khoảng"], ["after", "sau"], ["before", "trước"], ["on", "đúng ngày"]],
  text: [["contains", "chứa"], ["not_contains", "không chứa"], ["starts", "bắt đầu bằng"], ["empty", "trống"], ["not_empty", "không trống"]],
};
export const NO_VALUE = new Set(["empty", "not_empty", "zero", "nonzero"]);

export const foldVi = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/g, "d").replace(/Đ/g, "d").toLowerCase();

const vnum = (n: number | string) => (typeof n === "number" ? n.toLocaleString("vi-VN") : /^\d+$/.test(n) ? Number(n).toLocaleString("vi-VN") : n);
const vdate = (s: string | number) => (typeof s === "string" && /^\d{4}-\d{2}-\d{2}$/.test(s) ? s.split("-").reverse().join("/") : String(s));

export function condLabel(c: GridCond, title: string, kind: ColKind, line = false): string {
  const op = OPS[kind].find(([o]) => o === c.op)?.[1] ?? c.op;
  const vs = Array.isArray(c.value) ? c.value : c.value === undefined || c.value === "" ? [] : [c.value];
  const show = kind === "amount" ? vs.map(vnum) : kind === "date" ? vs.map(vdate) : vs.map(String);
  const v = NO_VALUE.has(c.op) ? "" : c.op === "between" ? ` ${show[0] ?? "…"} đến ${show[1] ?? "…"}` : ` ${show.join(", ")}`;
  return `${line ? "có dòng " : ""}${title} ${op}${v}`.replace(/\s+/g, " ").trim();
}

export const sortParam = (s: SortKey[]) => s.map(([k, a]) => `${k}:${a ? "asc" : "desc"}`).join(",");
export function parseSort(s: string | undefined): SortKey[] {
  if (!s) return [];
  return s.split(",").filter(Boolean).slice(0, 3).map((x) => { const [k, d] = x.split(":"); return [k, d !== "desc"] as SortKey; });
}
export function parseConds(s: string | undefined): GridCond[] {
  if (!s) return [];
  try { const v = JSON.parse(s) as unknown; return Array.isArray(v) ? (v as GridCond[]).filter((c) => c && typeof c.field === "string" && typeof c.op === "string") : []; } catch { return []; }
}

export function nextSort(cur: SortKey[], key: string, multi: boolean): SortKey[] {
  const i = cur.findIndex(([k]) => k === key);
  const step = (x: SortKey | undefined): SortKey | null => (!x ? [key, true] : x[1] ? [key, false] : null);
  if (!multi) { const n = step(cur[i]); return n ? [n] : []; }
  const out = [...cur];
  const n = step(cur[i]);
  if (i < 0) return n ? [...out, n].slice(0, 3) : out;
  if (n) out[i] = n; else out.splice(i, 1);
  return out;
}

const PERIOD = "vab.period";
export function workingRange(fallback: RangeKey = "month"): Range {
  try {
    const v = JSON.parse(sessionStorage.getItem(PERIOD) || "null") as Range | null;
    if (v && v.from && v.to) return v.key && v.key !== "custom" ? { key: v.key, ...rangeOf(v.key) } : v;
  } catch {  }
  return { key: fallback, ...rangeOf(fallback) };
}
export const hasWorkingRange = (): boolean => { try { return !!sessionStorage.getItem(PERIOD); } catch { return false; } };
export function setWorkingRange(r: Range) {
  try { sessionStorage.setItem(PERIOD, JSON.stringify(r)); } catch {  }
}
export const sameRange = (a: Range, b: Range) => a.from === b.from && a.to === b.to;

export interface ViewContent {
  grain?: "voucher" | "line";
  cols: string[];
  titles?: Record<string, string>;
  widths?: Record<string, number>;
  pin?: string[];
  sort?: SortKey[];
  f?: GridCond[];
  st?: string;
  density?: "compact" | "normal";
  period?: RangeKey;
}
export interface SysTemplate { key: string; name: string; note: string; content: ViewContent }
export interface ViewTemplate { id: number; screen: string; name: string; scope: "shared" | "personal"; mine: boolean; owner_name: string; content: string; version: number; book_form: boolean; updated_by: string; updated_at: string }

export function parseContent(s: string): ViewContent | null {
  try { const v = JSON.parse(s) as ViewContent; return v && Array.isArray(v.cols) ? v : null; } catch { return null; }
}

export function viewDiffers(a: ViewContent, b: ViewContent): boolean {
  const norm = (v: ViewContent) => JSON.stringify({ g: v.grain ?? "voucher", c: v.cols, t: v.titles ?? {}, p: v.pin ?? [], s: v.sort ?? [], f: v.f ?? [], st: v.st ?? "", d: v.density ?? "normal" });
  return norm(a) !== norm(b);
}

export interface ListState { q: string; st: string; sort: SortKey[]; f: GridCond[]; page: number; size: number; tpl: string }
export function listStateOf(p: Params): ListState {
  return {
    q: p.q ?? "",
    st: p.st ?? "",
    sort: parseSort(p.sort),
    f: parseConds(p.f),
    page: Math.max(0, Number(p.page) || 0),
    size: [50, 100, 200].includes(Number(p.n)) ? Number(p.n) : 50,
    tpl: p.tpl ?? "",
  };
}
