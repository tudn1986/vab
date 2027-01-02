import { useAccWarn } from "../accwarn";
import { useMemo, useState } from "react";
import { accountPick } from "../accpick";
import { api, errText } from "../api";
import { DateInput } from "../components/DateInput";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { PostingPreview } from "../components/PostingPreview";
import { isoToday, moneyZ } from "../format";
import { confirmPairs } from "../pairs";
import { useApp } from "../store";
import type { AssetView } from "./Assets";

export const disposeDefault = (a: Pick<AssetView, "kind" | "expense_account">) => (a.kind === "fixed" ? "811" : a.expense_account);
export function buildDispose(f: { date: string; reason: string; account: string }) {
  if (!f.date) return "Chọn ngày ghi giảm.";
  if (!f.reason.trim()) return "Nhập lý do ghi giảm.";
  return { date: f.date, reason: f.reason.trim(), loss_account: f.account };
}

export function DisposeDialog({ asset, onClose, onDone }: { asset: AssetView; onClose: () => void; onDone: () => void }) {
  const { leafAccounts } = useApp();
  const [f, setF] = useState({ date: isoToday(), reason: "", account: "" });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const picks = useMemo(() => accountPick(leafAccounts, /^(811|62|64|154|241)/, /^(1[1-4]|151|152|153|155|156|157|158|2[12]|3|4|5|7|911)/), [leafAccounts]);
  const path = `/assets/${asset.id}/dispose`;
  const body = buildDispose(f);
  const aw = useAccWarn();
  const save = async () => {
    if (typeof body === "string") { setErr(body); return; }
    setBusy(true); setErr("");
    try {
      if (!(await confirmPairs("POST", path, body))) return;
      await api.post(path, body);
      onDone();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const def = disposeDefault(asset);
  return (
    <Modal wide title={`Ghi giảm ${asset.code} - ${asset.name}`} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" data-nosave="" disabled={busy} onClick={save}>Ghi giảm</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Ngày ghi giảm (*)</label><DateInput aria-label="Ngày ghi giảm" value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <label>Lý do (*)</label><input aria-label="Lý do ghi giảm" value={f.reason} maxLength={200} onChange={(e) => setF({ ...f, reason: e.target.value })} placeholder="Thanh lý, nhượng bán, hỏng, mất" />
        <label>Giá trị còn lại</label><span><b>{moneyZ(asset.remaining)}</b></span>
        <label>Ghi Nợ TK</label><Picker label="TK nhận giá trị còn lại" warn={aw.cell({ fields: ["debit"], code: f.account || def })} items={picks} value={f.account} onChange={(v) => setF({ ...f, account: v })} placeholder={def} />
      </div>
      <p className="muted small">Bỏ trống TK thì giá trị còn lại ghi vào {def}{asset.kind === "fixed" ? " (chi phí khác)" : ", tài khoản chi phí khai trên thẻ"}.</p>
      <PostingPreview path={path} body={body} onFindings={aw.setFound} />
    </Modal>
  );
}
