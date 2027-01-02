import { api, ApiError } from "./api";
import { askConfirm } from "./components/Ask";
import { money } from "./format";

export type PairMode = "allow" | "warn" | "ask" | "block";
export interface PreviewLine { debit: string; debit_name: string; debit_object: string; credit: string; credit_name: string; credit_object: string; amount: number; memo: string }
export interface PreviewLater { item: string; name: string; qty: string; debit: string; debit_name: string; credit: string; credit_name: string }
export interface PairFinding { rule_id: number; kind: string; mode: PairMode; message: string; voucher_id: string; voucher_no: string; date: string; doc_type: string; item: string; debit: string; credit: string; amount: number; memo: string; line?: number; field?: string }
export interface PostingPreview { lines: PreviewLine[]; later: PreviewLater[]; findings: PairFinding[] }
export interface PairRule { id: number; kind: string; doc_type: string; debit: string; credit: string; mode: PairMode; message: string; builtin: boolean; updated_by: string; updated_at: string }

export const PAIR_MODES: Record<string, string> = { allow: "Cho phép", warn: "Cảnh báo tại ô", ask: "Hỏi lại khi ghi", block: "Chặn" };
export const PAIR_KINDS: Record<string, string> = {
  pair: "Cặp tài khoản Nợ, Có", stock_nature: "Tài khoản kho theo tính chất mặt hàng", material_cogs: "Vật liệu, công cụ xuất vào giá vốn",
  service_revenue: "Dịch vụ ghi doanh thu hàng hóa", asset_vat: "Thuế đầu vào khi mua tài sản",
  account_missing: "Bỏ trống tài khoản", account_class: "Tài khoản ngoài nhóm thường dùng của ô", object_missing: "Thiếu đối tượng",
};
export const SINGLE_KINDS = ["account_missing", "account_class", "object_missing"];
export const DOC_GROUPS: Record<string, string> = {
  "": "Mọi loại chứng từ", purchase: "Mua hàng", sale: "Bán hàng", adjust: "Trả lại, giảm giá", stock: "Kho", asset: "Tài sản, CCDC", payroll: "Tiền lương", cost: "Giá thành",
  voucher: "Phiếu thu, chi, kế toán", other: "Nghiệp vụ khác",
};

export const pairText = (d: string, c: string) => [d && `Nợ ${d}`, c && `Có ${c}`].filter(Boolean).join(" / ");
export const findingText = (f: PairFinding) => (f.field ? f.message : `${pairText(f.debit, f.credit)}${f.item ? ` (${f.item})` : ""}${f.amount ? ` ${money(f.amount)}` : ""}: ${f.message}`);

export function uniqueFindings(fs: PairFinding[]): PairFinding[] {
  const m = new Map<string, PairFinding>();
  for (const f of fs) {
    const k = f.field ? f.message : `${f.rule_id}|${f.debit}|${f.credit}|${f.item}`;
    const o = m.get(k);
    m.set(k, o ? { ...o, amount: o.amount + f.amount } : f);
  }
  return [...m.values()];
}

export async function confirmPairs(method: "POST" | "PUT", path: string, body: unknown): Promise<boolean> {
  let p: PostingPreview | null;
  try { p = await api.preview<PostingPreview>(method, path, body); } catch (e) { if (e instanceof ApiError) return true; throw e; }
  return askFindings(p?.findings ?? []);
}
export async function askFindings(all: PairFinding[]): Promise<boolean> {
  if (all.some((f) => f.mode === "block")) return true;
  const fs = uniqueFindings(all.filter((f) => f.mode === "ask"));
  if (!fs.length) return true;
  const more = fs.length > 8 ? ` Còn ${fs.length - 8} chỗ khác, xem ở Dò cặp tài khoản.` : "";
  return askConfirm("Kiểm tra cặp tài khoản", `Chứng từ có ${fs.length} chỗ cần xem lại tài khoản trước khi ghi sổ.${more}`, { ok: "Vẫn ghi sổ", warnings: fs.slice(0, 8).map(findingText) });
}
