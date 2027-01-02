
const nf = new Intl.NumberFormat("vi-VN", { maximumFractionDigits: 0 });
export const money = (n: number | null | undefined) => (n ? nf.format(n) : "");
export const moneyZ = (n: number | null | undefined) => nf.format(n ?? 0);
function splitNumber(t: string, single: (dot: boolean, whole: string, tail: string) => boolean): [string, string] | null {
  const seps = t.replace(/\d/g, "");
  if (!seps) return [t, ""];
  const last = seps[seps.length - 1], at = t.lastIndexOf(last), whole = t.slice(0, at), tail = t.slice(at + 1);
  const plain = (x: string) => x.replace(/[.,]/g, "");
  if (seps.length === 1) return single(last === ".", whole, tail) ? [whole, tail] : [plain(t), ""];
  const before = seps.slice(0, -1);
  if (!before.includes(last)) return [plain(whole), tail];
  return [...before].every((c) => c === last) ? [plain(t), ""] : null;
}
export function readDecimal(text: string, { maxFrac }: { maxFrac?: number } = {}): string | null {
  const m = /^(-?)([\d.,]*\d[\d.,]*)$/.exec(text.replace(/\s/g, ""));
  const p = m && splitNumber(m[2], (dot, whole, tail) => !(dot && tail.length === 3 && /^\d{1,3}$/.test(whole) && Number(whole) > 0));
  if (!m || !p) return null;
  const whole = p[0].replace(/^0+(?=\d)/, "") || "0";
  const frac = p[1].replace(/0+$/, "");
  let out = frac ? `${whole}.${frac}` : whole;
  if (maxFrac !== undefined && frac.length > maxFrac) out = String(Math.round(Number(`${out}e${maxFrac}`)) / 10 ** maxFrac);
  return Number(out) === 0 ? "0" : m[1] + out;
}
export const DECIMAL_HINT = "1,5 và 1.5 đều là một phẩy năm; 1.500 là một nghìn năm trăm";
export function parseAmountText(s: string): { n: number; frac: boolean } {
  let t = s.trim().replace(/\s|₫|vnd|đ/gi, "");
  let neg = false;
  if (/^\(.*\)$/.test(t)) { neg = true; t = t.slice(1, -1); }
  if (t.startsWith("-")) { neg = true; t = t.slice(1); }
  t = t.replace(/[^\d.,]/g, "");
  const [ip, fp] = splitNumber(t, (_dot, _whole, tail) => tail.length === 1 || tail.length === 2) ?? [t.replace(/[.,]/g, ""), ""];
  if (!ip && !fp) return { n: 0, frac: false };
  const v = Number(`${ip || "0"}.${fp || "0"}`);
  if (!Number.isFinite(v)) return { n: 0, frac: false };
  const r = Math.round(v);
  return { n: r === 0 ? 0 : neg ? -r : r, frac: !!fp && Number(fp) !== 0 };
}
export const parseMoney = (s: string): number => parseAmountText(s).n;
export const parseDec = (s: string): number => Number(readDecimal(s.replace(/[^\d.,\s-]/g, "")) ?? 0);
export const minorText = (n: number | null | undefined, minor: number) =>
  n == null ? "" : minor > 0 ? (n / 10 ** minor).toLocaleString("vi-VN", { maximumFractionDigits: minor }) : n.toLocaleString("vi-VN");
export const minorParse = (s: string, minor: number): number | null => {
  const v = readDecimal(s);
  return v === null ? null : Math.round(Number(`${v}e${minor}`)) || 0;
};
export const rateParse = (s: string): string => readDecimal(s) ?? s.replace(/\s/g, "");
export const rateText = (r: string | null | undefined) => {
  if (!r) return "";
  const n = Number(r);
  return Number.isFinite(n) ? n.toLocaleString("vi-VN", { maximumFractionDigits: 6 }) : r;
};
export const fxConvert = (original: number, minor: number, rate: string): number => {
  const r = Number(rate);
  return Number.isFinite(r) ? Math.round((original / 10 ** minor) * r) : 0;
};
export const rateOn = (rates: { date: string; rate: string }[], date: string): string | null => {
  let best: { date: string; rate: string } | null = null;
  for (const r of rates) if (r.date <= date && (!best || r.date > best.date)) best = r;
  return best?.rate ?? null;
};
const nf4 = new Intl.NumberFormat("vi-VN", { maximumFractionDigits: 4 });
export const decShow = (n: number | null | undefined) => (n ? nf4.format(n) : "");
export const dmy = (iso: string | null | undefined) => {
  if (!iso) return "";
  const [y, m, d] = iso.slice(0, 10).split("-");
  return `${d}/${m}/${y}`;
};
export const isoToday = () => {
  const t = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return `${t.getFullYear()}-${p(t.getMonth() + 1)}-${p(t.getDate())}`;
};

export type RangeKey = "month" | "quarter" | "year" | "lastmonth" | "lastquarter" | "lastyear" | "custom";
export const RANGE_LABEL: Record<RangeKey, string> = { month: "Tháng này", lastmonth: "Tháng trước", quarter: "Quý này", lastquarter: "Quý trước", year: "Năm nay", lastyear: "Năm trước", custom: "Tùy chọn" };
export function rangeOf(k: RangeKey, base = new Date()): { from: string; to: string } {
  const y = base.getFullYear();
  const m = base.getMonth();
  const iso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  switch (k) {
    case "lastmonth":
      return { from: iso(new Date(y, m - 1, 1)), to: iso(new Date(y, m, 0)) };
    case "quarter": {
      const q = Math.floor(m / 3) * 3;
      return { from: iso(new Date(y, q, 1)), to: iso(new Date(y, q + 3, 0)) };
    }
    case "lastquarter": {
      const q = Math.floor(m / 3) * 3 - 3;
      return { from: iso(new Date(y, q, 1)), to: iso(new Date(y, q + 3, 0)) };
    }
    case "lastyear":
      return { from: `${y - 1}-01-01`, to: `${y - 1}-12-31` };
    case "year":
      return { from: `${y}-01-01`, to: `${y}-12-31` };
    default:
      return { from: iso(new Date(y, m, 1)), to: iso(new Date(y, m + 1, 0)) };
  }
}

export const STATUS_LABEL: Record<string, string> = {
  draft: "Nháp",
  submitted: "Chờ duyệt",
  approved: "Đã duyệt",
  posted: "Đã ghi sổ",
  cancelled: "Đã hủy",
};

export const uid = () => (crypto.randomUUID ? crypto.randomUUID() : `${Date.now()}-${Math.random().toString(16).slice(2)}`);
