import { api, ApiError } from "./api";
import { digestDiff, type Digest } from "./formcheck";
import { dmy, minorText, moneyZ, uid } from "./format";
import { LINE_DIMS } from "./modules/DimExtra";
import type { Account, AccObject, VoucherIn, VoucherView } from "./types";

export interface Line { k: string; memo: string; auto?: string; debit: string; credit: string; amount: number; dObj: string; cObj: string; orig: string; manual: boolean; dims: Record<string, string>; from?: Origin;  adv?: boolean }
interface Origin { debit?: string; credit?: string; orig?: { n: number; cur: string } }

type Accounts = Map<string, Account>;
type Minor = Map<string, number>;
interface Saved { memo: string; debit?: string | null; credit?: string | null; amount: number; dObj?: string | null; cObj?: string | null; orig?: { n: number; cur: string } | null; manual?: boolean; adv?: boolean; dims?: Record<string, string | null> }
const setDims = (d: Record<string, string | null> | undefined) => Object.fromEntries(Object.entries(d ?? {}).filter(([, v]) => !!v)) as Record<string, string>;
export const lineOf = (s: Saved, acc: Accounts, minor: Minor): Line => ({
  k: uid(), memo: s.memo, debit: acc.get(s.debit ?? "")?.code ?? "", credit: acc.get(s.credit ?? "")?.code ?? "", amount: s.amount, dObj: s.dObj ?? "", cObj: s.cObj ?? "",
  orig: s.orig ? minorText(s.orig.n, minor.get(s.orig.cur) ?? 2) : "", manual: !!s.manual, dims: setDims(s.dims), ...(s.adv ? { adv: true } : {}),
  from: { debit: s.debit ?? undefined, credit: s.credit ?? undefined, orig: s.orig ?? undefined },
});
export const linesOf = (v: VoucherView, acc: Accounts, minor: Minor): Line[] => v.voucher.lines.map((l) => lineOf({
  memo: l.memo, debit: l.debit_account, credit: l.credit_account, amount: l.amount.amount, dObj: l.debit_object, cObj: l.credit_object,
  orig: l.amount.foreign && { n: l.amount.foreign.original, cur: l.amount.foreign.currency }, manual: l.amount.foreign?.manual && !l.amount.foreign.advance, adv: l.amount.foreign?.advance, dims: l.dims,
}, acc, minor));
export const patchLine = (l: Line, p: Partial<Line>): Line => ({
  ...l, ...(["debit", "credit", "dObj", "cObj", "orig", "amount"].some((k) => k in p) ? { adv: undefined } : {}), ...p, ...(l.from ? { from: { debit: "debit" in p ? undefined : l.from.debit, credit: "credit" in p ? undefined : l.from.credit, orig: "orig" in p ? undefined : l.from.orig } } : {}),
});
export function refreshLines(ls: Line[], acc: Accounts, minor: Minor): Line[] {
  let changed = false;
  const next = ls.map((l) => {
    const f = l.from;
    if (!f) return l;
    const debit = (f.debit && acc.get(f.debit)?.code) || l.debit, credit = (f.credit && acc.get(f.credit)?.code) || l.credit;
    const orig = f.orig && minor.has(f.orig.cur) ? minorText(f.orig.n, minor.get(f.orig.cur)!) : l.orig;
    if (debit === l.debit && credit === l.credit && orig === l.orig) return l;
    changed = true;
    return { ...l, debit, credit, orig };
  });
  return changed ? next : ls;
}
export const unresolved = (l: Line): "debit" | "credit" | null => (l.from?.debit && !l.debit ? "debit" : l.from?.credit && !l.credit ? "credit" : null);

export interface Kept {
  type: string; at: string; postDate: string; docDate: string; memo: string; objId: string; no: string; noTouched: boolean; lines: Line[];
  version?: number | null; idem?: string;
  cur?: string; rate?: string; rateTouched?: boolean; rateReason?: string; cashItem?: string; itemTouched?: boolean;
  copySrc?: { id: string; no: string; notes: string[] } | null;
}

export interface Head { postDate: string; docDate: string; objId: string; memo: string; cur: string; rate: string }
export function digest(h: Head, ls: Line[], x: { reason: string; functional: string; objById: Map<string, AccObject>; dimById: Map<string, { code: string }> }): Digest {
  const o = (id: string) => x.objById.get(id)?.code;
  return [
    ["Ngày hạch toán", dmy(h.postDate)], ["Ngày chứng từ", dmy(h.docDate)], ["Đối tượng", o(h.objId) ?? ""], [x.reason, h.memo.trim()], ["Loại tiền", h.cur || x.functional], ["Tỷ giá", h.cur ? h.rate : ""],
    ...ls.map((l, i): Digest[number] => [`Dòng ${i + 1}`, [l.memo, `Nợ ${l.debit || "?"} / Có ${l.credit || "?"}`, h.cur ? `${l.orig} ${h.cur}` : moneyZ(l.amount), o(l.dObj), o(l.cObj), ...LINE_DIMS.map(([k]) => x.dimById.get(l.dims[k] ?? "")?.code)].filter(Boolean).join(" · ")]),
  ];
}
export type Diff = ReturnType<typeof digestDiff>;

export function sameAsSent(v: VoucherView, b: VoucherIn, acc: Accounts): boolean {
  const x = v.voucher, code = (id: string) => acc.get(id)?.code ?? "";
  const dims = (d: Record<string, string | null> | undefined) => JSON.stringify(Object.entries(setDims(d)).sort());
  return x.posting_date === b.posting_date && x.voucher_date === b.voucher_date && x.memo.trim() === b.memo.trim() && (x.object_id ?? null) === (b.object_id ?? null)
    && (x.currency ?? "") === (b.currency ?? "") && (!b.exchange_rate || Number(x.exchange_rate) === Number(b.exchange_rate)) && x.lines.length === b.lines.length
    && b.lines.every((l, i) => {
      const y = x.lines[i];
      return (!l.debit_code || code(y.debit_account) === l.debit_code) && (!l.credit_code || code(y.credit_account) === l.credit_code)
        && (l.amount == null || y.amount.amount === l.amount) && (l.original == null || y.amount.foreign?.original === l.original)
        && (l.debit_object ?? null) === (y.debit_object ?? null) && (l.credit_object ?? null) === (y.credit_object ?? null) && y.memo.trim() === l.memo.trim() && dims(y.dims) === dims(l.dims);
    });
}

export type Job =
  | { kind: "create"; path: string; body: VoucherIn; key: string }
  | { kind: "update"; id: string; version: number; body: VoucherIn; post: boolean; step: "put" | "act"; actions: string[] };

export const isLost = (e: unknown) => e instanceof ApiError && (e.code === "network" || e.status === 408 || (e.status >= 500 && e.code !== "database_busy"));
export const LOST_TEXT = "Không nhận được trả lời của máy chủ, chưa biết chứng từ đã ghi hay chưa nên form tạm khóa. Bấm Kiểm tra lại: VAB hỏi lại bằng đúng nội dung vừa gửi, không ghi trùng; có kết quả rồi hãy sửa tiếp.";

export const savedIdOf = (e: ApiError) => ((e.details?.saved as { voucher?: { id?: string } } | undefined)?.voucher?.id) || null;

export async function lastEditor(id: string): Promise<string> {
  const rows = await api.get<{ seq: number; at: string; actor: string }[]>(`/vouchers/${id}/history`).catch(() => []);
  const r = Array.isArray(rows) ? [...rows].sort((a, b) => b.seq - a.seq)[0] : undefined;
  if (!r) return "người khác sửa";
  const t = new Date(r.at);
  return `${r.actor} sửa lúc ${t.toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" })} ngày ${t.toLocaleDateString("vi-VN")}`;
}

const shown = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)].filter((e) => !e.closest("[hidden]"));
export const reasonBox = () => shown('input[aria-label="Lý do tỷ giá"]')[0];
export const accountBox = (k: string, side: "debit" | "credit") =>
  shown(".vgrid[data-tab=post] tr[data-k]").find((r) => r.dataset.k === k)?.querySelectorAll<HTMLElement>(".picker input")[side === "debit" ? 0 : 1];

type Owner = NonNullable<VoucherView["owner"]>;
export const OWNER_SCREEN: Record<string, string> = {
  invoice_receipt: "buy/invrecv", transit: "buy/transit", purchase_cost: "buy/pcost", assembly: "stock/assembly", stagecost: "costing/stage", prodcost: "costing/prod", jobcost: "costing/job",
  overhead: "costing/overhead", stock_costing: "stock/costing", stock_count: "stock/stocktake", stock_provision: "stock/provision", asset_run: "assets/runs", asset_increase: "assets/fixed",
  asset_disposal: "assets/fixed", asset_upgrade: "assets/fixed", asset_revalue: "assets/fixed", cit: "tax/cit", deferred: "sell/deferred", vat_offset: "tax/summary", payroll_run: "payroll/runs",
  payroll_payment: "payroll/runs", advance: "general/advances", retro: "general/compare", loan_interest: "bank/loans", loan_voucher: "bank/loans", cash_count: "cash/count",
};
export function ownerHash(o: Owner, lines: { debit: string; credit: string }[]): string | null {
  const has = (p: string, side?: "debit") => lines.some((l) => l.debit.startsWith(p) || (!side && l.credit.startsWith(p)));
  const s = o.module === "trade_adjust" ? (has("331") ? "buy/adjust" : "sell/adjust") : o.module === "stock" ? (has("15", "debit") ? "stock/in" : "stock/out") : OWNER_SCREEN[o.module];
  return s ? `#/${s}` : null;
}
export const tradeKindOf = (id: string) => api.get<{ kind: "purchase" | "sale" }>(`/trade/documents/${id}`).then((t) => t.kind, () => null);
export const tradeScreen = (k: "purchase" | "sale") => (k === "purchase" ? "Mua hàng" : "Bán hàng");

export const takesObject = (a?: { code: string; object_kind?: string | null; track_fx?: boolean } | null) =>
  !!a && (!!a.object_kind || (!!a.track_fx && !/^11[123]/.test(a.code)));
