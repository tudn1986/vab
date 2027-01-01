import { useState } from "react";
import { api, ApiError, errText } from "../api";
import { Modal } from "./Modal";
import { REASON_MAX } from "./Ask";
import type { VoucherView } from "../types";

export function checkVoucherNo(s: string): string {
  const t = s.trim();
  if (!t) return "Nhập số chứng từ mới.";
  if ([...t].length > 20) return "Số chứng từ dài tối đa 20 ký tự.";
  if (/[\u0000-\u001f\u007f]/.test(t)) return "Số chứng từ có ký tự không in được.";
  return "";
}

export function suggestionOf(e: unknown): string | null {
  if (e instanceof ApiError && e.code === "voucher_no_taken") {
    const s = (e.details as { suggestion?: unknown } | undefined)?.suggestion;
    return typeof s === "string" && s ? s : null;
  }
  return null;
}

export function RenumberDialog({ id, current, version, posted, onDone, onClose }: {
  id: string; current: string; version?: number; posted: boolean;
  onDone: (v: VoucherView) => void; onClose: () => void;
}) {
  const [no, setNo] = useState(current);
  const [reason, setReason] = useState("");
  const [err, setErr] = useState("");
  const [hint, setHint] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    const bad = checkVoucherNo(no) || (no.trim() === current ? "Số mới giống số hiện tại." : "") || (!reason.trim() ? "Nhập lý do đổi số." : "");
    if (bad) { setErr(bad); return; }
    setBusy(true); setErr(""); setHint(null);
    try {
      const v = await api.post<VoucherView>(`/vouchers/${id}/renumber`, { voucher_no: no.trim(), reason: reason.trim(), version: version ?? null });
      onDone(v);
    } catch (e) {
      setErr(errText(e));
      setHint(suggestionOf(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal guard={false} title={`Sửa số chứng từ ${current}`} onClose={onClose} footer={<>
      <button className="btn ghost" onClick={onClose}>Thôi</button>
      <button className="btn primary" disabled={busy} onClick={() => void submit()}>Đổi số</button>
    </>}>
      <div className="form2" style={{ padding: 4 }}>
        <label htmlFor="rn-no">Số mới</label>
        <input id="rn-no" autoFocus maxLength={20} value={no} onChange={(e) => { setNo(e.target.value); setHint(null); }} onKeyDown={(e) => e.key === "Enter" && void submit()} />
        <label htmlFor="rn-reason">Lý do</label>
        <input id="rn-reason" maxLength={REASON_MAX} value={reason} placeholder="Ví dụ: đánh lại theo sổ giấy" onChange={(e) => setReason(e.target.value)} onKeyDown={(e) => e.key === "Enter" && void submit()} />
      </div>
      {err && <div className="alert err" role="alert">{err}{hint && <> <button className="btn small" onClick={() => { setNo(hint); setErr(""); setHint(null); }}>Dùng số {hint}</button></>}</div>}
      <p className="muted small u-mt-8">
        {posted
          ? "Chứng từ đã ghi sổ: chỉ đổi được khi kỳ kế toán còn mở. Sổ cái giữ số cũ làm dấu vết, các sổ và báo cáo hiện số mới. Nhật ký ghi số cũ, số mới và lý do."
          : "Nhật ký ghi số cũ, số mới và lý do."}
        {" "}Số không được trùng chứng từ khác cùng loại.
      </p>
    </Modal>
  );
}
