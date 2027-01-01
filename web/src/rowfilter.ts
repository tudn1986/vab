import { parseAmountText } from "./format";
import { foldVi, type ColKind, type GridCond } from "./listing";

export const EMPTY_WORD = "(trống)";
export const FILLED_WORD = "(có giá trị)";

export const FILTER_HINT: Record<ColKind, string> = {
  text: "Lọc…",
  account: "Lọc TK…",
  category: "Tất cả",
  amount: "=, >, <, a..b",
  date: "ngày, tháng, a..b",
};
export const FILTER_HELP: Record<ColKind, string> = {
  text: "Gõ chữ để lọc dòng chứa chữ đó (không cần dấu). !chữ: không chứa. chữ*: bắt đầu bằng. =chữ: đúng bằng. (trống): ô trống.",
  account: "642: tài khoản bắt đầu bằng 642. 111,112: là một trong. !642: khác. (trống): ô trống.",
  category: "Chọn một giá trị để lọc.",
  amount: "1000: bằng. >1000: từ 1000. <1000: đến 1000. 1000..5000: trong khoảng. !0: khác 0. Bấm Enter để lọc.",
  date: "05/12/2026: đúng ngày. 12/2026: cả tháng. 2026: cả năm. 01/12/2026..15/12/2026: trong khoảng. >ngày: sau, <ngày: trước.",
};

const pad = (n: number) => String(n).padStart(2, "0");
const lastDay = (y: number, m: number) => new Date(Date.UTC(y, m, 0)).getUTCDate();

export function parseDay(s: string, year = new Date().getFullYear()): [string, string] | null {
  const t = s.trim();
  let m = /^(\d{1,2})[/.-](\d{1,2})[/.-](\d{4})$/.exec(t);
  if (m) {
    const d = +m[1], mo = +m[2], y = +m[3];
    if (mo < 1 || mo > 12 || d < 1 || d > lastDay(y, mo)) return null;
    const iso = `${y}-${pad(mo)}-${pad(d)}`;
    return [iso, iso];
  }
  m = /^(\d{1,2})[/.-](\d{4})$/.exec(t);
  if (m) {
    const mo = +m[1], y = +m[2];
    if (mo < 1 || mo > 12) return null;
    return [`${y}-${pad(mo)}-01`, `${y}-${pad(mo)}-${pad(lastDay(y, mo))}`];
  }
  m = /^(\d{4})$/.exec(t);
  if (m) return [`${m[1]}-01-01`, `${m[1]}-12-31`];
  m = /^(\d{1,2})[/.-](\d{1,2})$/.exec(t);
  if (m) {
    const d = +m[1], mo = +m[2];
    if (mo < 1 || mo > 12 || d < 1 || d > lastDay(year, mo)) return null;
    const iso = `${year}-${pad(mo)}-${pad(d)}`;
    return [iso, iso];
  }
  return null;
}

export function cellIso(t: string): string {
  const s = t.trim();
  const m = /^(\d{2})\/(\d{2})\/(\d{4})/.exec(s);
  if (m) return `${m[3]}-${m[2]}-${m[1]}`;
  const i = /^(\d{4}-\d{2}-\d{2})/.exec(s);
  return i ? i[1] : "";
}

const isoDmy = (iso: string) => iso.split("-").reverse().join("/");
const num = (s: string): number | null => (/\d/.test(s) ? parseAmountText(s).n : null);

export type RowTest =
  | { op: "empty" | "filled" }
  | { op: "contains" | "not_contains" | "starts" | "equals"; words: string[]; s: string }
  | { op: "in" | "not_in"; vals: string[] }
  | { op: "num"; lo: number | null; hi: number | null; strictLo?: boolean; strictHi?: boolean; not?: boolean }
  | { op: "date"; lo: string | null; hi: string | null };

export function parseFilter(kind: ColKind, raw: string): RowTest | null | "bad" {
  const q = raw.trim();
  if (!q) return null;
  if (q === EMPTY_WORD || q === "=") return { op: "empty" };
  if (q === FILLED_WORD || q === "!=" || q === "!") return { op: "filled" };
  if (kind === "amount") {
    if (q === "!0") return { op: "num", lo: 0, hi: 0, not: true };
    const r = /^(.+?)\s*(?:\.\.|~)\s*(.+)$/.exec(q);
    if (r) { const a = num(r[1]), b = num(r[2]); return a === null || b === null ? "bad" : { op: "num", lo: Math.min(a, b), hi: Math.max(a, b) }; }
    const c = /^(>=|<=|>|<|=)?\s*(.+)$/.exec(q)!;
    const v = num(c[2]);
    if (v === null || /[a-zà-ỹ]/i.test(c[2].replace(/vnd|đ/gi, ""))) return "bad";
    const neg = c[2].trim().startsWith("-") ? -Math.abs(v) : v;
    switch (c[1]) {
      case ">": return { op: "num", lo: neg, hi: null, strictLo: true };
      case ">=": return { op: "num", lo: neg, hi: null };
      case "<": return { op: "num", lo: null, hi: neg, strictHi: true };
      case "<=": return { op: "num", lo: null, hi: neg };
      default: return { op: "num", lo: neg, hi: neg };
    }
  }
  if (kind === "date") {
    const r = /^(.+?)\s*(?:\.\.|~)\s*(.+)$/.exec(q);
    if (r) { const a = parseDay(r[1]), b = parseDay(r[2]); if (!a || !b) return "bad"; return a[0] <= b[1] ? { op: "date", lo: a[0], hi: b[1] } : { op: "date", lo: b[0], hi: a[1] }; }
    const c = /^(>=|<=|>|<|=)?\s*(.+)$/.exec(q)!;
    const d = parseDay(c[2]);
    if (!d) return "bad";
    switch (c[1]) {
      case ">": case ">=": return { op: "date", lo: c[1] === ">" ? nextDay(d[1]) : d[0], hi: null };
      case "<": case "<=": return { op: "date", lo: null, hi: c[1] === "<" ? prevDay(d[0]) : d[1] };
      default: return { op: "date", lo: d[0], hi: d[1] };
    }
  }
  if (kind === "account" || kind === "category") {
    const not = q.startsWith("!");
    const vals = (not ? q.slice(1) : q).split(/[,;]/).map((x) => x.trim()).filter(Boolean);
    if (!vals.length) return "bad";
    if (kind === "account" && vals.length === 1 && !not) return { op: "starts", words: [foldVi(vals[0])], s: vals[0] };
    return { op: not ? "not_in" : "in", vals };
  }
  if (q.startsWith("!")) { const s = q.slice(1).trim(); return s ? { op: "not_contains", words: foldVi(s).split(/\s+/).filter(Boolean), s } : "bad"; }
  if (q.startsWith("=")) { const s = q.slice(1).trim(); return { op: "equals", words: [foldVi(s)], s }; }
  if (q.endsWith("*") && q.length > 1) { const s = q.slice(0, -1).trim(); return { op: "starts", words: [foldVi(s)], s }; }
  return { op: "contains", words: foldVi(q).split(/\s+/).filter(Boolean), s: q };
}

function shift(iso: string, d: number) {
  const t = new Date(`${iso}T00:00:00Z`);
  t.setUTCDate(t.getUTCDate() + d);
  return t.toISOString().slice(0, 10);
}
const nextDay = (iso: string) => shift(iso, 1);
const prevDay = (iso: string) => shift(iso, -1);

export function matchCell(t: RowTest, text: string, n?: number): boolean {
  const s = text.trim();
  switch (t.op) {
    case "empty": return s === "" || n === 0;
    case "filled": return s !== "" && n !== 0;
    case "contains": { const f = foldVi(s); return t.words.every((w) => f.includes(w)); }
    case "not_contains": { const f = foldVi(s); return !t.words.every((w) => f.includes(w)); }
    case "starts": return foldVi(s).startsWith(t.words[0]);
    case "equals": return foldVi(s) === t.words[0];
    case "in": { const f = foldVi(s); return t.vals.some((v) => f === foldVi(v) || f.startsWith(foldVi(v))); }
    case "not_in": { const f = foldVi(s); return !t.vals.some((v) => f === foldVi(v) || f.startsWith(foldVi(v))); }
    case "num": {
      const v = n ?? (s ? parseAmountText(s).n : null);
      if (v === null) return false;
      if (t.not) return v !== 0;
      if (t.lo !== null && (t.strictLo ? v <= t.lo : v < t.lo)) return false;
      if (t.hi !== null && (t.strictHi ? v >= t.hi : v > t.hi)) return false;
      return true;
    }
    case "date": {
      const iso = cellIso(s);
      if (!iso) return false;
      return (t.lo === null || iso >= t.lo) && (t.hi === null || iso <= t.hi);
    }
  }
}

export function toCond(field: string, kind: ColKind, raw: string): GridCond | null | "bad" {
  const t = parseFilter(kind, raw);
  if (t === null || t === "bad") return t;
  if ((t.op === "empty" || t.op === "filled") && kind === "date") return "bad";
  if (t.op === "empty") return { field, op: kind === "amount" ? "zero" : "empty" };
  if (t.op === "filled") return { field, op: kind === "amount" ? "nonzero" : "not_empty" };
  if (kind === "amount" && t.op === "num") {
    if (t.not) return { field, op: "nonzero" };
    if (t.strictLo && t.lo !== null) return { field, op: "gte", value: t.lo + 1 };
    if (t.strictHi && t.hi !== null) return { field, op: "lte", value: t.hi - 1 };
    if (t.lo !== null && t.hi !== null) return t.lo === t.hi ? (t.lo === 0 ? { field, op: "zero" } : { field, op: "eq", value: t.lo }) : { field, op: "between", value: [t.lo, t.hi] };
    return t.lo !== null ? { field, op: "gte", value: t.lo } : { field, op: "lte", value: t.hi! };
  }
  if (kind === "date" && t.op === "date") {
    if (t.lo && t.hi) return t.lo === t.hi ? { field, op: "on", value: t.lo } : { field, op: "between", value: [t.lo, t.hi] };
    return t.lo ? { field, op: "after", value: prevDay(t.lo) } : { field, op: "before", value: nextDay(t.hi!) };
  }
  if (kind === "account") {
    if (t.op === "starts") return { field, op: "prefix", value: t.s };
    if (t.op === "in" || t.op === "not_in") return { field, op: t.op, value: t.vals };
    return "bad";
  }
  if (kind === "category") return t.op === "in" || t.op === "not_in" ? { field, op: t.op, value: t.vals } : "bad";
  switch (t.op) {
    case "contains": return { field, op: "contains", value: t.s };
    case "not_contains": return { field, op: "not_contains", value: t.s };
    case "starts": return { field, op: "starts", value: t.s };
    case "equals": return { field, op: "starts", value: t.s };
    default: return "bad";
  }
}

export function condText(c: GridCond | undefined): string {
  if (!c) return "";
  const vs = Array.isArray(c.value) ? c.value.map(String) : c.value === undefined || c.value === "" ? [] : [String(c.value)];
  const dd = (s: string) => (/^\d{4}-\d{2}-\d{2}$/.test(s) ? isoDmy(s) : s);
  switch (c.op) {
    case "empty": case "zero": return EMPTY_WORD;
    case "not_empty": return FILLED_WORD;
    case "nonzero": return "!0";
    case "contains": case "prefix": case "eq": return vs[0] ?? "";
    case "not_contains": return `!${vs[0] ?? ""}`;
    case "starts": return `${vs[0] ?? ""}*`;
    case "in": return vs.join(", ");
    case "not_in": return `!${vs.join(", ")}`;
    case "gte": return `>=${vs[0] ?? ""}`;
    case "lte": return `<=${vs[0] ?? ""}`;
    case "between": return `${dd(vs[0] ?? "")}..${dd(vs[1] ?? "")}`;
    case "on": return dd(vs[0] ?? "");
    case "after": return `>${dd(vs[0] ?? "")}`;
    case "before": return `<${dd(vs[0] ?? "")}`;
    default: return vs.join(", ");
  }
}
