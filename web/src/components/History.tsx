import { useState } from "react";
import { api } from "../api";
import { AUDIT_KIND, auditDetail } from "../audit";
import { moneyZ } from "../format";
import { useLoad } from "../store";
import { Modal } from "./Modal";

export interface HistoryRow { seq: number; at: string; actor: string; kind: string; subject: string; detail: string; snapshot: string | null }

const dt = (s: string) => (s ? new Date(s).toLocaleString("vi-VN") : "");

interface Snap { voucher?: { voucher_no?: string; posting_date?: string; memo?: string }; object?: string | null; lines_text?: { debit_account: string; credit_account: string; amount: number; memo: string }[] }

export function snapshotLines(json: string): string[] {
  try {
    const s = JSON.parse(json) as Snap;
    const head = [s.voucher?.voucher_no, s.voucher?.posting_date, s.voucher?.memo, s.object].filter(Boolean).join(" · ");
    return [head, ...(s.lines_text ?? []).map((l) => `Nợ ${l.debit_account} / Có ${l.credit_account}: ${moneyZ(l.amount)}${l.memo ? ` (${l.memo})` : ""}`)];
  } catch {
    return [];
  }
}

export function HistoryDialog({ id, no, onClose }: { id: string; no: string; onClose: () => void }) {
  const list = useLoad(() => api.get<HistoryRow[]>(`/vouchers/${id}/history`), [id]);
  const [open, setOpen] = useState<number | null>(null);
  return (
    <Modal wide title={`Lịch sử chứng từ ${no}`} onClose={onClose} footer={<button className="btn" onClick={onClose}>Đóng</button>}>
      {list.error && <div className="alert err">{list.error}</div>}
      {list.loading && <p className="muted">Đang tải…</p>}
      {list.data && !list.data.length && <p className="muted">Chưa có dòng nhật ký nào của chứng từ này.</p>}
      {list.data && list.data.length > 0 && (
        <table className="grid">
          <thead><tr><th className="u-w-150">Thời điểm</th><th className="u-w-110">Người làm</th><th className="u-w-170">Hành động</th><th className="u-w-110">Số</th><th>Lý do, thay đổi</th></tr></thead>
          <tbody>
            {list.data.map((r) => (
              <tr key={r.seq}>
                <td>{dt(r.at)}</td>
                <td>{r.actor}</td>
                <td>{AUDIT_KIND[r.kind] ?? r.kind}</td>
                <td>{r.subject}</td>
                <td>
                  {auditDetail(r.detail)}
                  {r.snapshot && <> <button type="button" className="btn small ghost" onClick={() => setOpen(open === r.seq ? null : r.seq)}>{open === r.seq ? "Ẩn nội dung" : "Xem nội dung lúc đó"}</button></>}
                  {r.snapshot && open === r.seq && <ul className="small" style={{ margin: "4px 0 0 16px" }}>{snapshotLines(r.snapshot).map((t, i) => <li key={i}>{t}</li>)}</ul>}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </Modal>
  );
}
