import { api, ApiError } from "./api";
import { askCancelReason } from "./components/Ask";
import { dmy, moneyZ } from "./format";
import type { VoucherView } from "./types";

export interface VoucherOwner { module: string; label: string; screen: string; run: boolean }
export interface CancelInfo { cancelled_no: string; cancelled_at: string; cancelled_by: string; reason: string }
export interface CancelCheck {
  voucher_id: string; voucher_type: string; voucher_no: string; posting_date: string; status: string; total: number; posted: boolean;
  blocked: { code: string; message: string } | null; owner: VoucherOwner | null;
  effects: { kind: string; count: number; text: string }[]; warnings: string[];
}

const monthOf = (iso: string) => (iso.length >= 7 ? `${iso.slice(5, 7)}/${iso.slice(0, 4)}` : iso);

export function cancelText(c: CancelCheck): { title: string; message: string; details: string[] } {
  const where = c.posted
    ? `sẽ ra khỏi danh sách, sổ và báo cáo tháng ${monthOf(c.posting_date)}`
    : "sẽ ra khỏi danh sách (chứng từ đang bỏ ghi, không còn trên sổ)";
  return {
    title: `Hủy chứng từ ${c.voucher_no}?`,
    message: `Chứng từ ngày ${dmy(c.posting_date)}, ${moneyZ(c.total)} đồng, ${where}. Nội dung còn trong nhật ký.`,
    details: c.effects.map((e) => `Cũng bị gỡ: ${e.text}.`),
  };
}

export async function cancelVoucher(id: string, no: string): Promise<VoucherView | null> {
  let check: CancelCheck | null = null;
  try {
    check = await api.get<CancelCheck>(`/vouchers/${id}/cancel-check`);
  } catch (e) {
    if (!(e instanceof ApiError && e.status === 404 && e.code !== "not_found")) throw e;
  }
  if (check?.blocked) throw new Error(check.blocked.message);
  const t = check ? cancelText(check) : { title: `Hủy chứng từ ${no}?`, message: "Chứng từ sẽ ra khỏi danh sách, sổ và báo cáo. Nội dung còn trong nhật ký.", details: [] };
  const reason = await askCancelReason(t.title, t.message, { details: t.details, warnings: check?.warnings });
  if (!reason) return null;
  return api.post<VoucherView>(`/vouchers/${id}/actions/cancel`, { reason });
}

export const cancelledToast = (no: string) => `Đã hủy ${no}. Xem trong Thiết lập › Nhật ký truy cập › Chứng từ đã hủy.`;
