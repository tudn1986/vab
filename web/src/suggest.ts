import type { InboxRow } from "./modules/Inbox";
import { money } from "./format";

export type FillField = "item" | "mode" | "factor" | "warehouse" | "account" | "department" | "expense_item" | "doc_type";
export interface FilledCell { field: string; value: string; state: "new" | "seen" | "edited" | string }
export type Fill = Partial<Record<FillField, { value: string; state: "new" | "seen" | "edited" }>>;
export interface SellerLine { code: string; name: string; unit: string; qty: string; unit_price: string; amount: number; discount: number; vat_code: string; vat_amount: number | null }

export interface SugEvidence { voucher_id: string; voucher_no: string; date: string; line_no: number; description: string; trade: boolean; invoice_no: string }
export interface SugOption { value: string; name: string; basis: string; count: number; total: number; last_date: string; why: string; evidence: SugEvidence[]; hidden: number }
export interface SugField { field: string; label: "thong_nhat" | "can_chon" | "tham_khao" | string; prefill: boolean; options: SugOption[]; note: string }
export interface SugLine { line_no: number; group: number; fields: SugField[]; holds: string[]; notes: string[]; sources: string[] }
export interface SugHabit { field: string; value: string; name: string; count: number; total: number }
export interface SugRelated { kind: "booked" | "awaiting" | "maybe" | "cancelled" | string; voucher_id: string; voucher_no: string; date: string; amount: number; trade: boolean; reason: string }
export interface SugMaybe { series: string; number: string; issue_date: string; gross_amount: number; voucher_id: string; voucher_no: string; voucher_date: string; trade: boolean }
export interface SugAnswer {
  mode: string; months: number; lines: SugLine[]; doc_type: SugField | null; habits: SugHabit[]; vouchers: number;
  related: SugRelated[]; maybe: SugMaybe[]; portal: { invoices: number; linked: number; unbooked: number; void: number; lines: number; paired: number };
}
export interface SugConfirm { series: string; number: string; voucher_id: string }

export interface FormLine {
  k: string; item: string; desc: string; wh: string; qty: string; price: number; amount: number; disc: number; account: string; vat: string; vatAmt: number | null;
  dep: string; exp: string; prj: string; ctr: string; co: string; st: string; direct: boolean; transit: boolean; cu: string; cf: number;
  sn?: number;
  seller?: SellerLine;
  fill?: Fill;
  touched?: string[];
}

export const FIELD_NAME: Record<string, string> = {
  item: "Mã hàng", mode: "Cách ghi", factor: "Quy đổi", warehouse: "Kho", account: "TK Nợ", department: "Bộ phận", expense_item: "Khoản mục",
  project: "Công trình", contract: "Hợp đồng", cost_object: "Đối tượng THCP", statistic: "Mã thống kê", doc_type: "Loại chứng từ",
};
export const MODE_NAME: Record<string, string> = { none: "Không qua kho", direct: "Dùng ngay", transit: "Hàng đi đường", stock: "Nhập kho" };
const KEY_OF: Record<string, keyof FormLine> = { item: "item", warehouse: "wh", account: "account", department: "dep", expense_item: "exp", project: "prj", contract: "ctr", cost_object: "co", statistic: "st" };
const ORDER: FillField[] = ["item", "factor", "warehouse", "account", "department", "expense_item", "mode"];

export const unitKey = (u: string) => u.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/gi, "d").toLowerCase().trim().replace(/\.$/, "");
const num = (v: string) => Number(v) || 0;

export function cellOf(l: FormLine, field: string): string {
  if (field === "mode") return !l.item ? "none" : l.direct ? "direct" : l.transit ? "transit" : "stock";
  if (field === "factor") return l.cf !== 1 ? String(l.cf) : "";
  const k = KEY_OF[field];
  return k ? String(l[k] ?? "") : "";
}

export function patchOf(l: FormLine, field: string, value: string): Partial<FormLine> {
  if (field === "mode") return { direct: value === "direct", transit: value === "transit" };
  if (field === "factor") return value ? { cu: l.seller?.unit || l.cu, cf: num(value) || 1 } : { cu: "", cf: 1 };
  if (field === "item") return { item: value, cu: "", cf: 1 };
  const k = KEY_OF[field];
  return k ? ({ [k]: value } as Partial<FormLine>) : {};
}

const FIELDS_OF: Partial<Record<keyof FormLine, string>> = { item: "item", wh: "warehouse", account: "account", dep: "department", exp: "expense_item", cf: "factor", direct: "mode", transit: "mode" };

export function touchLine<T extends FormLine>(before: T, after: T, patch: Partial<T>): T {
  if (before.sn === undefined && !before.fill) return after;
  const touched = new Set(after.touched ?? []);
  const fill: Fill = { ...(after.fill ?? {}) };
  for (const [k, field] of Object.entries(FIELDS_OF)) {
    if (!(k in patch)) continue;
    const f = field as FillField;
    const changed = cellOf(before, f) !== cellOf(after, f);
    if (!changed && Object.keys(patch).length > 1) continue;
    if (changed || fill[f]) touched.add(f);
    if (fill[f]) fill[f] = { ...fill[f]!, state: cellOf(after, f) === fill[f]!.value ? "seen" : "edited" };
  }
  return { ...after, touched: [...touched], fill };
}

export const givenOf = (lines: FormLine[], docMode = "") => lines
  .filter((l) => l.sn !== undefined && (!!docMode || (l.touched ?? []).some((f) => f === "item" || f === "account" || f === "mode")))
  .map((l) => {
    const t = new Set(l.touched);
    return { line_no: l.sn!, item: t.has("item") ? l.item : null, mode: docMode ? docMode : t.has("item") || t.has("mode") ? cellOf(l, "mode") : null, account: t.has("account") && l.account ? l.account : null };
  });

export interface ApplyOpts {  noItem?: boolean }

export function applyAnswer<T extends FormLine>(lines: T[], a: SugAnswer, o: ApplyOpts = {}): T[] {
  return lines.map((l) => {
    const s = l.sn === undefined ? undefined : a.lines.find((x) => x.line_no === l.sn);
    if (!s) return l;
    let n: T = { ...l, fill: { ...(l.fill ?? {}) } };
    for (const field of ORDER) {
      if ((n.touched ?? []).includes(field)) continue;
      const f = s.fields.find((x) => x.field === field);
      const want = f?.prefill ? f.options[0]?.value ?? "" : "";
      const had = n.fill![field];
      if (had && had.state !== "new") continue;
      const now = cellOf(n, field);
      const stocked = !!n.item && !n.direct;
      const fits = field === "item" ? !o.noItem : field === "factor" ? !!n.item : field === "warehouse" ? stocked : field === "account" ? !stocked : field === "mode" ? !!n.item && want === "transit" : true;
      if (want && fits) {
        if (!had && field !== "mode" && now) continue;
        if (had?.value !== want || now !== want) n = { ...n, ...patchOf(n, field, want) } as T;
        n.fill = { ...n.fill, [field]: { value: want, state: "new" } };
      } else if (had) {
        n = { ...n, ...patchOf(n, field, field === "mode" ? "stock" : "") } as T;
        const { [field]: _gone, ...rest } = n.fill!;
        n.fill = rest;
      }
    }
    return n;
  });
}

const each = <T extends FormLine>(lines: T[], f: (field: FillField, c: { value: string; state: string }, l: T) => { value: string; state: "new" | "seen" | "edited" } | null): T[] =>
  lines.map((l) => (l.fill && Object.keys(l.fill).length
    ? { ...l, fill: Object.fromEntries(Object.entries(l.fill).map(([k, c]) => [k, f(k as FillField, c!, l)]).filter(([, c]) => c)) as Fill } : l));

export const seeAll = <T extends FormLine>(lines: T[]): T[] => each(lines, (_f, c) => ({ value: c.value, state: c.state === "new" ? "seen" : (c.state as "seen" | "edited") }));
export const seeOne = <T extends FormLine>(lines: T[], k: string, field: string): T[] =>
  lines.map((l) => (l.k === k && l.fill?.[field as FillField]?.state === "new" ? { ...l, fill: { ...l.fill, [field]: { ...l.fill[field as FillField]!, state: "seen" as const } } } : l));

export function dropFills<T extends FormLine>(lines: T[]): T[] {
  return lines.map((l) => {
    let n = l;
    const gone: string[] = [];
    for (const field of [...ORDER].reverse()) {
      const c = l.fill?.[field];
      if (!c || c.state === "edited") continue;
      n = { ...n, ...patchOf(n, field, field === "mode" ? "stock" : "") } as T;
      gone.push(field);
    }
    if (!gone.length) return l;
    return { ...n, fill: Object.fromEntries(Object.entries(l.fill!).filter(([k]) => !gone.includes(k))) as Fill, touched: [...new Set([...(l.touched ?? []), ...gone])] };
  });
}

export function fillCount(lines: FormLine[], doc?: { state: string } | null) {
  const all = [...lines.flatMap((l) => Object.values(l.fill ?? {})), ...(doc ? [doc] : [])];
  return { filled: all.length, unseen: all.filter((c) => c!.state === "new").length };
}

export const filledOf = (l: FormLine): FilledCell[] => Object.entries(l.fill ?? {}).map(([field, c]) => ({ field, value: c!.value, state: c!.state }));
export const fillFrom = (cells: FilledCell[] | null | undefined): Fill => Object.fromEntries((cells ?? []).filter((c) => c.field !== "doc_type").map((c) => [c.field, { value: c.value, state: c.state }])) as Fill;

export function diffOf(l: FormLine, qtyApi: (s: string) => string): string[] {
  const s = l.seller;
  if (!s) return [];
  const out: string[] = [];
  if (l.desc.trim() !== s.name.trim()) out.push("tên");
  if (num(qtyApi(l.qty)) !== num(s.qty)) out.push("số lượng");
  if (s.unit_price && Math.abs(l.price - num(s.unit_price)) > 1e-4) out.push("đơn giá");
  if (l.amount !== s.amount) out.push("thành tiền");
  if ((l.disc || 0) !== s.discount) out.push("chiết khấu");
  if (l.vat !== s.vat_code) out.push("thuế suất");
  if (l.vatAmt !== null && s.vat_amount !== null && l.vatAmt !== s.vat_amount) out.push("tiền thuế");
  return out;
}
export const restoreOf = (s: SellerLine, qtyShow: (q: string) => string) => ({
  desc: s.name, qty: qtyShow(s.qty), price: num(s.unit_price), priceText: undefined, amount: s.amount, disc: s.discount, vat: s.vat_code, vatAmt: s.vat_amount,
});

export interface InvTotals { net: number; disc: number; vat: number | null }
export function totalsOf(lines: FormLine[]): InvTotals | null {
  const s = lines.map((l) => l.seller).filter((x): x is SellerLine => !!x);
  return s.length ? { net: s.reduce((a, x) => a + x.amount, 0), disc: s.reduce((a, x) => a + x.discount, 0), vat: s.some((x) => x.vat_amount === null) ? null : s.reduce((a, x) => a + (x.vat_amount ?? 0), 0) } : null;
}

export const ratio = (o: SugOption) => (o.total ? `${o.count}/${o.total}` : "");
export const shownValue = (field: string, o: { value: string; name: string }) =>
  field === "mode" ? MODE_NAME[o.value] ?? o.name : field === "factor" ? o.name : field === "item" && !o.value ? "không mã hàng" : o.value;
const BASIS: Record<string, string> = { similar: "tên gần giống", catalog: "danh mục", habit: "thói quen NCC", branch: "chi nhánh khác", other: "NCC khác", default: "TK ngầm định", ledger: "theo sổ", item: "cùng mã hàng" };
export const basisShort = (o: SugOption) => BASIS[o.basis] ?? ratio(o);

export const needsPick = (l: FormLine, f: SugField) => f.label === "can_chon" && f.options.length > 0 && !(l.touched ?? []).includes(f.field) && !l.fill?.[f.field as FillField] && (f.field === "mode" || !cellOf(l, f.field));

export function sameLines<T extends FormLine>(lines: T[], a: SugAnswer | null, l: T): { line: T; patch: Partial<T>; fields: string[] }[] {
  const g = a?.lines.find((x) => x.line_no === l.sn)?.group;
  if (g === undefined) return [];
  const decided = ORDER.filter((f) => f !== "mode" && f !== "factor" && ((l.touched ?? []).includes(f) || l.fill?.[f]?.state === "seen"));
  if (!decided.length) return [];
  return lines.filter((x) => x.k !== l.k && a!.lines.find((y) => y.line_no === x.sn)?.group === g).map((x) => {
    const fields = decided.filter((f) => !(x.touched ?? []).includes(f) && cellOf(x, f) !== cellOf(l, f));
    let patch: Partial<T> = {};
    for (const f of fields) patch = { ...patch, ...patchOf({ ...x, ...patch }, f, cellOf(l, f)) } as Partial<T>;
    if (fields.includes("item")) patch = { ...patch, cu: l.cu, cf: l.cf } as Partial<T>;
    return { line: x, patch, fields };
  }).filter((x) => x.fields.length);
}

const nn = (x?: string | null) => (x ?? "").trim().replace(/^0+(?=\d)/, "");
const keyOf = (r: InboxRow) => [(r.series ?? "").trim().toUpperCase(), nn(r.number)].join("|");
const tax = (r: InboxRow) => (r.seller_tax_code ?? "").trim();

export function sameSeller(pool: InboxRow[], src: InboxRow): InboxRow[] {
  const seen = new Set([keyOf(src)]);
  const out: InboxRow[] = [];
  for (const r of pool) {
    if (r.direction !== "purchase" || !tax(r) || tax(r) !== tax(src)) continue;
    const k = keyOf(r);
    if (seen.has(k)) { const i = out.findIndex((x) => keyOf(x) === k); if (i >= 0 && !out[i].detail && !out[i].xml && (r.detail || r.xml)) out[i] = r; continue; }
    seen.add(k);
    out.push(r);
  }
  return out.sort((a, b) => (b.issue_date || "").localeCompare(a.issue_date || ""));
}
export const MAX_OLD = 50;
const MAX_CHARS = 1_400_000;
export function oldPayload(list: InboxRow[], pack: (r: InboxRow) => Record<string, unknown>): Record<string, unknown>[] {
  const out: Record<string, unknown>[] = [];
  let n = 0;
  for (const r of list) {
    if (out.length >= MAX_OLD) break;
    if (!r.detail && !r.xml) continue;
    const p = pack(r.detail ? { ...r, xml: null } : r);
    const size = JSON.stringify(p).length;
    if (n + size > MAX_CHARS) continue;
    n += size;
    out.push(p);
  }
  return out;
}
export const toFetch = (list: InboxRow[], max = 12) => list.filter((r) => !r.detail && !r.xml && r.source === "gdt" && !["4", "6"].includes(r.invoice_status ?? "")).slice(0, max);

export interface SugConfig { mode: "fill" | "show" | "off"; months: number; others: boolean; price_pct: number; asset_floor: number }
export const SUG_DEFAULTS: SugConfig = { mode: "fill", months: 24, others: true, price_pct: 30, asset_floor: 30_000_000 };
export const SUG_KEY = "purchase_suggest";
export function readConfig(v: string | null | undefined): SugConfig {
  try { const o = v ? JSON.parse(v) : null; return o && typeof o === "object" ? { ...SUG_DEFAULTS, ...o } : { ...SUG_DEFAULTS }; } catch { return { ...SUG_DEFAULTS }; }
}
export function checkConfig(c: SugConfig): string {
  if (!(c.months >= 1 && c.months <= 60)) return "Số tháng xem lại từ 1 đến 60.";
  if (!(c.price_pct >= 1 && c.price_pct <= 1000)) return "Mức lệch đơn giá từ 1 đến 1.000 phần trăm.";
  if (!(c.asset_floor >= 0)) return "Ngưỡng tài sản là số không âm.";
  return "";
}
const SHOW_KEY = "vab.suggest.showOnly";
export const readShowOnly = () => { try { return localStorage.getItem(SHOW_KEY) === "1"; } catch { return false; } };
export const saveShowOnly = (on: boolean) => { try { localStorage.setItem(SHOW_KEY, on ? "1" : "0"); } catch {  } };

export const relatedText = (r: SugRelated, dmy: (d: string) => string): string => {
  const no = r.voucher_no ? `phiếu ${r.voucher_no}` : "một phiếu bạn không có quyền xem";
  const at = r.date ? ` ngày ${dmy(r.date)}` : "";
  if (r.kind === "booked") return `Hóa đơn này đã ghi ở ${no}${at}.`;
  if (r.kind === "awaiting") return `Có thể là hóa đơn của ${no}${at}, đang chờ nhận hóa đơn, tổng tiền ${money(r.amount)}.`;
  if (r.kind === "cancelled") return `Từng lập ở ${no}${at}, đã hủy${r.reason ? `: ${r.reason}` : ""}. Vẫn lập lại được.`;
  return `Có thể đã ghi ở ${no}${at}: cùng nhà cung cấp, cùng số tiền ${money(r.amount)}, không ghi số hóa đơn.`;
};
