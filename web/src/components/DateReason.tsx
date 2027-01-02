import { useState, type ReactNode } from "react";
import { errText } from "../api";
import { isoToday } from "../format";
import { DateInput } from "./DateInput";
import { Modal } from "./Modal";

export function DateReasonDialog({ title, intro, ok, withReason, initialDate, onOk, onClose }: {
  title: string; intro: ReactNode; ok: string; withReason: boolean; initialDate?: string;
  onOk: (date: string, reason: string) => Promise<void>; onClose: () => void;
}) {
  const [date, setDate] = useState(initialDate ?? isoToday());
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const ready = !!date && (!withReason || !!reason.trim());
  async function go() {
    setBusy(true);
    setErr("");
    try { await onOk(date, reason.trim()); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  }
  return (
    <Modal guard={false} title={title} onClose={onClose} footer={<>
      <button className="btn" onClick={onClose} disabled={busy}>Đóng</button>
      <button className="btn primary" disabled={!ready || busy} onClick={() => void go()}>{busy ? "Đang làm…" : ok}</button>
    </>}>
      <div className="muted u-mb-8">{intro}</div>
      <div className="field"><label>Ngày</label><DateInput aria-label="Ngày" value={date} onChange={(e) => setDate(e.target.value)} /></div>
      {withReason && <div className="field"><label>Lý do</label><textarea aria-label="Lý do" rows={2} className="u-w-100pc" value={reason} onChange={(e) => setReason(e.target.value)} /></div>}
      {err && <div className="alert err">{err}</div>}
    </Modal>
  );
}
