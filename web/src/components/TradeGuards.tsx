import { api, ApiError } from "../api";
import { askChoice, askConfirm, askReason } from "./Ask";
import type { CancelCheck } from "../cancel";
import { dmy, moneyZ } from "../format";
import type { TradeIn, TradeView, VoucherView } from "../types";

export interface SendReq { method: "POST" | "PUT"; path: string; body: TradeIn }

export const UNANSWERED = "Chưa biết chứng từ đã được ghi hay chưa vì không nhận được câu trả lời của máy chủ. Bấm Kiểm tra lại để gửi đúng nội dung cũ; có kết quả rồi mới sửa được.";

export const unanswered = (e: unknown): boolean =>
  !(e instanceof ApiError) || e.code === "network" || e.status === 408 || (e.status >= 500 && e.code !== "database_busy");

export function duplicateOf(e: unknown): { id: string; canAccept: boolean } | null {
  if (!(e instanceof ApiError) || e.code !== "invoice_duplicate") return null;
  const d = e.details as { voucher_id?: string; can_accept?: boolean } | undefined;
  return d?.voucher_id ? { id: d.voucher_id, canAccept: !!d.can_accept } : null;
}

export async function askDuplicate(message: string): Promise<{ reason: string } | "open" | null> {
  const choice = await askChoice("Hóa đơn đã có trên sổ", message, { ok: "Vẫn ghi, nêu lý do", alt: "Mở chứng từ đã có", cancel: "Không ghi" });
  if (choice === "alt") return "open";
  if (choice !== "ok") return null;
  const reason = await askReason("Lý do ghi hóa đơn trùng số", message, { ok: "Ghi sổ" });
  return reason ? { reason } : null;
}

export function savedOf(e: unknown): TradeView | null {
  if (!(e instanceof ApiError) || e.code !== "idempotency_mismatch") return null;
  return (e.details as { saved?: TradeView } | undefined)?.saved ?? null;
}

export function savedDiff(saved: TradeView, b: TradeIn): string {
  const net = b.lines.reduce((a, l) => a + l.amount - (l.discount ?? 0), 0);
  const out = [
    saved.date !== b.date && `ngày ${dmy(saved.date)}, đang nhập ${dmy(b.date)}`,
    saved.partner !== b.partner && `đối tượng ${saved.partner}, đang nhập ${b.partner}`,
    saved.net_amount !== net && `tiền hàng ${moneyZ(saved.net_amount)}, đang nhập ${moneyZ(net)}`,
  ].filter(Boolean);
  return `Đã ghi ở chứng từ ${saved.voucher_no}${out.length ? ` (${out.join("; ")})` : ""}.`;
}

export async function confirmLinkLoss(view: TradeView, b: TradeIn, total: number): Promise<boolean> {
  if (!view.active) return true;
  const account = !!b.settlement_account && !!view.settlement_account && b.settlement_account !== view.settlement_account;
  const why = [
    b.partner !== view.partner && "đối tượng",
    (b.settlement !== view.settlement || account) && "tài khoản thanh toán",
    total < view.gross_amount && "số tiền (giảm)",
  ].filter(Boolean);
  if (!why.length) return true;
  const check = await api.get<CancelCheck>(`/vouchers/${view.voucher_id}/cancel-check`).catch(() => null);
  const links = (check?.effects ?? []).filter((e) => e.kind === "offset" || e.kind === "bank_line");
  if (!links.length) return true;
  const have = links.map((e) => (e.kind === "offset" ? `${e.count} dòng đối trừ công nợ` : `${e.count} dòng sao kê đã khớp`)).join(", ");
  return askConfirm("Chứng từ đã đối trừ, khớp sao kê", `Chứng từ ${view.voucher_no} đang có ${have}. Bạn đổi ${why.join(", ")} nên phần không còn đúng sẽ bị gỡ hoặc giảm. Vẫn cất?`, { ok: "Vẫn cất" });
}

export async function openDocument(
  id: string,
  openTrade: (t: { kind: "purchase" | "sale"; id: string }) => void,
  openVoucher: (t: { type: string; id: string }) => void,
): Promise<void> {
  const trade = await api.get<TradeView>(`/trade/documents/${id}`).catch(() => null);
  if (trade) { openTrade({ kind: trade.kind === "sale" ? "sale" : "purchase", id }); return; }
  const v = await api.get<VoucherView>(`/vouchers/${id}`);
  openVoucher({ type: v.voucher.voucher_type, id });
}
