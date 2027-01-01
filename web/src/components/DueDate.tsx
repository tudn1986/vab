import { DateInput } from "./DateInput";
import { useState } from "react";
import { api, errText } from "../api";
import { dmy } from "../format";
import { useLoad } from "../store";

export interface VoucherDueView { voucher_id: string; doc_date: string; due_date: string; term_days: number }

export function termDue(docDate: string, days: number): string {
  const d = new Date(`${docDate}T00:00:00Z`);
  if (Number.isNaN(d.getTime())) return "";
  d.setUTCDate(d.getUTCDate() + Math.max(0, days));
  return d.toISOString().slice(0, 10);
}

export function DueDateBox({ id }: { id: string }) {
  const r = useLoad(() => api.get<VoucherDueView>(`/trade/documents/${id}/due`), [id]);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const v = r.data;
  if (!v) return null;
  const byTerm = termDue(v.doc_date, v.term_days);
  const save = async (due: string) => {
    setBusy(true);
    setErr("");
    try {
      await api.put(`/trade/documents/${id}/due`, { due_date: due });
      r.reload();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <span className="chk" title="Hạn thanh toán dùng cho tuổi nợ theo hạn và đối trừ chứng từ; không ghi sổ">
      Hạn thanh toán <DateInput aria-label="Hạn thanh toán" value={v.due_date || byTerm} min={v.doc_date} disabled={busy} onChange={(e) => void save(e.target.value === byTerm ? "" : e.target.value)} />
      {v.due_date ? <button className="btn ghost small" disabled={busy} onClick={() => void save("")}>Theo điều khoản ({v.term_days} ngày)</button>
        : <span className="muted small"> theo điều khoản {v.term_days} ngày{byTerm ? `, đến ${dmy(byTerm)}` : ""}</span>}
      {err && <span className="bad small"> {err}</span>}
    </span>
  );
}
