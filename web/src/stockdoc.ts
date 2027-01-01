import type { RowAction } from "./components/RowMenu";
import { parseMoney, readDecimal } from "./format";
import { baseQty } from "./units";

export type SlipKind = "receipt" | "issue" | "transfer";
export const SLIP_TITLE: Record<SlipKind, string> = { receipt: "Nhập kho", issue: "Xuất kho", transfer: "Chuyển kho" };

export interface LotPick { receipt_move_id: number; qty: string }
export interface StockReason { code: string; kind: SlipKind; name: string; account: string; default_account: string; hint: string; active: boolean }
export interface LineSource { key: string; line: number }
export interface StockDocLineInput {
  item: string; qty: string; amount?: number | null; memo?: string; inventory_account?: string | null; account?: string | null;
  lots?: LotPick[]; lot_no?: string; expiry?: string | null; alt_unit?: string; alt_qty?: string;
  source?: LineSource | null;
  dims?: Record<string, string | null>;
}
export interface StockDocInput {
  kind: SlipKind; reason: string; doc_no?: string | null; date: string; warehouse: string; to_warehouse?: string | null; final_warehouse?: string | null;
  object_code?: string | null; person?: string; department?: string; account?: string | null; memo?: string;
  ref_no?: string; ref_date?: string | null; attachments?: string; dims?: Record<string, string>;
  lines: StockDocLineInput[]; post: boolean; version?: number | null;
}
export interface StockDocRow {
  key: string; id: number | null; kind: SlipKind; doc_no: string; date: string; status: "draft" | "posted" | "cancelled"; source: string;
  reason: string; reason_name: string; warehouse: string; to_warehouse: string; final_warehouse?: string; source_doc?: number | null; person: string; object_code: string; object_name: string;
  memo: string; lines: number; qty: string; amount: number | null; uncosted: number; inventory_accounts: string; contra_accounts: string;
  voucher_id: string | null; voucher_no: string; created_by: string;
}
export interface StockDocLine {
  key: string; doc_no: string; date: string; kind: SlipKind; source: string; reason_name: string; move_id: number; item: string; item_name: string;
  unit: string; warehouse: string; to_warehouse: string; qty: string; amount: number | null; debit_account: string; credit_account: string;
  object_code: string; object_name: string; memo: string; lot_no: string; expiry: string | null; voucher_id: string | null; voucher_no: string;
}
export interface LinkLine { line: number; source_line: number; item: string; item_name: string; unit: string; qty: string }
export interface LinkView { key: string; doc_no: string; date: string; status: "draft" | "posted"; source: "purchase" | "slip"; lines: LinkLine[] }
export interface StockDocView extends StockDocRow {
  input: StockDocInput | null; detail: StockDocLine[]; version: number; cancel_reason: string;
  sources?: LinkView[]; issued?: LinkView[]; link_notes?: string[];
}
export interface IssueSourceRow {
  key: string; source: "purchase" | "slip"; doc_no: string; date: string; line: number; partner: string; partner_name: string;
  item: string; item_name: string; unit: string; method: string; warehouse: string; warehouse_name: string; account: string;
  lot_no: string; expiry: string | null; received: string; issued: string; drafted: string; remaining: string; over: string;
  available: string; suggest: string; unit_price: number | null; amount: number | null; receipt_move_id: number;
  dims: Record<string, string | null>; blocked: string;
}
export interface OnHandRow { item: string; item_name: string; unit: string; warehouse: string; account: string; qty: string; available: string }
export interface CostingLine {
  move_id: number; doc_no: string; date: string; item: string; item_name: string; unit: string; warehouse: string; qty: string; cost: number;
  debit_account: string; credit_account: string; transfer: boolean; error?: string;
}
export interface CostingChange { doc_no: string; date: string; item: string; warehouse: string; qty: string; old_cost: number; new_cost: number | null }
export interface CostingRedo { vouchers_cancelled: number; moves_reset: number; changes: CostingChange[]; old_total: number; new_total: number }
export interface AgingRow { item: string; item_name: string; unit: string; warehouse: string; qty: string; amount: number; last_in: string; last_out: string; idle_days: number; buckets: string[]; error?: string }
export interface LotBalance { item: string; item_name: string; unit: string; warehouse: string; lot_no: string; expiry: string | null; qty: string; days_left: number | null }
export interface CountMember { name: string; title: string; role: string }
export interface CountLine {
  line_no: number; item: string; item_name: string; unit: string; inventory_account: string; book_qty: string; book_amount: number; counted_qty: string;
  poor_qty: string; lost_qty: string; diff_qty: string; diff_amount: number; gain_amount: number | null; note: string; move_id: number | null; error?: string;
}
export interface CountResolution { id: number; date: string; decision: string; loss_amount: number; gain_amount: number; voucher_id: string; voucher_no: string }
export interface StockCount {
  id: number; doc_no: string; date: string; warehouse: string; warehouse_name: string; status: "draft" | "processed" | "cancelled"; purpose: string;
  conclusion: string; members: CountMember[]; lines: CountLine[]; version: number; surplus_lines: number; shortage_lines: number; loss_value: number;
  loss_uncosted: number; loss_resolved: number; gain_value: number; gain_resolved: number; resolutions: CountResolution[]; cancel_reason: string;
}
export interface ProvisionLine { item: string; item_name: string; unit: string; qty: string; cost: number; nrv_unit: number | null; required: number; note: string; error?: string }
export interface Provision {
  id: number | null; as_of: string; account: string; expense: string; lines: ProvisionLine[]; required: number; previous: number; difference: number;
  voucher_id: string | null; voucher_no: string; memo: string;
}
export interface Norm { product: string; product_name: string; unit: string; lines: { component: string; qty: string; note: string }[] }

export const SOURCE_LABEL: Record<string, string> = {
  slip: "Phiếu kho", purchase: "Mua hàng", sale: "Bán hàng", return: "Trả lại hàng", stocktake: "Kiểm kê", assembly: "Lắp ráp, tháo dỡ",
  production: "Sản xuất", old: "Phiếu cũ chưa có số",
};
export const DOC_STATUS: Record<string, string> = { draft: "Nháp", posted: "Đã ghi sổ kho", cancelled: "Đã hủy" };

export function cellQty(s: string): string {
  const v = readDecimal(s);
  return v === null || v.startsWith("-") ? "" : v;
}

export interface PastedLine { item: string; qty: string; price: number; amount: number; lot_no: string; memo: string }
export function parsePasted(kind: SlipKind, text: string, items: { code: string }[]): { lines: PastedLine[]; errors: string[] } {
  const known = new Map(items.map((i) => [i.code.toLowerCase(), i.code]));
  const lines: PastedLine[] = [];
  const errors: string[] = [];
  const rows = text.split(/\r?\n/);
  for (const [i, raw] of rows.entries()) {
    if (!raw.trim()) continue;
    const c = raw.split("\t").map((x) => x.trim());
    const code = known.get((c[0] ?? "").toLowerCase());
    const qty = cellQty(c[1] ?? "");
    if (!code && !qty && !lines.length && !errors.length) continue;
    if (!code) { errors.push(`Dòng ${i + 1}: không có mã hàng "${c[0]}" trong danh mục.`); continue; }
    if (!(Number(qty) > 0)) { errors.push(`Dòng ${i + 1} (${code}): số lượng "${c[1] ?? ""}" không đọc được.`); continue; }
    if (kind === "receipt") {
      const price = parseMoney(c[2] ?? "");
      const amount = parseMoney(c[3] ?? "") || Math.round(price * Number(qty));
      if (!(amount > 0)) { errors.push(`Dòng ${i + 1} (${code}): thiếu đơn giá hoặc thành tiền.`); continue; }
      lines.push({ item: code, qty, price: price || Math.round(amount / Number(qty)), amount, lot_no: c[4] ?? "", memo: c[5] ?? "" });
    } else lines.push({ item: code, qty, price: 0, amount: 0, lot_no: c[2] ?? "", memo: c[3] ?? "" });
  }
  return { lines, errors };
}

export function normLines(norm: Norm | undefined, product: number): { item: string; qty: string }[] {
  if (!norm || !(product > 0)) return [];
  return norm.lines.map((l) => ({ item: l.component, qty: baseQty(Number(l.qty) || 0, product) }));
}

export function issueBlock(r: Pick<StockDocRow, "kind" | "status" | "source" | "source_doc">): string | undefined {
  if (r.kind !== "receipt") return "chỉ lập từ phiếu nhập";
  if (r.status === "cancelled") return "phiếu đã hủy";
  if (r.status !== "posted") return "phiếu chưa ghi sổ kho";
  if (r.source_doc) return "phiếu xác nhận hàng đang chuyển";
  if (r.source !== "slip" && r.source !== "purchase") return `phiếu do ${SOURCE_LABEL[r.source] ?? r.source} lập`;
  return undefined;
}

export function docActions(r: StockDocRow, on: { view: () => void; edit: () => void; post: () => void; unpost: () => void; copy: () => void; print: () => void; voucher: () => void; cancel: () => void; issue?: () => void }): RowAction[] {
  const own = r.source === "slip";
  const no = own ? undefined : `phiếu do ${SOURCE_LABEL[r.source] ?? r.source} lập`;
  const own2 = r.source_doc ? "phiếu xác nhận hàng đang chuyển, chỉ hủy rồi xác nhận lại" : undefined;
  const dead = r.status === "cancelled" ? "phiếu đã hủy" : undefined;
  return [
    { label: "Xem", run: on.view },
    { label: "Sửa", run: on.edit, disabled: no ?? dead ?? own2 },
    r.status === "posted" ? { label: "Bỏ ghi sổ kho", run: on.unpost, disabled: no ?? own2 } : { label: "Ghi sổ kho", run: on.post, disabled: no ?? dead },
    { label: "Nhân bản", run: on.copy, disabled: no ?? own2 },
    ...(on.issue && r.kind === "receipt" ? [{ label: "Lập phiếu xuất", run: on.issue, disabled: issueBlock(r) }] : []),
    { label: "In phiếu", run: on.print, disabled: dead },
    { label: "Mở chứng từ kế toán", run: on.voucher, disabled: r.voucher_id ? undefined : "chưa có bút toán" },
    { label: "Hủy phiếu", run: on.cancel, disabled: no ?? dead, danger: true },
  ];
}

const r4 = (n: number) => Math.round(n * 1e4) / 1e4;

export function sourceRoom(s: Pick<IssueSourceRow, "remaining" | "drafted">): number {
  return Math.max(r4((Number(s.remaining) || 0) - (Number(s.drafted) || 0)), 0);
}

export function setDims(d: Record<string, string | null> | undefined): Record<string, string> {
  return Object.fromEntries(Object.entries(d ?? {}).filter((e): e is [string, string] => !!e[1]));
}

export interface SourcePick { row: IssueSourceRow; qty: string }
export interface SlipPrefill { warehouse: string; date: string; ref: string; refDate: string; memo: string; picks: SourcePick[]; notes: string[] }

const docsOf = (picks: SourcePick[]) => [...new Map(picks.map((p) => [p.row.key, p.row])).values()];

export function prefillFrom(picks: SourcePick[], notes: string[] = []): SlipPrefill {
  const docs = docsOf(picks);
  const first = docs[0];
  const ref = first ? first.doc_no + (docs.length > 1 ? ` và ${docs.length - 1} phiếu khác` : "") : "";
  const objects = new Set(picks.map((p) => p.row.dims?.cost_object).filter(Boolean));
  return {
    warehouse: picks[0]?.row.warehouse ?? "",
    date: picks.reduce((d, p) => (p.row.date > d ? p.row.date : d), ""),
    ref, refDate: first?.date ?? "",
    memo: ref ? `Xuất kho theo phiếu nhập ${ref}` : "",
    picks,
    notes: [...notes, ...(objects.size > 1 ? ["Các dòng hàng thuộc nhiều đối tượng tập hợp chi phí khác nhau. VAB giữ đối tượng của từng dòng; mẫu 02-VT chỉ có một đối tượng hạch toán, nên muốn tách phiếu thì lập phiếu xuất riêng cho từng đối tượng."] : [])],
  };
}

export interface PivotRow { item: string; item_name: string; unit: string; by: Record<string, number>; total: number; min: number | null; short: number }
export function pivotOnHand(rows: OnHandRow[], minOf: (item: string) => string | undefined): PivotRow[] {
  const m = new Map<string, PivotRow>();
  for (const r of rows) {
    let x = m.get(r.item);
    if (!x) {
      const t = minOf(r.item);
      x = { item: r.item, item_name: r.item_name, unit: r.unit, by: {}, total: 0, min: t && Number.isFinite(Number(t)) ? Number(t) : null, short: 0 };
      m.set(r.item, x);
    }
    const q = Number(r.qty) || 0;
    x.by[r.warehouse] = Math.round(((x.by[r.warehouse] ?? 0) + q) * 1e4) / 1e4;
    x.total = Math.round((x.total + q) * 1e4) / 1e4;
  }
  const out = [...m.values()];
  for (const x of out) x.short = x.min !== null && x.total < x.min ? Math.round((x.min - x.total) * 1e4) / 1e4 : 0;
  return out.sort((a, b) => a.item.localeCompare(b.item));
}

export interface GroupedLine { key: string; label: string; lines: number; amount: number; uncosted: number }
export function groupLines(rows: StockDocLine[], by: "reason" | "contra" | "object" | "warehouse" | "item"): GroupedLine[] {
  const m = new Map<string, GroupedLine>();
  for (const r of rows) {
    const [k, label] = by === "reason" ? [r.reason_name || SOURCE_LABEL[r.source] || r.source, r.reason_name || SOURCE_LABEL[r.source] || r.source]
      : by === "contra" ? [r.kind === "receipt" ? r.credit_account : r.debit_account, (r.kind === "receipt" ? r.credit_account : r.debit_account) || "(không có bút toán)"]
      : by === "object" ? [r.object_code, r.object_code ? `${r.object_code} ${r.object_name}` : "(không có đối tượng)"]
      : by === "item" ? [r.item, `${r.item} ${r.item_name}`]
      : [r.warehouse, r.warehouse];
    const x = m.get(k) ?? { key: k, label, lines: 0, amount: 0, uncosted: 0 };
    x.lines++; x.amount += r.amount ?? 0; if (r.amount === null) x.uncosted++;
    m.set(k, x);
  }
  return [...m.values()].sort((a, b) => b.amount - a.amount || a.label.localeCompare(b.label));
}

export function provisionNeed(qty: string, cost: number, nrvUnit: number | null): number {
  if (nrvUnit === null) return 0;
  return Math.max(0, cost - Math.round((Number(qty) || 0) * nrvUnit));
}
